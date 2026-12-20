//! T-VF-815: the runtime gate. No draft reaches the outbox or the mock chat unless the Validator
//! passed it and a validation receipt is in the ledger.
//!
//! How it works:
//! 1. [`Gate::check`] runs the fixed Validator rules ([`crate::validator::validate`]) and any extra
//!    check a pack adds (for example `reeve_packs::boarding_house::verify_draft`), then writes one
//!    receipt: `validator_passed` or `validator_failed`. The receipt carries the SHA-256 of the exact
//!    draft text. A failure records only a short rule code, never the text.
//! 2. [`Outbox::stage`] and [`MockChat::deliver`] do not trust the caller. Each reads the ledger,
//!    checks that the chain verifies and that a `validator_passed` receipt exists for this run and
//!    this exact text, and refuses otherwise. A draft changed by one character after the check has a
//!    different hash, so it is refused too.
//!
//! 3. A hard block sits in front of both exits and in front of [`Gate::check`] (T-VF-819). A run
//!    with two `validator_failed` receipts, or one held for the owner, is blocked for good, and so
//!    is any run that carries the exact text of a held draft. A later `validator_passed` receipt,
//!    from weaker rules or a third draft, does not lift it. Each refusal at an exit writes an
//!    `operation` receipt with the event `blocked` and the reason `held_for_owner`.
//!
//! 4. The owner can lift a hard block for one draft (T-WF-856). [`record_owner_release`] writes one
//!    `operation` receipt (rail `draft_release`, event `exception_raised`, ref `owner_released:r<hash
//!    of the written reason>`) tied to the run and the SHA-256 of that exact text. It lifts the block
//!    for that run and that text only: a different text, or the same text under another run, stays
//!    blocked. Older failure and hold receipts stay in the ledger. After a release only receipts
//!    that come later count: the draft must pass the Validator again (a `validator_passed` receipt
//!    from before the release is ignored), and one new failure blocks it again. The written reason
//!    is never stored, only a short hash of it.
//!
//! The same gate fits any text Reeve drafts: a rent reminder, an invoice, a bill, a subscription
//! notice or a marketing post. The facts and the extra checks decide what is allowed.

use crate::retry::HELD_REASON;
use crate::validator::{validate, Facts};
use reeve_receipts::{
    append_checked, sha256_hex, verify, Body, Entry, GuardError, Ledger, LifecycleBody,
    LifecycleEvent, OperationBody, OperationEvent, PiiScanner, Store,
};
use std::fmt;

/// An extra check from a pack. Returns short codes, one per problem; empty means it passed.
pub type ExtraCheck<'a> = &'a dyn Fn(&str) -> Vec<String>;

/// Why a draft was held back.
#[derive(Debug)]
pub enum GateError {
    /// The Validator or a pack check found problems. The codes are rule ids like `R10`. A failure
    /// receipt was written.
    Failed(Vec<String>),
    /// No passing validation receipt for this run and this exact text. Nothing was staged or sent.
    NoReceipt,
    /// The ledger chain does not verify, so no receipt in it can be trusted.
    LedgerUntrusted,
    /// The draft, or its run, failed validation twice or was held for the owner. It can never be
    /// staged or sent from here, whatever receipts come later. Only the owner can decide.
    HeldForOwner,
    /// The ledger or the privacy gate refused the receipt. Nothing was staged or sent.
    Guard(GuardError),
}

impl GateError {
    /// The words for the owner. Codes and hashes stay out.
    pub fn owner_message(&self) -> &'static str {
        match self {
            GateError::Failed(_) => "Reeve held this message back because it broke a safety rule.",
            GateError::NoReceipt | GateError::LedgerUntrusted => {
                "Reeve did not send this message because it was not checked first."
            }
            GateError::HeldForOwner => {
                "Reeve will not send this message. It needs your look first."
            }
            GateError::Guard(e) => e.owner_message(),
        }
    }

    /// The same words in Indonesian. Codes and hashes stay out.
    pub fn owner_message_id(&self) -> &'static str {
        match self {
            GateError::Failed(_) => "Reeve menahan pesan ini karena melanggar aturan keamanan.",
            GateError::NoReceipt | GateError::LedgerUntrusted => {
                "Reeve tidak mengirim pesan ini karena belum diperiksa lebih dulu."
            }
            GateError::HeldForOwner => {
                "Reeve tidak akan mengirim pesan ini. Pesan ini perlu Anda lihat dulu."
            }
            GateError::Guard(e) => e.owner_message(),
        }
    }
}

impl fmt::Display for GateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GateError::Failed(codes) => write!(f, "validator failed: {}", codes.join(",")),
            GateError::NoReceipt => write!(f, "no validation receipt for this draft"),
            GateError::LedgerUntrusted => write!(f, "ledger chain does not verify"),
            GateError::HeldForOwner => write!(f, "this draft is held for the owner"),
            GateError::Guard(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for GateError {}

/// Hex SHA-256 of a draft's exact text. This is what a validation receipt is tied to.
pub fn draft_hash(text: &str) -> String {
    sha256_hex(text.as_bytes())
}

/// The Validator plus any pack checks, with the facts they need.
pub struct Gate<'a> {
    pub facts: &'a Facts,
    /// Rule ids to run; `None` runs all of them.
    pub rules: Option<&'a [&'a str]>,
    pub extra: Vec<ExtraCheck<'a>>,
    /// Approved version supplied by the caller, or none when unknown.
    pub recipe_version_hash: Option<&'a str>,
}

impl<'a> Gate<'a> {
    pub fn new(facts: &'a Facts) -> Gate<'a> {
        Gate {
            facts,
            rules: None,
            extra: Vec::new(),
            recipe_version_hash: None,
        }
    }

    /// Check one draft and write the receipt. Only `Ok` lets the draft move on.
    pub fn check<S: Store>(
        &self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        at: &str,
        run_id: &str,
        text: &str,
    ) -> Result<(), GateError> {
        let entries = ledger
            .store()
            .entries()
            .map_err(|_| GateError::LedgerUntrusted)?;
        if hard_blocked(&entries, run_id, &draft_hash(text)) {
            // No new check can lift the block, and no passing receipt is written for it.
            record_refusal(
                ledger,
                scanner,
                at,
                "validator",
                run_id,
                text,
                self.recipe_version_hash,
            )?;
            return Err(GateError::HeldForOwner);
        }
        let mut codes: Vec<String> = validate(text, self.facts, self.rules)
            .iter()
            .map(|h| h.rule.to_string())
            .collect();
        for check in &self.extra {
            codes.extend(check(text));
        }
        let passed = codes.is_empty();
        record(
            ledger,
            scanner,
            at,
            run_id,
            if passed {
                LifecycleEvent::ValidatorPassed
            } else {
                LifecycleEvent::ValidatorFailed
            },
            codes.first().cloned(),
            text,
        )?;
        if passed {
            Ok(())
        } else {
            Err(GateError::Failed(codes))
        }
    }
}

pub(crate) fn record<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    at: &str,
    run_id: &str,
    event: LifecycleEvent,
    reason: Option<String>,
    text: &str,
) -> Result<(), GateError> {
    let body = Body::Lifecycle(LifecycleBody {
        at: at.into(),
        run_id: run_id.into(),
        event,
        operation_id: None,
        reason,
        receipt_hash: Some(draft_hash(text)),
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(GateError::Guard)
}

/// The rail of an owner release receipt.
pub const RELEASE_RAIL: &str = "draft_release";
/// Start of the ref of an owner release receipt. The rest is `r` and 16 hex characters of the
/// SHA-256 of the written reason. The letter keeps a run of digits from looking like a number.
pub const RELEASE_REF_PREFIX: &str = "owner_released:";

/// Where the last owner release for this run and this exact text sits in the ledger, if any.
fn release_index(entries: &[Entry], run_id: &str, hash: &str) -> Option<usize> {
    entries.iter().rposition(|e| {
        let f = e.fields();
        let text_of = |k: &str| f.get(k).and_then(|v| v.as_str());
        text_of("kind") == Some("operation")
            && text_of("rail") == Some(RELEASE_RAIL)
            && text_of("event") == Some("exception_raised")
            && text_of("operation_id") == Some(run_id)
            && text_of("receipt_hash") == Some(hash)
            && text_of("ref").is_some_and(|r| r.starts_with(RELEASE_REF_PREFIX))
    })
}

/// True when the run failed validation twice, was held for the owner, or the text is the exact text
/// of a draft held for the owner under any run. Reads receipts only; a later pass does not matter.
///
/// An owner release for this run and this text (T-WF-856) cuts the history: only receipts after it
/// count, and one new failure is enough to block again.
fn hard_blocked(entries: &[Entry], run_id: &str, hash: &str) -> bool {
    let released = release_index(entries, run_id, hash);
    let start = released.map_or(0, |i| i + 1);
    let limit = if released.is_some() { 1 } else { 2 };
    let mut failed = 0;
    for e in &entries[start..] {
        let f = e.fields();
        let text_of = |k: &str| f.get(k).and_then(|v| v.as_str());
        if text_of("kind") != Some("lifecycle") || text_of("event") != Some("validator_failed") {
            continue;
        }
        let held = text_of("reason") == Some(HELD_REASON);
        if held && text_of("receipt_hash") == Some(hash) {
            return true;
        }
        if text_of("run_id") == Some(run_id) {
            if held {
                return true;
            }
            failed += 1;
        }
    }
    failed >= limit
}

/// Why an owner release was refused.
#[derive(Debug)]
pub enum ReleaseError {
    /// This run and this text are not blocked, so there is nothing to release.
    NotBlocked,
    /// The ledger chain does not verify.
    LedgerUntrusted,
    /// The ledger or the privacy gate refused the receipt. Nothing was released.
    Guard(GuardError),
}

impl fmt::Display for ReleaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReleaseError::NotBlocked => write!(f, "this draft is not blocked"),
            ReleaseError::LedgerUntrusted => write!(f, "ledger chain does not verify"),
            ReleaseError::Guard(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ReleaseError {}

/// True when the ledger verifies and this run and this text hash are hard-blocked right now.
pub fn is_blocked<S: Store>(
    ledger: &Ledger<S>,
    run_id: &str,
    hash: &str,
) -> Result<bool, ReleaseError> {
    let entries = ledger
        .store()
        .entries()
        .map_err(|_| ReleaseError::LedgerUntrusted)?;
    verify(&entries).map_err(|_| ReleaseError::LedgerUntrusted)?;
    Ok(hard_blocked(&entries, run_id, hash))
}

/// The short code of a written reason, as it appears in the release receipt ref.
pub fn reason_code(reason: &str) -> String {
    format!("r{}", &sha256_hex(reason.trim().as_bytes())[..16])
}

/// Lift the hard block for one run and one exact text hash, on the owner's written reason.
/// Refused when the chain does not verify or the draft is not blocked. The receipt holds the
/// run, the hash and a short code of the reason, never the text or the reason itself. It adds to
/// the ledger and changes no earlier receipt. This only lifts the hold: the draft must still pass
/// the Validator (BR-012).
pub fn record_owner_release<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    at: &str,
    run_id: &str,
    hash: &str,
    reason: &str,
) -> Result<(), ReleaseError> {
    if !is_blocked(ledger, run_id, hash)? {
        return Err(ReleaseError::NotBlocked);
    }
    let body = Body::Operation(OperationBody {
        at: at.into(),
        operation_id: run_id.into(),
        rail: RELEASE_RAIL.into(),
        event: OperationEvent::ExceptionRaised,
        tenant: None,
        amount: None,
        r#ref: Some(format!("{RELEASE_REF_PREFIX}{}", reason_code(reason))),
        channel: None,
        receipt_hash: hash.into(),
        recipe_version_hash: None,
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(ReleaseError::Guard)
}

/// The refusal receipt: an `operation` entry, event `blocked`, reason `held_for_owner`, tied to the
/// run and to the SHA-256 of the refused text. The text itself is never stored.
fn record_refusal<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    at: &str,
    rail: &str,
    run_id: &str,
    text: &str,
    version: Option<&str>,
) -> Result<(), GateError> {
    let body = Body::Operation(OperationBody {
        recipe_version_hash: version
            .filter(|v| {
                v.len() == 64
                    && v.bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            })
            .map(str::to_owned),
        at: at.into(),
        operation_id: run_id.into(),
        rail: rail.into(),
        event: OperationEvent::Blocked,
        tenant: None,
        amount: None,
        r#ref: Some(HELD_REASON.into()),
        channel: None,
        receipt_hash: draft_hash(text),
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(GateError::Guard)
}

/// The runtime check both exits share: a verified chain with a `validator_passed` receipt for this
/// run and this exact text, and no hard block (twice failed or held for the owner) on the run or the
/// text. The block is checked first, so a later `validator_passed` receipt cannot lift it.
pub fn require_receipt<S: Store>(
    ledger: &Ledger<S>,
    run_id: &str,
    text: &str,
) -> Result<(), GateError> {
    let entries = ledger
        .store()
        .entries()
        .map_err(|_| GateError::LedgerUntrusted)?;
    verify(&entries).map_err(|_| GateError::LedgerUntrusted)?;
    let want = draft_hash(text);
    if hard_blocked(&entries, run_id, &want) {
        return Err(GateError::HeldForOwner);
    }
    // After an owner release, only a pass that comes later counts (T-WF-856).
    let after = release_index(&entries, run_id, &want).map_or(0, |i| i + 1);
    let found = entries[after..].iter().any(|e| {
        let f = e.fields();
        let text_of = |k: &str| f.get(k).and_then(|v| v.as_str());
        text_of("kind") == Some("lifecycle")
            && text_of("event") == Some("validator_passed")
            && text_of("run_id") == Some(run_id)
            && text_of("receipt_hash") == Some(want.as_str())
    });
    if found {
        Ok(())
    } else {
        Err(GateError::NoReceipt)
    }
}

/// Drafts waiting for the owner to look at them. The only way in is [`Outbox::stage`].
#[derive(Debug, Default)]
pub struct Outbox {
    staged: Vec<String>,
    /// Approved version supplied by the caller.
    pub recipe_version_hash: Option<String>,
}

impl Outbox {
    pub fn staged(&self) -> &[String] {
        &self.staged
    }

    /// Stage a draft: refused unless a passing receipt exists, then writes `outbox_staged`.
    pub fn stage<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        at: &str,
        run_id: &str,
        text: &str,
    ) -> Result<(), GateError> {
        match require_receipt(ledger, run_id, text) {
            Err(GateError::HeldForOwner) => {
                record_refusal(
                    ledger,
                    scanner,
                    at,
                    "outbox",
                    run_id,
                    text,
                    self.recipe_version_hash.as_deref(),
                )?;
                return Err(GateError::HeldForOwner);
            }
            other => other?,
        }
        record(
            ledger,
            scanner,
            at,
            run_id,
            LifecycleEvent::OutboxStaged,
            None,
            text,
        )?;
        self.staged.push(text.to_string());
        Ok(())
    }
}

/// The mock chat for tests. It shows what would be sent and never touches a real chat.
#[derive(Debug, Default)]
pub struct MockChat {
    delivered: Vec<String>,
    /// Approved version supplied by the caller.
    pub recipe_version_hash: Option<String>,
}

impl MockChat {
    pub fn delivered(&self) -> &[String] {
        &self.delivered
    }

    /// Show a message in the mock chat: refused unless a passing receipt exists. A held draft is
    /// refused here too, but this form cannot write the refusal receipt; use
    /// [`MockChat::deliver_recorded`] when the ledger is writable.
    pub fn deliver<S: Store>(
        &mut self,
        ledger: &Ledger<S>,
        run_id: &str,
        text: &str,
    ) -> Result<(), GateError> {
        require_receipt(ledger, run_id, text)?;
        self.delivered.push(text.to_string());
        Ok(())
    }

    /// Like [`MockChat::deliver`], and a refusal for a held draft also writes the `blocked`
    /// operation receipt (rail `mock_chat`).
    pub fn deliver_recorded<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        at: &str,
        run_id: &str,
        text: &str,
    ) -> Result<(), GateError> {
        match require_receipt(ledger, run_id, text) {
            Err(GateError::HeldForOwner) => {
                record_refusal(
                    ledger,
                    scanner,
                    at,
                    "mock_chat",
                    run_id,
                    text,
                    self.recipe_version_hash.as_deref(),
                )?;
                return Err(GateError::HeldForOwner);
            }
            other => other?,
        }
        self.delivered.push(text.to_string());
        Ok(())
    }
}
