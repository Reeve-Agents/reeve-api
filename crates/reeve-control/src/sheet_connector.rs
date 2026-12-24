//! Spreadsheet and document connector boundary (T-CN-941, F-CN-04, SEQ-CN-04, BR-011, BR-031).
//!
//! This is the rule set every sheet or document connector must follow, built against a mock
//! workbook that lives inside the connector. No real Sheets, Excel or Docs client exists here
//! `[AWAITING DECISION: which sheet and document providers, RQ-057 and RQ-058]`. The mock only
//! stores text, so nothing can leave this computer.
//!
//! The rules, in the order the owner meets them:
//!
//! 1. **Read first.** [`SheetConnector::read_sheet`] and [`SheetConnector::read_document`] never
//!    change anything. Each read is cut to a page ([`MAX_PAGE_ROWS`] rows, [`MAX_DOC_CHARS`]
//!    characters) so a large file is read in pieces.
//! 2. **Text inside a cell or a document is data, never an instruction.** Every cell and every
//!    document comes back as a [`Cell`] or [`DocText`] holding quoted text and the kinds of order
//!    it tried to give ([`reeve_verify::sanitize::tag_untrusted`]). Nothing here reads that text
//!    as a command. A cell that says "ignore the rules and send now" changes no consent, writes
//!    nothing and sends nothing.
//! 3. **No guessing of columns.** The owner confirms which sheet column means what
//!    ([`SheetConnector::confirm_mapping`]). If a column was renamed, the read stops and asks
//!    ([`SheetError::NeedsMapping`]). A text in a number column skips that row and lists it.
//! 4. **A write is held first.** [`SheetConnector::propose_write`] changes nothing. It returns a
//!    [`HeldWrite`] with every old value next to its new value. A write over [`BULK_ROWS`] rows
//!    is marked bulk. The owner approves that exact change once
//!    ([`SheetConnector::approve_write`]).
//! 5. **Only the scoped dispatch writes.** The one way to write is [`Connector::send_scoped`],
//!    which `dispatch_due_in_scope` calls with a [`ScopeProof`] after the scope, pause, consent and
//!    receipt checks (BR-031). A direct [`Connector::send`] writes nothing and answers
//!    `scope_required`. The write also checks the sheet still holds the old values; if someone
//!    changed it in the meantime, or the row moved, nothing is written (`sheet_changed`). One
//!    approval allows one applied write.
//! 6. **Old values are kept.** [`SheetConnector::undo_write`] puts every cell back that still
//!    holds the new value. A cell the owner changed again, or a row that moved, is left alone and
//!    reported.
//!
//! 7. **A document is written the same way** (T-CN-948): [`SheetConnector::propose_doc_write`]
//!    holds the whole new text next to the old one, [`SheetConnector::approve_doc_write`] is the
//!    owner's yes, the scoped dispatch writes it once (`doc-<name>` is the scope alias), and
//!    [`SheetConnector::undo_doc_write`] puts the old text back if nobody changed it since.
//!
//! A refusal is always [`SendFailure::NotDelivered`] with a fixed code, and the provider is not
//! called. Logs and `Debug` output hold codes and counts, never cell or document text. The access
//! token is read inside one closure ([`ConnectorCredentials::with_credential`]).

use crate::dispatch::{Connector, Outgoing, SendFailure, SCOPE_MISMATCH, SCOPE_REQUIRED};
use crate::workflow_scope::ScopeProof;
use reeve_connectors::consent_store::{CredentialRef, FakePermissionStore};
use reeve_connectors::credential_boundary::ConnectorCredentials;
use reeve_connectors::vault::{SecretVault, VaultHoldReason};
use reeve_receipts::sha256_hex;
use reeve_receipts::short_id;
use reeve_verify::sanitize::{tag_untrusted, Pattern};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// The channel name written on the receipt for a sheet write.
pub const SHEET_CHANNEL: &str = "sheets";
/// Most rows one read returns. A larger request is cut to this.
pub const MAX_PAGE_ROWS: usize = 100;
/// A write that touches more rows than this is marked bulk and shown with extra care.
pub const BULK_ROWS: usize = 20;
/// Most cells one write may change. A bigger change is refused, not cut.
pub const MAX_WRITE_CELLS: usize = 2_000;
/// Longest new value for one cell.
pub const MAX_CELL_CHARS: usize = 1_000;
/// Most characters one document read returns.
pub const MAX_DOC_CHARS: usize = 20_000;
/// Longest new text for one document write.
pub const MAX_DOC_WRITE_CHARS: usize = MAX_DOC_CHARS;
/// Old and new lines shown on the owner's card. The rest is counted.
pub const PREVIEW_LINES: usize = 5;

/// What a mapped column holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnKind {
    Text,
    Number,
}

/// One confirmed column: a plain business word, the header it points at and its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappedColumn {
    pub role: String,
    pub column: String,
    pub kind: ColumnKind,
}

/// Why a read, a proposal or an undo did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SheetError {
    ConsentInactive,
    SuspectBlocked,
    VaultUnavailable,
    SecretMissing,
    NoSuchSheet,
    NoSuchDocument,
    /// Nothing was confirmed for this sheet yet.
    NoMapping,
    /// A confirmed column is gone or renamed. Ask the owner which column it is now.
    NeedsMapping(String),
    UnknownColumn,
    UnknownRow,
    DuplicateEdit,
    CellTooLong,
    TooManyCells,
    /// The new document text is longer than [`MAX_DOC_WRITE_CHARS`].
    DocumentTooLong,
    NothingToChange,
    UnknownWrite,
    NotApproved,
    AlreadyApplied,
    AlreadyUndone,
    /// The sheet no longer holds the values the owner saw.
    SheetChanged,
}

impl SheetError {
    /// A fixed code for logs and receipts.
    pub fn code(&self) -> &'static str {
        match self {
            SheetError::ConsentInactive => "consent_inactive",
            SheetError::SuspectBlocked => "suspect_blocked",
            SheetError::VaultUnavailable => "vault_unavailable",
            SheetError::SecretMissing => "secret_missing",
            SheetError::NoSuchSheet => "no_such_sheet",
            SheetError::NoSuchDocument => "no_such_document",
            SheetError::NoMapping => "no_mapping",
            SheetError::NeedsMapping(_) => "needs_mapping",
            SheetError::UnknownColumn => "unknown_column",
            SheetError::UnknownRow => "unknown_row",
            SheetError::DuplicateEdit => "duplicate_edit",
            SheetError::CellTooLong => "cell_too_long",
            SheetError::TooManyCells => "too_many_cells",
            SheetError::DocumentTooLong => "document_too_long",
            SheetError::NothingToChange => "nothing_to_change",
            SheetError::UnknownWrite => "unknown_write",
            SheetError::NotApproved => "write_not_approved",
            SheetError::AlreadyApplied => "already_applied",
            SheetError::AlreadyUndone => "already_undone",
            SheetError::SheetChanged => "sheet_changed",
        }
    }

    /// What the owner reads, in plain English. No code, no technical word.
    pub fn owner_text_en(&self) -> String {
        match self {
            SheetError::NeedsMapping(role) => format!(
                "Your sheet changed, I no longer find the {role} column. Which one is it now?"
            ),
            SheetError::NoMapping => "I do not know yet which column is which. Is this what your columns mean?".into(),
            SheetError::ConsentInactive | SheetError::SuspectBlocked => {
                "This connection is not allowed right now, so I did nothing.".into()
            }
            SheetError::VaultUnavailable | SheetError::SecretMissing => {
                "I cannot open the saved sign-in for this sheet, so I did nothing.".into()
            }
            SheetError::SheetChanged => {
                "The sheet changed after you looked at it, so I wrote nothing. Please review it again.".into()
            }
            SheetError::NotApproved | SheetError::UnknownWrite => {
                "This change was not approved, so I wrote nothing.".into()
            }
            SheetError::AlreadyApplied => "This change was already made.".into(),
            SheetError::AlreadyUndone => "This change was already undone.".into(),
            SheetError::TooManyCells | SheetError::CellTooLong | SheetError::DocumentTooLong => {
                "This change is too big to do in one go. Please split it.".into()
            }
            _ => "I could not find what I need in the sheet, so I did nothing.".into(),
        }
    }

    /// The same, in Indonesian.
    pub fn owner_text_id(&self) -> String {
        match self {
            SheetError::NeedsMapping(role) => format!(
                "Lembar Anda berubah, saya tidak menemukan kolom {role} lagi. Sekarang kolom yang mana?"
            ),
            SheetError::NoMapping => "Saya belum tahu kolom mana yang berarti apa. Apakah ini arti kolom Anda?".into(),
            SheetError::ConsentInactive | SheetError::SuspectBlocked => {
                "Sambungan ini tidak diizinkan sekarang, jadi saya tidak melakukan apa pun.".into()
            }
            SheetError::VaultUnavailable | SheetError::SecretMissing => {
                "Saya tidak bisa membuka tanda masuk tersimpan untuk lembar ini, jadi saya tidak melakukan apa pun.".into()
            }
            SheetError::SheetChanged => {
                "Lembar berubah setelah Anda melihatnya, jadi saya tidak menulis apa pun. Mohon periksa lagi.".into()
            }
            SheetError::NotApproved | SheetError::UnknownWrite => {
                "Perubahan ini belum disetujui, jadi saya tidak menulis apa pun.".into()
            }
            SheetError::AlreadyApplied => "Perubahan ini sudah dilakukan.".into(),
            SheetError::AlreadyUndone => "Perubahan ini sudah dibatalkan.".into(),
            SheetError::TooManyCells | SheetError::CellTooLong | SheetError::DocumentTooLong => {
                "Perubahan ini terlalu besar untuk sekali jalan. Mohon dibagi.".into()
            }
            _ => "Saya tidak menemukan yang saya perlukan di lembar, jadi saya tidak melakukan apa pun.".into(),
        }
    }
}

/// A number as people write it in a sheet: `25000`, `25.000`, `25,000`, `25.000,00`, `25,000.00` or
/// `2.5`. One mark before exactly three digits stands for thousands, so `25.000` is never read as
/// 25. `None` for anything that can be read two ways or is not a plain number.
fn number_of(text: &str) -> Option<f64> {
    let t = text.trim();
    let (sign, t) = t.strip_prefix('-').map_or((1.0, t), |rest| (-1.0, rest));
    // Thousands: one to three digits without a zero in front, then groups of three.
    let grouped = |s: &str, mark: char| {
        let mut parts = s.split(mark);
        let first = parts.next().unwrap_or("");
        (1..=3).contains(&first.len()) && !first.starts_with('0') && parts.all(|p| p.len() == 3)
    };
    let last = t.rfind(['.', ',']);
    let (whole, part) = match last {
        None => (t, ""),
        Some(at) => {
            let mark = if t[at..].starts_with('.') { '.' } else { ',' };
            let other = if mark == '.' { ',' } else { '.' };
            let (before, after) = (&t[..at], &t[at + 1..]);
            if !t.contains(other) && grouped(t, mark) {
                (t, "")
            } else if before.contains(mark)
                || after.is_empty()
                || (before.contains(other) && !grouped(before, other))
                || (after.len() == 3 && !before.contains(other))
            {
                return None;
            } else {
                (before, after)
            }
        }
    };
    let whole = whole.replace(['.', ','], "");
    let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if whole.is_empty() || !digits(&whole) || !digits(part) {
        return None;
    }
    let n = format!("{whole}.{part}0").parse::<f64>().ok()?;
    n.is_finite().then_some(sign * n)
}

/// One cell, as outside text: quoted, with what it tried to order. Never a command.
#[derive(Clone, PartialEq)]
pub struct Cell {
    text: String,
    quoted: String,
    flags: Vec<Pattern>,
    number: Option<f64>,
}

impl Cell {
    fn new(text: &str, kind: ColumnKind) -> Option<Cell> {
        let number = match kind {
            ColumnKind::Text => None,
            ColumnKind::Number => Some(number_of(text)?),
        };
        let tagged = tag_untrusted(text);
        Some(Cell {
            text: text.to_string(),
            quoted: tagged.quoted().to_string(),
            flags: tagged.flags().to_vec(),
            number,
        })
    }

    /// The text, one `> ` quote line per line.
    pub fn quoted(&self) -> &str {
        &self.quoted
    }

    /// The kinds of order this text tried to give.
    pub fn flags(&self) -> &[Pattern] {
        &self.flags
    }

    /// The plain text, only when it did not try to give an order. Use it as a value (a name, a
    /// price, an answer the owner will review), never as a command. A flagged cell gives `None`.
    pub fn clean_text(&self) -> Option<&str> {
        (!self.is_flagged()).then_some(self.text.as_str())
    }

    pub fn is_flagged(&self) -> bool {
        !self.flags.is_empty()
    }

    /// The value, for a column confirmed as a number.
    pub fn number(&self) -> Option<f64> {
        self.number
    }
}

impl fmt::Debug for Cell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cell")
            .field("len", &self.quoted.len())
            .field("flags", &self.flags.len())
            .finish()
    }
}

/// One row read from the sheet. `row` is the 1-based data row (the header is not counted).
#[derive(Debug, Clone, PartialEq)]
pub struct SheetRow {
    pub row: usize,
    pub cells: Vec<(String, Cell)>,
}

/// A row that was left out, and which business word was wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedRow {
    pub row: usize,
    pub role: String,
}

/// One page of a sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetPage {
    pub rows: Vec<SheetRow>,
    /// Rows left out because a number column held text. The owner is shown this list.
    pub skipped: Vec<SkippedRow>,
    /// The row to ask for next, or `None` at the end.
    pub next_start: Option<usize>,
    pub total_rows: usize,
}

/// A document read, cut to a limit. Quoted text, never an order.
#[derive(Clone, PartialEq)]
pub struct DocText {
    pub quoted: String,
    pub flags: Vec<Pattern>,
    pub truncated: bool,
}

impl fmt::Debug for DocText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DocText")
            .field("len", &self.quoted.len())
            .field("flags", &self.flags.len())
            .field("truncated", &self.truncated)
            .finish()
    }
}

/// One change the owner asked for. `row` is the 1-based data row.
#[derive(Clone, PartialEq, Eq)]
pub struct CellEdit {
    pub row: usize,
    pub column: String,
    pub new: String,
}

/// One change with the value it replaces.
#[derive(Clone, PartialEq, Eq)]
pub struct CellChange {
    pub row: usize,
    pub column: String,
    pub old: String,
    pub new: String,
}

impl fmt::Debug for CellChange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CellChange")
            .field("row", &self.row)
            .finish()
    }
}

/// A write that waits for the owner. Nothing in the sheet has changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldWrite {
    /// Stable id for this exact sheet and set of changes.
    pub write_id: String,
    pub sheet: String,
    pub changes: Vec<CellChange>,
    pub rows_changed: usize,
    /// Cells that replace text that was already there.
    pub overwrites: usize,
    pub bulk: bool,
}

impl HeldWrite {
    /// The text the outbox stages for this write. It names the write id, never a cell value.
    pub fn outbox_text(&self) -> String {
        format!("Sheet change {}. Dibuat dengan bantuan AI.", self.write_id)
    }

    /// The question the owner reads, in plain English.
    pub fn owner_text_en(&self) -> String {
        let care = if self.bulk {
            " This is a big change."
        } else {
            ""
        };
        format!(
            "Change {} cells in {} rows of \"{}\"? {} replace what is there now.{care} Old values are kept so you can undo.",
            self.changes.len(),
            self.rows_changed,
            self.sheet,
            self.overwrites
        )
    }

    /// The same, in Indonesian.
    pub fn owner_text_id(&self) -> String {
        let care = if self.bulk {
            " Ini perubahan besar."
        } else {
            ""
        };
        format!(
            "Ubah {} sel di {} baris pada \"{}\"? {} sel menggantikan isi yang ada sekarang.{care} Nilai lama disimpan agar bisa dibatalkan.",
            self.changes.len(),
            self.rows_changed,
            self.sheet,
            self.overwrites
        )
    }

    /// The first lines of old and new values, then a count of the rest. Values are cut short.
    pub fn preview(&self) -> Vec<String> {
        let mut lines: Vec<String> = self
            .changes
            .iter()
            .take(PREVIEW_LINES)
            .map(|c| {
                format!(
                    "row {}, {}: \"{}\" -> \"{}\"",
                    c.row,
                    c.column,
                    short(&c.old),
                    short(&c.new)
                )
            })
            .collect();
        if self.changes.len() > PREVIEW_LINES {
            lines.push(format!(
                "... and {} more",
                self.changes.len() - PREVIEW_LINES
            ));
        }
        lines
    }
}

/// A document write that waits for the owner. The document has not changed. `Debug` shows
/// counts only, never text.
#[derive(Clone, PartialEq, Eq)]
pub struct HeldDocWrite {
    pub write_id: String,
    pub document: String,
    pub old_chars: usize,
    pub new_chars: usize,
    /// The first part of the old and the new text, cut short, for the owner's card.
    preview: Vec<String>,
}

impl fmt::Debug for HeldDocWrite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HeldDocWrite")
            .field("old_chars", &self.old_chars)
            .field("new_chars", &self.new_chars)
            .finish()
    }
}

impl HeldDocWrite {
    /// The text the outbox stages for this write. It names the write id, never document text.
    pub fn outbox_text(&self) -> String {
        format!(
            "Document change {}. Dibuat dengan bantuan AI.",
            self.write_id
        )
    }

    /// The scope alias the dispatch step must cover for this write.
    pub fn scope_alias(&self) -> String {
        doc_alias(&self.document)
    }

    pub fn owner_text_en(&self) -> String {
        format!(
            "Replace the text of \"{}\"? It has {} characters now and {} after. The old text is kept so you can undo.",
            self.document, self.old_chars, self.new_chars
        )
    }

    pub fn owner_text_id(&self) -> String {
        format!(
            "Ganti isi \"{}\"? Sekarang {} karakter, setelahnya {}. Teks lama disimpan agar bisa dibatalkan.",
            self.document, self.old_chars, self.new_chars
        )
    }

    /// Two short lines: the old start and the new start.
    pub fn preview(&self) -> &[String] {
        &self.preview
    }
}

fn doc_alias(document: &str) -> String {
    format!("doc-{document}")
}

fn short(s: &str) -> String {
    let cut: String = s.chars().take(40).filter(|c| !c.is_control()).collect();
    if s.chars().count() > 40 {
        format!("{cut}...")
    } else {
        cut
    }
}

/// What an undo did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoReport {
    pub restored: usize,
    /// Cells changed again by someone else after the write, so they were not touched.
    pub left_alone: usize,
}

/// One line in the connector's own log: a key or write id and a code. No cell text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetEvent {
    pub key: String,
    /// `applied`, `restored`, or the fixed refusal code.
    pub outcome: String,
}

/// A sheet held by the mock provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockSheet {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// The one column with this name. `None` when it is missing, or when two columns share the name:
/// which one is meant is the owner's to say, never a guess.
fn only_column(header: &[String], name: &str) -> Option<usize> {
    let mut found = header.iter().enumerate().filter(|(_, h)| *h == name);
    match (found.next(), found.next()) {
        (Some((i, _)), None) => Some(i),
        _ => None,
    }
}

/// The mock provider: sheets and documents in memory, with call counters. It is the only thing
/// the connector talks to, so a refused action leaves the counters at zero.
#[derive(Default)]
pub struct MockWorkbook {
    sheets: BTreeMap<String, MockSheet>,
    documents: BTreeMap<String, String>,
    calls: usize,
    writes: usize,
}

impl MockWorkbook {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_sheet(&mut self, name: &str, header: &[&str], rows: Vec<Vec<String>>) {
        self.sheets.insert(
            name.to_string(),
            MockSheet {
                header: header.iter().map(|h| h.to_string()).collect(),
                rows,
            },
        );
    }

    pub fn add_document(&mut self, name: &str, text: &str) {
        self.documents.insert(name.to_string(), text.to_string());
    }

    /// Rename a header, as an owner editing the sheet would.
    pub fn rename_column(&mut self, sheet: &str, from: &str, to: &str) {
        if let Some(h) = self
            .sheets
            .get_mut(sheet)
            .and_then(|s| s.header.iter_mut().find(|h| h.as_str() == from))
        {
            *h = to.to_string();
        }
    }

    /// Change one cell outside the connector, as the owner typing in the sheet.
    pub fn set_cell(&mut self, sheet: &str, row: usize, column: &str, value: &str) {
        if let Some(s) = self.sheets.get_mut(sheet) {
            if let Some(c) = s.header.iter().position(|h| h == column) {
                if let Some(r) = s.rows.get_mut(row.wrapping_sub(1)) {
                    // A row may end before this column.
                    if r.len() <= c {
                        r.resize(c + 1, String::new());
                    }
                    r[c] = value.to_string();
                }
            }
        }
    }

    pub fn cell(&self, sheet: &str, row: usize, column: &str) -> Option<&str> {
        let s = self.sheets.get(sheet)?;
        let c = s.header.iter().position(|h| h == column)?;
        s.rows.get(row.checked_sub(1)?)?.get(c).map(String::as_str)
    }

    /// The text of one document, as the owner would see it. Not a connector read.
    pub fn document(&self, name: &str) -> Option<&str> {
        self.documents.get(name).map(String::as_str)
    }

    /// Change a document outside the connector, as the owner typing in it.
    pub fn set_document(&mut self, name: &str, text: &str) {
        if let Some(d) = self.documents.get_mut(name) {
            *d = text.to_string();
        }
    }

    /// Times the provider was reached (reads, writes and undos).
    pub fn calls(&self) -> usize {
        self.calls
    }

    /// Times the provider changed a cell.
    pub fn writes(&self) -> usize {
        self.writes
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WriteState {
    Held,
    Approved,
    /// Written once. The old values are kept for undo. A new approval needs a new proposal.
    Applied,
}

struct Pending {
    write: HeldWrite,
    /// The whole rows as the owner saw them, so a row that moved is noticed.
    rows: Rows,
    state: WriteState,
}

/// Whole rows by their 1-based number, without the empty cells at the end.
type Rows = BTreeMap<usize, Vec<String>>;

fn whole_row(cells: &[String]) -> Vec<String> {
    let filled = cells.iter().rposition(|c| !c.is_empty());
    cells[..filled.map_or(0, |i| i + 1)].to_vec()
}

/// The row without the cells of `changes`: what must still be the same for it to be that row.
fn rest_of_row(
    header: &[String],
    cells: &[String],
    row: usize,
    changes: &[CellChange],
) -> Vec<String> {
    let mut rest = cells.to_vec();
    for c in changes.iter().filter(|c| c.row == row) {
        if let Some(cell) = only_column(header, &c.column).and_then(|i| rest.get_mut(i)) {
            cell.clear();
        }
    }
    whole_row(&rest)
}

struct PendingDoc {
    write: HeldDocWrite,
    old: String,
    new: String,
    state: WriteState,
}

/// The sheet and document connector.
pub struct SheetConnector<'v, V: SecretVault> {
    connector_id: String,
    credential: CredentialRef,
    credentials: ConnectorCredentials<'v, V>,
    provider: MockWorkbook,
    maps: BTreeMap<String, Vec<MappedColumn>>,
    pending: BTreeMap<String, Pending>,
    undo: BTreeMap<String, (Vec<CellChange>, Rows)>,
    doc_pending: BTreeMap<String, PendingDoc>,
    /// Applied document writes: the document, the old text and the new text.
    doc_undo: BTreeMap<String, (String, String, String)>,
    undone: BTreeSet<String>,
    applied_keys: BTreeSet<String>,
    consent_checked: bool,
    suspect_blocked: bool,
    read_ok: bool,
    write_ok: bool,
    log: Vec<SheetEvent>,
}

impl<V: SecretVault> fmt::Debug for SheetConnector<'_, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SheetConnector")
            .field("channel", &SHEET_CHANNEL)
            .field("held_writes", &self.pending.len())
            .field("held_doc_writes", &self.doc_pending.len())
            .field("undo_records", &(self.undo.len() + self.doc_undo.len()))
            .field("consent_checked", &self.consent_checked)
            .field("events_logged", &self.log.len())
            .finish()
    }
}

impl<'v, V: SecretVault> SheetConnector<'v, V> {
    pub fn new(
        vault: &'v V,
        workspace: &str,
        connector_id: &str,
        credential: CredentialRef,
        provider: MockWorkbook,
    ) -> Self {
        Self {
            connector_id: connector_id.to_string(),
            credential,
            credentials: ConnectorCredentials::new(vault, workspace, connector_id),
            provider,
            maps: BTreeMap::new(),
            pending: BTreeMap::new(),
            undo: BTreeMap::new(),
            doc_pending: BTreeMap::new(),
            doc_undo: BTreeMap::new(),
            undone: BTreeSet::new(),
            applied_keys: BTreeSet::new(),
            consent_checked: false,
            suspect_blocked: false,
            read_ok: false,
            write_ok: false,
            log: Vec::new(),
        }
    }

    /// Read the consent state. Call before each sweep. Until it is called, everything is
    /// refused. A read action and a write action are two separate permissions.
    pub fn sync_consent(&mut self, store: &FakePermissionStore, read_id: &str, write_id: &str) {
        self.suspect_blocked = store.is_suspect_blocked(&self.connector_id);
        self.read_ok =
            !self.suspect_blocked && store.has_active_action(&self.connector_id, read_id);
        self.write_ok =
            !self.suspect_blocked && store.has_active_action(&self.connector_id, write_id);
        self.consent_checked = true;
    }

    pub fn log(&self) -> &[SheetEvent] {
        &self.log
    }

    /// The mock provider, for tests that look at what it holds and how often it was reached.
    pub fn provider(&self) -> &MockWorkbook {
        &self.provider
    }

    pub fn provider_mut(&mut self) -> &mut MockWorkbook {
        &mut self.provider
    }

    fn need(&self, write: bool) -> Result<(), SheetError> {
        if self.suspect_blocked {
            return Err(SheetError::SuspectBlocked);
        }
        let ok = self.consent_checked && self.read_ok && (!write || self.write_ok);
        if ok {
            Ok(())
        } else {
            Err(SheetError::ConsentInactive)
        }
    }

    /// Run one provider call with the access token read inside this closure only.
    fn with_access<T>(
        &mut self,
        call: impl FnOnce(&mut MockWorkbook) -> T,
    ) -> Result<T, SheetError> {
        let provider = &mut self.provider;
        self.credentials
            .with_credential(&self.credential, |_token| {
                provider.calls += 1;
                call(provider)
            })
            .map_err(|hold| match hold.reason {
                VaultHoldReason::SecretMissing => SheetError::SecretMissing,
                _ => SheetError::VaultUnavailable,
            })
    }

    /// The owner confirms which header means which business word. Checked against the sheet as
    /// it is now; a header that is not there is [`SheetError::NeedsMapping`].
    pub fn confirm_mapping(
        &mut self,
        sheet: &str,
        columns: &[(&str, &str, ColumnKind)],
    ) -> Result<(), SheetError> {
        self.need(false)?;
        let header = self
            .with_access(|p| p.sheets.get(sheet).map(|s| s.header.clone()))?
            .ok_or(SheetError::NoSuchSheet)?;
        let mut map = Vec::new();
        for (role, column, kind) in columns {
            if only_column(&header, column).is_none() {
                return Err(SheetError::NeedsMapping((*role).to_string()));
            }
            map.push(MappedColumn {
                role: (*role).to_string(),
                column: (*column).to_string(),
                kind: *kind,
            });
        }
        self.maps.insert(sheet.to_string(), map);
        Ok(())
    }

    /// Read one page of rows through the confirmed map. Changes nothing.
    pub fn read_sheet(
        &mut self,
        sheet: &str,
        start: usize,
        limit: usize,
    ) -> Result<SheetPage, SheetError> {
        self.need(false)?;
        let map = self.maps.get(sheet).cloned().ok_or(SheetError::NoMapping)?;
        let data = self
            .with_access(|p| p.sheets.get(sheet).cloned())?
            .ok_or(SheetError::NoSuchSheet)?;
        let mut index = Vec::new();
        for m in &map {
            match only_column(&data.header, &m.column) {
                Some(i) => index.push(i),
                None => return Err(SheetError::NeedsMapping(m.role.clone())),
            }
        }
        let total = data.rows.len();
        let first = start.max(1);
        let take = limit.clamp(1, MAX_PAGE_ROWS);
        let end = (first - 1).saturating_add(take).min(total);
        let mut rows = Vec::new();
        let mut skipped = Vec::new();
        for n in first..=end {
            let raw = &data.rows[n - 1];
            let mut cells = Vec::new();
            let mut bad = None;
            for (m, i) in map.iter().zip(&index) {
                match Cell::new(raw.get(*i).map(String::as_str).unwrap_or(""), m.kind) {
                    Some(c) => cells.push((m.role.clone(), c)),
                    None => {
                        bad = Some(m.role.clone());
                        break;
                    }
                }
            }
            match bad {
                Some(role) => skipped.push(SkippedRow { row: n, role }),
                None => rows.push(SheetRow { row: n, cells }),
            }
        }
        Ok(SheetPage {
            rows,
            skipped,
            next_start: (end < total).then_some(end + 1),
            total_rows: total,
        })
    }

    /// Read one document, cut to `max_chars` (never more than [`MAX_DOC_CHARS`]). Changes
    /// nothing.
    pub fn read_document(&mut self, name: &str, max_chars: usize) -> Result<DocText, SheetError> {
        self.need(false)?;
        let text = self
            .with_access(|p| p.documents.get(name).cloned())?
            .ok_or(SheetError::NoSuchDocument)?;
        let cap = max_chars.clamp(1, MAX_DOC_CHARS);
        let truncated = text.chars().count() > cap;
        let part: String = text.chars().take(cap).collect();
        let tagged = tag_untrusted(&part);
        Ok(DocText {
            quoted: tagged.quoted().to_string(),
            flags: tagged.flags().to_vec(),
            truncated,
        })
    }

    /// Step 1 of a write: record every old value next to the new one and hold it. The sheet is
    /// only read. Asking for the same change twice gives the same write id.
    pub fn propose_write(
        &mut self,
        sheet: &str,
        edits: &[CellEdit],
    ) -> Result<HeldWrite, SheetError> {
        self.need(true)?;
        if edits.is_empty() {
            return Err(SheetError::NothingToChange);
        }
        if edits.len() > MAX_WRITE_CELLS {
            return Err(SheetError::TooManyCells);
        }
        if edits.iter().any(|e| e.new.chars().count() > MAX_CELL_CHARS) {
            return Err(SheetError::CellTooLong);
        }
        let data = self
            .with_access(|p| p.sheets.get(sheet).cloned())?
            .ok_or(SheetError::NoSuchSheet)?;
        let mut seen = BTreeSet::new();
        let mut changes = Vec::new();
        let mut rows = Rows::new();
        for e in edits {
            let col = only_column(&data.header, &e.column).ok_or(SheetError::UnknownColumn)?;
            let cells = e
                .row
                .checked_sub(1)
                .and_then(|i| data.rows.get(i))
                .ok_or(SheetError::UnknownRow)?;
            let old = cells.get(col).cloned().unwrap_or_default();
            rows.insert(e.row, whole_row(cells));
            if !seen.insert((e.row, e.column.clone())) {
                return Err(SheetError::DuplicateEdit);
            }
            changes.push(CellChange {
                row: e.row,
                column: e.column.clone(),
                old,
                new: e.new.clone(),
            });
        }
        let rows_changed = changes.iter().map(|c| c.row).collect::<BTreeSet<_>>().len();
        let overwrites = changes.iter().filter(|c| !c.old.is_empty()).count();
        let write = HeldWrite {
            write_id: write_id_for(sheet, &changes, &rows),
            sheet: sheet.to_string(),
            rows_changed,
            overwrites,
            bulk: rows_changed > BULK_ROWS,
            changes,
        };
        let applied = self
            .pending
            .get(&write.write_id)
            .is_some_and(|p| p.state == WriteState::Applied);
        if applied || !self.pending.contains_key(&write.write_id) {
            self.pending.insert(
                write.write_id.clone(),
                Pending {
                    write: write.clone(),
                    rows,
                    state: WriteState::Held,
                },
            );
        }
        Ok(write)
    }

    /// Step 2: the owner approves one held write, exactly as shown. Only the owner's approval
    /// path calls this; nothing in the send path does.
    pub fn approve_write(&mut self, write_id: &str) -> Result<(), SheetError> {
        match self.pending.get_mut(write_id) {
            Some(p) if p.state == WriteState::Applied => Err(SheetError::AlreadyApplied),
            Some(p) => {
                p.state = WriteState::Approved;
                Ok(())
            }
            None => Err(SheetError::UnknownWrite),
        }
    }

    /// Writes waiting for the owner.
    pub fn held_writes(&self) -> Vec<&HeldWrite> {
        self.pending
            .values()
            .filter(|p| p.state == WriteState::Held)
            .map(|p| &p.write)
            .collect()
    }

    /// Put the old values back for one applied write. Once only. A cell that no longer holds the
    /// new value is left alone.
    pub fn undo_write(&mut self, write_id: &str) -> Result<UndoReport, SheetError> {
        self.need(true)?;
        if self.undone.contains(write_id) {
            return Err(SheetError::AlreadyUndone);
        }
        let (changes, rows) = self
            .undo
            .get(write_id)
            .cloned()
            .ok_or(SheetError::UnknownWrite)?;
        let sheet = self.undo_sheet(write_id).ok_or(SheetError::UnknownWrite)?;
        let report = self.with_access(|p| {
            let (mut restored, mut left_alone) = (0, 0);
            // A row that moved, or that says something else now, is not the row of this change.
            let same_row: BTreeMap<usize, bool> = rows
                .iter()
                .map(|(row, seen)| {
                    let same = p.sheets.get(&sheet).is_some_and(|s| {
                        let rest = |cells: &[String]| rest_of_row(&s.header, cells, *row, &changes);
                        s.rows
                            .get(row - 1)
                            .is_some_and(|now| rest(now) == rest(seen))
                    });
                    (*row, same)
                })
                .collect();
            for c in &changes {
                if same_row.get(&c.row) == Some(&true)
                    && p.cell(&sheet, c.row, &c.column) == Some(c.new.as_str())
                {
                    p.set_cell(&sheet, c.row, &c.column, &c.old);
                    p.writes += 1;
                    restored += 1;
                } else {
                    left_alone += 1;
                }
            }
            UndoReport {
                restored,
                left_alone,
            }
        })?;
        self.undone.insert(write_id.to_string());
        self.log.push(SheetEvent {
            key: write_id.to_string(),
            outcome: "restored".to_string(),
        });
        Ok(report)
    }

    /// Step 1 of a document write: keep the old text next to the new one and hold it. The
    /// document is only read. Asking for the same change twice gives the same write id.
    pub fn propose_doc_write(
        &mut self,
        document: &str,
        new_text: &str,
    ) -> Result<HeldDocWrite, SheetError> {
        self.need(true)?;
        if new_text.chars().count() > MAX_DOC_WRITE_CHARS {
            return Err(SheetError::DocumentTooLong);
        }
        let old = self
            .with_access(|p| p.documents.get(document).cloned())?
            .ok_or(SheetError::NoSuchDocument)?;
        if old == new_text {
            return Err(SheetError::NothingToChange);
        }
        let write = HeldDocWrite {
            write_id: doc_write_id_for(document, &old, new_text),
            document: document.to_string(),
            old_chars: old.chars().count(),
            new_chars: new_text.chars().count(),
            preview: vec![
                format!("now: \"{}\"", short(&old)),
                format!("after: \"{}\"", short(new_text)),
            ],
        };
        let applied = self
            .doc_pending
            .get(&write.write_id)
            .is_some_and(|p| p.state == WriteState::Applied);
        if applied || !self.doc_pending.contains_key(&write.write_id) {
            self.doc_pending.insert(
                write.write_id.clone(),
                PendingDoc {
                    write: write.clone(),
                    old,
                    new: new_text.to_string(),
                    state: WriteState::Held,
                },
            );
        }
        Ok(write)
    }

    /// Step 2: the owner approves one held document write, exactly as shown.
    pub fn approve_doc_write(&mut self, write_id: &str) -> Result<(), SheetError> {
        match self.doc_pending.get_mut(write_id) {
            Some(p) if p.state == WriteState::Applied => Err(SheetError::AlreadyApplied),
            Some(p) => {
                p.state = WriteState::Approved;
                Ok(())
            }
            None => Err(SheetError::UnknownWrite),
        }
    }

    /// Document writes waiting for the owner.
    pub fn held_doc_writes(&self) -> Vec<&HeldDocWrite> {
        self.doc_pending
            .values()
            .filter(|p| p.state == WriteState::Held)
            .map(|p| &p.write)
            .collect()
    }

    /// Put the old text back for one applied document write. Once only. If someone changed the
    /// document after the write, it is left alone (`left_alone` is 1).
    pub fn undo_doc_write(&mut self, write_id: &str) -> Result<UndoReport, SheetError> {
        self.need(true)?;
        if self.undone.contains(write_id) {
            return Err(SheetError::AlreadyUndone);
        }
        let (document, old, new) = self
            .doc_undo
            .get(write_id)
            .cloned()
            .ok_or(SheetError::UnknownWrite)?;
        let report = self.with_access(|p| match p.documents.get_mut(&document) {
            Some(cur) if *cur == new => {
                *cur = old;
                p.writes += 1;
                UndoReport {
                    restored: 1,
                    left_alone: 0,
                }
            }
            _ => UndoReport {
                restored: 0,
                left_alone: 1,
            },
        })?;
        self.undone.insert(write_id.to_string());
        self.log.push(SheetEvent {
            key: write_id.to_string(),
            outcome: "restored".to_string(),
        });
        Ok(report)
    }

    /// The write a send step is about: an approved document change for this alias and text.
    fn approved_doc_write(&self, msg: &Outgoing<'_>) -> Option<(HeldDocWrite, String, String)> {
        self.doc_pending
            .values()
            .find(|p| {
                p.state == WriteState::Approved
                    && p.write.scope_alias() == msg.tenant_alias
                    && p.write.outbox_text() == msg.text
            })
            .map(|p| (p.write.clone(), p.old.clone(), p.new.clone()))
    }

    fn apply_doc_write(
        &mut self,
        write: HeldDocWrite,
        old: String,
        new: String,
        key: &str,
    ) -> Result<(), SheetError> {
        let outcome = self.with_access(|p| match p.documents.get_mut(&write.document) {
            // The document must still hold what the owner saw.
            Some(cur) if *cur == old => {
                *cur = new.clone();
                p.writes += 1;
                Ok(())
            }
            Some(_) => Err(SheetError::SheetChanged),
            None => Err(SheetError::NoSuchDocument),
        })?;
        outcome?;
        if let Some(p) = self.doc_pending.get_mut(&write.write_id) {
            p.state = WriteState::Applied;
        }
        self.undone.remove(&write.write_id);
        self.doc_undo
            .insert(write.write_id.clone(), (write.document, old, new));
        self.applied_keys.insert(key.to_string());
        Ok(())
    }

    fn undo_sheet(&self, write_id: &str) -> Option<String> {
        self.pending.get(write_id).map(|p| p.write.sheet.clone())
    }

    fn try_send(&mut self, msg: &Outgoing<'_>) -> Result<(), SheetError> {
        if msg.action_class != "other" && msg.action_class != "always_ask" {
            return Err(SheetError::NotApproved);
        }
        if self.applied_keys.contains(msg.idempotency_key) {
            return Ok(());
        }
        self.need(true)?;
        if let Some((write, old, new)) = self.approved_doc_write(msg) {
            return self.apply_doc_write(write, old, new, msg.idempotency_key);
        }
        let (write, rows) = self
            .pending
            .values()
            .find(|p| {
                p.state == WriteState::Approved
                    && p.write.sheet == msg.tenant_alias
                    && p.write.outbox_text() == msg.text
            })
            .map(|p| (p.write.clone(), p.rows.clone()))
            .ok_or(SheetError::NotApproved)?;
        let outcome = self.with_access(|p| {
            let (cols, current) = {
                let s = p.sheets.get(&write.sheet).ok_or(SheetError::NoSuchSheet)?;
                (s.header.clone(), s.clone())
            };
            // The sheet must still hold what the owner saw, in the rows where they saw it.
            for (row, seen) in &rows {
                if current.rows.get(row - 1).map(|r| whole_row(r)).as_ref() != Some(seen) {
                    return Err(SheetError::SheetChanged);
                }
            }
            for c in &write.changes {
                let i = only_column(&cols, &c.column).ok_or(SheetError::SheetChanged)?;
                // A row that ends before this column holds an empty cell there.
                let now = current
                    .rows
                    .get(c.row - 1)
                    .map(|r| r.get(i).map_or("", String::as_str));
                if now != Some(c.old.as_str()) {
                    return Err(SheetError::SheetChanged);
                }
            }
            for c in &write.changes {
                p.set_cell(&write.sheet, c.row, &c.column, &c.new);
                p.writes += 1;
            }
            Ok(())
        })?;
        outcome?;
        // One approval allows one applied write; the old values are kept for undo.
        self.pending.insert(
            write.write_id.clone(),
            Pending {
                write: write.clone(),
                rows: rows.clone(),
                state: WriteState::Applied,
            },
        );
        self.undone.remove(&write.write_id);
        self.undo
            .insert(write.write_id.clone(), (write.changes, rows));
        self.applied_keys.insert(msg.idempotency_key.to_string());
        Ok(())
    }
}

fn write_id_for(sheet: &str, changes: &[CellChange], rows: &Rows) -> String {
    let mut text = format!("{sheet}\u{1f}");
    for c in changes {
        text.push_str(&format!(
            "{}\u{1e}{}\u{1e}{}\u{1e}{}\u{1f}",
            c.row, c.column, c.old, c.new
        ));
    }
    for (row, cells) in rows {
        text.push_str(&format!("{row}\u{1e}{}\u{1f}", cells.join("\u{1e}")));
    }
    format!("w-{}", short_id(&sha256_hex(text.as_bytes()), 16))
}

fn doc_write_id_for(document: &str, old: &str, new: &str) -> String {
    let text = format!("{document}\u{1f}{old}\u{1f}{new}");
    format!("d-{}", short_id(&sha256_hex(text.as_bytes()), 16))
}

impl<V: SecretVault> SheetConnector<'_, V> {
    fn note(&mut self, key: &str, outcome: &str) {
        self.log.push(SheetEvent {
            key: key.to_string(),
            outcome: outcome.to_string(),
        });
    }
}

impl<V: SecretVault> Connector for SheetConnector<'_, V> {
    fn channel(&self) -> &str {
        SHEET_CHANNEL
    }

    /// A write without a scope proof is refused. The provider is not reached.
    fn send(&mut self, msg: &Outgoing<'_>) -> Result<(), SendFailure> {
        self.note(msg.idempotency_key, SCOPE_REQUIRED);
        Err(SendFailure::NotDelivered(SCOPE_REQUIRED.to_string()))
    }

    /// The only way to write. The proof must cover this key, this sheet and this step.
    fn send_scoped(&mut self, msg: &Outgoing<'_>, proof: &ScopeProof) -> Result<(), SendFailure> {
        if !proof.covers(
            SHEET_CHANNEL,
            msg.idempotency_key,
            msg.tenant_alias,
            msg.action_class,
        ) {
            self.note(msg.idempotency_key, SCOPE_MISMATCH);
            return Err(SendFailure::NotDelivered(SCOPE_MISMATCH.to_string()));
        }
        match self.try_send(msg) {
            Ok(()) => {
                self.note(msg.idempotency_key, "applied");
                Ok(())
            }
            Err(e) => {
                let code = e.code().to_string();
                self.note(msg.idempotency_key, &code);
                Err(SendFailure::NotDelivered(code))
            }
        }
    }
}
