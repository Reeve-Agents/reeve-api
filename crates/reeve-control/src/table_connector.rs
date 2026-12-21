//! Database and no-code table connector boundary (T-CN-943, BP-2.1.1.1, BP-3.1.1.1, F-CN-14,
//! SEQ-CN-14, BR-031, T-CN-027, T-CN-028).
//!
//! Mock only, reusing the INC-3 [`Connector`] trait, [`CredentialRef`], and [`FakePermissionStore`]
//! consent / [`ConnectorHealthMonitor`] health gates:
//! - Owner and staff see the same shared list of rows inside one owner scope.
//! - Every write goes strictly to the named table and pinned columns; out-of-scope tables or
//!   columns are refused and recorded.
//! - Any schema drift (renamed, missing, added, or retyped column) stops the run (`SchemaChanged`)
//!   until re-pinned.
//! - Bulk writes (> 1 row, e.g. 42 rows per T-CN-027) are held for owner approval with a sample
//!   of up to 5 rows and preserve old values for undo/restore.
//! - Text inside table cells is tagged as untrusted data (`P6`) and never executed.
//!
//! Library only: no network, no real database, no clock of its own, no model calls.

use crate::connector_health::{ConnectorHealthMonitor, HealthBlock};
use crate::dispatch::{Connector, Outgoing, SendFailure};
use crate::p2_defs::Choice;
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_connectors::consent_store::FakePermissionStore;
use reeve_connectors::mock_build::looks_secret;
use reeve_connectors::CredentialRef;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, Body, GuardError, Ledger, OperationBody,
    OperationEvent, PiiScanner, Store,
};
use reeve_verify::sanitize::tag_untrusted;
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Channel name for the mock table connector on [`Connector::channel`].
pub const TABLE_CHANNEL: &str = "mock_table";
/// Receipt rail for table connector boundary events.
pub const RAIL: &str = "table_connector";
/// Maximum sample rows shown in a held bulk-write approval card (`SEQ-CN-14`).
pub const BULK_SAMPLE_LIMIT: usize = 5;

fn pick<'a>(lang: Lang, en: &'a str, id: &'a str) -> &'a str {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
}

/// Column data type in the pinned table schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColumnType {
    Text,
    Integer,
    Boolean,
}

/// One column in a mock table schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnSpec {
    pub name: String,
    pub kind: ColumnType,
    pub required: bool,
}

/// Schema of one mock table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableSchema {
    pub table_name: String,
    pub columns: BTreeMap<String, ColumnSpec>,
}

impl TableSchema {
    pub fn new(table_name: &str, columns: Vec<ColumnSpec>) -> Result<Self, TableError> {
        let name = table_name.trim();
        if name.is_empty() || looks_secret(name) || columns.is_empty() {
            return Err(TableError::InvalidConfig("table schema"));
        }
        let mut map = BTreeMap::new();
        for col in columns {
            let cname = col.name.trim().to_string();
            if cname.is_empty() || looks_secret(&cname) {
                return Err(TableError::InvalidConfig("column name"));
            }
            if map
                .insert(
                    cname.clone(),
                    ColumnSpec {
                        name: cname,
                        kind: col.kind,
                        required: col.required,
                    },
                )
                .is_some()
            {
                return Err(TableError::InvalidConfig("duplicate column"));
            }
        }
        Ok(Self {
            table_name: name.to_string(),
            columns: map,
        })
    }

    pub fn hash(&self) -> String {
        let val = serde_json::to_value(self).expect("schema serialises");
        sha256_hex(canonical_json(&val).expect("canonical").as_bytes())
    }
}

/// Typed cell value stored in a mock table row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TableValue {
    Text(String),
    Integer(i64),
    Boolean(bool),
}

impl TableValue {
    pub fn kind(&self) -> ColumnType {
        match self {
            TableValue::Text(_) => ColumnType::Text,
            TableValue::Integer(_) => ColumnType::Integer,
            TableValue::Boolean(_) => ColumnType::Boolean,
        }
    }
}

/// Safe view of a cell exposed to owner and staff (`P6`: text values stay quoted data).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedCell {
    pub value: TableValue,
    pub quoted_text: Option<String>,
    pub untrusted_instruction_detected: bool,
}

/// One row in the shared owner/staff view (`BP-2.1.1.1`, `BP-3.1.1.1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedRow {
    pub row_id: String,
    pub cells: BTreeMap<String, SharedCell>,
    pub updated_at: u64,
}

/// Internal stored row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableRow {
    pub row_id: String,
    pub cells: BTreeMap<String, TableValue>,
    pub updated_at: u64,
}

/// A single row mutation targeting named columns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowWrite {
    pub row_id: String,
    pub columns: BTreeMap<String, TableValue>,
}

/// Undo snapshot for one write (single or approved bulk) so old values can be restored (`T-CN-027`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteUndoRecord {
    pub undo_id: String,
    pub table_name: String,
    /// `None` means the row was newly inserted and undo removes it.
    pub previous_rows: BTreeMap<String, Option<TableRow>>,
    pub written_at: u64,
}

/// Bulk write (> 1 row) held for owner approval (`SEQ-CN-14`, `T-CN-027`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingBulkWrite {
    pub proposal_id: String,
    pub table_name: String,
    pub updates: Vec<RowWrite>,
    pub sample_rows: Vec<RowWrite>,
    pub question_en: String,
    pub question_id: String,
    pub choices_en: Vec<Choice>,
    pub choices_id: Vec<Choice>,
    pub created_at: u64,
}

/// Result of a write request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableWriteOutcome {
    Applied {
        rows_written: usize,
        undo_id: String,
    },
    HeldForApproval {
        proposal_id: String,
        row_count: usize,
        sample_rows: Vec<RowWrite>,
        question_en: String,
        question_id: String,
    },
}

/// Recorded dispatch write when [`MockTableConnector`] runs via [`Connector::send`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DispatchedTableWrite {
    pub table_name: String,
    pub row_id: String,
    pub columns: BTreeMap<String, TableValue>,
    pub idempotency_key: String,
    pub credential_ref: String,
}

/// Errors returned by the mock table boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableError {
    WrongOwner,
    WrongRole,
    ClockUnavailable,
    InvalidConfig(&'static str),
    ConsentInactive,
    SuspectBlocked,
    HealthBlocked(HealthBlock),
    WriteNotPermitted,
    TableOutsideScope { expected: String, got: String },
    ColumnOutsideScope { column: String },
    ColumnTypeMismatch { column: String },
    SchemaChanged { reason: String },
    RunStopped,
    NotFound(String),
    UnsafeValue(&'static str),
    Receipt(String),
}

impl TableError {
    pub fn owner_message(&self, lang: Lang) -> String {
        match self {
            TableError::WrongOwner => pick(
                lang,
                "This table belongs to another business.",
                "Tabel ini milik usaha lain.",
            )
            .to_string(),
            TableError::WrongRole => Role::Staff.refusal(lang).to_string(),
            TableError::ClockUnavailable => pick(
                lang,
                "Reeve could not read the time, so the table was not changed.",
                "Reeve tidak bisa membaca waktu, jadi tabel tidak diubah.",
            )
            .to_string(),
            TableError::ConsentInactive | TableError::SuspectBlocked => pick(
                lang,
                "This table app is disconnected or blocked, so nothing changed.",
                "Aplikasi tabel ini terputus atau diblokir, jadi tidak ada yang diubah.",
            )
            .to_string(),
            TableError::HealthBlocked(b) => b.owner_message(lang).to_string(),
            TableError::WriteNotPermitted => pick(
                lang,
                "This step may only read the table.",
                "Langkah ini hanya boleh membaca tabel.",
            )
            .to_string(),
            TableError::TableOutsideScope { .. } => pick(
                lang,
                "Blocked: the change tried to touch a table outside the approved scope.",
                "Diblokir: perubahan mencoba menyentuh tabel di luar cakupan yang disetujui.",
            )
            .to_string(),
            TableError::ColumnOutsideScope { .. } | TableError::ColumnTypeMismatch { .. } => pick(
                lang,
                "Blocked: a column is outside the approved scope or has the wrong type.",
                "Diblokir: kolom berada di luar cakupan yang disetujui atau tipenya salah.",
            )
            .to_string(),
            TableError::SchemaChanged { .. } | TableError::RunStopped => pick(
                lang,
                "Stopped: a column in your table changed or was renamed, so Reeve paused this run.",
                "Dihentikan: kolom di tabel Anda berubah atau berganti nama, jadi Reeve menghentikan proses ini.",
            )
            .to_string(),
            TableError::NotFound(_) => pick(
                lang,
                "That pending update or undo record was not found.",
                "Pembaruan tertunda atau catatan pembatalan itu tidak ditemukan.",
            )
            .to_string(),
            TableError::InvalidConfig(_) | TableError::UnsafeValue(_) | TableError::Receipt(_) => {
                pick(
                    lang,
                    "Reeve could not complete the table check safely, so nothing changed.",
                    "Reeve tidak bisa menyelesaikan pemeriksaan tabel dengan aman, jadi tidak ada yang diubah.",
                )
                .to_string()
            }
        }
    }
}

impl fmt::Display for TableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TableError::WrongOwner => write!(f, "wrong owner scope"),
            TableError::WrongRole => write!(f, "role may not approve table write or undo"),
            TableError::ClockUnavailable => write!(f, "clock unavailable"),
            TableError::InvalidConfig(w) => write!(f, "invalid table config: {w}"),
            TableError::ConsentInactive => write!(f, "connector consent is not active"),
            TableError::SuspectBlocked => write!(f, "connector is blocked as suspect"),
            TableError::HealthBlocked(b) => write!(f, "{b}"),
            TableError::WriteNotPermitted => write!(f, "write is not permitted in scope"),
            TableError::TableOutsideScope { expected, got } => {
                write!(f, "table {got} is outside approved table {expected}")
            }
            TableError::ColumnOutsideScope { column } => {
                write!(f, "column {column} is outside approved columns")
            }
            TableError::ColumnTypeMismatch { column } => {
                write!(f, "column {column} type mismatch")
            }
            TableError::SchemaChanged { reason } => write!(f, "schema changed: {reason}"),
            TableError::RunStopped => write!(f, "run stopped due to earlier schema change"),
            TableError::NotFound(id) => write!(f, "not found: {id}"),
            TableError::UnsafeValue(w) => write!(f, "unsafe table value: {w}"),
            TableError::Receipt(e) => write!(f, "receipt error: {e}"),
        }
    }
}

impl std::error::Error for TableError {}

/// Mock database / no-code table connector boundary (`T-CN-943`).
#[derive(Debug, Clone)]
pub struct MockTableConnector {
    connector_id: String,
    owner: String,
    credential_ref: CredentialRef,
    pinned_schema: TableSchema,
    live_schema: TableSchema,
    pinned_schema_hash: String,
    allowed_columns: BTreeSet<String>,
    allow_write: bool,
    consent_active: bool,
    suspect_blocked: bool,
    health_required: bool,
    health_state: Option<Result<(), HealthBlock>>,
    run_stopped: bool,
    rows: BTreeMap<String, TableRow>,
    row_order: Vec<String>,
    pending_bulk: BTreeMap<String, PendingBulkWrite>,
    undo_log: BTreeMap<String, WriteUndoRecord>,
    seen_dispatch_keys: BTreeSet<String>,
    dispatched_writes: Vec<DispatchedTableWrite>,
    next_id: u64,
}

impl MockTableConnector {
    /// Build a mock table connector bound to one pinned table, column list, and `CredentialRef`.
    pub fn new(
        connector_id: &str,
        owner: &str,
        credential_ref: CredentialRef,
        pinned_schema: TableSchema,
        allowed_columns: &[&str],
        allow_write: bool,
    ) -> Result<Self, TableError> {
        if connector_id.trim().is_empty() || looks_secret(connector_id) {
            return Err(TableError::InvalidConfig("connector_id"));
        }
        if owner.trim().is_empty() {
            return Err(TableError::WrongOwner);
        }
        let cols: BTreeSet<String> = allowed_columns
            .iter()
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty())
            .collect();
        if cols.is_empty() || !cols.iter().all(|c| pinned_schema.columns.contains_key(c)) {
            return Err(TableError::InvalidConfig("allowed_columns"));
        }
        let pinned_schema_hash = pinned_schema.hash();
        Ok(Self {
            connector_id: connector_id.trim().to_string(),
            owner: owner.trim().to_string(),
            credential_ref,
            live_schema: pinned_schema.clone(),
            pinned_schema,
            pinned_schema_hash,
            allowed_columns: cols,
            allow_write,
            consent_active: true,
            suspect_blocked: false,
            health_required: false,
            health_state: None,
            run_stopped: false,
            rows: BTreeMap::new(),
            row_order: Vec::new(),
            pending_bulk: BTreeMap::new(),
            undo_log: BTreeMap::new(),
            seen_dispatch_keys: BTreeSet::new(),
            dispatched_writes: Vec::new(),
            next_id: 1,
        })
    }

    pub fn connector_id(&self) -> &str {
        &self.connector_id
    }

    pub fn credential_ref(&self) -> &CredentialRef {
        &self.credential_ref
    }

    pub fn is_run_stopped(&self) -> bool {
        self.run_stopped
    }

    pub fn dispatched_writes(&self) -> &[DispatchedTableWrite] {
        &self.dispatched_writes
    }

    /// Synchronise consent from [`FakePermissionStore`].
    pub fn sync_consent(
        &mut self,
        store: &FakePermissionStore,
        read_action_id: &str,
        write_action_id: Option<&str>,
    ) {
        self.suspect_blocked = store.is_suspect_blocked(&self.connector_id);
        let read_ok = store.has_active_action(&self.connector_id, read_action_id);
        let write_ok = match write_action_id {
            Some(w) if self.allow_write => store.has_active_action(&self.connector_id, w),
            _ => true,
        };
        self.consent_active = !self.suspect_blocked && read_ok && write_ok;
    }

    /// Synchronise health status from [`ConnectorHealthMonitor`].
    pub fn sync_health<S: Store>(
        &mut self,
        monitor: &mut ConnectorHealthMonitor,
        store: &FakePermissionStore,
        ledger: &Ledger<S>,
        now: Option<u64>,
        workflow_id: &str,
    ) -> Result<(), HealthBlock> {
        self.health_required = true;
        let res = monitor.check_send(store, ledger, now, &self.connector_id, workflow_id);
        self.health_state = Some(res);
        res
    }

    /// Seed initial mock rows (fixture setup).
    pub fn seed_rows(&mut self, rows: Vec<TableRow>) -> Result<(), TableError> {
        for row in rows {
            if row.row_id.trim().is_empty() {
                return Err(TableError::InvalidConfig("row_id"));
            }
            if !self.rows.contains_key(&row.row_id) {
                self.row_order.push(row.row_id.clone());
            }
            self.rows.insert(row.row_id.clone(), row);
        }
        Ok(())
    }

    /// Simulate an external table schema drift (e.g. a renamed or removed column).
    pub fn simulate_live_schema_change(&mut self, new_schema: TableSchema) {
        self.live_schema = new_schema;
    }

    fn check_owner(&self, owner: &str) -> Result<(), TableError> {
        if owner.trim().is_empty() || owner.trim() != self.owner {
            return Err(TableError::WrongOwner);
        }
        Ok(())
    }

    fn check_active_gates(&self) -> Result<(), TableError> {
        if self.suspect_blocked {
            return Err(TableError::SuspectBlocked);
        }
        if !self.consent_active {
            return Err(TableError::ConsentInactive);
        }
        if self.health_required {
            match self.health_state {
                Some(Ok(())) => {}
                Some(Err(block)) => return Err(TableError::HealthBlocked(block)),
                None => return Err(TableError::HealthBlocked(HealthBlock::Unknown)),
            }
        }
        if self.run_stopped {
            return Err(TableError::RunStopped);
        }
        Ok(())
    }

    fn detect_schema_drift(&self) -> Option<String> {
        if self.live_schema.table_name != self.pinned_schema.table_name {
            return Some(format!(
                "table renamed from {} to {}",
                self.pinned_schema.table_name, self.live_schema.table_name
            ));
        }
        for col in &self.allowed_columns {
            match (
                self.pinned_schema.columns.get(col),
                self.live_schema.columns.get(col),
            ) {
                (Some(expected), Some(actual)) if expected == actual => {}
                (Some(_), None) => {
                    return Some(format!("approved column '{col}' missing or renamed"))
                }
                (Some(_), Some(_)) => {
                    return Some(format!("approved column '{col}' definition changed"))
                }
                _ => return Some(format!("column '{col}' missing from pinned schema")),
            }
        }
        if self.live_schema.hash() != self.pinned_schema_hash {
            return Some("table schema hash changed".to_string());
        }
        None
    }

    fn record_block_receipt<S: Store>(
        &self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: u64,
        reason: &str,
    ) -> Result<(), TableError> {
        let now_i64 = i64::try_from(now).map_err(|_| TableError::ClockUnavailable)?;
        let at = wib_timestamp(now_i64);
        let trace_hash = sha256_hex(
            canonical_json(&json!({
                "connector_hash": sha256_hex(self.connector_id.as_bytes()),
                "reason": reason,
            }))
            .expect("canonical")
            .as_bytes(),
        );
        append_checked(
            ledger,
            scanner,
            &Body::Operation(OperationBody {
                at,
                operation_id: format!("table-block-{trace_hash}"),
                rail: RAIL.to_string(),
                event: OperationEvent::Blocked,
                tenant: None,
                amount: None,
                r#ref: Some(reason.to_string()),
                channel: Some(TABLE_CHANNEL.to_string()),
                receipt_hash: trace_hash,
                recipe_version_hash: Some(self.pinned_schema_hash.clone()),
            }),
        )
        .map(|_| ())
        .map_err(|e: GuardError| TableError::Receipt(e.to_string()))
    }

    fn check_schema_or_stop<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: u64,
    ) -> Result<(), TableError> {
        if let Some(reason) = self.detect_schema_drift() {
            self.run_stopped = true;
            self.record_block_receipt(ledger, scanner, now, "schema_changed")?;
            return Err(TableError::SchemaChanged { reason });
        }
        Ok(())
    }

    fn validate_row_write(&self, update: &RowWrite) -> Result<(), TableError> {
        if update.row_id.trim().is_empty() || looks_secret(&update.row_id) {
            return Err(TableError::UnsafeValue("row_id"));
        }
        if update.columns.is_empty() {
            return Err(TableError::InvalidConfig("empty row update"));
        }
        for (col, val) in &update.columns {
            if !self.allowed_columns.contains(col) {
                return Err(TableError::ColumnOutsideScope {
                    column: col.clone(),
                });
            }
            let spec = self.pinned_schema.columns.get(col).ok_or_else(|| {
                TableError::ColumnOutsideScope {
                    column: col.clone(),
                }
            })?;
            if val.kind() != spec.kind {
                return Err(TableError::ColumnTypeMismatch {
                    column: col.clone(),
                });
            }
            if let TableValue::Text(s) = val {
                if looks_secret(s) {
                    return Err(TableError::UnsafeValue("secret in cell"));
                }
            }
        }
        Ok(())
    }

    /// List rows in one shared view visible to owner, manager, staff, and viewer (`BP-2.1.1.1`, `BP-3.1.1.1`).
    /// Cell text is returned tagged/quoted as untrusted data (`P6`).
    pub fn list_shared_rows<S: Store>(
        &mut self,
        owner: &str,
        _role: Role,
        table_name: &str,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<Vec<SharedRow>, TableError> {
        self.check_owner(owner)?;
        let now = now.ok_or(TableError::ClockUnavailable)?;
        self.check_active_gates()?;
        if table_name != self.pinned_schema.table_name {
            self.record_block_receipt(ledger, scanner, now, "table_outside_scope")?;
            return Err(TableError::TableOutsideScope {
                expected: self.pinned_schema.table_name.clone(),
                got: table_name.to_string(),
            });
        }
        self.check_schema_or_stop(ledger, scanner, now)?;

        let mut out = Vec::new();
        for row_id in &self.row_order {
            if let Some(row) = self.rows.get(row_id) {
                let mut cells = BTreeMap::new();
                for (k, v) in &row.cells {
                    if !self.allowed_columns.contains(k) {
                        continue;
                    }
                    let (quoted_text, untrusted_instruction_detected) = match v {
                        TableValue::Text(s) => {
                            let tagged = tag_untrusted(s);
                            (
                                Some(tagged.quoted().to_string()),
                                !tagged.flags().is_empty(),
                            )
                        }
                        _ => (None, false),
                    };
                    cells.insert(
                        k.clone(),
                        SharedCell {
                            value: v.clone(),
                            quoted_text,
                            untrusted_instruction_detected,
                        },
                    );
                }
                out.push(SharedRow {
                    row_id: row.row_id.clone(),
                    cells,
                    updated_at: row.updated_at,
                });
            }
        }
        Ok(out)
    }

    fn apply_updates_with_undo<S: Store>(
        &mut self,
        updates: &[RowWrite],
        now: u64,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<String, TableError> {
        let undo_id = format!("undo-{:04}", self.next_id);
        self.next_id += 1;
        let now_i64 = i64::try_from(now).map_err(|_| TableError::ClockUnavailable)?;
        let at = wib_timestamp(now_i64);
        let trace_hash = sha256_hex(
            canonical_json(&json!({
                "connector_hash": sha256_hex(self.connector_id.as_bytes()),
                "undo_id": undo_id,
                "rows": updates.len(),
            }))
            .expect("canonical")
            .as_bytes(),
        );
        append_checked(
            ledger,
            scanner,
            &Body::Operation(OperationBody {
                at,
                operation_id: format!("table-write-{undo_id}"),
                rail: RAIL.to_string(),
                event: OperationEvent::MessageLogged,
                tenant: None,
                amount: None,
                r#ref: Some(undo_id.clone()),
                channel: Some(TABLE_CHANNEL.to_string()),
                receipt_hash: trace_hash,
                recipe_version_hash: Some(self.pinned_schema_hash.clone()),
            }),
        )
        .map(|_| ())
        .map_err(|e: GuardError| TableError::Receipt(e.to_string()))?;

        let mut previous_rows = BTreeMap::new();
        for u in updates {
            let prev = self.rows.get(&u.row_id).cloned();
            previous_rows.entry(u.row_id.clone()).or_insert(prev);

            let entry = self.rows.entry(u.row_id.clone()).or_insert_with(|| {
                self.row_order.push(u.row_id.clone());
                TableRow {
                    row_id: u.row_id.clone(),
                    cells: BTreeMap::new(),
                    updated_at: now,
                }
            });
            for (k, v) in &u.columns {
                entry.cells.insert(k.clone(), v.clone());
            }
            entry.updated_at = now;
        }

        self.undo_log.insert(
            undo_id.clone(),
            WriteUndoRecord {
                undo_id: undo_id.clone(),
                table_name: self.pinned_schema.table_name.clone(),
                previous_rows,
                written_at: now,
            },
        );
        Ok(undo_id)
    }

    /// Request a write to the named table and columns.
    /// Single-row writes apply immediately when permitted; bulk writes (> 1 row, e.g. 42 rows)
    /// are held for owner approval with a sample of up to 5 rows (`T-CN-027`, `SEQ-CN-14`).
    #[allow(clippy::too_many_arguments)]
    pub fn write_rows<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        table_name: &str,
        updates: Vec<RowWrite>,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<TableWriteOutcome, TableError> {
        self.check_owner(owner)?;
        let now = now.ok_or(TableError::ClockUnavailable)?;
        self.check_active_gates()?;
        if !self.allow_write {
            self.record_block_receipt(ledger, scanner, now, "write_not_permitted")?;
            return Err(TableError::WriteNotPermitted);
        }
        if table_name != self.pinned_schema.table_name {
            self.record_block_receipt(ledger, scanner, now, "table_outside_scope")?;
            return Err(TableError::TableOutsideScope {
                expected: self.pinned_schema.table_name.clone(),
                got: table_name.to_string(),
            });
        }
        self.check_schema_or_stop(ledger, scanner, now)?;
        if updates.is_empty() {
            return Err(TableError::InvalidConfig("empty updates"));
        }
        for u in &updates {
            if let Err(err) = self.validate_row_write(u) {
                self.record_block_receipt(ledger, scanner, now, "invalid_write_scope")?;
                return Err(err);
            }
        }

        if updates.len() > 1 {
            let proposal_id = format!("bulk-{:04}", self.next_id);
            self.next_id += 1;
            let row_count = updates.len();
            let sample_rows: Vec<RowWrite> =
                updates.iter().take(BULK_SAMPLE_LIMIT).cloned().collect();
            let question_en = format!(
                "Update {row_count} rows in your {} table?",
                self.pinned_schema.table_name
            );
            let question_id = format!(
                "Perbarui {row_count} baris di tabel {} Anda?",
                self.pinned_schema.table_name
            );
            self.pending_bulk.insert(
                proposal_id.clone(),
                PendingBulkWrite {
                    proposal_id: proposal_id.clone(),
                    table_name: table_name.to_string(),
                    updates,
                    sample_rows: sample_rows.clone(),
                    question_en: question_en.clone(),
                    question_id: question_id.clone(),
                    choices_en: vec![
                        Choice {
                            label: "Update".to_string(),
                            recommended: true,
                        },
                        Choice {
                            label: "Cancel".to_string(),
                            recommended: false,
                        },
                        Choice {
                            label: "Explain first".to_string(),
                            recommended: false,
                        },
                    ],
                    choices_id: vec![
                        Choice {
                            label: "Perbarui".to_string(),
                            recommended: true,
                        },
                        Choice {
                            label: "Batalkan".to_string(),
                            recommended: false,
                        },
                        Choice {
                            label: "Jelaskan dulu".to_string(),
                            recommended: false,
                        },
                    ],
                    created_at: now,
                },
            );
            return Ok(TableWriteOutcome::HeldForApproval {
                proposal_id,
                row_count,
                sample_rows,
                question_en,
                question_id,
            });
        }

        if !role.may_decide() {
            return Err(TableError::WrongRole);
        }
        let undo_id = self.apply_updates_with_undo(&updates, now, ledger, scanner)?;
        Ok(TableWriteOutcome::Applied {
            rows_written: 1,
            undo_id,
        })
    }

    /// Approve and apply a held bulk write (`Owner` or `Manager` only), saving old values for undo.
    pub fn approve_bulk_write<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        proposal_id: &str,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<TableWriteOutcome, TableError> {
        self.check_owner(owner)?;
        if !role.may_decide() {
            return Err(TableError::WrongRole);
        }
        let now = now.ok_or(TableError::ClockUnavailable)?;
        self.check_active_gates()?;
        self.check_schema_or_stop(ledger, scanner, now)?;

        let proposal = self
            .pending_bulk
            .remove(proposal_id)
            .ok_or_else(|| TableError::NotFound(proposal_id.to_string()))?;
        let count = proposal.updates.len();
        let undo_id = self.apply_updates_with_undo(&proposal.updates, now, ledger, scanner)?;
        Ok(TableWriteOutcome::Applied {
            rows_written: count,
            undo_id,
        })
    }

    /// Restore old row values saved from a previous write (`T-CN-027`, `F-CN-14`).
    pub fn undo_write<S: Store>(
        &mut self,
        owner: &str,
        role: Role,
        undo_id: &str,
        now: Option<u64>,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
    ) -> Result<usize, TableError> {
        self.check_owner(owner)?;
        if !role.may_decide() {
            return Err(TableError::WrongRole);
        }
        let now = now.ok_or(TableError::ClockUnavailable)?;
        let now_i64 = i64::try_from(now).map_err(|_| TableError::ClockUnavailable)?;
        let at = wib_timestamp(now_i64);
        let record = self
            .undo_log
            .remove(undo_id)
            .ok_or_else(|| TableError::NotFound(undo_id.to_string()))?;

        let trace_hash = sha256_hex(undo_id.as_bytes());
        append_checked(
            ledger,
            scanner,
            &Body::Operation(OperationBody {
                at,
                operation_id: format!("table-undo-{undo_id}"),
                rail: RAIL.to_string(),
                event: OperationEvent::MessageLogged,
                tenant: None,
                amount: None,
                r#ref: Some("undo_table_write".to_string()),
                channel: Some(TABLE_CHANNEL.to_string()),
                receipt_hash: trace_hash,
                recipe_version_hash: Some(self.pinned_schema_hash.clone()),
            }),
        )
        .map(|_| ())
        .map_err(|e: GuardError| TableError::Receipt(e.to_string()))?;

        let restored = record.previous_rows.len();
        for (row_id, prev) in record.previous_rows {
            match prev {
                Some(old_row) => {
                    self.rows.insert(row_id, old_row);
                }
                None => {
                    self.rows.remove(&row_id);
                    self.row_order.retain(|id| id != &row_id);
                }
            }
        }
        Ok(restored)
    }
}

#[derive(Deserialize)]
struct DispatchWritePayload {
    table: String,
    row_id: String,
    columns: BTreeMap<String, TableValue>,
}

impl Connector for MockTableConnector {
    fn channel(&self) -> &str {
        TABLE_CHANNEL
    }

    fn send(&mut self, msg: &Outgoing<'_>) -> Result<(), SendFailure> {
        if self.suspect_blocked || !self.consent_active {
            return Err(SendFailure::NotDelivered(
                "connector_consent_inactive".into(),
            ));
        }
        if self.health_required && !matches!(self.health_state, Some(Ok(()))) {
            return Err(SendFailure::NotDelivered("connector_health_blocked".into()));
        }
        if self.run_stopped {
            return Err(SendFailure::NotDelivered("schema_changed_stopped".into()));
        }
        if self.detect_schema_drift().is_some() {
            self.run_stopped = true;
            return Err(SendFailure::NotDelivered("schema_changed".into()));
        }
        if !self.allow_write || !matches!(msg.action_class, "table_write" | "other") {
            return Err(SendFailure::NotDelivered("action_not_permitted".into()));
        }
        if self.seen_dispatch_keys.contains(msg.idempotency_key) {
            return Ok(());
        }
        let payload: DispatchWritePayload = serde_json::from_str(msg.text)
            .map_err(|_| SendFailure::NotDelivered("invalid_table_payload".into()))?;
        if payload.table != self.pinned_schema.table_name {
            return Err(SendFailure::NotDelivered("table_outside_scope".into()));
        }
        let row_write = RowWrite {
            row_id: payload.row_id.clone(),
            columns: payload.columns.clone(),
        };
        if self.validate_row_write(&row_write).is_err() {
            return Err(SendFailure::NotDelivered("column_outside_scope".into()));
        }

        let entry = self.rows.entry(payload.row_id.clone()).or_insert_with(|| {
            self.row_order.push(payload.row_id.clone());
            TableRow {
                row_id: payload.row_id.clone(),
                cells: BTreeMap::new(),
                updated_at: 0,
            }
        });
        for (k, v) in &payload.columns {
            entry.cells.insert(k.clone(), v.clone());
        }
        self.seen_dispatch_keys
            .insert(msg.idempotency_key.to_string());
        self.dispatched_writes.push(DispatchedTableWrite {
            table_name: payload.table,
            row_id: payload.row_id,
            columns: payload.columns,
            idempotency_key: msg.idempotency_key.to_string(),
            credential_ref: self.credential_ref.as_str().to_string(),
        });
        Ok(())
    }
}
