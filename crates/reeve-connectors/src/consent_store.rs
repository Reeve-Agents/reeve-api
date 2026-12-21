//! Fake persistent storage for connector consent, opaque credential references, revocation, and
//! suspect-connector blocking (T-CN-921, BP-14.2.2, BP-14.5).
//!
//! Credentials are **opaque references only** (for example `vault-ref:wa-1`); raw secrets,
//! passwords, or tokens are rejected by [`CredentialRef::new`]. Real OS keychain storage lives in
//! `T-PL-921` and is untouched here.
//!
//! Persistence across simulated restarts uses [`FakePermissionStore::save_text`] and
//! [`FakePermissionStore::restore`], which fails closed on corrupt or inconsistent data.

use crate::consent::{consent_hash, valid_slug, validate_action, ConsentAction, ConsentError};
use crate::mock_build::looks_secret;
use reeve_workflow::copy::Locale;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

const MAX_CREDENTIAL_REF_CHARS: usize = 64;
const MAX_RECENT_ACTIONS: usize = 50;

const SECRET_PREFIXES: [&str; 12] = [
    "sk_", "pk_", "rk_", "whsec_", "ghp_", "gho_", "akia", "bearer", "token=", "secret=",
    "password", "apikey",
];

/// Opaque credential reference pointing to an external vault entry. Never holds a secret value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialRef(String);

/// Why a credential reference was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialError {
    Empty,
    TooLong,
    InvalidFormat,
    LooksLikeSecret,
}

impl fmt::Display for CredentialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CredentialError::Empty => write!(f, "credential reference is empty"),
            CredentialError::TooLong => write!(f, "credential reference is too long"),
            CredentialError::InvalidFormat => write!(f, "credential reference has invalid format"),
            CredentialError::LooksLikeSecret => {
                write!(
                    f,
                    "raw secret material is not allowed in a credential reference"
                )
            }
        }
    }
}

impl std::error::Error for CredentialError {}

impl CredentialRef {
    /// Validate and wrap an opaque credential reference. Rejects raw secrets or passwords.
    pub fn new(raw: &str) -> Result<Self, CredentialError> {
        if raw.trim().is_empty() {
            return Err(CredentialError::Empty);
        }
        if raw != raw.trim() {
            return Err(CredentialError::InvalidFormat);
        }
        if raw.len() > MAX_CREDENTIAL_REF_CHARS {
            return Err(CredentialError::TooLong);
        }
        if !raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':'))
        {
            return Err(CredentialError::InvalidFormat);
        }
        let lower = raw.to_ascii_lowercase();
        if looks_secret(raw) || SECRET_PREFIXES.iter().any(|p| lower.starts_with(p)) {
            return Err(CredentialError::LooksLikeSecret);
        }
        Ok(Self(raw.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Outcome of one recorded connector action (no PII, no secrets).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionOutcome {
    Allowed,
    Blocked,
    Held,
}

/// One recent connector action stored for owner review (`BP-14.5.3.2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionRecord {
    pub at: u64,
    pub workflow_id: String,
    pub action_label_en: String,
    pub action_label_id: String,
    pub outcome: ActionOutcome,
}

impl ActionRecord {
    /// Plain summary line for the owner, without raw secrets or technical ids.
    pub fn plain_line(&self, locale: Locale) -> String {
        match (self.outcome, locale) {
            (ActionOutcome::Allowed, Locale::En) => {
                format!("Allowed: {}", self.action_label_en)
            }
            (ActionOutcome::Allowed, Locale::Id) => {
                format!("Diizinkan: {}", self.action_label_id)
            }
            (ActionOutcome::Blocked, Locale::En) => {
                format!("Blocked: {}", self.action_label_en)
            }
            (ActionOutcome::Blocked, Locale::Id) => {
                format!("Diblokir: {}", self.action_label_id)
            }
            (ActionOutcome::Held, Locale::En) => {
                format!("Held: {}", self.action_label_en)
            }
            (ActionOutcome::Held, Locale::Id) => {
                format!("Ditahan: {}", self.action_label_id)
            }
        }
    }
}

/// Active permission stored in fake storage after the owner approves narrow consent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredPermission {
    pub connector_id: String,
    pub credential_ref: CredentialRef,
    pub actions: Vec<ConsentAction>,
    pub workflows: BTreeSet<String>,
    pub consent_hash: String,
    pub granted_at: u64,
}

/// Why a store mutation failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreOpError {
    SuspectBlocked(String),
    InvalidPermission(String),
    Consent(ConsentError),
}

impl fmt::Display for StoreOpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreOpError::SuspectBlocked(id) => {
                write!(f, "connector {id} is blocked as suspect")
            }
            StoreOpError::InvalidPermission(why) => write!(f, "invalid stored permission: {why}"),
            StoreOpError::Consent(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for StoreOpError {}

/// Why saved fake storage could not be restored. Fails closed (empty store).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreRestoreError {
    Unreadable,
    CorruptPermission(String),
}

impl fmt::Display for StoreRestoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreRestoreError::Unreadable => write!(f, "saved permission store is unreadable"),
            StoreRestoreError::CorruptPermission(why) => {
                write!(f, "saved permission store is corrupt: {why}")
            }
        }
    }
}

impl std::error::Error for StoreRestoreError {}

/// Serialisable fake permission storage (`T-CN-921`).
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FakePermissionStore {
    permissions: BTreeMap<String, StoredPermission>,
    suspect_blocked: BTreeSet<String>,
    recent_actions: BTreeMap<String, Vec<ActionRecord>>,
}

impl FakePermissionStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Serialise for simulated restart persistence.
    pub fn save_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// Restore from saved text. Fails closed on corrupt JSON, invalid credential references,
    /// invalid actions, or tampered consent hashes.
    pub fn restore(text: &str) -> Result<Self, StoreRestoreError> {
        let store: FakePermissionStore =
            serde_json::from_str(text).map_err(|_| StoreRestoreError::Unreadable)?;
        for (key, perm) in &store.permissions {
            if key != &perm.connector_id || !valid_slug(key, 48) {
                return Err(StoreRestoreError::CorruptPermission(
                    "connector key mismatch".into(),
                ));
            }
            if store.suspect_blocked.contains(key) {
                return Err(StoreRestoreError::CorruptPermission(
                    "suspect connector still holds permission".into(),
                ));
            }
            CredentialRef::new(perm.credential_ref.as_str())
                .map_err(|e| StoreRestoreError::CorruptPermission(e.to_string()))?;
            if perm.actions.is_empty() {
                return Err(StoreRestoreError::CorruptPermission(
                    "empty action list".into(),
                ));
            }
            for action in &perm.actions {
                validate_action(action)
                    .map_err(|e| StoreRestoreError::CorruptPermission(e.to_string()))?;
            }
            for wf in &perm.workflows {
                if !valid_slug(wf, 64) {
                    return Err(StoreRestoreError::CorruptPermission(
                        "invalid workflow id".into(),
                    ));
                }
            }
            let expected = consent_hash(&perm.connector_id, &perm.actions);
            if perm.consent_hash != expected {
                return Err(StoreRestoreError::CorruptPermission(
                    "consent hash mismatch".into(),
                ));
            }
        }
        Ok(store)
    }

    pub fn permission(&self, connector_id: &str) -> Option<&StoredPermission> {
        if self.suspect_blocked.contains(connector_id) {
            return None;
        }
        self.permissions.get(connector_id)
    }

    pub fn is_suspect_blocked(&self, connector_id: &str) -> bool {
        self.suspect_blocked.contains(connector_id)
    }

    pub fn has_active_action(&self, connector_id: &str, action_id: &str) -> bool {
        self.permission(connector_id)
            .is_some_and(|p| p.actions.iter().any(|a| a.id == action_id))
    }

    pub fn affected_workflows(&self, connector_id: &str) -> BTreeSet<String> {
        self.permissions
            .get(connector_id)
            .map(|p| p.workflows.clone())
            .unwrap_or_default()
    }

    pub fn store_permission(&mut self, perm: StoredPermission) -> Result<(), StoreOpError> {
        if self.suspect_blocked.contains(&perm.connector_id) {
            return Err(StoreOpError::SuspectBlocked(perm.connector_id));
        }
        CredentialRef::new(perm.credential_ref.as_str())
            .map_err(|e| StoreOpError::InvalidPermission(e.to_string()))?;
        if perm.actions.is_empty() {
            return Err(StoreOpError::Consent(ConsentError::MissingPermissions));
        }
        for a in &perm.actions {
            validate_action(a).map_err(StoreOpError::Consent)?;
        }
        let expected = consent_hash(&perm.connector_id, &perm.actions);
        if perm.consent_hash != expected {
            return Err(StoreOpError::InvalidPermission(
                "consent hash mismatch".into(),
            ));
        }
        self.permissions.insert(perm.connector_id.clone(), perm);
        Ok(())
    }

    /// Delete the stored permission and its credential reference (`BP-14.5.2.1`).
    pub fn delete_permission(&mut self, connector_id: &str) -> Option<StoredPermission> {
        self.permissions.remove(connector_id)
    }

    /// Block a suspect connector at once (`BP-14.5.3`) and delete any stored permission.
    pub fn mark_suspect(&mut self, connector_id: &str) -> Option<StoredPermission> {
        self.suspect_blocked.insert(connector_id.to_string());
        self.permissions.remove(connector_id)
    }

    pub fn clear_suspect(&mut self, connector_id: &str) {
        self.suspect_blocked.remove(connector_id);
    }

    pub fn record_action(&mut self, connector_id: &str, record: ActionRecord) {
        let log = self
            .recent_actions
            .entry(connector_id.to_string())
            .or_default();
        log.push(record);
        if log.len() > MAX_RECENT_ACTIONS {
            let drain = log.len() - MAX_RECENT_ACTIONS;
            log.drain(0..drain);
        }
    }

    pub fn recent_actions(&self, connector_id: &str) -> &[ActionRecord] {
        self.recent_actions
            .get(connector_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Plain list of recent actions by this connector (`BP-14.5.3.2`).
    pub fn recent_actions_plain(&self, connector_id: &str, locale: Locale) -> Vec<String> {
        self.recent_actions(connector_id)
            .iter()
            .map(|r| r.plain_line(locale))
            .collect()
    }
}
