//! Mock credential boundary for connectors (T-PL-920, F-PL-06, SEQ-PL-06, KEP-20).
//!
//! Callers (consent records, run plans, receipts, chat adapters) hold only a [`CredentialRef`]
//! such as `vault-ref:wa-1`. This module turns that fake reference into a vault slot
//! ([`SecretRef`]) and hands the secret value to a connector only inside one closure. Nothing
//! here returns, stores, logs or serialises a credential value.
//!
//! It is built on the [`SecretVault`] trait of [`crate::vault`] (T-PL-921), so one boundary
//! works for the in-memory test vault and for the OS keychain vault.
//!
//! **Fail closed:** a locked, missing or unreachable vault becomes a [`VaultHold`]. The caller
//! must stop and send nothing. There is no fallback to environment variables, files or a
//! default value.
//!
//! **Redaction:** [`scrub_secret`] removes a secret from any text before that text can reach a
//! log, a receipt or an error message (for example when a provider echoes a token back).

use crate::consent_store::CredentialRef;
use crate::vault::{
    ConnectorSecretBoundary, SecretRef, SecretValue, SecretVault, VaultError, VaultHold,
};

/// Text that replaces a secret value wherever it is scrubbed.
pub const REDACTED: &str = "[redacted]";

/// Map an opaque [`CredentialRef`] to the vault slot of one workspace and connector.
///
/// The reference text becomes the slot label (`:` becomes `.`). An invalid mapping is an error,
/// never a default slot.
pub fn secret_ref_for(
    workspace: &str,
    connector_id: &str,
    credential: &CredentialRef,
) -> Result<SecretRef, VaultError> {
    SecretRef::new(
        workspace,
        connector_id,
        &credential.as_str().replace(':', "."),
    )
}

/// Vault access for one connector in one workspace. Holds a vault handle and two names, never a
/// secret.
pub struct ConnectorCredentials<'a, V: SecretVault> {
    boundary: ConnectorSecretBoundary<'a, V>,
    workspace: String,
    connector_id: String,
}

impl<'a, V: SecretVault> ConnectorCredentials<'a, V> {
    /// Bind the boundary to `workspace` and `connector_id`.
    pub fn new(vault: &'a V, workspace: &str, connector_id: &str) -> Self {
        Self {
            boundary: ConnectorSecretBoundary::new(vault),
            workspace: workspace.to_string(),
            connector_id: connector_id.to_string(),
        }
    }

    /// Check that a secret exists for `credential` without reading its value. A vault that is
    /// locked or unreachable is a hold, not `false`.
    pub fn is_connected(&self, credential: &CredentialRef) -> Result<bool, VaultHold> {
        let slot = self.slot(credential)?;
        self.boundary_vault_has(&slot)
    }

    /// Run `call` with the secret value for `credential`. The value cannot leave the closure
    /// except through what `call` returns, so connectors must return only non-secret data.
    pub fn with_credential<T>(
        &self,
        credential: &CredentialRef,
        call: impl FnOnce(&SecretValue) -> T,
    ) -> Result<T, VaultHold> {
        let slot = self.slot(credential)?;
        self.boundary.with_secret(&slot, call)
    }

    fn slot(&self, credential: &CredentialRef) -> Result<SecretRef, VaultHold> {
        secret_ref_for(&self.workspace, &self.connector_id, credential).map_err(|e| e.hold())
    }

    fn boundary_vault_has(&self, slot: &SecretRef) -> Result<bool, VaultHold> {
        // `with_secret` is the only read path; it returns the value only to this closure, which
        // discards it.
        match self.boundary.with_secret(slot, |_| ()) {
            Ok(()) => Ok(true),
            Err(hold) if hold.reason == crate::vault::VaultHoldReason::SecretMissing => Ok(false),
            Err(hold) => Err(hold),
        }
    }
}

/// Replace every copy of `secret` in `text` with [`REDACTED`]. Use it on any provider text
/// (error bodies, headers) before it is logged, stored or shown.
pub fn scrub_secret(text: &str, secret: &SecretValue) -> String {
    let value = secret.expose();
    if value.is_empty() {
        return text.to_string();
    }
    text.replace(value, REDACTED)
}
