//! Local-first OS keychain vault for connector secrets (T-PL-921, T-PL-920, KEP-20, F-PL-06).
//!
//! Connector secrets live in the owner's device OS keychain via the `keyring` crate (macOS
//! Keychain, Windows Credential Manager, Linux Secret Service; Android Keystore stores plug in via
//! [`KeyringVault::with_store`]). The master key never leaves the owner's device.
//!
//! **Opaque reference boundary:** callers outside the connector layer pass and persist only
//! [`SecretRef`] handles, never secret values. [`SecretValue`] has a redacted `Debug`
//! implementation, no `Display`, no `Serialize`, no `Clone`, and clears its buffer on drop.
//!
//! **Fail closed:** if the OS keychain is missing, locked, or unreachable, every vault operation
//! returns [`VaultError`] (producing a clear [`VaultHold`] state and blocked receipt), never
//! falling back to environment variables or plain files. Server-held tokens remain out of scope
//! (`RQ-056`).

use reeve_receipts::body::{Body, OperationBody, OperationEvent};
use reeve_receipts::sha256_hex;
use reeve_workflow::copy::Locale;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Default service namespace passed to the OS keychain.
pub const DEFAULT_VAULT_SERVICE: &str = "reeve-connector-vault";

/// Receipt rail name for vault actions and fail-closed holds.
pub const VAULT_RAIL: &str = "vault";

/// Longest allowed identifier segment in a [`SecretRef`] or service name.
pub const MAX_SEGMENT_LEN: usize = 64;

/// Maximum secret payload size accepted by [`SecretValue`], in bytes.
pub const MAX_SECRET_BYTES: usize = 16_384;

/// Opaque reference to a connector secret slot in the vault.
///
/// This type identifies *which* secret slot is needed without ever holding a secret value. It is
/// safe to log, serialise, and store in consent records or receipts.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SecretRef {
    workspace: String,
    connector: String,
    label: String,
}

impl SecretRef {
    /// Build a validated opaque reference for `workspace`, `connector`, and `label`.
    pub fn new(workspace: &str, connector: &str, label: &str) -> Result<Self, VaultError> {
        validate_segment(workspace, "invalid_workspace")?;
        validate_segment(connector, "invalid_connector")?;
        validate_segment(label, "invalid_label")?;
        Ok(Self {
            workspace: workspace.to_string(),
            connector: connector.to_string(),
            label: label.to_string(),
        })
    }

    pub fn workspace(&self) -> &str {
        &self.workspace
    }

    pub fn connector(&self) -> &str {
        &self.connector
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    /// Stable non-secret account key passed to the underlying keychain entry.
    pub fn opaque_key(&self) -> String {
        format!("{}/{}/{}", self.workspace, self.connector, self.label)
    }

    /// Re-validate all segments (protects against untrusted deserialisation).
    pub fn validate(&self) -> Result<(), VaultError> {
        validate_segment(&self.workspace, "invalid_workspace")?;
        validate_segment(&self.connector, "invalid_connector")?;
        validate_segment(&self.label, "invalid_label")?;
        Ok(())
    }
}

impl fmt::Display for SecretRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "vault://{}/{}/{}",
            self.workspace, self.connector, self.label
        )
    }
}

fn validate_segment(segment: &str, reason: &'static str) -> Result<(), VaultError> {
    if segment.is_empty()
        || segment.len() > MAX_SEGMENT_LEN
        || segment == "."
        || segment == ".."
        || segment.contains("..")
        || !segment
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(VaultError::InvalidInput { reason });
    }
    Ok(())
}

/// Secret material returned solely to the connector boundary executing an authorised call.
///
/// Deliberately omits `Display`, `Serialize`, `Deserialize`, and `Clone`, redacts `Debug`, and
/// clears its buffer when dropped.
pub struct SecretValue {
    inner: String,
}

impl SecretValue {
    /// Wrap a non-empty, bounded secret string.
    pub fn new(value: impl Into<String>) -> Result<Self, VaultError> {
        let inner = value.into();
        if inner.trim().is_empty() {
            return Err(VaultError::InvalidInput {
                reason: "empty_secret",
            });
        }
        if inner.len() > MAX_SECRET_BYTES {
            return Err(VaultError::InvalidInput {
                reason: "secret_too_long",
            });
        }
        Ok(Self { inner })
    }

    /// Expose the raw secret string strictly inside the connector execution boundary.
    pub fn expose(&self) -> &str {
        &self.inner
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecretValue")
            .field("value", &"[REDACTED]")
            .field("len", &self.inner.len())
            .finish()
    }
}

impl Drop for SecretValue {
    fn drop(&mut self) {
        self.inner.clear();
    }
}

/// Why a vault call stopped and held the workflow instead of proceeding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultHoldReason {
    /// The OS keychain is missing, locked, or unreachable (never falls back to files or env).
    VaultUnavailable,
    /// No secret is stored for the requested reference (not connected or already disconnected).
    SecretMissing,
    /// The secret reference or input failed validation.
    InvalidReference,
    /// Stored bytes in the keychain could not be decoded safely.
    CorruptSecret,
}

impl VaultHoldReason {
    pub fn code(self) -> &'static str {
        match self {
            VaultHoldReason::VaultUnavailable => "vault_unavailable",
            VaultHoldReason::SecretMissing => "secret_missing",
            VaultHoldReason::InvalidReference => "invalid_reference",
            VaultHoldReason::CorruptSecret => "corrupt_secret",
        }
    }
}

/// Clear fail-closed held state produced when the vault cannot supply a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultHold {
    pub held: bool,
    pub reason: VaultHoldReason,
    pub code: String,
    pub reference: Option<SecretRef>,
}

impl VaultHold {
    /// Plain business wording for the owner in English or Indonesian (no secret, no jargon).
    pub fn owner_message(&self, locale: Locale) -> &'static str {
        match (self.reason, locale) {
            (VaultHoldReason::VaultUnavailable, Locale::En) => {
                "Your device lock is closed or unavailable, so Reeve paused and sent nothing."
            }
            (VaultHoldReason::VaultUnavailable, Locale::Id) => {
                "Kunci perangkat sedang tertutup atau tidak tersedia, jadi Reeve berhenti dan tidak mengirim apa pun."
            }
            (VaultHoldReason::SecretMissing, Locale::En) => {
                "This app is not connected on this device yet, so Reeve paused and sent nothing."
            }
            (VaultHoldReason::SecretMissing, Locale::Id) => {
                "Aplikasi ini belum terhubung di perangkat ini, jadi Reeve berhenti dan tidak mengirim apa pun."
            }
            (VaultHoldReason::InvalidReference, Locale::En) => {
                "The saved connection details could not be checked, so Reeve paused and sent nothing."
            }
            (VaultHoldReason::InvalidReference, Locale::Id) => {
                "Detail sambungan yang tersimpan tidak dapat diperiksa, jadi Reeve berhenti dan tidak mengirim apa pun."
            }
            (VaultHoldReason::CorruptSecret, Locale::En) => {
                "The saved connection on this device could not be read safely. Please connect the app again."
            }
            (VaultHoldReason::CorruptSecret, Locale::Id) => {
                "Sambungan yang tersimpan di perangkat ini tidak dapat dibaca dengan aman. Silakan hubungkan ulang aplikasi."
            }
        }
    }

    /// Build a `Blocked` ledger receipt recording this held state without any secret material.
    pub fn to_blocked_receipt(&self, at: &str, operation_id: &str) -> Body {
        let target = self
            .reference
            .as_ref()
            .map(SecretRef::opaque_key)
            .unwrap_or_else(|| "none".to_string());
        let ref_code = format!("vault_held:{}:{target}", self.code);
        Body::Operation(OperationBody {
            at: at.to_string(),
            operation_id: operation_id.to_string(),
            rail: VAULT_RAIL.to_string(),
            event: OperationEvent::Blocked,
            tenant: None,
            amount: None,
            receipt_hash: sha256_hex(ref_code.as_bytes()),
            r#ref: Some(ref_code),
            channel: None,
            recipe_version_hash: None,
        })
    }
}

/// Sanitized vault errors. Never holds raw secret bytes or platform error dumps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultError {
    Unavailable { code: &'static str },
    NotFound { reference: SecretRef },
    InvalidInput { reason: &'static str },
    BadData { code: &'static str },
    BackendFailure { code: &'static str },
}

impl VaultError {
    pub fn code(&self) -> &'static str {
        match self {
            VaultError::Unavailable { code }
            | VaultError::BadData { code }
            | VaultError::BackendFailure { code } => code,
            VaultError::NotFound { .. } => "not_found",
            VaultError::InvalidInput { reason } => reason,
        }
    }

    /// Convert any vault error into a fail-closed [`VaultHold`].
    pub fn hold(&self) -> VaultHold {
        let (reason, reference) = match self {
            VaultError::Unavailable { .. } | VaultError::BackendFailure { .. } => {
                (VaultHoldReason::VaultUnavailable, None)
            }
            VaultError::NotFound { reference } => {
                (VaultHoldReason::SecretMissing, Some(reference.clone()))
            }
            VaultError::InvalidInput { .. } => (VaultHoldReason::InvalidReference, None),
            VaultError::BadData { .. } => (VaultHoldReason::CorruptSecret, None),
        };
        VaultHold {
            held: true,
            reason,
            code: self.code().to_string(),
            reference,
        }
    }

    /// Plain-words message for the owner.
    pub fn owner_message(&self, locale: Locale) -> &'static str {
        self.hold().owner_message(locale)
    }
}

impl fmt::Display for VaultError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VaultError::Unavailable { code } => write!(f, "vault unavailable ({code})"),
            VaultError::NotFound { reference } => {
                write!(f, "vault entry not found for {reference}")
            }
            VaultError::InvalidInput { reason } => write!(f, "invalid vault input ({reason})"),
            VaultError::BadData { code } => write!(f, "vault entry data unusable ({code})"),
            VaultError::BackendFailure { code } => write!(f, "vault backend failed ({code})"),
        }
    }
}

impl std::error::Error for VaultError {}

/// Non-secret vault lifecycle events recorded in the ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultEvent {
    Connected,
    Disconnected,
}

impl VaultEvent {
    pub fn code(self) -> &'static str {
        match self {
            VaultEvent::Connected => "vault_connected",
            VaultEvent::Disconnected => "vault_disconnected",
        }
    }
}

/// Build a non-secret operation receipt for connecting or disconnecting a secret reference.
pub fn vault_receipt(
    event: VaultEvent,
    reference: &SecretRef,
    at: &str,
    operation_id: &str,
) -> Body {
    let ref_code = format!("{}:{}", event.code(), reference.opaque_key());
    Body::Operation(OperationBody {
        at: at.to_string(),
        operation_id: operation_id.to_string(),
        rail: VAULT_RAIL.to_string(),
        event: OperationEvent::MessageLogged,
        tenant: None,
        amount: None,
        receipt_hash: sha256_hex(ref_code.as_bytes()),
        r#ref: Some(ref_code),
        channel: None,
        recipe_version_hash: None,
    })
}

/// Local-first secret vault abstraction (T-PL-921, T-PL-920).
///
/// Callers hold only [`SecretRef`] handles; see [`crate::credential_boundary`] for the boundary
/// that connectors use. Every method fails closed: a locked, missing or unreachable store is an
/// error, never an empty value or an environment fallback.
///
/// **Open gap (RQ-030, T-RD-920):** KEP-20 names the Android Keystore through the `keyring`
/// crate, but no official `keyring` page documents an Android store. Third-party Tauri plugins
/// built on `keyring-core` exist and their licence is not stated. Until Hans picks one
/// ([AWAITING DECISION: Android secret store for the owner phone]), an Android store is a custom
/// implementation of this trait or a `keyring_core::CredentialStore` passed to
/// [`KeyringVault::with_store`]. Server-held tokens stay open in RQ-056.
pub trait SecretVault: Send + Sync {
    /// Store or update the secret for `reference`.
    fn store(&self, reference: &SecretRef, secret: &SecretValue) -> Result<(), VaultError>;

    /// Read the secret for `reference`, failing closed when missing, locked, or unreachable.
    fn read(&self, reference: &SecretRef) -> Result<SecretValue, VaultError>;

    /// Delete the secret for `reference` (used on Disconnect / revoke).
    fn delete(&self, reference: &SecretRef) -> Result<(), VaultError>;

    /// Check whether a secret is stored for `reference` without returning its value.
    fn has(&self, reference: &SecretRef) -> Result<bool, VaultError> {
        match self.read(reference) {
            Ok(_) => Ok(true),
            Err(VaultError::NotFound { .. }) => Ok(false),
            Err(err) => Err(err),
        }
    }
}

enum KeyringBackend {
    /// Uses `keyring` (`v1`) OS-native keychain (macOS Keychain, Windows Credential Manager,
    /// Linux Secret Service).
    OsDefault,
    /// Uses an explicit `keyring_core::CredentialStore` (for mock testing or custom stores such as
    /// Android Keystore).
    Store(Arc<keyring_core::CredentialStore>),
}

/// `keyring`-backed implementation of [`SecretVault`].
pub struct KeyringVault {
    service: String,
    backend: KeyringBackend,
}

impl fmt::Debug for KeyringVault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match &self.backend {
            KeyringBackend::OsDefault => "os_keychain",
            KeyringBackend::Store(_) => "credential_store",
        };
        f.debug_struct("KeyringVault")
            .field("service", &self.service)
            .field("backend", &kind)
            .finish()
    }
}

impl KeyringVault {
    /// Connect to the device's OS keychain via `keyring`.
    ///
    /// Fails closed immediately if the platform keychain store is unavailable, locked, or
    /// unsupported; never falls back to files or environment variables.
    pub fn os_keychain(service: impl Into<String>) -> Result<Self, VaultError> {
        let service = service.into();
        validate_segment(&service, "invalid_service")?;
        if let Err(err) = keyring::Entry::store_status() {
            return Err(map_keyring_error(err, None));
        }
        Ok(Self {
            service,
            backend: KeyringBackend::OsDefault,
        })
    }

    /// Build a vault backed by an explicit `keyring_core::CredentialStore` (for example
    /// `keyring_core::mock::Store` in tests or a platform store on Android).
    pub fn with_store(
        service: impl Into<String>,
        store: Arc<keyring_core::CredentialStore>,
    ) -> Result<Self, VaultError> {
        let service = service.into();
        validate_segment(&service, "invalid_service")?;
        Ok(Self {
            service,
            backend: KeyringBackend::Store(store),
        })
    }

    /// Build a process-local mock vault using `keyring_core::mock::Store`.
    ///
    /// Never touches the host OS keychain or any file.
    pub fn mock(service: impl Into<String>) -> Result<Self, VaultError> {
        let store = keyring_core::mock::Store::new().map_err(|e| map_keyring_error(&e, None))?;
        Self::with_store(service, store)
    }

    pub fn service(&self) -> &str {
        &self.service
    }

    fn run_entry<T>(
        &self,
        reference: &SecretRef,
        op: impl FnOnce(&keyring_core::Entry) -> keyring::Result<T>,
    ) -> Result<T, VaultError> {
        reference.validate()?;
        let account = reference.opaque_key();
        let entry = match &self.backend {
            KeyringBackend::OsDefault => keyring::Entry::new(&self.service, &account)
                .map(|e| e.inner)
                .map_err(|e| map_keyring_error(&e, Some(reference)))?,
            KeyringBackend::Store(store) => {
                keyring_core::Entry::new_in_store(store, &self.service, &account)
                    .map_err(|e| map_keyring_error(&e, Some(reference)))?
            }
        };
        op(&entry).map_err(|e| map_keyring_error(&e, Some(reference)))
    }
}

impl SecretVault for KeyringVault {
    fn store(&self, reference: &SecretRef, secret: &SecretValue) -> Result<(), VaultError> {
        self.run_entry(reference, |entry| entry.set_password(secret.expose()))
    }

    fn read(&self, reference: &SecretRef) -> Result<SecretValue, VaultError> {
        let raw = self.run_entry(reference, |entry| entry.get_password())?;
        SecretValue::new(raw)
    }

    fn delete(&self, reference: &SecretRef) -> Result<(), VaultError> {
        self.run_entry(reference, |entry| entry.delete_credential())
    }
}

/// Convert any `keyring::Error` into a sanitized [`VaultError`], stripping raw secret bytes and
/// backend strings so secrets never enter error messages or logs.
pub fn map_keyring_error(err: &keyring::Error, reference: Option<&SecretRef>) -> VaultError {
    match err {
        keyring::Error::NoEntry => match reference {
            Some(r) => VaultError::NotFound {
                reference: r.clone(),
            },
            None => VaultError::Unavailable { code: "no_entry" },
        },
        keyring::Error::NoStorageAccess(_) => VaultError::Unavailable {
            code: "no_storage_access",
        },
        keyring::Error::NoDefaultStore => VaultError::Unavailable {
            code: "no_default_store",
        },
        keyring::Error::NotSupportedByStore(_) => VaultError::Unavailable {
            code: "unsupported_store",
        },
        keyring::Error::PlatformFailure(_) => VaultError::Unavailable {
            code: "platform_failure",
        },
        keyring::Error::BadEncoding(_) => VaultError::BadData {
            code: "bad_encoding",
        },
        keyring::Error::BadDataFormat(_, _) => VaultError::BadData {
            code: "bad_data_format",
        },
        keyring::Error::BadStoreFormat(_) => VaultError::BadData {
            code: "bad_store_format",
        },
        keyring::Error::TooLong(_, _) => VaultError::InvalidInput {
            reason: "entry_too_long",
        },
        keyring::Error::Invalid(_, _) => VaultError::InvalidInput {
            reason: "invalid_entry",
        },
        keyring::Error::Ambiguous(_) => VaultError::BackendFailure {
            code: "ambiguous_entry",
        },
        _ => VaultError::BackendFailure {
            code: "unknown_keyring_error",
        },
    }
}

/// Thread-safe in-memory fake vault for unit and Auditor suites.
///
/// Supports simulating a locked keychain via [`InMemoryVault::set_locked`]; never reads files or
/// environment variables and never exposes secret values in `Debug`.
#[derive(Default)]
pub struct InMemoryVault {
    entries: Mutex<BTreeMap<String, String>>,
    locked: AtomicBool,
}

impl fmt::Debug for InMemoryVault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let count = self.entries.lock().map(|m| m.len()).unwrap_or(0);
        f.debug_struct("InMemoryVault")
            .field("locked", &self.locked.load(Ordering::SeqCst))
            .field("entry_count", &count)
            .finish()
    }
}

impl InMemoryVault {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_locked(&self, locked: bool) {
        self.locked.store(locked, Ordering::SeqCst);
    }

    pub fn is_locked(&self) -> bool {
        self.locked.load(Ordering::SeqCst)
    }

    pub fn len(&self) -> usize {
        self.entries.lock().map(|m| m.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn ensure_unlocked(&self) -> Result<(), VaultError> {
        if self.is_locked() {
            return Err(VaultError::Unavailable {
                code: "vault_locked",
            });
        }
        Ok(())
    }
}

impl SecretVault for InMemoryVault {
    fn store(&self, reference: &SecretRef, secret: &SecretValue) -> Result<(), VaultError> {
        reference.validate()?;
        self.ensure_unlocked()?;
        let mut guard = self
            .entries
            .lock()
            .map_err(|_| VaultError::BackendFailure {
                code: "lock_poisoned",
            })?;
        guard.insert(reference.opaque_key(), secret.expose().to_string());
        Ok(())
    }

    fn read(&self, reference: &SecretRef) -> Result<SecretValue, VaultError> {
        reference.validate()?;
        self.ensure_unlocked()?;
        let guard = self
            .entries
            .lock()
            .map_err(|_| VaultError::BackendFailure {
                code: "lock_poisoned",
            })?;
        let raw = guard
            .get(&reference.opaque_key())
            .ok_or_else(|| VaultError::NotFound {
                reference: reference.clone(),
            })?;
        SecretValue::new(raw.clone())
    }

    fn delete(&self, reference: &SecretRef) -> Result<(), VaultError> {
        reference.validate()?;
        self.ensure_unlocked()?;
        let mut guard = self
            .entries
            .lock()
            .map_err(|_| VaultError::BackendFailure {
                code: "lock_poisoned",
            })?;
        guard
            .remove(&reference.opaque_key())
            .ok_or_else(|| VaultError::NotFound {
                reference: reference.clone(),
            })?;
        Ok(())
    }
}

/// Connector boundary enforcing `T-PL-920` / `T-PL-921`: callers hold only [`SecretRef`] handles,
/// while secret values stay scoped inside [`ConnectorSecretBoundary::with_secret`].
pub struct ConnectorSecretBoundary<'a, V: SecretVault> {
    vault: &'a V,
}

impl<'a, V: SecretVault> ConnectorSecretBoundary<'a, V> {
    pub fn new(vault: &'a V) -> Self {
        Self { vault }
    }

    /// Connect a secret into the vault, consuming the [`SecretValue`] and returning only a
    /// non-secret [`Body`] receipt.
    pub fn connect(
        &self,
        reference: &SecretRef,
        secret: SecretValue,
        at: &str,
        operation_id: &str,
    ) -> Result<Body, VaultError> {
        self.vault.store(reference, &secret)?;
        drop(secret);
        Ok(vault_receipt(
            VaultEvent::Connected,
            reference,
            at,
            operation_id,
        ))
    }

    /// Disconnect and delete a secret from the vault, returning a non-secret [`Body`] receipt.
    pub fn disconnect(
        &self,
        reference: &SecretRef,
        at: &str,
        operation_id: &str,
    ) -> Result<Body, VaultError> {
        self.vault.delete(reference)?;
        Ok(vault_receipt(
            VaultEvent::Disconnected,
            reference,
            at,
            operation_id,
        ))
    }

    /// Execute `call` with the secret strictly inside the connector scope.
    ///
    /// On vault failure (locked, unreachable, missing, or invalid), returns `Err(VaultHold)` so
    /// the caller holds safely without sending.
    pub fn with_secret<T>(
        &self,
        reference: &SecretRef,
        call: impl FnOnce(&SecretValue) -> T,
    ) -> Result<T, VaultHold> {
        let secret = self.vault.read(reference).map_err(|e| e.hold())?;
        Ok(call(&secret))
    }
}
