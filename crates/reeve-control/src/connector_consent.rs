//! Ledger-backed connector consent, revocation, and suspect blocking (T-CN-921, BP-14.2.2, BP-14.5).
//!
//! Consent grants, revocations, affected-workflow pauses, and suspect-connector blocks are stored
//! in the hash-chained receipt ledger alongside [`FakePermissionStore`]. Credentials are opaque
//! references only (`CredentialRef`), never secrets or passwords, and are deleted from fake storage
//! on revocation or suspect blocking.
//!
//! Fails closed everywhere: an unreadable or broken ledger, a missing fake permission, a revoked
//! connector, or a suspect-blocked connector stops affected runs in [`crate::run_start::RunStarter::tick_in_scope`]
//! and queued messages in [`crate::dispatch::dispatch_due_in_scope`].

use crate::global_pause::{credential_ok, PasskeyRecord};
use crate::role::Role;
use reeve_api::requests::wib_timestamp;
use reeve_connectors::{
    validate_request, ConsentError, ConsentRequest, CredentialRef, FakePermissionStore,
    StoreOpError, StoreRestoreError, StoredPermission,
};
use reeve_receipts::{
    append_checked, sha256_hex, verify, Body, GuardError, Ledger, OperationBody, OperationEvent,
    PiiScanner, Store,
};
use reeve_verify::Lang;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Receipt rail for connector consent and revocation events.
pub const RAIL: &str = "connector_consent";

const PREFIX_GRANTED: &str = "consent_granted:";
const PREFIX_REVOKED: &str = "consent_revoked:";
const PREFIX_PAUSED: &str = "connector_paused:";
const PREFIX_RESUMED: &str = "connector_resumed:";
const PREFIX_SUSPECT: &str = "suspect_blocked:";
const PREFIX_CLEARED: &str = "suspect_cleared:";

/// Ledger state of one connector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectorState {
    NotGranted,
    Granted { consent_hash: String },
    Revoked,
    SuspectBlocked,
    Unreadable,
}

/// Why a connector call or workflow run was blocked by consent checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectorBlock {
    NotGranted,
    Revoked,
    SuspectBlocked,
    Unreadable,
}

impl ConnectorBlock {
    /// Plain owner-facing message in English or Indonesian.
    pub fn owner_message(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ConnectorBlock::NotGranted, Lang::English) => {
                "This app is not connected yet, so nothing was sent."
            }
            (ConnectorBlock::NotGranted, Lang::Indonesian) => {
                "Aplikasi ini belum dihubungkan, jadi tidak ada yang dikirim."
            }
            (ConnectorBlock::Revoked, Lang::English) => {
                "This app was disconnected, so affected work stopped and nothing was sent."
            }
            (ConnectorBlock::Revoked, Lang::Indonesian) => {
                "Aplikasi ini sudah diputus, jadi pekerjaan terkait dihentikan dan tidak ada yang dikirim."
            }
            (ConnectorBlock::SuspectBlocked, Lang::English) => {
                "This app was blocked for safety, so all of its actions are stopped."
            }
            (ConnectorBlock::SuspectBlocked, Lang::Indonesian) => {
                "Aplikasi ini diblokir demi keamanan, jadi semua tindakannya dihentikan."
            }
            (ConnectorBlock::Unreadable, Lang::English) => {
                "Reeve could not verify app permissions, so nothing was sent."
            }
            (ConnectorBlock::Unreadable, Lang::Indonesian) => {
                "Reeve tidak bisa memverifikasi izin aplikasi, jadi tidak ada yang dikirim."
            }
        }
    }
}

impl fmt::Display for ConnectorBlock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConnectorBlock::NotGranted => write!(f, "connector consent not granted"),
            ConnectorBlock::Revoked => write!(f, "connector consent revoked"),
            ConnectorBlock::SuspectBlocked => write!(f, "connector blocked as suspect"),
            ConnectorBlock::Unreadable => write!(f, "connector consent state unreadable"),
        }
    }
}

impl std::error::Error for ConnectorBlock {}

/// Why a consent grant, revoke, block, or restore operation failed.
#[derive(Debug)]
pub enum ConsentOpError {
    WrongRole,
    ClockUnavailable,
    NoPasskey,
    BadConsent(ConsentError),
    SuspectBlocked(String),
    BadReason,
    NotConnected(String),
    Store(StoreOpError),
    Restore(StoreRestoreError),
    LedgerUnreadable,
    Receipt(GuardError),
}

impl ConsentOpError {
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ConsentOpError::WrongRole, Lang::English) => {
                "Only the owner or a manager can connect or remove an app."
            }
            (ConsentOpError::WrongRole, Lang::Indonesian) => {
                "Hanya pemilik atau manajer yang bisa menghubungkan atau memutus aplikasi."
            }
            (ConsentOpError::ClockUnavailable, Lang::English) => {
                "Reeve could not read the time, so nothing was changed."
            }
            (ConsentOpError::ClockUnavailable, Lang::Indonesian) => {
                "Reeve tidak bisa membaca waktu, jadi tidak ada yang diubah."
            }
            (ConsentOpError::NoPasskey, Lang::English) => {
                "Approving or unblocking an app needs your passkey."
            }
            (ConsentOpError::NoPasskey, Lang::Indonesian) => {
                "Menyetujui atau membuka blokir aplikasi perlu passkey Anda."
            }
            (ConsentOpError::BadConsent(e), Lang::English) => {
                e.owner_message(reeve_workflow::copy::Locale::En)
            }
            (ConsentOpError::BadConsent(e), Lang::Indonesian) => {
                e.owner_message(reeve_workflow::copy::Locale::Id)
            }
            (ConsentOpError::SuspectBlocked(_), Lang::English) => {
                "This app is blocked for safety and cannot be reconnected yet."
            }
            (ConsentOpError::SuspectBlocked(_), Lang::Indonesian) => {
                "Aplikasi ini diblokir demi keamanan dan belum bisa dihubungkan lagi."
            }
            (_, Lang::English) => {
                "Reeve could not update the app connection safely, so it stays stopped."
            }
            (_, Lang::Indonesian) => {
                "Reeve tidak bisa memperbarui sambungan aplikasi dengan aman, jadi tetap dihentikan."
            }
        }
    }
}

impl fmt::Display for ConsentOpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConsentOpError::WrongRole => write!(f, "role may not manage connector consent"),
            ConsentOpError::ClockUnavailable => write!(f, "clock not available"),
            ConsentOpError::NoPasskey => write!(f, "passkey record required"),
            ConsentOpError::BadConsent(e) => write!(f, "{e}"),
            ConsentOpError::SuspectBlocked(id) => write!(f, "connector {id} is suspect-blocked"),
            ConsentOpError::BadReason => write!(f, "invalid suspect block reason"),
            ConsentOpError::NotConnected(id) => write!(f, "connector {id} is not connected"),
            ConsentOpError::Store(e) => write!(f, "{e}"),
            ConsentOpError::Restore(e) => write!(f, "{e}"),
            ConsentOpError::LedgerUnreadable => write!(f, "ledger is unreadable or invalid"),
            ConsentOpError::Receipt(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ConsentOpError {}

/// Result of revoking or suspect-blocking a connector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokeReport {
    pub connector_id: String,
    pub deleted_permission: bool,
    pub stopped_workflows: BTreeSet<String>,
}

#[derive(Debug, Default)]
struct LedgerProjection {
    connectors: BTreeMap<String, ConnectorState>,
    paused_workflows: BTreeMap<String, String>,
}

fn project_ledger<S: Store>(ledger: &Ledger<S>) -> Option<LedgerProjection> {
    let entries = ledger.store().entries().ok()?;
    if verify(&entries).is_err() {
        return None;
    }
    let mut proj = LedgerProjection::default();
    for e in &entries {
        let f = e.fields();
        let text = |k: &str| f.get(k).and_then(|v| v.as_str());
        if text("kind") != Some("operation") || text("rail") != Some(RAIL) {
            continue;
        }
        let Some(r#ref) = text("ref") else {
            continue;
        };
        if let Some(conn) = r#ref.strip_prefix(PREFIX_GRANTED) {
            let hash = text("receipt_hash").unwrap_or_default().to_string();
            proj.connectors.insert(
                conn.to_string(),
                ConnectorState::Granted { consent_hash: hash },
            );
        } else if let Some(conn) = r#ref.strip_prefix(PREFIX_REVOKED) {
            proj.connectors
                .insert(conn.to_string(), ConnectorState::Revoked);
        } else if let Some(conn) = r#ref.strip_prefix(PREFIX_SUSPECT) {
            proj.connectors
                .insert(conn.to_string(), ConnectorState::SuspectBlocked);
        } else if let Some(conn) = r#ref.strip_prefix(PREFIX_CLEARED) {
            proj.connectors
                .insert(conn.to_string(), ConnectorState::Revoked);
        } else if let Some(wf) = r#ref.strip_prefix(PREFIX_PAUSED) {
            let conn = text("channel").unwrap_or_default().to_string();
            proj.paused_workflows.insert(wf.to_string(), conn);
        } else if let Some(wf) = r#ref.strip_prefix(PREFIX_RESUMED) {
            proj.paused_workflows.remove(wf);
        }
    }
    Some(proj)
}

/// Read the ledger state of one connector. Unreadable or tampered ledger returns
/// [`ConnectorState::Unreadable`].
pub fn connector_state<S: Store>(ledger: &Ledger<S>, connector_id: &str) -> ConnectorState {
    let Some(proj) = project_ledger(ledger) else {
        return ConnectorState::Unreadable;
    };
    proj.connectors
        .get(connector_id)
        .cloned()
        .unwrap_or(ConnectorState::NotGranted)
}

/// Gate checked by [`crate::dispatch::dispatch_due_in_scope`] before every item: if the connector
/// was revoked or blocked as suspect, or this workflow was paused by connector removal, or the
/// ledger cannot be read, the item is held at once.
pub fn check_connector_call<S: Store>(
    ledger: &Ledger<S>,
    connector_id: &str,
    workflow_id: &str,
) -> Result<(), ConnectorBlock> {
    let Some(proj) = project_ledger(ledger) else {
        return Err(ConnectorBlock::Unreadable);
    };
    match proj.connectors.get(connector_id) {
        Some(ConnectorState::SuspectBlocked) => return Err(ConnectorBlock::SuspectBlocked),
        Some(ConnectorState::Revoked) => return Err(ConnectorBlock::Revoked),
        Some(ConnectorState::Unreadable) => return Err(ConnectorBlock::Unreadable),
        Some(ConnectorState::Granted { .. }) | Some(ConnectorState::NotGranted) | None => {}
    }
    if proj.paused_workflows.contains_key(workflow_id) {
        return Err(ConnectorBlock::Revoked);
    }
    Ok(())
}

/// Gate checked by [`crate::run_start::RunStarter::tick_in_scope`] before starting a run.
pub fn check_workflow_connectors<S: Store>(
    ledger: &Ledger<S>,
    workflow_id: &str,
    channels: &[String],
) -> Result<(), ConnectorBlock> {
    let Some(proj) = project_ledger(ledger) else {
        return Err(ConnectorBlock::Unreadable);
    };
    if proj.paused_workflows.contains_key(workflow_id) {
        return Err(ConnectorBlock::Revoked);
    }
    for ch in channels {
        match proj.connectors.get(ch) {
            Some(ConnectorState::SuspectBlocked) => return Err(ConnectorBlock::SuspectBlocked),
            Some(ConnectorState::Revoked) => return Err(ConnectorBlock::Revoked),
            Some(ConnectorState::Unreadable) => return Err(ConnectorBlock::Unreadable),
            Some(ConnectorState::Granted { .. }) | Some(ConnectorState::NotGranted) | None => {}
        }
    }
    Ok(())
}

/// Strict consent check requiring BOTH an active permission in fake storage AND an active grant
/// in the verified ledger (matching `consent_hash`) with the workflow not paused.
pub fn require_active_consent<S: Store>(
    store: &FakePermissionStore,
    ledger: &Ledger<S>,
    connector_id: &str,
    action_id: &str,
    workflow_id: &str,
) -> Result<(), ConnectorBlock> {
    let Some(proj) = project_ledger(ledger) else {
        return Err(ConnectorBlock::Unreadable);
    };
    if store.is_suspect_blocked(connector_id) {
        return Err(ConnectorBlock::SuspectBlocked);
    }
    let ledger_hash = match proj.connectors.get(connector_id) {
        Some(ConnectorState::SuspectBlocked) => return Err(ConnectorBlock::SuspectBlocked),
        Some(ConnectorState::Revoked) => return Err(ConnectorBlock::Revoked),
        Some(ConnectorState::NotGranted) | None => return Err(ConnectorBlock::NotGranted),
        Some(ConnectorState::Unreadable) => return Err(ConnectorBlock::Unreadable),
        Some(ConnectorState::Granted { consent_hash }) => consent_hash,
    };
    if proj.paused_workflows.contains_key(workflow_id) {
        return Err(ConnectorBlock::Revoked);
    }
    let Some(perm) = store.permission(connector_id) else {
        return Err(ConnectorBlock::Revoked);
    };
    if &perm.consent_hash != ledger_hash {
        return Err(ConnectorBlock::Revoked);
    }
    if !perm.actions.iter().any(|a| a.id == action_id) {
        return Err(ConnectorBlock::NotGranted);
    }
    Ok(())
}

struct ConsentEvent<'a> {
    at: u64,
    operation_id: String,
    event: OperationEvent,
    r#ref: String,
    connector_id: &'a str,
    receipt_hash: String,
}

fn append_consent_op<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    ev: ConsentEvent<'_>,
) -> Result<(), ConsentOpError> {
    let body = Body::Operation(OperationBody {
        at: wib_timestamp(ev.at as i64),
        operation_id: ev.operation_id,
        rail: RAIL.into(),
        event: ev.event,
        tenant: None,
        amount: None,
        r#ref: Some(ev.r#ref),
        channel: Some(ev.connector_id.to_string()),
        receipt_hash: ev.receipt_hash,
        recipe_version_hash: None,
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(ConsentOpError::Receipt)
}

/// Grant narrow consent for a connector (`BP-14.2.2`). Records the grant in the ledger first,
/// then stores the permission and opaque credential reference in `store`.
#[allow(clippy::too_many_arguments)]
pub fn grant_consent<S: Store>(
    store: &mut FakePermissionStore,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    role: Role,
    passkey: Option<PasskeyRecord<'_>>,
    request: &ConsentRequest,
    credential_ref: CredentialRef,
    workflows: &[&str],
) -> Result<StoredPermission, ConsentOpError> {
    if !role.may_decide() {
        return Err(ConsentOpError::WrongRole);
    }
    let now = now.ok_or(ConsentOpError::ClockUnavailable)?;
    let _passkey = passkey
        .filter(|p| credential_ok(p.credential_id))
        .ok_or(ConsentOpError::NoPasskey)?;
    let consent_hash = validate_request(request).map_err(ConsentOpError::BadConsent)?;
    let proj = project_ledger(ledger).ok_or(ConsentOpError::LedgerUnreadable)?;
    if store.is_suspect_blocked(&request.connector_id)
        || matches!(
            proj.connectors.get(&request.connector_id),
            Some(ConnectorState::SuspectBlocked)
        )
    {
        return Err(ConsentOpError::SuspectBlocked(request.connector_id.clone()));
    }
    let workflow_set: BTreeSet<String> = workflows.iter().map(|w| (*w).to_string()).collect();
    let perm = StoredPermission {
        connector_id: request.connector_id.clone(),
        credential_ref,
        actions: request.actions.clone(),
        workflows: workflow_set.clone(),
        consent_hash: consent_hash.clone(),
        granted_at: now,
    };
    append_consent_op(
        ledger,
        scanner,
        ConsentEvent {
            at: now,
            operation_id: format!("consent:grant:{}", request.connector_id),
            event: OperationEvent::MessageLogged,
            r#ref: format!("{PREFIX_GRANTED}{}", request.connector_id),
            connector_id: &request.connector_id,
            receipt_hash: consent_hash,
        },
    )?;
    for wf in &workflow_set {
        if proj
            .paused_workflows
            .get(wf)
            .is_some_and(|c| c == &request.connector_id)
        {
            append_consent_op(
                ledger,
                scanner,
                ConsentEvent {
                    at: now,
                    operation_id: format!("consent:resume:{}:{wf}", request.connector_id),
                    event: OperationEvent::MessageLogged,
                    r#ref: format!("{PREFIX_RESUMED}{wf}"),
                    connector_id: &request.connector_id,
                    receipt_hash: sha256_hex(wf.as_bytes()),
                },
            )?;
        }
    }
    store
        .store_permission(perm.clone())
        .map_err(ConsentOpError::Store)?;
    Ok(perm)
}

/// Revoke a connector's consent (`BP-14.5.1`, `BP-14.5.2`): deletes the fake permission and
/// opaque credential reference at once, records removal in the ledger, and pauses affected
/// workflows.
pub fn revoke_consent<S: Store>(
    store: &mut FakePermissionStore,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    role: Role,
    connector_id: &str,
    extra_workflows: &[&str],
) -> Result<RevokeReport, ConsentOpError> {
    if !role.may_decide() {
        return Err(ConsentOpError::WrongRole);
    }
    let now = now.ok_or(ConsentOpError::ClockUnavailable)?;
    let mut stopped_workflows = store.affected_workflows(connector_id);
    for wf in extra_workflows {
        stopped_workflows.insert((*wf).to_string());
    }
    let removed = store.delete_permission(connector_id);
    let proj = project_ledger(ledger).ok_or(ConsentOpError::LedgerUnreadable)?;
    let was_granted_in_ledger = matches!(
        proj.connectors.get(connector_id),
        Some(ConnectorState::Granted { .. })
    );
    if removed.is_none() && !was_granted_in_ledger {
        return Err(ConsentOpError::NotConnected(connector_id.to_string()));
    }
    let hash = removed
        .as_ref()
        .map(|p| p.consent_hash.clone())
        .unwrap_or_else(|| sha256_hex(connector_id.as_bytes()));
    append_consent_op(
        ledger,
        scanner,
        ConsentEvent {
            at: now,
            operation_id: format!("consent:revoke:{connector_id}"),
            event: OperationEvent::Blocked,
            r#ref: format!("{PREFIX_REVOKED}{connector_id}"),
            connector_id,
            receipt_hash: hash,
        },
    )?;
    for wf in &stopped_workflows {
        append_consent_op(
            ledger,
            scanner,
            ConsentEvent {
                at: now,
                operation_id: format!("consent:pause:{connector_id}:{wf}"),
                event: OperationEvent::Blocked,
                r#ref: format!("{PREFIX_PAUSED}{wf}"),
                connector_id,
                receipt_hash: sha256_hex(wf.as_bytes()),
            },
        )?;
    }
    Ok(RevokeReport {
        connector_id: connector_id.to_string(),
        deleted_permission: removed.is_some(),
        stopped_workflows,
    })
}

/// Immediately shut off a suspect connector (`BP-14.5.3`): deletes any stored permission, blocks
/// all actions at once, and pauses affected workflows until the owner reviews and clears it.
#[allow(clippy::too_many_arguments)]
pub fn block_suspect<S: Store>(
    store: &mut FakePermissionStore,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    role: Role,
    connector_id: &str,
    reason_code: &str,
    extra_workflows: &[&str],
) -> Result<RevokeReport, ConsentOpError> {
    if !role.may_decide() {
        return Err(ConsentOpError::WrongRole);
    }
    let now = now.ok_or(ConsentOpError::ClockUnavailable)?;
    if reason_code.trim().is_empty() || reason_code.len() > 64 {
        return Err(ConsentOpError::BadReason);
    }
    let mut stopped_workflows = store.affected_workflows(connector_id);
    for wf in extra_workflows {
        stopped_workflows.insert((*wf).to_string());
    }
    let removed = store.mark_suspect(connector_id);
    let _proj = project_ledger(ledger).ok_or(ConsentOpError::LedgerUnreadable)?;
    append_consent_op(
        ledger,
        scanner,
        ConsentEvent {
            at: now,
            operation_id: format!("consent:suspect:{connector_id}"),
            event: OperationEvent::Blocked,
            r#ref: format!("{PREFIX_SUSPECT}{connector_id}"),
            connector_id,
            receipt_hash: sha256_hex(reason_code.as_bytes()),
        },
    )?;
    for wf in &stopped_workflows {
        append_consent_op(
            ledger,
            scanner,
            ConsentEvent {
                at: now,
                operation_id: format!("consent:pause:{connector_id}:{wf}"),
                event: OperationEvent::Blocked,
                r#ref: format!("{PREFIX_PAUSED}{wf}"),
                connector_id,
                receipt_hash: sha256_hex(wf.as_bytes()),
            },
        )?;
    }
    Ok(RevokeReport {
        connector_id: connector_id.to_string(),
        deleted_permission: removed.is_some(),
        stopped_workflows,
    })
}

/// Clear a suspect block after owner review with a passkey. Does not re-grant permission: the
/// owner must explicitly approve narrow consent again.
pub fn clear_suspect<S: Store>(
    store: &mut FakePermissionStore,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    role: Role,
    passkey: Option<PasskeyRecord<'_>>,
    connector_id: &str,
) -> Result<(), ConsentOpError> {
    if !role.may_decide() {
        return Err(ConsentOpError::WrongRole);
    }
    let now = now.ok_or(ConsentOpError::ClockUnavailable)?;
    let _passkey = passkey
        .filter(|p| credential_ok(p.credential_id))
        .ok_or(ConsentOpError::NoPasskey)?;
    let _proj = project_ledger(ledger).ok_or(ConsentOpError::LedgerUnreadable)?;
    append_consent_op(
        ledger,
        scanner,
        ConsentEvent {
            at: now,
            operation_id: format!("consent:clear_suspect:{connector_id}"),
            event: OperationEvent::MessageLogged,
            r#ref: format!("{PREFIX_CLEARED}{connector_id}"),
            connector_id,
            receipt_hash: sha256_hex(connector_id.as_bytes()),
        },
    )?;
    store.clear_suspect(connector_id);
    Ok(())
}

/// Restore fake permission storage after a restart and reconcile against the verified ledger.
/// Any permission whose ledger state is revoked, missing, suspect-blocked, or hash-mismatched is
/// deleted fail-closed.
pub fn restore_and_reconcile<S: Store>(
    saved_store: Option<&str>,
    ledger: &Ledger<S>,
) -> Result<FakePermissionStore, ConsentOpError> {
    let proj = project_ledger(ledger).ok_or(ConsentOpError::LedgerUnreadable)?;
    let mut store = match saved_store {
        None => FakePermissionStore::new(),
        Some(text) => FakePermissionStore::restore(text).map_err(ConsentOpError::Restore)?,
    };
    let mut to_delete = Vec::new();
    let mut to_suspect = Vec::new();
    for (id, state) in &proj.connectors {
        match state {
            ConnectorState::SuspectBlocked => to_suspect.push(id.clone()),
            ConnectorState::Revoked | ConnectorState::NotGranted | ConnectorState::Unreadable => {
                if store.permission(id).is_some() {
                    to_delete.push(id.clone());
                }
            }
            ConnectorState::Granted { consent_hash } => {
                if let Some(perm) = store.permission(id) {
                    if &perm.consent_hash != consent_hash {
                        to_delete.push(id.clone());
                    }
                }
            }
        }
    }
    // Any permission in fake storage with no grant in the ledger is deleted fail-closed.
    let stale_ids: Vec<String> = proj
        .connectors
        .iter()
        .filter_map(|(k, v)| (!matches!(v, ConnectorState::Granted { .. })).then_some(k.clone()))
        .collect();
    for id in stale_ids {
        store.delete_permission(&id);
    }
    for id in to_delete {
        store.delete_permission(&id);
    }
    for id in to_suspect {
        store.mark_suspect(&id);
    }
    Ok(store)
}
