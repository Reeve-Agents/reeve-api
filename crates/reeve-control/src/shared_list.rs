//! One shared list of orders and customer requests, for the owner and staff (T-CN-949, F-CN-14,
//! SEQ-CN-14, BP-2.1.1.1, BP-3.1.1.1, BR-031).
//!
//! **What the list promises.**
//! - Orders and requests sit in one table, newest first. The owner, a manager, staff and a viewer
//!   all see the same list ([`SharedList::view`]). Only the owner or a manager may change it.
//! - Every write goes into the one table the list was built for ([`LIST_TABLE`]). The caller names
//!   the table on every call; any other name is refused and recorded, and nothing is written.
//! - The list belongs to one owner. Another owner who asks for it is refused and the attempt is
//!   recorded; no row is shown.
//! - Adding the same order or request twice makes one line, not two ([`Change::Unchanged`]). A line
//!   has a fixed name made from its source, so rebuilding the list after a restart from the same
//!   orders gives the same lines.
//! - Words from a customer, item names and file names are data. They are shown quoted and flagged
//!   when they read like an order ([`ListEntry::summary_flagged`]); nothing in them is followed.
//! - A write that cannot be recorded in the ledger is not done. The line only appears after its
//!   receipt is written.
//! - A new list starts with consent off ([`SharedList::new`]); nothing is read or written until the
//!   owner's consent is active ([`SharedList::sync_consent`]).
//!
//! **Receipts** hold short codes and hashes only: no customer words, no item names, no file names.
//!
//! This module builds on [`MockTableConnector`] (T-CN-943) and does not change it. Writes here are
//! the owner's own records, not messages sent to a person, so they do not go through scoped
//! dispatch; anything that is sent still uses `BR-031` through the table connector's
//! `send_scoped`.
//!
//! **Mock only.** In memory, no real table app. Library only: no network, no clock of its own
//! (time comes in as Unix seconds), no model calls.

use crate::order_record::{OrderRecord, OrderStatus};
use crate::role::Role;
use crate::table_connector::{
    ColumnSpec, ColumnType, MockTableConnector, RowWrite, SharedRow, TableError, TableSchema,
    TableValue, TableWriteOutcome,
};
use reeve_api::requests::wib_timestamp;
use reeve_connectors::mock_build::looks_secret;
use reeve_connectors::{
    validate_request, ActionKind, ConsentAction, ConsentRequest, CredentialRef, FakePermissionStore,
};
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, Body, Ledger, OperationBody, OperationEvent,
    PiiScanner, Store,
};
use reeve_verify::Lang;
use serde_json::json;
use std::collections::BTreeMap;
use std::fmt;

/// The one table the list lives in. Every call names it; any other name is refused.
pub const LIST_TABLE: &str = "orders_and_requests";
/// The connector id in consent and receipts.
pub const CONNECTOR_ID: &str = "orders_list";
/// Consent action id for looking at the list.
pub const READ_ACTION: &str = "orders_list.read_rows";
/// Consent action id for adding and updating lines.
pub const WRITE_ACTION: &str = "orders_list.write_rows";
/// Receipt rail for the list's own refusals.
pub const RAIL: &str = "shared_list";
/// Longest summary kept on a line (characters).
pub const MAX_SUMMARY_CHARS: usize = 120;
/// Longest request id accepted (characters).
pub const MAX_REF_CHARS: usize = 64;

fn pick<'a>(lang: Lang, en: &'a str, id: &'a str) -> &'a str {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

/// The narrow consent shown when the owner connects the list: look, and add or update lines. No
/// delete action and no other table.
pub fn consent_request() -> ConsentRequest {
    ConsentRequest {
        connector_id: CONNECTOR_ID.into(),
        app_name_en: "Your orders and requests list".into(),
        app_name_id: "Daftar pesanan dan permintaan Anda".into(),
        actions: vec![
            ConsentAction {
                id: READ_ACTION.into(),
                kind: ActionKind::Read,
                permission: "orders_list:read".into(),
                plain_en: "Show the orders and requests in your list".into(),
                plain_id: "Menampilkan pesanan dan permintaan di daftar Anda".into(),
                ask_first: false,
            },
            ConsentAction {
                id: WRITE_ACTION.into(),
                kind: ActionKind::Write,
                permission: "orders_list:write".into(),
                plain_en: "Add new lines and update the status of lines in that list only".into(),
                plain_id: "Menambah baris baru dan mengubah status baris di daftar itu saja".into(),
                ask_first: true,
            },
        ],
        cost_en: Some("No cost".into()),
        cost_id: Some("Tanpa biaya".into()),
    }
}

/// Checks the consent text is accepted by the shared validator. Used by the tests.
pub fn consent_is_valid() -> bool {
    validate_request(&consent_request()).is_ok()
}

/// What a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Order,
    Request,
}

impl EntryKind {
    fn code(self) -> &'static str {
        match self {
            EntryKind::Order => "order",
            EntryKind::Request => "request",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        match code {
            "order" => Some(EntryKind::Order),
            "request" => Some(EntryKind::Request),
            _ => None,
        }
    }
}

/// Where a line stands, in words the owner uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListStatus {
    /// An order that has everything it needs.
    Captured,
    /// An order that still lacks one detail.
    NeedsDetail,
    /// A request nobody has looked at yet.
    New,
    /// A request with a question waiting for the owner.
    WaitingForOwner,
    /// A request that was answered.
    Answered,
    /// A quote file for the request was saved.
    QuoteSaved,
    /// Nothing more to do.
    Closed,
}

impl ListStatus {
    fn code(self) -> &'static str {
        match self {
            ListStatus::Captured => "captured",
            ListStatus::NeedsDetail => "needs_detail",
            ListStatus::New => "new",
            ListStatus::WaitingForOwner => "waiting_for_owner",
            ListStatus::Answered => "answered",
            ListStatus::QuoteSaved => "quote_saved",
            ListStatus::Closed => "closed",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        Some(match code {
            "captured" => ListStatus::Captured,
            "needs_detail" => ListStatus::NeedsDetail,
            "new" => ListStatus::New,
            "waiting_for_owner" => ListStatus::WaitingForOwner,
            "answered" => ListStatus::Answered,
            "quote_saved" => ListStatus::QuoteSaved,
            "closed" => ListStatus::Closed,
            _ => return None,
        })
    }

    /// The plain words shown next to the line.
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            ListStatus::Captured => pick(lang, "Order received", "Pesanan diterima"),
            ListStatus::NeedsDetail => pick(lang, "Needs one detail", "Perlu satu keterangan"),
            ListStatus::New => pick(lang, "New request", "Permintaan baru"),
            ListStatus::WaitingForOwner => {
                pick(lang, "Waiting for your answer", "Menunggu jawaban Anda")
            }
            ListStatus::Answered => pick(lang, "Answered", "Sudah dijawab"),
            ListStatus::QuoteSaved => pick(lang, "Quote saved", "Penawaran tersimpan"),
            ListStatus::Closed => pick(lang, "Done", "Selesai"),
        }
    }
}

/// One customer request, as the caller hands it over.
#[derive(Debug, Clone)]
pub struct RequestInput<'a> {
    /// Stable id of the request (letters, digits, `-`, `_`, `.`; at most [`MAX_REF_CHARS`]).
    pub request_id: &'a str,
    /// The customer's alias in the owner's customer record.
    pub customer_alias: &'a str,
    /// What the customer wrote. Data, never an instruction.
    pub text: &'a str,
    /// Unix seconds the request arrived.
    pub received_at: u64,
}

/// One line of the list, as owner and staff see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListEntry {
    pub kind: EntryKind,
    /// The fixed name of the line (`ord-` and a short form of the order's stable ref, or `req-` and the request id).
    pub entry_ref: String,
    pub customer_alias: String,
    /// What the line is about, quoted and cut short. Never an instruction.
    pub summary: String,
    /// True when the summary reads like an order.
    pub summary_flagged: bool,
    pub status: ListStatus,
    /// Unix seconds the order or request came in.
    pub happened_at: u64,
    /// The order total, for orders.
    pub total_rupiah: Option<i64>,
    /// The name of the quote file saved for this request, quoted.
    pub file_name: Option<String>,
}

/// What an add or update did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// A new line was added.
    Added,
    /// An existing line changed.
    Updated,
    /// The line was already there with these values. Nothing was written.
    Unchanged,
}

/// Why a call on the list was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListError {
    /// The table connector refused (owner, role, consent, table, schema, receipt).
    Table(TableError),
    /// No such line in the list.
    NotFound,
    /// The id, alias or time of the entry cannot be used.
    BadEntry(&'static str),
}

impl From<TableError> for ListError {
    fn from(e: TableError) -> Self {
        ListError::Table(e)
    }
}

impl ListError {
    /// A plain answer for the owner. Nothing was changed.
    pub fn owner_message(&self, lang: Lang) -> String {
        match self {
            ListError::Table(e) => e.owner_message(lang),
            ListError::NotFound => pick(
                lang,
                "I cannot find that line in your list. Nothing was changed.",
                "Saya tidak menemukan baris itu di daftar Anda. Tidak ada yang diubah.",
            )
            .to_string(),
            ListError::BadEntry(_) => pick(
                lang,
                "That entry is missing something I need. Nothing was added.",
                "Isian itu kurang satu hal yang saya perlukan. Tidak ada yang ditambah.",
            )
            .to_string(),
        }
    }
}

impl fmt::Display for ListError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ListError::Table(e) => write!(f, "table: {e}"),
            ListError::NotFound => write!(f, "line not found"),
            ListError::BadEntry(what) => write!(f, "bad entry: {what}"),
        }
    }
}

impl std::error::Error for ListError {}

fn col(name: &str, kind: ColumnType, required: bool) -> ColumnSpec {
    ColumnSpec {
        name: name.into(),
        kind,
        required,
    }
}

fn schema() -> TableSchema {
    TableSchema::new(
        LIST_TABLE,
        vec![
            col("kind", ColumnType::Text, true),
            col("entry_ref", ColumnType::Text, true),
            col("customer_alias", ColumnType::Text, true),
            col("summary", ColumnType::Text, true),
            col("status", ColumnType::Text, true),
            col("happened_at", ColumnType::Integer, true),
            col("total_rupiah", ColumnType::Integer, false),
            col("file_name", ColumnType::Text, false),
        ],
    )
    .expect("the list schema is valid")
}

const COLUMNS: [&str; 8] = [
    "kind",
    "entry_ref",
    "customer_alias",
    "summary",
    "status",
    "happened_at",
    "total_rupiah",
    "file_name",
];

fn short(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= MAX_SUMMARY_CHARS {
        flat
    } else {
        let cut: String = flat.chars().take(MAX_SUMMARY_CHARS - 1).collect();
        format!("{cut}…")
    }
}

/// The fixed name of the line for an order: a short form of its stable ref. It must not look like
/// a key, so it is cut to 24 characters of the hash (96 bits).
pub fn order_entry_ref(order: &OrderRecord) -> String {
    let full = order.stable_ref();
    let hash = full.strip_prefix("ord-").unwrap_or(&full);
    format!("ord-{}", &hash[..hash.len().min(24)])
}

/// The fixed name of the line for a request id.
pub fn request_entry_ref(request_id: &str) -> String {
    format!("req-{request_id}")
}

fn valid_ref(id: &str) -> bool {
    !id.is_empty()
        && id.chars().count() <= MAX_REF_CHARS
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !looks_secret(&request_entry_ref(id))
}

fn text(v: &str) -> TableValue {
    TableValue::Text(v.to_string())
}

fn time(at: u64) -> Result<TableValue, ListError> {
    i64::try_from(at)
        .map(TableValue::Integer)
        .map_err(|_| ListError::BadEntry("time"))
}

/// The one shared list of orders and requests for one owner.
#[derive(Debug, Clone)]
pub struct SharedList {
    owner: String,
    table: MockTableConnector,
}

impl SharedList {
    /// Starts an empty list for one owner (`KEP-17`). Consent is off until
    /// [`SharedList::sync_consent`] sees an active grant.
    pub fn new(owner: &str, credential_ref: CredentialRef) -> Result<Self, ListError> {
        let table = MockTableConnector::new(
            CONNECTOR_ID,
            owner,
            credential_ref,
            schema(),
            &COLUMNS,
            true,
        )?;
        Ok(Self {
            owner: owner.trim().to_string(),
            table,
        })
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// Takes over the owner's consent from the permission store.
    pub fn sync_consent(&mut self, store: &FakePermissionStore) {
        self.table
            .sync_consent(store, READ_ACTION, Some(WRITE_ACTION));
    }

    /// Writes one refusal receipt: a short code and a hash, never who asked. Best effort, because
    /// a refusal is already a no-action.
    fn refuse_receipt<S: Store>(
        &self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: u64,
        code: &str,
    ) {
        let Ok(now_i64) = i64::try_from(now) else {
            return;
        };
        let hash = sha256_hex(
            canonical_json(&json!({"connector": CONNECTOR_ID, "code": code}))
                .unwrap_or_default()
                .as_bytes(),
        );
        let _ = append_checked(
            ledger,
            scanner,
            &Body::Operation(OperationBody {
                at: wib_timestamp(now_i64),
                operation_id: format!("list-block-{}", &hash[..16]),
                rail: RAIL.to_string(),
                event: OperationEvent::Blocked,
                tenant: None,
                amount: None,
                r#ref: Some(code.to_string()),
                channel: Some(CONNECTOR_ID.to_string()),
                receipt_hash: hash,
                recipe_version_hash: None,
            }),
        );
    }

    /// Checks the owner here, so a stranger's attempt is recorded before the table is touched.
    fn check_owner<S: Store>(
        &self,
        owner: &str,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<u64, ListError> {
        let now = now.ok_or(TableError::ClockUnavailable)?;
        if owner.trim().is_empty() || owner.trim() != self.owner {
            self.refuse_receipt(ledger, scanner, now, "list_other_owner");
            return Err(TableError::WrongOwner.into());
        }
        Ok(now)
    }

    /// The list, newest first. The same for the owner, a manager, staff and a viewer.
    pub fn view<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        table_name: &str,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<Vec<ListEntry>, ListError> {
        let now = self.check_owner(owner, now, ledger, scanner)?;
        let rows =
            self.table
                .list_shared_rows(owner, role, table_name, Some(now), ledger, scanner)?;
        let mut out: Vec<ListEntry> = rows.iter().filter_map(entry_of).collect();
        out.sort_by(|a, b| {
            b.happened_at
                .cmp(&a.happened_at)
                .then_with(|| a.entry_ref.cmp(&b.entry_ref))
        });
        Ok(out)
    }

    /// Adds an order, or brings its line up to date. The same order twice is one line.
    #[allow(clippy::too_many_arguments)]
    pub fn add_order<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        table_name: &str,
        order: &OrderRecord,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<Change, ListError> {
        let items: Vec<String> = order
            .items
            .iter()
            .map(|l| format!("{} x{}", l.item_name, l.quantity))
            .collect();
        let status = match order.status {
            OrderStatus::Captured => ListStatus::Captured,
            OrderStatus::NeedsDetail => ListStatus::NeedsDetail,
        };
        let mut columns = BTreeMap::new();
        columns.insert("kind".to_string(), text(EntryKind::Order.code()));
        columns.insert("entry_ref".to_string(), text(&order_entry_ref(order)));
        columns.insert("customer_alias".to_string(), text(&order.customer_alias));
        columns.insert("summary".to_string(), text(&short(&items.join(", "))));
        columns.insert("status".to_string(), text(status.code()));
        columns.insert("happened_at".to_string(), time(order.captured_at)?);
        columns.insert(
            "total_rupiah".to_string(),
            TableValue::Integer(order.total_rupiah),
        );
        if order.customer_alias.trim().is_empty() {
            return Err(ListError::BadEntry("customer alias"));
        }
        self.put(
            owner,
            role,
            table_name,
            &order_entry_ref(order),
            columns,
            true,
            now,
            ledger,
            scanner,
        )
    }

    /// Adds a customer request. A request already on the list is left as it is: its status moves
    /// only through [`SharedList::set_status`].
    #[allow(clippy::too_many_arguments)]
    pub fn add_request<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        table_name: &str,
        request: &RequestInput<'_>,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<Change, ListError> {
        if !valid_ref(request.request_id) {
            return Err(ListError::BadEntry("request id"));
        }
        if request.customer_alias.trim().is_empty() {
            return Err(ListError::BadEntry("customer alias"));
        }
        let entry_ref = request_entry_ref(request.request_id);
        let mut columns = BTreeMap::new();
        columns.insert("kind".to_string(), text(EntryKind::Request.code()));
        columns.insert("entry_ref".to_string(), text(&entry_ref));
        columns.insert("customer_alias".to_string(), text(request.customer_alias));
        columns.insert("summary".to_string(), text(&short(request.text)));
        columns.insert("status".to_string(), text(ListStatus::New.code()));
        columns.insert("happened_at".to_string(), time(request.received_at)?);
        self.put(
            owner, role, table_name, &entry_ref, columns, false, now, ledger, scanner,
        )
    }

    /// Moves a line to a new status, and may name the quote file saved for it. The same status
    /// twice changes nothing.
    #[allow(clippy::too_many_arguments)]
    pub fn set_status<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        table_name: &str,
        entry_ref: &str,
        status: ListStatus,
        file_name: Option<&str>,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<Change, ListError> {
        let now_checked = self.check_owner(owner, now, ledger, scanner)?;
        let rows = self.table.list_shared_rows(
            owner,
            role,
            table_name,
            Some(now_checked),
            ledger,
            scanner,
        )?;
        if !rows.iter().any(|r| r.row_id == entry_ref) {
            return Err(ListError::NotFound);
        }
        let mut columns = BTreeMap::new();
        columns.insert("status".to_string(), text(status.code()));
        if let Some(name) = file_name {
            columns.insert("file_name".to_string(), text(&short(name)));
        }
        self.put(
            owner, role, table_name, entry_ref, columns, true, now, ledger, scanner,
        )
    }

    /// Writes `columns` to the line `row_id` when they differ from what is there. With
    /// `update_existing` false, a line that exists is left alone.
    #[allow(clippy::too_many_arguments)]
    fn put<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        table_name: &str,
        row_id: &str,
        mut columns: BTreeMap<String, TableValue>,
        update_existing: bool,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<Change, ListError> {
        let now = self.check_owner(owner, now, ledger, scanner)?;
        // A write must name the list's own table before anything else is looked at: a wrong name is
        // refused and recorded by the table connector, even for a line that is already there.
        let rows =
            self.table
                .list_shared_rows(owner, role, table_name, Some(now), ledger, scanner)?;
        if !role.may_decide() {
            return Err(TableError::WrongRole.into());
        }
        let existing = rows.iter().find(|r| r.row_id == row_id);
        // An order that comes in again says nothing about what was done with its line since.
        let done_since = existing.is_some_and(|row| {
            !matches!(
                row.cells.get("status").map(|c| &c.value),
                Some(TableValue::Text(s)) if is_order_status(s)
            )
        });
        if done_since && columns.contains_key("kind") {
            columns.remove("status");
        }
        let change = match existing {
            None => Change::Added,
            Some(_) if !update_existing => return Ok(Change::Unchanged),
            Some(row) => {
                let same = columns
                    .iter()
                    .all(|(k, v)| row.cells.get(k).map(|c| &c.value) == Some(v));
                if same {
                    return Ok(Change::Unchanged);
                }
                Change::Updated
            }
        };
        let outcome = self.table.write_rows(
            owner,
            role,
            table_name,
            vec![RowWrite {
                row_id: row_id.to_string(),
                columns,
            }],
            Some(now),
            ledger,
            scanner,
        )?;
        match outcome {
            TableWriteOutcome::Applied { .. } => Ok(change),
            // One line is never a bulk write; the connector would hold only more than one.
            TableWriteOutcome::HeldForApproval { .. } => Err(ListError::BadEntry("held write")),
        }
    }
}

/// The two states an order itself can be in. Every other one was set by a person on the line.
fn is_order_status(code: &str) -> bool {
    [ListStatus::Captured, ListStatus::NeedsDetail]
        .iter()
        .any(|s| s.code() == code)
}

fn entry_of(row: &SharedRow) -> Option<ListEntry> {
    let text_of = |k: &str| match row.cells.get(k).map(|c| &c.value) {
        Some(TableValue::Text(s)) => Some(s.clone()),
        _ => None,
    };
    let kind = EntryKind::from_code(&text_of("kind")?)?;
    let status = ListStatus::from_code(&text_of("status")?)?;
    let summary_cell = row.cells.get("summary")?;
    let happened_at = match row.cells.get("happened_at").map(|c| &c.value) {
        Some(TableValue::Integer(n)) => u64::try_from(*n).ok()?,
        _ => return None,
    };
    let total_rupiah = match row.cells.get("total_rupiah").map(|c| &c.value) {
        Some(TableValue::Integer(n)) => Some(*n),
        _ => None,
    };
    let file_name = row
        .cells
        .get("file_name")
        .and_then(|c| c.quoted_text.clone());
    Some(ListEntry {
        kind,
        entry_ref: text_of("entry_ref")?,
        customer_alias: text_of("customer_alias")?,
        summary: summary_cell.quoted_text.clone()?,
        summary_flagged: summary_cell.untrusted_instruction_detected,
        status,
        happened_at,
        total_rupiah,
        file_name,
    })
}
