//! T-VF-818: one correction, then the owner (BP-12.3.2, F-VF-02, F-CT-07, SEQ-VF-02).
//!
//! A draft that breaks a rule is not thrown away at once and not sent. [`RetryFlow::run`] does this:
//!
//! 1. Check the first draft with the gate ([`crate::gate::Gate::check`]). If it passes, done.
//! 2. If it fails, give the exact reasons to one correction step and check the corrected draft from
//!    scratch. The correction step is an `FnOnce`, so the type itself allows it to run at most once.
//! 3. If the second draft also fails, the message is held for the owner ("This message needs your
//!    look") in a [`HeldInbox`], with the exact problems, and a held receipt is written. A held
//!    message never goes out: its receipt says `validator_failed`, so [`crate::gate::Outbox::stage`]
//!    and [`crate::gate::MockChat::deliver`] refuse it, and the same run cannot be tried again.
//!
//! The held receipt is a `validator_failed` entry with the reason `held_for_owner` and the SHA-256
//! of the second draft. It needs no new receipt kind, so the TypeScript schema stays in step.
//! Nothing here calls a model, the network or a clock; the caller passes the time.

use crate::gate::{draft_hash, record, Gate, GateError};
use crate::validator::validate;
use reeve_receipts::{Ledger, LifecycleEvent, PiiScanner, Store};
use std::fmt;

/// The reason code on the held receipt.
pub const HELD_REASON: &str = "held_for_owner";

/// What the owner reads when a message is held.
pub const OWNER_HOLD_MESSAGE: &str = "This message needs your look.";

/// One thing wrong with a draft, for the correction step and for the owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason {
    /// The rule id, for example `R09`.
    pub code: String,
    /// What is wrong, in plain words. Pack checks that give only a code repeat the code here.
    pub message: String,
}

/// A message waiting for the owner. It is never sent unless the owner says so later, which is a
/// separate step with its own passkey rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldDraft {
    pub run_id: String,
    /// The second draft, the one that failed last.
    pub text: String,
    /// SHA-256 of `text`, the same hash the receipts carry.
    pub hash: String,
    /// What is wrong with the second draft.
    pub reasons: Vec<Reason>,
}

/// Messages held for the owner. The only way in is [`RetryFlow::run`].
#[derive(Debug, Default)]
pub struct HeldInbox {
    held: Vec<HeldDraft>,
}

impl HeldInbox {
    pub fn held(&self) -> &[HeldDraft] {
        &self.held
    }

    pub fn is_held(&self, run_id: &str) -> bool {
        self.held.iter().any(|h| h.run_id == run_id)
    }
}

/// How one run of the flow ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlowOutcome {
    /// A draft passed. `attempts` is 1 when the first draft passed and 2 after the one correction.
    /// The caller stages `text` with [`crate::gate::Outbox::stage`].
    Passed { text: String, attempts: u8 },
    /// Both drafts failed. The message sits in the [`HeldInbox`] and a held receipt was written.
    Held(HeldDraft),
}

/// Why the flow could not run.
#[derive(Debug)]
pub enum RetryError {
    /// This run is already held for the owner. Nobody can run it again.
    AlreadyHeld,
    /// The ledger or the privacy gate refused a receipt. Nothing was staged or sent.
    Gate(GateError),
}

impl fmt::Display for RetryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RetryError::AlreadyHeld => write!(f, "this message is already held for the owner"),
            RetryError::Gate(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for RetryError {}

impl RetryError {
    /// The words for the owner.
    pub fn owner_message(&self) -> &'static str {
        match self {
            RetryError::AlreadyHeld => OWNER_HOLD_MESSAGE,
            RetryError::Gate(e) => e.owner_message(),
        }
    }
}

/// Why a [`RetryFlow::try_run`] call stopped before producing a flow outcome.
#[derive(Debug)]
pub enum TryRetryError<E> {
    Retry(RetryError),
    Aborted(E),
}

/// The retry-then-hold flow around a [`Gate`].
pub struct RetryFlow<'a> {
    pub gate: &'a Gate<'a>,
}

impl<'a> RetryFlow<'a> {
    pub fn new(gate: &'a Gate<'a>) -> RetryFlow<'a> {
        RetryFlow { gate }
    }

    /// Check `first`. On a failure, call `correct` once with the reasons and check what it returns.
    /// On a second failure, hold the message for the owner.
    #[allow(clippy::too_many_arguments)]
    pub fn run<S: Store>(
        &self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        inbox: &mut HeldInbox,
        at: &str,
        run_id: &str,
        first: &str,
        correct: impl FnOnce(&[Reason]) -> String,
    ) -> Result<FlowOutcome, RetryError> {
        match self.try_run(ledger, scanner, inbox, at, run_id, first, |_, reasons| {
            Ok::<_, std::convert::Infallible>(correct(reasons))
        }) {
            Ok(outcome) => Ok(outcome),
            Err(TryRetryError::Retry(e)) => Err(e),
            Err(TryRetryError::Aborted(never)) => match never {},
        }
    }

    /// Like [`RetryFlow::run`], except `correct` receives `&mut Ledger<S>` and may abort before a
    /// second draft is produced (for example when a spend gate holds the call). Aborting leaves
    /// `inbox` untouched and writes no `held_for_owner` receipt.
    #[allow(clippy::too_many_arguments)]
    pub fn try_run<S: Store, E>(
        &self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        inbox: &mut HeldInbox,
        at: &str,
        run_id: &str,
        first: &str,
        correct: impl FnOnce(&mut Ledger<S>, &[Reason]) -> Result<String, E>,
    ) -> Result<FlowOutcome, TryRetryError<E>> {
        if inbox.is_held(run_id) {
            return Err(TryRetryError::Retry(RetryError::AlreadyHeld));
        }
        let codes = match self.gate.check(ledger, scanner, at, run_id, first) {
            Ok(()) => {
                return Ok(FlowOutcome::Passed {
                    text: first.to_string(),
                    attempts: 1,
                })
            }
            Err(GateError::Failed(codes)) => codes,
            Err(e) => return Err(TryRetryError::Retry(RetryError::Gate(e))),
        };
        let reasons = self.reasons(&codes, first);
        let second = correct(ledger, &reasons).map_err(TryRetryError::Aborted)?;
        let codes = match self.gate.check(ledger, scanner, at, run_id, &second) {
            Ok(()) => {
                return Ok(FlowOutcome::Passed {
                    text: second,
                    attempts: 2,
                })
            }
            Err(GateError::Failed(codes)) => codes,
            Err(e) => return Err(TryRetryError::Retry(RetryError::Gate(e))),
        };
        let held = HeldDraft {
            run_id: run_id.to_string(),
            hash: draft_hash(&second),
            reasons: self.reasons(&codes, &second),
            text: second,
        };
        record(
            ledger,
            scanner,
            at,
            run_id,
            LifecycleEvent::ValidatorFailed,
            Some(HELD_REASON.to_string()),
            &held.text,
        )
        .map_err(|e| TryRetryError::Retry(RetryError::Gate(e)))?;
        inbox.held.push(held.clone());
        Ok(FlowOutcome::Held(held))
    }

    /// Pair each failing code with its plain message when the fixed rules know it.
    fn reasons(&self, codes: &[String], text: &str) -> Vec<Reason> {
        let hits = validate(text, self.gate.facts, self.gate.rules);
        codes
            .iter()
            .map(|c| Reason {
                code: c.clone(),
                message: hits
                    .iter()
                    .find(|h| h.rule == c)
                    .map_or_else(|| c.clone(), |h| h.message.clone()),
            })
            .collect()
    }
}
