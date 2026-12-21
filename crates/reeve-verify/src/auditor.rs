//! T-VF-803: an Auditor context that starts clean.
//!
//! The Auditor judges the work, not the Builder's story about it. [`AuditorContext::boot`] takes
//! only two things: the frozen bundle (the exact version the owner would approve) and the owner's
//! rule text. It takes no Builder session, prompt history or notes, so there is nothing to share.
//! The context has no mutable state and no way to reach the Builder.
//!
//! Boot is refused when:
//! - the bundle holds any Builder-only field, at any depth ([`check_auditor_payload`]);
//! - the bundle no longer matches the hash it was frozen with (it was changed after freezing);
//! - the owner's rule text is empty.
//!
//! Limit: a Builder note pasted as a plain value (not under a Builder-only key) cannot be told apart
//! from real work by a key check. Freeze the bundle from the Builder's output fields only.
//!
//! The same context serves any check: a rent reminder, an invoice, a bill, a subscription notice or
//! a marketing post.

use crate::ledger_bridge::{append_audit, AuditResult, BridgeError};
use crate::sanitize::{check_auditor_payload, PayloadError};
use reeve_receipts::{canonical_json, sha256_hex, Entry, Ledger, PiiScanner, Store};
use serde_json::{json, Value};
use std::fmt;

/// Hex SHA-256 of a bundle in canonical form. This is the "version hash" in receipts.
pub fn bundle_hash(bundle: &Value) -> Result<String, BootError> {
    let bytes = canonical_json(bundle).map_err(|_| BootError::Unhashable)?;
    Ok(sha256_hex(bytes.as_bytes()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootError {
    /// A Builder-only field is in the bundle.
    BuilderField(PayloadError),
    /// The bundle does not match the hash it was frozen with.
    NotFrozen,
    /// The bundle cannot be put in canonical form (for example a non-finite number).
    Unhashable,
    /// No owner rule text, so there is nothing to audit against.
    NoRules,
}

impl BootError {
    pub fn owner_message(&self) -> &'static str {
        "Reeve could not start the independent check, so it did not go ahead."
    }
}

impl fmt::Display for BootError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BootError::BuilderField(e) => write!(f, "{e}"),
            BootError::NotFrozen => write!(f, "bundle does not match its frozen hash"),
            BootError::Unhashable => write!(f, "bundle has no canonical form"),
            BootError::NoRules => write!(f, "owner rule text is empty"),
        }
    }
}

impl std::error::Error for BootError {}

/// What the Auditor sees. Nothing else is in the context.
#[derive(Debug, Clone, PartialEq)]
pub struct AuditorContext {
    bundle: Value,
    rules: String,
    version_hash: String,
}

impl AuditorContext {
    /// Start an Auditor from the frozen bundle, its hash and the owner's rule text.
    pub fn boot(
        bundle: &Value,
        frozen_hash: &str,
        owner_rules: &str,
    ) -> Result<AuditorContext, BootError> {
        check_auditor_payload(bundle).map_err(BootError::BuilderField)?;
        let version_hash = bundle_hash(bundle)?;
        if version_hash != frozen_hash {
            return Err(BootError::NotFrozen);
        }
        if owner_rules.trim().is_empty() {
            return Err(BootError::NoRules);
        }
        Ok(AuditorContext {
            bundle: bundle.clone(),
            rules: owner_rules.to_string(),
            version_hash,
        })
    }

    pub fn bundle(&self) -> &Value {
        &self.bundle
    }

    pub fn rules(&self) -> &str {
        &self.rules
    }

    pub fn version_hash(&self) -> &str {
        &self.version_hash
    }

    /// Everything the Auditor model would be given, as one JSON value. A test can read it to prove
    /// what is and is not inside.
    pub fn inputs(&self) -> Value {
        json!({ "bundle": self.bundle, "owner_rules": self.rules })
    }

    /// Write this Auditor's verdict for the version it was started with (T-VF-811).
    pub fn record<S: Store>(
        &self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        at: &str,
        run_id: &str,
        passed: bool,
        score: u8,
    ) -> Result<Entry, BridgeError> {
        append_audit(
            ledger,
            scanner,
            &AuditResult {
                at,
                run_id,
                version_hash: &self.version_hash,
                passed,
                score,
                counts: None,
                suite_version: None,
            },
        )
    }
}
