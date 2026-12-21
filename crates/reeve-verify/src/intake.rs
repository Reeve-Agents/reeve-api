//! T-WF-810: the Auditor checks the bundle hash on arrival.
//!
//! The Auditor does not trust the hash it is told. [`receive`] recomputes the SHA-256 of the bundle
//! it got and compares it with the hash the owner's approval will be about. On any difference (a
//! byte changed in transit, or an older version sent by mistake) it stops before any check runs and
//! writes a `refused_bundle_mismatch` receipt in the ledger. Nothing is audited and nothing is
//! approved on a bundle that does not match.
//!
//! The mismatch receipt is a receipt with the position `Auditor` and a verdict that is neither
//! `pass` nor `fail`, so [`crate::ledger_bridge::audit_of`] never reads it as an audit result.

use crate::auditor::bundle_hash;
use crate::bundle::{Bundle, BundleError};
use crate::ledger_bridge::AUDITOR_POSITION;
use reeve_receipts::{append_checked, Body, Entry, Ledger, PiiScanner, Store};
use serde_json::Value;
use std::fmt;

/// The verdict written into the refusal receipt.
pub const REFUSED_BUNDLE_MISMATCH: &str = "refused_bundle_mismatch";

/// A bundle that arrived intact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Received {
    pub bundle: Bundle,
    pub hash: String,
}

#[derive(Debug)]
pub enum IntakeError {
    /// The bundle is not the one that was frozen. `receipt` is the refusal entry, or `None` when
    /// the ledger itself refused to store it (the audit still does not run).
    Mismatch {
        expected: String,
        actual: String,
        receipt: Option<Entry>,
    },
    /// The bundle is unreadable or incomplete.
    Malformed(BundleError),
}

impl IntakeError {
    /// The words for the owner.
    pub fn owner_message(&self) -> String {
        match self {
            IntakeError::Mismatch { .. } => {
                "The version changed on its way to the independent check, so Reeve stopped. Nothing was checked or approved."
                    .to_string()
            }
            IntakeError::Malformed(e) => e.owner_message(),
        }
    }
}

impl fmt::Display for IntakeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IntakeError::Mismatch {
                expected, actual, ..
            } => write!(f, "bundle hash {actual} is not the frozen hash {expected}"),
            IntakeError::Malformed(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for IntakeError {}

fn is_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Receive a bundle: recompute its hash, compare, and only then read it. A mismatch aborts and
/// leaves a `refused_bundle_mismatch` receipt that carries the hash the owner expected.
pub fn receive<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    at: &str,
    run_id: &str,
    bundle: &Value,
    expected_hash: &str,
) -> Result<Received, IntakeError> {
    if !is_hash(expected_hash) {
        return Err(IntakeError::Malformed(BundleError::Invalid(
            "expected hash is not a SHA-256 hex",
        )));
    }
    if run_id.is_empty() {
        return Err(IntakeError::Malformed(BundleError::Invalid(
            "run id is empty",
        )));
    }
    let actual =
        bundle_hash(bundle).map_err(|_| IntakeError::Malformed(BundleError::Unhashable))?;
    if actual != expected_hash {
        return Err(mismatch(ledger, scanner, at, run_id, expected_hash, actual));
    }
    let bundle = Bundle::from_value(bundle).map_err(IntakeError::Malformed)?;
    // The bytes matched, but the bundle must also be in canonical order, or the hash would not be
    // the one `Frozen` hands out.
    let canonical = bundle.hash().map_err(IntakeError::Malformed)?;
    if canonical != expected_hash {
        return Err(mismatch(
            ledger,
            scanner,
            at,
            run_id,
            expected_hash,
            canonical,
        ));
    }
    Ok(Received {
        bundle,
        hash: actual,
    })
}

fn mismatch<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    at: &str,
    run_id: &str,
    expected: &str,
    actual: String,
) -> IntakeError {
    let body = Body::Receipt {
        at: at.to_string(),
        receipt_hash: expected.to_string(),
        run_id: run_id.to_string(),
        verdict: REFUSED_BUNDLE_MISMATCH.to_string(),
        score: None,
        position: Some(AUDITOR_POSITION.to_string()),
        planted: None,
        caught: None,
        suite_version: None,
    };
    IntakeError::Mismatch {
        expected: expected.to_string(),
        actual,
        receipt: append_checked(ledger, scanner, &body).ok(),
    }
}
