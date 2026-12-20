//! Verification helpers for INC-1a (W1-S1: T-VF-800, T-VF-802, T-VF-817; Wave 3: T-VF-803, T-VF-815).
//!
//! Plain code only: no model call, no network, no clock. Each check answers yes or no, so a test can
//! plant a bad input and prove it was caught.
//!
//! - [`sanitize`]: outside text is data, never an order (T-VF-800); the Auditor never sees the
//!   Builder's notes (T-VF-802).
//! - [`validator`]: the fixed draft rules (tone, claims, prices, links, AI label, length, personal
//!   data) as plain code (T-VF-816, BR-012).
//! - [`pseudonym`]: real names, phones and rooms become aliases before a model call, and a canary
//!   blocks any leak on the way out (T-VF-817, BR-014).
//! - [`auditor`]: the Auditor starts from the frozen bundle and the owner's rule text only, with no
//!   Builder state (T-VF-803).
//! - [`gate`]: no draft reaches the outbox or the mock chat without a Validator pass and a validation
//!   receipt in the ledger (T-VF-815, BR-012).
//! - [`plant`]: the Auditor plants known defects (wrong amount, missed condition, wrong recipient,
//!   doubled send, leaked secret and the rest of the TypeScript reference set) into isolated copies of
//!   a recipe and tracks them (T-VF-804).
//! - [`audit_report`]: every finished audit gives one plain verdict and one hash-chained receipt; an
//!   unsaved result never counts as a pass (T-VF-809).
//! - [`feedback`]: after a failed audit the Builder gets the failed business checks in plain words,
//!   never the planted defects or the test inputs (T-VF-812).
//! - [`repair`]: the FAILED AUDIT loop, three rounds at most, then the owner decides, and nothing goes
//!   live without the owner's approval (T-AG-810, T-AG-811).
//! - [`audit_run`]: inside the audit run, an unpinned tool and a rupiah spend over the cap or the call
//!   limit are refused and recorded (T-VF-807, BR-023, BR-028).
//! - [`regressions`]: a blocked draft is saved with its refusal reasons and replayed on every re-audit
//!   or rebuild, so a recipe change cannot let it through (T-VF-820).
//! - [`retry`]: a failed draft gets exactly one correction; a second failure holds it for the owner
//!   and nothing is sent (T-VF-818, BP-12.3.2).
//! - [`verdict_copy`]: the audit result as plain sentences for the owner, one per business risk, with no
//!   rule ids or stack traces (T-VF-810).
//! - [`ledger_bridge`]: the audit result and the owner's decision become receipts in the hash-chained
//!   ledger (T-VF-811, T-VF-814, BR-016).

pub mod audit_report;
pub mod audit_run;
pub mod auditor;
pub mod feedback;
pub mod gate;
pub mod ledger_bridge;
pub mod plant;
pub mod pseudonym;
pub mod regressions;
pub mod repair;
pub mod retry;
pub mod sanitize;
pub mod validator;
pub mod verdict_copy;

pub use audit_report::{complete, Completed, RunInfo};
pub use audit_run::{AuditRun, Call, CallError, CostGate, SpendRefusal, REFUSED_SPEND};
pub use auditor::{bundle_hash, AuditorContext, BootError};
pub use feedback::{leaks, Feedback, Leak as FeedbackLeak, Problem};
pub use gate::{draft_hash, require_receipt, Gate, GateError, MockChat, Outbox};
pub use ledger_bridge::{
    append_audit, append_decision, audit_body, audit_of, decision_body, decision_of, decisions_for,
    AuditResult, BridgeError, DecisionRecord, OwnerDecision, AUDITOR_POSITION,
};
pub use plant::{
    defects, equivalent_defects, plant, run, Class, Defect, Planted, Recipe, Tracker, Verdict,
};
pub use pseudonym::{Kind, Leak, Pseudonymizer};
pub use regressions::{
    BlockedCase, Regression, RegressionFound, RegressionSuite, Replay, SaveError, Saved, MAX_CASES,
};
pub use repair::{
    drive, AuditorPort, Builder, Config, Next, Outcome, Request, Status, Stop, TransitionError,
    MAX_ROUNDS,
};
pub use retry::{FlowOutcome, HeldDraft, HeldInbox, Reason, RetryError, RetryFlow, HELD_REASON};
pub use sanitize::{
    check_auditor_payload, strip_builder_notes, tag_untrusted, Pattern, PayloadError, Tagged,
};
pub use verdict_copy::{jargon_in, owner_lines, risk_from_raw, AuditSummary, Lang, Risk};
