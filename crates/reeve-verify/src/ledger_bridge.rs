//! Writes verification results into the hash-chained receipt ledger (T-VF-811, T-VF-814).
//!
//! Two kinds of entry:
//! - the audit result for one version: pass or fail, a score and who gave it (`Auditor`);
//! - the owner's decision on that version: approved, declined or change requested.
//!
//! Both point at the version hash, so a reader can follow one version from its audit to the owner's
//! decision. Every body goes through the privacy gate before it is stored, and the ledger links it
//! to the entry before it. The owner decision carries the passkey credential id, which is the
//! attribution. No free text is stored: a decline or a change request records only that it
//! happened. What the owner wrote stays in the chat, not in the track record.
//!
//! An approval entry with no `outcome` means approved. Read entries with [`decision_of`], never by
//! looking at the entry kind alone.
//!
//! The same steps fit a rent reminder, an invoice, a subscription notice or a marketing post.

use reeve_receipts::{
    append_checked, ApprovalOutcome, Body, Entry, GuardError, Ledger, PiiScanner, Store,
};
use serde_json::Value;
use std::fmt;

/// The position that gives the audit verdict.
pub const AUDITOR_POSITION: &str = "Auditor";

/// The audit result for one version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditResult<'a> {
    /// ISO time of the audit.
    pub at: &'a str,
    pub run_id: &'a str,
    /// Hex SHA-256 of the version that was audited.
    pub version_hash: &'a str,
    pub passed: bool,
    /// Whole number from 0 to 100.
    pub score: u8,
    /// The raw count: mistakes planted, then mistakes caught. Saved next to the score so a reader
    /// never has to work it back from the score. `None` writes a receipt without counts.
    pub counts: Option<(u32, u32)>,
    /// Audit suite version bound to this check. `None` omits the field for older callers.
    pub suite_version: Option<&'a str>,
}

/// What the owner decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerDecision {
    Approved,
    Declined,
    ChangeRequested,
}

/// One owner decision, signed with a passkey.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionRecord<'a> {
    pub at: &'a str,
    /// The rulebook or plan the version belongs to.
    pub rulebook_id: &'a str,
    /// Hex SHA-256 of the version the owner looked at.
    pub version_hash: &'a str,
    /// Who signed: the passkey credential id.
    pub credential_id: &'a str,
    pub decision: OwnerDecision,
}

#[derive(Debug)]
pub enum BridgeError {
    /// The input is not a valid record. Nothing was stored.
    Invalid(&'static str),
    /// The privacy gate or the ledger refused the entry.
    Guard(GuardError),
}

impl BridgeError {
    /// The words for the owner. Technical detail stays in `Display`.
    pub fn owner_message(&self) -> &'static str {
        match self {
            BridgeError::Invalid(_) => "Reeve could not record this result. Nothing was saved.",
            BridgeError::Guard(e) => e.owner_message(),
        }
    }
}

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BridgeError::Invalid(why) => write!(f, "invalid record: {why}"),
            BridgeError::Guard(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for BridgeError {}

fn is_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The ledger body for an audit result.
pub fn audit_body(r: &AuditResult<'_>) -> Result<Body, BridgeError> {
    if !is_hash(r.version_hash) {
        return Err(BridgeError::Invalid("version hash is not a SHA-256 hex"));
    }
    if r.score > 100 {
        return Err(BridgeError::Invalid("score is above 100"));
    }
    if r.run_id.is_empty() {
        return Err(BridgeError::Invalid("run id is empty"));
    }
    if matches!(r.counts, Some((planted, caught)) if caught > planted) {
        return Err(BridgeError::Invalid("caught is more than planted"));
    }
    if matches!(r.suite_version, Some(s) if s.trim().is_empty()) {
        return Err(BridgeError::Invalid("suite version is empty"));
    }
    Ok(Body::Receipt {
        at: r.at.to_string(),
        receipt_hash: r.version_hash.to_string(),
        run_id: r.run_id.to_string(),
        verdict: if r.passed { "pass" } else { "fail" }.to_string(),
        score: Some(i64::from(r.score)),
        position: Some(AUDITOR_POSITION.to_string()),
        planted: r.counts.map(|(p, _)| i64::from(p)),
        caught: r.counts.map(|(_, c)| i64::from(c)),
        suite_version: r.suite_version.map(|s| s.trim().to_string()),
    })
}

/// The ledger body for an owner decision.
pub fn decision_body(r: &DecisionRecord<'_>) -> Result<Body, BridgeError> {
    if !is_hash(r.version_hash) {
        return Err(BridgeError::Invalid("version hash is not a SHA-256 hex"));
    }
    if r.credential_id.trim().is_empty() {
        return Err(BridgeError::Invalid("no credential id, so no attribution"));
    }
    if r.rulebook_id.is_empty() {
        return Err(BridgeError::Invalid("rulebook id is empty"));
    }
    Ok(Body::Approval {
        settlement_key: None,
        at: r.at.to_string(),
        rulebook_id: r.rulebook_id.to_string(),
        receipt_hash: r.version_hash.to_string(),
        credential_id: r.credential_id.to_string(),
        outcome: match r.decision {
            OwnerDecision::Approved => None,
            OwnerDecision::Declined => Some(ApprovalOutcome::Declined),
            OwnerDecision::ChangeRequested => Some(ApprovalOutcome::ChangeRequested),
        },
    })
}

/// Append the audit result (T-VF-811). The entry links to the one before it.
pub fn append_audit<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    r: &AuditResult<'_>,
) -> Result<Entry, BridgeError> {
    let body = audit_body(r)?;
    append_checked(ledger, scanner, &body).map_err(BridgeError::Guard)
}

/// Append the owner's decision (T-VF-814): approved, declined or change requested.
pub fn append_decision<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    r: &DecisionRecord<'_>,
) -> Result<Entry, BridgeError> {
    let body = decision_body(r)?;
    append_checked(ledger, scanner, &body).map_err(BridgeError::Guard)
}

/// What a stored entry says about the owner's decision: the version hash and the decision.
/// `None` for any entry that is not an owner decision.
pub fn decision_of(entry: &Entry) -> Option<(&str, OwnerDecision)> {
    let f = entry.fields();
    if f.get("kind")?.as_str()? != "approval" {
        return None;
    }
    let hash = f.get("receipt_hash")?.as_str()?;
    let decision = match f.get("outcome") {
        None => OwnerDecision::Approved,
        Some(Value::String(s)) if s == "declined" => OwnerDecision::Declined,
        Some(Value::String(s)) if s == "change_requested" => OwnerDecision::ChangeRequested,
        // An outcome this code does not know is not read as an approval.
        Some(_) => return None,
    };
    Some((hash, decision))
}

/// What a stored entry says about an audit: the version hash, pass or fail, and the score.
/// `None` for any entry that is not an audit receipt from the Auditor.
pub fn audit_of(entry: &Entry) -> Option<(&str, bool, Option<i64>)> {
    let f = entry.fields();
    if f.get("kind")?.as_str()? != "receipt" || f.get("position")?.as_str()? != AUDITOR_POSITION {
        return None;
    }
    let passed = match f.get("verdict")?.as_str()? {
        "pass" => true,
        "fail" => false,
        _ => return None,
    };
    Some((
        f.get("receipt_hash")?.as_str()?,
        passed,
        f.get("score").and_then(Value::as_i64),
    ))
}

/// The raw count saved in an audit receipt: mistakes planted, then mistakes caught.
/// `None` for an entry that is not an Auditor receipt, for older receipts that carry no count, and
/// for a count that does not make sense (negative, or caught above planted).
pub fn audit_counts_of(entry: &Entry) -> Option<(u32, u32)> {
    audit_of(entry)?;
    let f = entry.fields();
    let planted = u32::try_from(f.get("planted")?.as_i64()?).ok()?;
    let caught = u32::try_from(f.get("caught")?.as_i64()?).ok()?;
    (caught <= planted).then_some((planted, caught))
}

/// The audit suite version saved in an audit receipt. `None` for non-audit receipts or receipts
/// without a non-empty `suite_version`.
pub fn audit_suite_of(entry: &Entry) -> Option<&str> {
    audit_of(entry)?;
    let suite = entry.fields().get("suite_version")?.as_str()?.trim();
    (!suite.is_empty()).then_some(suite)
}

/// The decisions in a chain for one version, oldest first, with their `seq`.
pub fn decisions_for(entries: &[Entry], version_hash: &str) -> Vec<(i64, OwnerDecision)> {
    entries
        .iter()
        .filter_map(|e| match (e.seq(), decision_of(e)) {
            (Some(seq), Some((h, d))) if h == version_hash => Some((seq, d)),
            _ => None,
        })
        .collect()
}
