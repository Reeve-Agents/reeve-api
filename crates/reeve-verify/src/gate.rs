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
//! The same gate fits any text Reeve drafts: a rent reminder, an invoice, a bill, a subscription
//! notice or a marketing post. The facts and the extra checks decide what is allowed.

use crate::validator::{validate, Facts};
use reeve_receipts::{
    append_checked, sha256_hex, verify, Body, GuardError, Ledger, LifecycleBody, LifecycleEvent,
    PiiScanner, Store,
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
}

impl<'a> Gate<'a> {
    pub fn new(facts: &'a Facts) -> Gate<'a> {
        Gate {
            facts,
            rules: None,
            extra: Vec::new(),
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

/// The runtime check both exits share: a verified chain with a `validator_passed` receipt for this
/// run and this exact text.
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
    let found = entries.iter().any(|e| {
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
        require_receipt(ledger, run_id, text)?;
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
}

impl MockChat {
    pub fn delivered(&self) -> &[String] {
        &self.delivered
    }

    /// Show a message in the mock chat: refused unless a passing receipt exists.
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
}
