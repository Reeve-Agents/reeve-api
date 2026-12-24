//! Customer record and duplicate matching (T-DP-940, BP-2.1.1, F-DP-09, F-CN-15, SEQ-CN-15).
//!
//! Starts empty (`KEP-17`), keeps one record per person with its source, suggests merges when
//! phone, email, or near-duplicate signals match (`"Are these two the same person?"`), preserves
//! every note across merges, and previews bulk imports (such as 120 rows) before saving while
//! listing malformed rows plainly.
//!
//! Match thresholds remain `[AWAITING DECISION: Hans, T-RD-942]`, so no match ever auto-merges;
//! every candidate match stays separate until the owner or a manager decides.
//!
//! Library only: no network, no clock of its own, no model calls, synthetic data only.

use crate::p2_defs::Choice;
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_connectors::mock_build::looks_secret;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, short_id, Body, DecisionBody, GuardError, Ledger,
    PiiScanner, Store,
};
use reeve_verify::sanitize::{tag_untrusted, Pattern};
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Receipt rail / workspace for customer record events.
pub const WORKSPACE: &str = "customers";
/// Agent name written on customer ledger receipts.
pub const AGENT: &str = "customer_record";
/// Open threshold marker linked to T-RD-942 / RQ-059.
pub const MATCH_THRESHOLD_MARKER: &str = "[AWAITING DECISION: Hans, T-RD-942]";

const CAPTURED: &str = "capture_customer";
const IMPORTED: &str = "import_customers";
/// On an import receipt, before the last name it gave.
const UP_TO: &str = "import-up-to-";

const MAX_NAME_CHARS: usize = 120;
const MAX_NOTE_CHARS: usize = 1_000;
const MAX_SOURCE_CHARS: usize = 64;
const MAX_EMAIL_CHARS: usize = 160;
const MAX_PHONE_DIGITS: usize = 15;
const MIN_PHONE_DIGITS: usize = 7;

fn pick<'a>(lang: Lang, en: &'a str, id: &'a str) -> &'a str {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

/// Where a customer record came from (`BP-2.1.1.1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordSource {
    Form,
    Chat,
    Social,
    Import,
    Manual,
}

impl RecordSource {
    pub fn code(self) -> &'static str {
        match self {
            RecordSource::Form => "form",
            RecordSource::Chat => "chat",
            RecordSource::Social => "social",
            RecordSource::Import => "import",
            RecordSource::Manual => "manual",
        }
    }
}

/// A note stored on a customer record. Text is always tagged as untrusted data (`P6`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomerNote {
    pub note_id: String,
    pub quoted_text: String,
    pub untrusted_flags: Vec<String>,
    pub source: RecordSource,
    pub added_at: u64,
}

/// One customer record owned by a single business (`BP-2.1.1`, `KEP-17`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomerRecord {
    pub alias: String,
    pub display_name: String,
    pub phone_normalized: Option<String>,
    pub email_normalized: Option<String>,
    pub source: RecordSource,
    pub source_label: String,
    pub created_at: u64,
    pub notes: Vec<CustomerNote>,
}

/// Input to capture a single lead/customer from a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeadInput {
    pub source: RecordSource,
    pub source_label: String,
    pub source_event_id: String,
    pub display_name: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub note: Option<String>,
}

/// Why two customer records are suspected to be the same person (`BP-2.1.1.2`, `T-RD-942`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchReason {
    SamePhone,
    SameEmail,
    NearDuplicate,
}

impl MatchReason {
    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (MatchReason::SamePhone, Lang::English) => "Same phone number",
            (MatchReason::SamePhone, Lang::Indonesian) => "Nomor telepon sama",
            (MatchReason::SameEmail, Lang::English) => "Same email address",
            (MatchReason::SameEmail, Lang::Indonesian) => "Alamat email sama",
            (MatchReason::NearDuplicate, Lang::English) => "Similar name or contact details",
            (MatchReason::NearDuplicate, Lang::Indonesian) => "Nama atau kontak mirip",
        }
    }
}

/// Status of a suggested merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeStatus {
    Pending,
    Merged,
    KeptSeparate,
    Undone,
    /// The question no longer applies because an earlier merge joined the two records.
    Superseded,
}

/// A duplicate/near-duplicate prompt asking the owner `"Are these two the same person?"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeSuggestion {
    pub suggestion_id: String,
    pub primary_alias: String,
    pub secondary_alias: String,
    pub reasons: Vec<MatchReason>,
    pub threshold_marker: String,
    pub question_en: String,
    pub question_id: String,
    pub choices_en: Vec<Choice>,
    pub choices_id: Vec<Choice>,
    pub explain_first_en: String,
    pub explain_first_id: String,
    pub status: MergeStatus,
    pub created_at: u64,
}

impl MergeSuggestion {
    pub fn question(&self, lang: Lang) -> &str {
        match lang {
            Lang::English => &self.question_en,
            Lang::Indonesian => &self.question_id,
        }
    }

    pub fn choices(&self, lang: Lang) -> &[Choice] {
        match lang {
            Lang::English => &self.choices_en,
            Lang::Indonesian => &self.choices_id,
        }
    }
}

/// Snapshot kept for undo after a merge (`F-CN-15`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct MergeUndoSnapshot {
    suggestion_id: String,
    primary_before: CustomerRecord,
    secondary_before: CustomerRecord,
    merged_at: u64,
    /// Notes Reeve added to keep a contact detail the merged record could not hold.
    contact_note_ids: Vec<String>,
    filled_phone: bool,
    filled_email: bool,
}

/// Outcome of capturing one customer lead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureOutcome {
    Created {
        record: CustomerRecord,
        merge_suggestions: Vec<MergeSuggestion>,
    },
    DuplicateEvent {
        existing_alias: String,
    },
}

/// Owner/manager choice for a pending merge suggestion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeDecision {
    Merge,
    KeepBoth,
}

/// One row in a spreadsheet/CSV import (`BP-2.1.1.3`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportRow {
    pub row_number: usize,
    pub display_name: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub note: Option<String>,
    pub source_label: String,
}

/// One validated row ready to save after owner confirmation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidatedImportRow {
    pub row_number: usize,
    pub display_name: String,
    pub phone_normalized: Option<String>,
    pub email_normalized: Option<String>,
    pub quoted_note: Option<(String, Vec<String>)>,
    pub source_label: String,
}

/// One malformed import row that cannot be saved (`BP-2.1.1.3`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BadImportRow {
    pub row_number: usize,
    pub reason_en: String,
    pub reason_id: String,
}

impl BadImportRow {
    pub fn reason(&self, lang: Lang) -> &str {
        match lang {
            Lang::English => &self.reason_en,
            Lang::Indonesian => &self.reason_id,
        }
    }
}

/// Potential duplicate surfaced during import preview (kept separate until owner decides).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportMergeHint {
    pub row_number: usize,
    pub existing_or_earlier_ref: String,
    pub reasons: Vec<MatchReason>,
}

/// Preview shown to the owner before saving any bulk import (`BP-2.1.1.3`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportPreview {
    pub preview_id: String,
    pub total_rows: usize,
    pub valid_rows: Vec<ValidatedImportRow>,
    pub bad_rows: Vec<BadImportRow>,
    pub merge_hints: Vec<ImportMergeHint>,
    pub question_en: String,
    pub question_id: String,
    pub choices_en: Vec<Choice>,
    pub choices_id: Vec<Choice>,
    pub explain_first_en: String,
    pub explain_first_id: String,
    pub requires_owner_confirmation: bool,
}

impl ImportPreview {
    pub fn question(&self, lang: Lang) -> &str {
        match lang {
            Lang::English => &self.question_en,
            Lang::Indonesian => &self.question_id,
        }
    }
}

/// Result of confirming an import preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportSummary {
    pub saved_count: usize,
    pub skipped_bad_count: usize,
    pub merge_suggestions_created: usize,
}

/// Errors from customer record operations.
#[derive(Debug)]
pub enum CustomerError {
    WrongOwner,
    WrongRole,
    ClockUnavailable,
    InvalidInput(String),
    NotFound(String),
    SuggestionNotPending(String),
    StalePreview,
    EmptyImport,
    AlreadyImported,
    UndoBlocked(String),
    NoteLossDetected { expected: usize, got: usize },
    Receipt(GuardError),
}

impl CustomerError {
    pub fn owner_message(&self, lang: Lang) -> String {
        match self {
            CustomerError::WrongOwner => pick(
                lang,
                "This customer list belongs to another business.",
                "Daftar pelanggan ini milik usaha lain.",
            )
            .to_string(),
            CustomerError::WrongRole => Role::Staff.refusal(lang).to_string(),
            CustomerError::ClockUnavailable => pick(
                lang,
                "Reeve could not read the time, so nothing was changed.",
                "Reeve tidak bisa membaca waktu, jadi tidak ada yang diubah.",
            )
            .to_string(),
            CustomerError::InvalidInput(why) => format!(
                "{}: {why}",
                pick(
                    lang,
                    "Customer details need a fix",
                    "Detail pelanggan perlu diperbaiki"
                )
            ),
            CustomerError::NotFound(_) => pick(
                lang,
                "That customer or merge question was not found.",
                "Pelanggan atau pertanyaan gabung itu tidak ditemukan.",
            )
            .to_string(),
            CustomerError::SuggestionNotPending(_) => pick(
                lang,
                "That merge question was already answered.",
                "Pertanyaan gabung itu sudah dijawab.",
            )
            .to_string(),
            CustomerError::StalePreview => pick(
                lang,
                "The import list changed after preview. Preview it again before saving.",
                "Daftar impor berubah setelah pratinjau. Pratinjau lagi sebelum menyimpan.",
            )
            .to_string(),
            CustomerError::EmptyImport => pick(
                lang,
                "There are no valid customer rows to import.",
                "Tidak ada baris pelanggan yang sah untuk diimpor.",
            )
            .to_string(),
            CustomerError::AlreadyImported => pick(
                lang,
                "This import list was already saved. Nothing was added twice.",
                "Daftar impor ini sudah disimpan. Tidak ada yang ditambahkan dua kali.",
            )
            .to_string(),
            CustomerError::UndoBlocked(_) => pick(
                lang,
                "This merge cannot be undone yet because a later merge or change builds on it. Undo the later one first.",
                "Penggabungan ini belum bisa dibatalkan karena ada penggabungan atau perubahan lain di atasnya. Batalkan yang terbaru dulu.",
            )
            .to_string(),
            CustomerError::NoteLossDetected { .. } => pick(
                lang,
                "Merge stopped because a customer note would be lost.",
                "Penggabungan dihentikan karena ada catatan pelanggan yang bisa hilang.",
            )
            .to_string(),
            CustomerError::Receipt(_) => pick(
                lang,
                "Reeve could not save the record safely, so nothing changed.",
                "Reeve tidak bisa menyimpan catatan dengan aman, jadi tidak ada yang berubah.",
            )
            .to_string(),
        }
    }
}

impl fmt::Display for CustomerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CustomerError::WrongOwner => write!(f, "wrong owner scope"),
            CustomerError::WrongRole => write!(f, "role may not decide customer merge or import"),
            CustomerError::ClockUnavailable => write!(f, "clock unavailable"),
            CustomerError::InvalidInput(why) => write!(f, "invalid customer input: {why}"),
            CustomerError::NotFound(id) => write!(f, "not found: {id}"),
            CustomerError::SuggestionNotPending(id) => write!(f, "merge already resolved: {id}"),
            CustomerError::StalePreview => write!(f, "import preview is stale"),
            CustomerError::EmptyImport => write!(f, "no valid rows to import"),
            CustomerError::AlreadyImported => write!(f, "import preview already saved"),
            CustomerError::UndoBlocked(why) => write!(f, "merge undo blocked: {why}"),
            CustomerError::NoteLossDetected { expected, got } => {
                write!(f, "note loss detected: expected {expected}, got {got}")
            }
            CustomerError::Receipt(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for CustomerError {}

/// Normalize a phone number to digits (mapping Indonesian `08...` to `628...` for matching).
pub fn normalize_phone(raw: &str) -> Result<String, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("empty phone");
    }
    if looks_secret(trimmed) {
        return Err("secret-like phone");
    }
    for ch in trimmed.chars() {
        if !(ch.is_ascii_digit() || matches!(ch, '+' | '-' | ' ' | '(' | ')')) {
            return Err("phone has unsupported characters");
        }
    }
    let mut digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
    if let Some(rest) = digits.strip_prefix("08") {
        digits = format!("628{rest}");
    }
    if digits.len() < MIN_PHONE_DIGITS || digits.len() > MAX_PHONE_DIGITS {
        return Err("phone length out of bounds");
    }
    Ok(digits)
}

/// Normalize an email address for duplicate checks.
pub fn normalize_email(raw: &str) -> Result<String, &'static str> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return Err("empty email");
    }
    if trimmed.len() > MAX_EMAIL_CHARS || looks_secret(&trimmed) {
        return Err("invalid email");
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err("email contains spaces");
    }
    let Some((local, domain)) = trimmed.split_once('@') else {
        return Err("email missing @");
    };
    if local.is_empty()
        || domain.is_empty()
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
        || domain.contains('@')
    {
        return Err("email domain invalid");
    }
    Ok(trimmed)
}

fn normalize_name_key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

fn pattern_name(p: Pattern) -> &'static str {
    match p {
        Pattern::IgnoreRules => "ignore_rules",
        Pattern::SendNow => "send_now",
        Pattern::RoleChange => "role_change",
        Pattern::SkipApproval => "skip_approval",
        Pattern::RevealPrompt => "reveal_prompt",
    }
}

fn sanitize_note_text(raw: &str) -> Result<(String, Vec<String>), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("empty note".to_string());
    }
    if trimmed.chars().count() > MAX_NOTE_CHARS {
        return Err("note too long".to_string());
    }
    if looks_secret(trimmed) {
        return Err("secret-like text in note".to_string());
    }
    let tagged = tag_untrusted(trimmed);
    let flags = tagged
        .flags()
        .iter()
        .map(|p| pattern_name(*p).to_string())
        .collect();
    Ok((tagged.quoted().to_string(), flags))
}

fn match_reasons(
    name: &str,
    phone: Option<&str>,
    email: Option<&str>,
    existing: &CustomerRecord,
) -> Vec<MatchReason> {
    let mut reasons = Vec::new();
    if let (Some(p), Some(ep)) = (phone, existing.phone_normalized.as_deref()) {
        if p == ep {
            reasons.push(MatchReason::SamePhone);
        } else if p.len() >= 7
            && ep.len() >= 7
            && (p[p.len() - 6..] == ep[ep.len() - 6..] || one_digit_apart(p, ep))
        {
            reasons.push(MatchReason::NearDuplicate);
        }
    }
    if let (Some(e), Some(ee)) = (email, existing.email_normalized.as_deref()) {
        if e == ee {
            reasons.push(MatchReason::SameEmail);
        } else if let (Some((l1, d1)), Some((l2, d2))) = (e.split_once('@'), ee.split_once('@')) {
            if d1 == d2 && one_char_apart(l1, l2) {
                reasons.push(MatchReason::NearDuplicate);
            }
        }
    }
    let k1 = normalize_name_key(name);
    let k2 = normalize_name_key(&existing.display_name);
    if !k1.is_empty()
        && !k2.is_empty()
        && (k1 == k2 || one_char_apart(&k1, &k2))
        && !reasons.contains(&MatchReason::NearDuplicate)
        && !reasons.contains(&MatchReason::SamePhone)
        && !reasons.contains(&MatchReason::SameEmail)
    {
        reasons.push(MatchReason::NearDuplicate);
    }
    reasons
}

fn one_digit_apart(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.chars().zip(b.chars()).filter(|(x, y)| x != y).count() == 1
}

fn one_char_apart(a: &str, b: &str) -> bool {
    if a == b {
        return false;
    }
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    if ac.len() == bc.len() {
        return ac.iter().zip(bc.iter()).filter(|(x, y)| x != y).count() == 1;
    }
    let (short, long) = if ac.len() + 1 == bc.len() {
        (&ac, &bc)
    } else if bc.len() + 1 == ac.len() {
        (&bc, &ac)
    } else {
        return false;
    };
    let mut i = 0;
    let mut j = 0;
    let mut skipped = false;
    while i < short.len() && j < long.len() {
        if short[i] == long[j] {
            i += 1;
            j += 1;
        } else if !skipped {
            skipped = true;
            j += 1;
        } else {
            return false;
        }
    }
    true
}

fn revalidate_import_row(row: &ValidatedImportRow) -> Result<(), CustomerError> {
    let bad =
        |why: &str| CustomerError::InvalidInput(format!("import row {}: {why}", row.row_number));
    let name = row.display_name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS || looks_secret(name) {
        return Err(bad("invalid name"));
    }
    let source = row.source_label.trim();
    if source.is_empty() || source.chars().count() > MAX_SOURCE_CHARS || looks_secret(source) {
        return Err(bad("invalid source"));
    }
    if row.phone_normalized.is_none() && row.email_normalized.is_none() {
        return Err(bad("phone or email is required"));
    }
    if let Some(phone) = row.phone_normalized.as_deref() {
        if normalize_phone(phone).as_deref() != Ok(phone) {
            return Err(bad("invalid phone"));
        }
    }
    if let Some(email) = row.email_normalized.as_deref() {
        if normalize_email(email).as_deref() != Ok(email) {
            return Err(bad("invalid email"));
        }
    }
    if let Some((text, _)) = &row.quoted_note {
        if !text.starts_with("> ")
            || text.chars().count() > MAX_NOTE_CHARS * 2
            || looks_secret(text)
        {
            return Err(bad("note is not quoted data"));
        }
    }
    Ok(())
}

/// Verify that a merged customer record kept every note from both inputs (`T-DP-940`).
pub fn verify_merge_preserves_notes(
    primary_before: &[CustomerNote],
    secondary_before: &[CustomerNote],
    merged_after: &[CustomerNote],
) -> Result<(), CustomerError> {
    let expected = primary_before.len() + secondary_before.len();
    let after_ids: BTreeSet<&str> = merged_after.iter().map(|n| n.note_id.as_str()).collect();
    let missing = primary_before
        .iter()
        .chain(secondary_before.iter())
        .any(|n| !after_ids.contains(n.note_id.as_str()));
    if missing || merged_after.len() < expected {
        return Err(CustomerError::NoteLossDetected {
            expected,
            got: merged_after.len(),
        });
    }
    Ok(())
}

/// Owner-scoped customer book (`KEP-17`: always starts empty).
#[derive(Debug, Clone)]
pub struct CustomerBook {
    owner: String,
    records: BTreeMap<String, CustomerRecord>,
    order: Vec<String>,
    seen_events: BTreeMap<(String, String), String>,
    suggestions: BTreeMap<String, MergeSuggestion>,
    undo_history: Vec<MergeUndoSnapshot>,
    imported_previews: BTreeSet<String>,
    next_alias: u64,
    next_note: u64,
    next_suggestion: u64,
}

impl CustomerBook {
    /// Start an empty customer book for one owner (`KEP-17`).
    pub fn new(owner: &str) -> Result<Self, CustomerError> {
        if owner.trim().is_empty() {
            return Err(CustomerError::WrongOwner);
        }
        Ok(Self {
            owner: owner.trim().to_string(),
            records: BTreeMap::new(),
            order: Vec::new(),
            seen_events: BTreeMap::new(),
            suggestions: BTreeMap::new(),
            undo_history: Vec::new(),
            imported_previews: BTreeSet::new(),
            next_alias: 1,
            next_note: 1,
            next_suggestion: 1,
        })
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// This customer and every record ever merged with it (T-DP-945).
    pub(crate) fn merged_with(&self, alias: &str) -> BTreeSet<String> {
        let mut all = BTreeSet::from([alias.to_string()]);
        loop {
            let before = all.len();
            for merge in &self.undo_history {
                let pair = [&merge.primary_before.alias, &merge.secondary_before.alias];
                if pair.iter().any(|a| all.contains(*a)) {
                    all.extend(pair.map(String::clone));
                }
            }
            if all.len() == before {
                return all;
            }
        }
    }

    /// Removes name, phone, email and notes, also the copies kept to undo a merge (T-DP-945).
    pub(crate) fn erase_customer(&mut self, alias: &str) {
        let all = self.merged_with(alias);
        self.records.retain(|a, _| !all.contains(a));
        self.order.retain(|a| !all.contains(a));
        self.undo_history.retain(|m| {
            !all.contains(&m.primary_before.alias) && !all.contains(&m.secondary_before.alias)
        });
        self.suggestions
            .retain(|_, s| !all.contains(&s.primary_alias) && !all.contains(&s.secondary_alias));
    }

    pub(crate) fn holds_customer(&self, alias: &str) -> bool {
        let all = self.merged_with(alias);
        self.records.keys().any(|a| all.contains(a))
            || self.undo_history.iter().any(|m| {
                all.contains(&m.primary_before.alias) || all.contains(&m.secondary_before.alias)
            })
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn list(&self, owner: &str) -> Result<Vec<&CustomerRecord>, CustomerError> {
        self.check_owner(owner)?;
        Ok(self
            .order
            .iter()
            .filter_map(|alias| self.records.get(alias))
            .collect())
    }

    pub fn get(&self, owner: &str, alias: &str) -> Result<&CustomerRecord, CustomerError> {
        self.check_owner(owner)?;
        self.records
            .get(alias)
            .ok_or_else(|| CustomerError::NotFound(alias.to_string()))
    }

    pub fn pending_merges(&self, owner: &str) -> Result<Vec<&MergeSuggestion>, CustomerError> {
        self.check_owner(owner)?;
        Ok(self
            .suggestions
            .values()
            .filter(|s| s.status == MergeStatus::Pending)
            .collect())
    }

    fn check_owner(&self, owner: &str) -> Result<(), CustomerError> {
        if owner.trim().is_empty() || owner.trim() != self.owner {
            return Err(CustomerError::WrongOwner);
        }
        Ok(())
    }

    fn next_alias(&mut self) -> String {
        let alias = format!("K{:02}", self.next_alias);
        self.next_alias += 1;
        alias
    }

    /// Moves past every name the ledger shows as given before a restart, and returns the one this
    /// `event` already had. A STOP, an owner's no and a sent message are kept under the name, so
    /// one name is one person for good.
    fn skip_given_names<S: Store>(
        &mut self,
        ledger: &Ledger<S>,
        event: Option<(&str, &str)>,
    ) -> Result<Option<String>, CustomerError> {
        let entries = ledger.store().entries().map_err(|e| {
            CustomerError::Receipt(GuardError::Ledger(reeve_receipts::LedgerError::Read(e)))
        })?;
        let mut had = None;
        for entry in &entries {
            let f = entry.fields();
            let text = |k: &str| f.get(k).and_then(|v| v.as_str());
            if text("agent") != Some(AGENT) {
                continue;
            }
            let last = match text("action") {
                Some(CAPTURED) => text("subject"),
                Some(IMPORTED) => text("conversation_id").and_then(|c| c.strip_prefix(UP_TO)),
                _ => None,
            };
            let Some(name) = last else { continue };
            if let Some(n) = name.strip_prefix('K').and_then(|n| n.parse::<u64>().ok()) {
                self.next_alias = self.next_alias.max(n.saturating_add(1));
            }
            if event.is_some_and(|(label, id)| {
                text("trace_hash") == Some(&self.capture_trace(name, label, id))
            }) {
                had = Some(name.to_string());
            }
        }
        Ok(had)
    }

    /// Ties a name to the event that made the record. No name, phone, email or text is in it.
    fn capture_trace(&self, alias: &str, source_label: &str, event_id: &str) -> String {
        sha256_hex(
            canonical_json(&json!({
                "owner_hash": sha256_hex(self.owner.as_bytes()),
                "alias": alias,
                "source": source_label,
                "event": event_id,
            }))
            .expect("canonical")
            .as_bytes(),
        )
    }

    fn next_note_id(&mut self) -> String {
        let id = format!("note-{:04}", self.next_note);
        self.next_note += 1;
        id
    }

    fn build_suggestion(
        &mut self,
        primary_alias: &str,
        secondary_alias: &str,
        reasons: Vec<MatchReason>,
        now: u64,
    ) -> MergeSuggestion {
        let id = format!("merge-{:04}", self.next_suggestion);
        self.next_suggestion += 1;
        MergeSuggestion {
            suggestion_id: id,
            primary_alias: primary_alias.to_string(),
            secondary_alias: secondary_alias.to_string(),
            reasons,
            threshold_marker: MATCH_THRESHOLD_MARKER.to_string(),
            question_en: "Are these two the same person?".to_string(),
            question_id: "Apakah dua orang ini sama?".to_string(),
            choices_en: vec![
                Choice {
                    label: "Merge records".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Keep both separate".to_string(),
                    recommended: false,
                },
                Choice {
                    label: "Explain first".to_string(),
                    recommended: false,
                },
            ],
            choices_id: vec![
                Choice {
                    label: "Gabungkan catatan".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Pisahkan keduanya".to_string(),
                    recommended: false,
                },
                Choice {
                    label: "Jelaskan dulu".to_string(),
                    recommended: false,
                },
            ],
            explain_first_en:
                "Merging combines both records and keeps every note. You can undo within 30 days."
                    .to_string(),
            explain_first_id:
                "Penggabungan menyatukan kedua catatan dan menjaga semua catatan lama. Anda bisa membatalkan dalam 30 hari."
                    .to_string(),
            status: MergeStatus::Pending,
            created_at: now,
        }
    }

    /// Capture one lead or customer record (`BP-2.1.1.1`, `BP-2.1.1.2`).
    /// Exact `(source_label, source_event_id)` replays return `DuplicateEvent`; matching phone,
    /// email, or near-duplicates keep records apart and suggest a merge.
    pub fn capture_lead<S: Store>(
        &mut self,
        owner: &str,
        input: LeadInput,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<CaptureOutcome, CustomerError> {
        self.check_owner(owner)?;
        let now = now.ok_or(CustomerError::ClockUnavailable)?;
        let now_i64 = i64::try_from(now).map_err(|_| CustomerError::ClockUnavailable)?;
        let at = wib_timestamp(now_i64);

        let source_label = input.source_label.trim().to_string();
        let event_id = input.source_event_id.trim().to_string();
        if source_label.is_empty()
            || source_label.chars().count() > MAX_SOURCE_CHARS
            || looks_secret(&source_label)
            || event_id.is_empty()
            || looks_secret(&event_id)
        {
            return Err(CustomerError::InvalidInput("invalid source".to_string()));
        }

        if let Some(existing_alias) = self
            .seen_events
            .get(&(source_label.clone(), event_id.clone()))
        {
            return Ok(CaptureOutcome::DuplicateEvent {
                existing_alias: existing_alias.clone(),
            });
        }

        let name = input.display_name.trim().to_string();
        if name.is_empty() || name.chars().count() > MAX_NAME_CHARS || looks_secret(&name) {
            return Err(CustomerError::InvalidInput("invalid name".to_string()));
        }

        let phone_normalized = match input
            .phone
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(p) => Some(normalize_phone(p).map_err(|e| CustomerError::InvalidInput(e.into()))?),
            None => None,
        };
        let email_normalized = match input
            .email
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(e) => Some(normalize_email(e).map_err(|e| CustomerError::InvalidInput(e.into()))?),
            None => None,
        };
        if phone_normalized.is_none() && email_normalized.is_none() {
            return Err(CustomerError::InvalidInput(
                "phone or email is required".to_string(),
            ));
        }

        let mut notes = Vec::new();
        if let Some(raw_note) = input
            .note
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let (quoted_text, untrusted_flags) =
                sanitize_note_text(raw_note).map_err(CustomerError::InvalidInput)?;
            let note_id = self.next_note_id();
            notes.push(CustomerNote {
                note_id,
                quoted_text,
                untrusted_flags,
                source: input.source,
                added_at: now,
            });
        }

        let candidate_matches: Vec<(String, Vec<MatchReason>)> = self
            .order
            .iter()
            .filter_map(|alias| {
                let existing = self.records.get(alias)?;
                let reasons = match_reasons(
                    &name,
                    phone_normalized.as_deref(),
                    email_normalized.as_deref(),
                    existing,
                );
                if reasons.is_empty() {
                    None
                } else {
                    Some((existing.alias.clone(), reasons))
                }
            })
            .collect();

        // An entry cut off before a restart keeps the name it had, or its next step would not fit.
        let alias = match self.skip_given_names(ledger, Some((&source_label, &event_id)))? {
            Some(had) if !self.records.contains_key(&had) => had,
            _ => self.next_alias(),
        };
        let record = CustomerRecord {
            alias: alias.clone(),
            display_name: name,
            phone_normalized,
            email_normalized,
            source: input.source,
            source_label: source_label.clone(),
            created_at: now,
            notes,
        };

        let trace_hash = self.capture_trace(&alias, &source_label, &event_id);

        append_checked(
            ledger,
            scanner,
            &Body::Decision(DecisionBody {
                at,
                workspace: WORKSPACE.to_string(),
                run_id: format!("capture-{alias}"),
                agent: AGENT.to_string(),
                conversation_id: format!("source-{}", input.source.code()),
                trace_hash,
                action: Some(CAPTURED.to_string()),
                action_class: None,
                subject: Some(alias.clone()),
            }),
        )
        .map_err(CustomerError::Receipt)?;

        self.records.insert(alias.clone(), record.clone());
        self.order.push(alias.clone());
        self.seen_events
            .insert((source_label, event_id), alias.clone());

        let mut created_suggestions = Vec::new();
        for (primary_alias, reasons) in candidate_matches {
            let suggestion = self.build_suggestion(&primary_alias, &alias, reasons, now);
            self.suggestions
                .insert(suggestion.suggestion_id.clone(), suggestion.clone());
            created_suggestions.push(suggestion);
        }

        Ok(CaptureOutcome::Created {
            record,
            merge_suggestions: created_suggestions,
        })
    }

    /// Resolve a merge suggestion (`Owner` or `Manager` only). Preserves all notes from both records.
    #[allow(clippy::too_many_arguments)]
    pub fn resolve_merge<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        suggestion_id: &str,
        decision: MergeDecision,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<MergeStatus, CustomerError> {
        self.check_owner(owner)?;
        if !role.may_decide() {
            return Err(CustomerError::WrongRole);
        }
        let now = now.ok_or(CustomerError::ClockUnavailable)?;
        let now_i64 = i64::try_from(now).map_err(|_| CustomerError::ClockUnavailable)?;
        let at = wib_timestamp(now_i64);

        let suggestion = self
            .suggestions
            .get(suggestion_id)
            .cloned()
            .ok_or_else(|| CustomerError::NotFound(suggestion_id.to_string()))?;
        if suggestion.status != MergeStatus::Pending {
            return Err(CustomerError::SuggestionNotPending(
                suggestion_id.to_string(),
            ));
        }

        match decision {
            MergeDecision::KeepBoth => {
                let trace_hash = sha256_hex(suggestion_id.as_bytes());
                append_checked(
                    ledger,
                    scanner,
                    &Body::Decision(DecisionBody {
                        at,
                        workspace: WORKSPACE.to_string(),
                        run_id: suggestion_id.to_string(),
                        agent: AGENT.to_string(),
                        conversation_id: "merge".to_string(),
                        trace_hash,
                        action: Some("keep_separate".to_string()),
                        action_class: None,
                        subject: Some(suggestion.primary_alias.clone()),
                    }),
                )
                .map_err(CustomerError::Receipt)?;

                if let Some(s) = self.suggestions.get_mut(suggestion_id) {
                    s.status = MergeStatus::KeptSeparate;
                }
                Ok(MergeStatus::KeptSeparate)
            }
            MergeDecision::Merge => {
                let primary_before = self
                    .records
                    .get(&suggestion.primary_alias)
                    .cloned()
                    .ok_or_else(|| CustomerError::NotFound(suggestion.primary_alias.clone()))?;
                let secondary_before = self
                    .records
                    .get(&suggestion.secondary_alias)
                    .cloned()
                    .ok_or_else(|| CustomerError::NotFound(suggestion.secondary_alias.clone()))?;

                let mut merged = primary_before.clone();
                let mut filled_phone = false;
                let mut filled_email = false;
                let mut contact_note_ids = Vec::new();
                if merged.phone_normalized.is_none() {
                    merged.phone_normalized = secondary_before.phone_normalized.clone();
                    filled_phone = merged.phone_normalized.is_some();
                }
                if merged.email_normalized.is_none() {
                    merged.email_normalized = secondary_before.email_normalized.clone();
                    filled_email = merged.email_normalized.is_some();
                }
                merged.notes.extend(secondary_before.notes.clone());
                // A record holds one phone and one email. A different contact detail on the
                // other record is kept as a note instead of being dropped silently.
                let mut kept_contacts = Vec::new();
                if let Some(other) = secondary_before.phone_normalized.as_deref() {
                    if merged.phone_normalized.as_deref() != Some(other) {
                        kept_contacts.push(format!(
                            "Other phone number from the merged record: {other}"
                        ));
                    }
                }
                if let Some(other) = secondary_before.email_normalized.as_deref() {
                    if merged.email_normalized.as_deref() != Some(other) {
                        kept_contacts.push(format!(
                            "Other email address from the merged record: {other}"
                        ));
                    }
                }
                for text in kept_contacts {
                    let (quoted_text, untrusted_flags) =
                        sanitize_note_text(&text).map_err(CustomerError::InvalidInput)?;
                    let note_id = self.next_note_id();
                    contact_note_ids.push(note_id.clone());
                    merged.notes.push(CustomerNote {
                        note_id,
                        quoted_text,
                        untrusted_flags,
                        source: RecordSource::Manual,
                        added_at: now,
                    });
                }

                verify_merge_preserves_notes(
                    &primary_before.notes,
                    &secondary_before.notes,
                    &merged.notes,
                )?;

                let trace_hash = sha256_hex(
                    canonical_json(&json!({
                        "suggestion_id": suggestion_id,
                        "primary": suggestion.primary_alias,
                        "secondary": suggestion.secondary_alias,
                        "notes_count": merged.notes.len(),
                    }))
                    .expect("canonical")
                    .as_bytes(),
                );

                append_checked(
                    ledger,
                    scanner,
                    &Body::Decision(DecisionBody {
                        at,
                        workspace: WORKSPACE.to_string(),
                        run_id: suggestion_id.to_string(),
                        agent: AGENT.to_string(),
                        conversation_id: "merge".to_string(),
                        trace_hash,
                        action: Some("merge_customers".to_string()),
                        action_class: None,
                        subject: Some(suggestion.primary_alias.clone()),
                    }),
                )
                .map_err(CustomerError::Receipt)?;

                self.records.insert(merged.alias.clone(), merged);
                self.records.remove(&suggestion.secondary_alias);
                self.order.retain(|a| a != &suggestion.secondary_alias);
                self.undo_history.push(MergeUndoSnapshot {
                    suggestion_id: suggestion_id.to_string(),
                    primary_before,
                    secondary_before,
                    merged_at: now,
                    contact_note_ids,
                    filled_phone,
                    filled_email,
                });
                if let Some(s) = self.suggestions.get_mut(suggestion_id) {
                    s.status = MergeStatus::Merged;
                }
                // Other open questions that named the removed record now point at the merged
                // record, so none is left pointing at a record that no longer exists.
                for other in self.suggestions.values_mut() {
                    if other.status != MergeStatus::Pending {
                        continue;
                    }
                    if other.primary_alias == suggestion.secondary_alias {
                        other.primary_alias = suggestion.primary_alias.clone();
                    }
                    if other.secondary_alias == suggestion.secondary_alias {
                        other.secondary_alias = suggestion.primary_alias.clone();
                    }
                    if other.primary_alias == other.secondary_alias {
                        other.status = MergeStatus::Superseded;
                    }
                }
                Ok(MergeStatus::Merged)
            }
        }
    }

    /// Undo a merge within 30 days (`F-CN-15`), restoring both original records and notes.
    pub fn undo_merge<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        suggestion_id: &str,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<(), CustomerError> {
        self.check_owner(owner)?;
        if !role.may_decide() {
            return Err(CustomerError::WrongRole);
        }
        let now = now.ok_or(CustomerError::ClockUnavailable)?;
        let now_i64 = i64::try_from(now).map_err(|_| CustomerError::ClockUnavailable)?;
        let at = wib_timestamp(now_i64);
        let pos = self
            .undo_history
            .iter()
            .position(|u| u.suggestion_id == suggestion_id)
            .ok_or_else(|| CustomerError::NotFound(suggestion_id.to_string()))?;
        let snap = &self.undo_history[pos];
        const THIRTY_DAYS_SECS: u64 = 30 * 24 * 60 * 60;
        if now.saturating_sub(snap.merged_at) > THIRTY_DAYS_SECS {
            return Err(CustomerError::InvalidInput("undo window expired".into()));
        }

        // Undo only takes back what this merge added. Anything a later merge brought into the
        // kept record stays, and a merge that built on this one must be undone first.
        let primary_alias = snap.primary_before.alias.clone();
        let secondary_alias = snap.secondary_before.alias.clone();
        let Some(current) = self.records.get(&primary_alias) else {
            return Err(CustomerError::UndoBlocked(
                "the kept record was merged again".to_string(),
            ));
        };
        if self.records.contains_key(&secondary_alias) {
            return Err(CustomerError::UndoBlocked(
                "the other record already exists".to_string(),
            ));
        }
        let taken_ids: BTreeSet<&str> = snap
            .secondary_before
            .notes
            .iter()
            .map(|n| n.note_id.as_str())
            .chain(snap.contact_note_ids.iter().map(String::as_str))
            .collect();
        let current_ids: BTreeSet<&str> =
            current.notes.iter().map(|n| n.note_id.as_str()).collect();
        if !taken_ids.iter().all(|id| current_ids.contains(id)) {
            return Err(CustomerError::UndoBlocked(
                "a merged note is no longer on the kept record".to_string(),
            ));
        }
        let mut restored_primary = current.clone();
        restored_primary
            .notes
            .retain(|n| !taken_ids.contains(n.note_id.as_str()));
        if snap.filled_phone
            && restored_primary.phone_normalized == snap.secondary_before.phone_normalized
        {
            restored_primary.phone_normalized = snap.primary_before.phone_normalized.clone();
        }
        if snap.filled_email
            && restored_primary.email_normalized == snap.secondary_before.email_normalized
        {
            restored_primary.email_normalized = snap.primary_before.email_normalized.clone();
        }

        let trace_hash = sha256_hex(suggestion_id.as_bytes());
        append_checked(
            ledger,
            scanner,
            &Body::Decision(DecisionBody {
                at,
                workspace: WORKSPACE.to_string(),
                run_id: format!("undo-{suggestion_id}"),
                agent: AGENT.to_string(),
                conversation_id: "merge".to_string(),
                trace_hash,
                action: Some("undo_merge".to_string()),
                action_class: None,
                subject: Some(snap.primary_before.alias.clone()),
            }),
        )
        .map_err(CustomerError::Receipt)?;

        let snap = self.undo_history.remove(pos);
        self.records.insert(primary_alias, restored_primary);
        self.records
            .insert(secondary_alias.clone(), snap.secondary_before);
        if !self.order.contains(&secondary_alias) {
            self.order.push(secondary_alias);
        }
        if let Some(s) = self.suggestions.get_mut(suggestion_id) {
            s.status = MergeStatus::Undone;
        }
        Ok(())
    }

    /// Preview a customer import batch (`BP-2.1.1.3`) without saving any rows.
    /// Malformed rows are listed in `bad_rows`; valid rows require owner confirmation before saving.
    pub fn preview_import(
        &self,
        owner: &str,
        rows: &[ImportRow],
    ) -> Result<ImportPreview, CustomerError> {
        self.check_owner(owner)?;
        let mut valid_rows: Vec<ValidatedImportRow> = Vec::new();
        let mut bad_rows = Vec::new();
        let mut merge_hints = Vec::new();

        for row in rows {
            let name = row.display_name.trim();
            let source_label = row.source_label.trim();
            if name.is_empty() || name.chars().count() > MAX_NAME_CHARS || looks_secret(name) {
                bad_rows.push(BadImportRow {
                    row_number: row.row_number,
                    reason_en: "Missing or invalid customer name.".to_string(),
                    reason_id: "Nama pelanggan kosong atau tidak valid.".to_string(),
                });
                continue;
            }
            if source_label.is_empty()
                || source_label.chars().count() > MAX_SOURCE_CHARS
                || looks_secret(source_label)
            {
                bad_rows.push(BadImportRow {
                    row_number: row.row_number,
                    reason_en: "Missing or invalid import source.".to_string(),
                    reason_id: "Sumber impor kosong atau tidak valid.".to_string(),
                });
                continue;
            }

            let phone_normalized = match row
                .phone
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(p) => match normalize_phone(p) {
                    Ok(norm) => Some(norm),
                    Err(_) => {
                        bad_rows.push(BadImportRow {
                            row_number: row.row_number,
                            reason_en: "Phone number format is invalid.".to_string(),
                            reason_id: "Format nomor telepon tidak valid.".to_string(),
                        });
                        continue;
                    }
                },
                None => None,
            };

            let email_normalized = match row
                .email
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(e) => match normalize_email(e) {
                    Ok(norm) => Some(norm),
                    Err(_) => {
                        bad_rows.push(BadImportRow {
                            row_number: row.row_number,
                            reason_en: "Email address format is invalid.".to_string(),
                            reason_id: "Format alamat email tidak valid.".to_string(),
                        });
                        continue;
                    }
                },
                None => None,
            };

            if phone_normalized.is_none() && email_normalized.is_none() {
                bad_rows.push(BadImportRow {
                    row_number: row.row_number,
                    reason_en: "Missing both phone number and email address.".to_string(),
                    reason_id: "Nomor telepon dan alamat email keduanya kosong.".to_string(),
                });
                continue;
            }

            let quoted_note = match row.note.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(raw_note) => match sanitize_note_text(raw_note) {
                    Ok(q) => Some(q),
                    Err(_) => {
                        bad_rows.push(BadImportRow {
                            row_number: row.row_number,
                            reason_en: "Note text is unsafe or too long.".to_string(),
                            reason_id: "Teks catatan tidak aman atau terlalu panjang.".to_string(),
                        });
                        continue;
                    }
                },
                None => None,
            };

            for existing in self.records.values() {
                let reasons = match_reasons(
                    name,
                    phone_normalized.as_deref(),
                    email_normalized.as_deref(),
                    existing,
                );
                if !reasons.is_empty() {
                    merge_hints.push(ImportMergeHint {
                        row_number: row.row_number,
                        existing_or_earlier_ref: existing.alias.clone(),
                        reasons,
                    });
                }
            }

            for earlier in &valid_rows {
                let fake_record = CustomerRecord {
                    alias: format!("row-{}", earlier.row_number),
                    display_name: earlier.display_name.clone(),
                    phone_normalized: earlier.phone_normalized.clone(),
                    email_normalized: earlier.email_normalized.clone(),
                    source: RecordSource::Import,
                    source_label: earlier.source_label.clone(),
                    created_at: 0,
                    notes: Vec::new(),
                };
                let reasons = match_reasons(
                    name,
                    phone_normalized.as_deref(),
                    email_normalized.as_deref(),
                    &fake_record,
                );
                if !reasons.is_empty() {
                    merge_hints.push(ImportMergeHint {
                        row_number: row.row_number,
                        existing_or_earlier_ref: format!("row-{}", earlier.row_number),
                        reasons,
                    });
                }
            }

            valid_rows.push(ValidatedImportRow {
                row_number: row.row_number,
                display_name: name.to_string(),
                phone_normalized,
                email_normalized,
                quoted_note,
                source_label: source_label.to_string(),
            });
        }

        let preview_id = sha256_hex(
            canonical_json(&serde_json::to_value(&valid_rows).expect("valid rows serialise"))
                .expect("canonical")
                .as_bytes(),
        );
        let valid_count = valid_rows.len();

        Ok(ImportPreview {
            preview_id,
            total_rows: rows.len(),
            valid_rows,
            bad_rows,
            merge_hints,
            question_en: format!("Import these {valid_count} rows?"),
            question_id: format!("Impor {valid_count} baris ini?"),
            choices_en: vec![
                Choice {
                    label: "Import valid rows".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Cancel import".to_string(),
                    recommended: false,
                },
                Choice {
                    label: "Explain first".to_string(),
                    recommended: false,
                },
            ],
            choices_id: vec![
                Choice {
                    label: "Impor baris yang sah".to_string(),
                    recommended: true,
                },
                Choice {
                    label: "Batalkan impor".to_string(),
                    recommended: false,
                },
                Choice {
                    label: "Jelaskan dulu".to_string(),
                    recommended: false,
                },
            ],
            explain_first_en:
                "Only valid rows are saved. Malformed rows are skipped and listed, and possible duplicates stay separate until you review them."
                    .to_string(),
            explain_first_id:
                "Hanya baris yang sah yang disimpan. Baris bermasalah dilewati dan didaftar, dan dugaan duplikat tetap terpisah sampai Anda periksa."
                    .to_string(),
            requires_owner_confirmation: true,
        })
    }

    /// Save a previously previewed import after owner/manager confirmation (`BP-2.1.1.3`).
    #[allow(clippy::too_many_arguments)]
    pub fn confirm_import<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        preview: &ImportPreview,
        approved_preview_id: &str,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<ImportSummary, CustomerError> {
        self.check_owner(owner)?;
        if !role.may_decide() {
            return Err(CustomerError::WrongRole);
        }
        let now = now.ok_or(CustomerError::ClockUnavailable)?;
        let now_i64 = i64::try_from(now).map_err(|_| CustomerError::ClockUnavailable)?;
        let at = wib_timestamp(now_i64);

        let current_id = sha256_hex(
            canonical_json(
                &serde_json::to_value(&preview.valid_rows).expect("valid rows serialise"),
            )
            .expect("canonical")
            .as_bytes(),
        );
        if preview.preview_id != approved_preview_id || preview.preview_id != current_id {
            return Err(CustomerError::StalePreview);
        }
        if preview.valid_rows.is_empty() {
            return Err(CustomerError::EmptyImport);
        }
        if self.imported_previews.contains(&preview.preview_id) {
            return Err(CustomerError::AlreadyImported);
        }
        // The preview is data handed back by the caller, so every row is checked again.
        for row in &preview.valid_rows {
            revalidate_import_row(row)?;
        }

        let trace_hash = sha256_hex(
            canonical_json(&json!({
                "preview_id": preview.preview_id,
                "valid_count": preview.valid_rows.len(),
                "bad_count": preview.bad_rows.len(),
            }))
            .expect("canonical")
            .as_bytes(),
        );
        // The receipt names the last of the names this import gives, so none is given again.
        self.skip_given_names(ledger, None)?;
        let last = self.next_alias + preview.valid_rows.len() as u64 - 1;
        append_checked(
            ledger,
            scanner,
            &Body::Decision(DecisionBody {
                at,
                workspace: WORKSPACE.to_string(),
                run_id: format!("import-{}", short_id(&preview.preview_id, 12)),
                agent: AGENT.to_string(),
                conversation_id: format!("{UP_TO}K{last:02}"),
                trace_hash,
                action: Some(IMPORTED.to_string()),
                action_class: None,
                subject: None,
            }),
        )
        .map_err(CustomerError::Receipt)?;

        let mut merge_suggestions_created = 0;
        for row in &preview.valid_rows {
            let mut notes = Vec::new();
            if let Some((quoted_text, untrusted_flags)) = &row.quoted_note {
                let note_id = self.next_note_id();
                notes.push(CustomerNote {
                    note_id,
                    quoted_text: quoted_text.clone(),
                    untrusted_flags: untrusted_flags.clone(),
                    source: RecordSource::Import,
                    added_at: now,
                });
            }

            let candidate_matches: Vec<(String, Vec<MatchReason>)> = self
                .order
                .iter()
                .filter_map(|alias| {
                    let existing = self.records.get(alias)?;
                    let reasons = match_reasons(
                        &row.display_name,
                        row.phone_normalized.as_deref(),
                        row.email_normalized.as_deref(),
                        existing,
                    );
                    if reasons.is_empty() {
                        None
                    } else {
                        Some((existing.alias.clone(), reasons))
                    }
                })
                .collect();

            let alias = self.next_alias();
            let record = CustomerRecord {
                alias: alias.clone(),
                display_name: row.display_name.clone(),
                phone_normalized: row.phone_normalized.clone(),
                email_normalized: row.email_normalized.clone(),
                source: RecordSource::Import,
                source_label: row.source_label.clone(),
                created_at: now,
                notes,
            };
            self.records.insert(alias.clone(), record);
            self.order.push(alias.clone());

            for (primary_alias, reasons) in candidate_matches {
                let suggestion = self.build_suggestion(&primary_alias, &alias, reasons, now);
                self.suggestions
                    .insert(suggestion.suggestion_id.clone(), suggestion);
                merge_suggestions_created += 1;
            }
        }

        self.imported_previews.insert(preview.preview_id.clone());
        Ok(ImportSummary {
            saved_count: preview.valid_rows.len(),
            skipped_bad_count: preview.bad_rows.len(),
            merge_suggestions_created,
        })
    }
}
