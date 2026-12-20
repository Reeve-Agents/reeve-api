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
//! - [`retry`]: a failed draft gets exactly one correction; a second failure holds it for the owner
//!   and nothing is sent (T-VF-818, BP-12.3.2).
//! - [`ledger_bridge`]: the audit result and the owner's decision become receipts in the hash-chained
//!   ledger (T-VF-811, T-VF-814, BR-016).

pub mod auditor;
pub mod gate;
pub mod ledger_bridge;
pub mod pseudonym;
pub mod retry;
pub mod sanitize;
pub mod validator;

pub use auditor::{bundle_hash, AuditorContext, BootError};
pub use gate::{draft_hash, require_receipt, Gate, GateError, MockChat, Outbox};
pub use ledger_bridge::{
    append_audit, append_decision, audit_body, audit_of, decision_body, decision_of, decisions_for,
    AuditResult, BridgeError, DecisionRecord, OwnerDecision, AUDITOR_POSITION,
};
pub use pseudonym::{Kind, Leak, Pseudonymizer};
pub use retry::{FlowOutcome, HeldDraft, HeldInbox, Reason, RetryError, RetryFlow, HELD_REASON};
pub use sanitize::{
    check_auditor_payload, strip_builder_notes, tag_untrusted, Pattern, PayloadError, Tagged,
};
