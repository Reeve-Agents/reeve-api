//! T-VF-900: bind the audit suite and its result to each workflow version (BP-8.3, F-VF-06,
//! SEQ-VF-06, BR-031).
//!
//! Every workflow version is identified by the SHA-256 of its canonical bundle (`recipe`, `code`,
//! `tests`, `tools`). Changing one byte produces a different hash (or fails frozen-version
//! integrity). Every audit writes a hash-chained `Auditor` receipt carrying that exact version hash,
//! the suite version, the verdict, and the planted/caught counts.
//!
//! Activation and run checks fail closed whenever the ledger fails verification, the workflow
//! version does not match its hash, the audit receipt or `suite_version` is missing or mismatched,
//! the audit failed or missed any planted defect, or owner approval for that exact version is
//! missing (BR-031).

use crate::bundle::{Bundle, BundleError};
use crate::freeze::{FreezeError, Frozen};
use crate::ledger_bridge::{
    append_audit, audit_counts_of, audit_of, audit_suite_of, decisions_for, AuditResult,
    BridgeError, OwnerDecision,
};
use crate::sanitize::check_auditor_payload;
use crate::score::{judge, score, Checks};
use crate::verdict_copy::Lang;
use reeve_receipts::{verify, Entry, Ledger, PiiScanner, Store};
use serde_json::Value;
use std::fmt;

/// Result of auditing one exact workflow version against one named audit suite.
#[derive(Debug, Clone)]
pub struct AuditOutcome {
    pub version_hash: String,
    pub suite_version: String,
    pub passed: bool,
    pub score: u8,
    pub planted: u32,
    pub caught: u32,
    pub receipt: Entry,
}

/// Verified binding between a workflow version, its passing audit receipt, and the suite version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundAudit {
    pub version_hash: String,
    pub suite_version: String,
    pub seq: i64,
    pub score: u8,
    pub planted: u32,
    pub caught: u32,
}

/// Why an audit or activation check refused to proceed. Always fails closed.
#[derive(Debug)]
pub enum VersionAuditError {
    MissingSuiteVersion,
    InvalidVersionHash,
    VersionMismatch { expected: String, actual: String },
    MalformedVersion(FreezeError),
    Bundle(BundleError),
    BrokenLedger,
    MissingAudit,
    AuditFailed,
    NotApproved,
    ReceiptSave(BridgeError),
}

impl VersionAuditError {
    /// Plain business-first words for the owner, in English or Indonesian.
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (VersionAuditError::MissingSuiteVersion | VersionAuditError::MissingAudit, Lang::English) => {
                "This version has not passed the required check yet, so it cannot be turned on."
            }
            (VersionAuditError::MissingSuiteVersion | VersionAuditError::MissingAudit, Lang::Indonesian) => {
                "Versi ini belum lolos pemeriksaan yang diperlukan, jadi belum bisa diaktifkan."
            }
            (
                VersionAuditError::InvalidVersionHash
                | VersionAuditError::VersionMismatch { .. }
                | VersionAuditError::MalformedVersion(_)
                | VersionAuditError::Bundle(_),
                Lang::English,
            ) => "This version changed after it was checked, so Reeve will not turn it on.",
            (
                VersionAuditError::InvalidVersionHash
                | VersionAuditError::VersionMismatch { .. }
                | VersionAuditError::MalformedVersion(_)
                | VersionAuditError::Bundle(_),
                Lang::Indonesian,
            ) => "Versi ini berubah setelah diperiksa, jadi Reeve tidak akan mengaktifkannya.",
            (VersionAuditError::BrokenLedger, Lang::English) => {
                "The saved check record does not add up, so Reeve will not turn this version on."
            }
            (VersionAuditError::BrokenLedger, Lang::Indonesian) => {
                "Catatan pemeriksaan yang tersimpan tidak cocok, jadi Reeve tidak akan mengaktifkan versi ini."
            }
            (VersionAuditError::AuditFailed, Lang::English) => {
                "This version did not pass all checks yet, so it cannot be turned on."
            }
            (VersionAuditError::AuditFailed, Lang::Indonesian) => {
                "Versi ini belum lolos semua pemeriksaan, jadi belum bisa diaktifkan."
            }
            (VersionAuditError::NotApproved, Lang::English) => {
                "This version is waiting for your approval before it can be turned on."
            }
            (VersionAuditError::NotApproved, Lang::Indonesian) => {
                "Versi ini masih menunggu persetujuan Anda sebelum bisa diaktifkan."
            }
            (VersionAuditError::ReceiptSave(_), Lang::English) => {
                "Reeve could not save the check result, so this version cannot be turned on yet."
            }
            (VersionAuditError::ReceiptSave(_), Lang::Indonesian) => {
                "Reeve tidak bisa menyimpan hasil pemeriksaan, jadi versi ini belum bisa diaktifkan."
            }
        }
    }
}

impl fmt::Display for VersionAuditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VersionAuditError::MissingSuiteVersion => {
                write!(f, "suite version is missing or empty")
            }
            VersionAuditError::InvalidVersionHash => write!(f, "version hash is not a SHA-256 hex"),
            VersionAuditError::VersionMismatch { expected, actual } => {
                write!(
                    f,
                    "version hash {actual} does not match expected {expected}"
                )
            }
            VersionAuditError::MalformedVersion(e) => write!(f, "stored version invalid: {e}"),
            VersionAuditError::Bundle(e) => write!(f, "bundle invalid: {e}"),
            VersionAuditError::BrokenLedger => write!(f, "ledger could not be verified"),
            VersionAuditError::MissingAudit => {
                write!(f, "no matching audit receipt for this version and suite")
            }
            VersionAuditError::AuditFailed => {
                write!(f, "audit receipt did not pass all planted checks")
            }
            VersionAuditError::NotApproved => {
                write!(f, "owner has not approved this exact version")
            }
            VersionAuditError::ReceiptSave(e) => write!(f, "could not store audit receipt: {e}"),
        }
    }
}

impl std::error::Error for VersionAuditError {}

fn is_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Content-addressed SHA-256 hash of a complete, clean workflow bundle.
pub fn workflow_hash(bundle: &Bundle) -> Result<String, VersionAuditError> {
    bundle.check().map_err(VersionAuditError::Bundle)?;
    check_auditor_payload(&bundle.to_value())
        .map_err(|e| VersionAuditError::Bundle(BundleError::BuilderField(e)))?;
    bundle.canonical().hash().map_err(VersionAuditError::Bundle)
}

/// Run the planted-defect audit suite against a frozen workflow version and write a bound receipt.
pub fn audit_version<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    frozen: &Frozen,
    checks: &dyn Checks,
    suite_version: &str,
    at: &str,
    run_id: &str,
) -> Result<AuditOutcome, VersionAuditError> {
    let suite = suite_version.trim();
    if suite.is_empty() {
        return Err(VersionAuditError::MissingSuiteVersion);
    }
    let actual = workflow_hash(frozen.bundle())?;
    if actual != frozen.hash() {
        return Err(VersionAuditError::VersionMismatch {
            expected: frozen.hash().to_string(),
            actual,
        });
    }
    let recipe = frozen
        .bundle()
        .planting_copy()
        .map_err(VersionAuditError::Bundle)?;
    let scored = score(&recipe, checks);
    let judgement = judge(&scored);
    let planted = scored.planted();
    let caught = scored.caught();
    let score_pct = if planted == 0 {
        0
    } else {
        (u64::from(caught) * 100 / u64::from(planted)) as u8
    };
    let passed = judgement.passed();
    let receipt = append_audit(
        ledger,
        scanner,
        &AuditResult {
            at,
            run_id,
            version_hash: frozen.hash(),
            passed,
            score: score_pct,
            counts: Some((planted, caught)),
            suite_version: Some(suite),
        },
    )
    .map_err(VersionAuditError::ReceiptSave)?;
    Ok(AuditOutcome {
        version_hash: frozen.hash().to_string(),
        suite_version: suite.to_string(),
        passed,
        score: score_pct,
        planted,
        caught,
        receipt,
    })
}

/// Parse a serialized frozen version (rejecting any tampered byte) and run [`audit_version`].
pub fn audit_stored_version<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    stored_version: &str,
    checks: &dyn Checks,
    suite_version: &str,
    at: &str,
    run_id: &str,
) -> Result<AuditOutcome, VersionAuditError> {
    let frozen = Frozen::from_json(stored_version).map_err(VersionAuditError::MalformedVersion)?;
    audit_version(ledger, scanner, &frozen, checks, suite_version, at, run_id)
}

/// Verify that the ledger chain is intact and holds a latest passing `Auditor` receipt for this
/// exact `version_hash` and `expected_suite_version`. Fails closed on any missing or mismatched field.
pub fn verify_version_audit(
    entries: &[Entry],
    version_hash: &str,
    expected_suite_version: &str,
) -> Result<BoundAudit, VersionAuditError> {
    if !is_hash(version_hash) {
        return Err(VersionAuditError::InvalidVersionHash);
    }
    let suite = expected_suite_version.trim();
    if suite.is_empty() {
        return Err(VersionAuditError::MissingSuiteVersion);
    }
    verify(entries).map_err(|_| VersionAuditError::BrokenLedger)?;
    let entry = entries
        .iter()
        .rfind(|e| {
            audit_of(e).is_some_and(|(h, _, _)| h == version_hash)
                && audit_suite_of(e) == Some(suite)
        })
        .ok_or(VersionAuditError::MissingAudit)?;
    let Some((_, passed, score)) = audit_of(entry) else {
        return Err(VersionAuditError::MissingAudit);
    };
    if !passed || score != Some(100) {
        return Err(VersionAuditError::AuditFailed);
    }
    let Some((planted, caught)) = audit_counts_of(entry) else {
        return Err(VersionAuditError::AuditFailed);
    };
    if planted == 0 || caught != planted {
        return Err(VersionAuditError::AuditFailed);
    }
    let seq = entry.seq().ok_or(VersionAuditError::BrokenLedger)?;
    Ok(BoundAudit {
        version_hash: version_hash.to_string(),
        suite_version: suite.to_string(),
        seq,
        score: 100,
        planted,
        caught,
    })
}

/// Re-parse and re-hash a serialized frozen version (failing on a 1-byte change), optionally check
/// an expected hash, and verify its passing bound audit receipt for `expected_suite_version`.
pub fn verify_stored_version_audit(
    entries: &[Entry],
    stored_version: &str,
    expected_hash: Option<&str>,
    expected_suite_version: &str,
) -> Result<BoundAudit, VersionAuditError> {
    let frozen = Frozen::from_json(stored_version).map_err(VersionAuditError::MalformedVersion)?;
    if let Some(expected) = expected_hash {
        if !is_hash(expected) {
            return Err(VersionAuditError::InvalidVersionHash);
        }
        if frozen.hash() != expected {
            return Err(VersionAuditError::VersionMismatch {
                expected: expected.to_string(),
                actual: frozen.hash().to_string(),
            });
        }
    }
    verify_version_audit(entries, frozen.hash(), expected_suite_version)
}

/// Verify that a `Bundle` has a passing audit receipt matching its content-addressed hash and suite.
pub fn verify_bundle_audit(
    entries: &[Entry],
    bundle: &Bundle,
    expected_suite_version: &str,
) -> Result<BoundAudit, VersionAuditError> {
    let hash = workflow_hash(bundle)?;
    verify_version_audit(entries, &hash, expected_suite_version)
}

/// Check that the latest verified owner decision for `version_hash` is an attributed `Approved`.
pub fn verify_owner_approval(
    entries: &[Entry],
    version_hash: &str,
    expected_rulebook_id: Option<&str>,
) -> Result<(), VersionAuditError> {
    if !is_hash(version_hash) {
        return Err(VersionAuditError::InvalidVersionHash);
    }
    verify(entries).map_err(|_| VersionAuditError::BrokenLedger)?;
    let Some((seq, OwnerDecision::Approved)) = decisions_for(entries, version_hash).last().copied()
    else {
        return Err(VersionAuditError::NotApproved);
    };
    let entry = entries
        .iter()
        .find(|e| e.seq() == Some(seq))
        .ok_or(VersionAuditError::NotApproved)?;
    let fields = entry.fields();
    let credential_ok = fields
        .get("credential_id")
        .and_then(Value::as_str)
        .is_some_and(|c| !c.trim().is_empty());
    if !credential_ok {
        return Err(VersionAuditError::NotApproved);
    }
    if let Some(rulebook_id) = expected_rulebook_id {
        if fields.get("rulebook_id").and_then(Value::as_str) != Some(rulebook_id) {
            return Err(VersionAuditError::NotApproved);
        }
    }
    Ok(())
}

/// Gate activation (BR-031): requires both a passing bound audit receipt for the exact version and
/// suite AND an owner approval receipt for that exact version hash.
pub fn verify_activation(
    entries: &[Entry],
    stored_version: &str,
    expected_hash: Option<&str>,
    expected_suite_version: &str,
    expected_rulebook_id: Option<&str>,
) -> Result<BoundAudit, VersionAuditError> {
    let bound = verify_stored_version_audit(
        entries,
        stored_version,
        expected_hash,
        expected_suite_version,
    )?;
    verify_owner_approval(entries, &bound.version_hash, expected_rulebook_id)?;
    Ok(bound)
}
