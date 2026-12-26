//! Verification helpers for INC-1a (W1-S1: T-VF-800, T-VF-802, T-VF-817; Wave 3: T-VF-803, T-VF-815;
//! Wave 5: T-AG-809, T-WF-809, T-WF-810; Wave 6: T-WF-808).
//! Wave 5: T-AG-809, T-WF-809, T-WF-810; Wave 6: T-PL-800, T-PL-801; INC-2: T-PL-901).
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
//!   receipt in the ledger (T-VF-815, BR-012). A draft that failed twice or was held is hard-blocked at
//!   every exit and in the check itself, and each refusal leaves a `blocked` receipt (T-VF-819). The
//!   owner can lift the block for one run and one exact text with a written reason; the draft must
//!   pass the Validator again (T-WF-856).
//! - [`plant`]: the Auditor plants known defects (wrong amount, missed condition, wrong recipient,
//!   doubled send, leaked secret and the rest of the TypeScript reference set) into isolated copies of
//!   a recipe and tracks them (T-VF-804).
//! - [`audit_report`]: every finished audit gives one plain verdict and one hash-chained receipt; an
//!   unsaved result never counts as a pass (T-VF-809).
//! - [`feedback`]: after a failed audit the Builder gets the failed business checks in plain words,
//!   never the planted defects or the test inputs (T-VF-812).
//! - [`repair`]: the FAILED AUDIT loop, three rounds at most, then the owner decides, and nothing goes
//!   live without the owner's approval (T-AG-810, T-AG-811).
//! - [`score`]: every planted copy gets a caught or missed verdict from the version's checks, and one
//!   missed copy fails the audit (T-VF-806, T-VF-805).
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
//! - [`bundle`]: one version as four parts in a fixed order (recipe, code, tests, pinned tool
//!   manifest), checked for completeness before the Auditor starts (T-AG-809).
//! - [`freeze`]: freeze a version under its canonical SHA-256; an edit after freezing fails and needs
//!   a new draft (T-WF-809).
//! - [`attachments`]: test and simulation pass/fail summaries and a timestamp are attached to the
//!   candidate before it freezes; missing or failing ones refuse the freeze (T-WF-808).
//! - [`intake`]: the Auditor recomputes the hash on arrival and aborts with a mismatch receipt
//!   (T-WF-810).
//! - [`sandbox`]: strip what the plan does not declare, then run the candidate in a deny-by-default
//!   box that records every block (T-PL-800).
//! - [`isolation`]: candidate work runs only with the files, hosts and environment keys it declared;
//!   anything else is refused and recorded, and with no working enforcer nothing runs (T-PL-901).
//! - [`test_run`]: run the candidate on ten synthetic records (K01 to K10) with a mock connector and
//!   no real call (T-PL-801).

pub mod amount_words;
pub mod amounts_in_text;
pub mod attachments;
pub mod audit_report;
pub mod audit_run;
pub mod auditor;
pub mod block_review;
pub mod bundle;
pub mod external_text;
pub mod feedback;
pub mod figures;
pub mod freeze;
pub mod gate;
pub mod intake;
pub mod isolation;
#[cfg(feature = "wasi-enforcer")]
pub mod isolation_wasi;
pub mod ledger_bridge;
pub mod plant;
pub mod pseudonym;
pub mod regressions;
pub mod repair;
pub mod retry;
pub mod sandbox;
pub mod sanitize;
pub mod score;
pub mod test_run;
pub mod validator;
pub mod verdict_copy;
pub mod version_audit;

pub use attachments::{AttachmentError, Attachments, SimulationSummary, TestSummary, MAX_NOTE};
pub use audit_report::{complete, Completed, RunInfo};
pub use audit_run::{AuditRun, Call, CallError, CostGate, SpendRefusal, REFUSED_SPEND};
pub use auditor::{bundle_hash, AuditorContext, BootError};
pub use bundle::{Bundle, BundleError, Section, TestEntry, FORMAT, SECTIONS};
pub use external_text::{
    prepare_external_payload, prepare_external_payload_recorded, verify_outbound_payload,
    DetectedField, ExternalPseudonymiser, ExternalRequest, FieldKind, HoldReason, OutboundPayload,
    PseudonymiserError, TextPseudonymiser, EGRESS_RAIL,
};
pub use feedback::{leaks, Feedback, Leak as FeedbackLeak, Problem};
pub use freeze::{Draft, FreezeError, Frozen, VersionStore};
pub use gate::{
    draft_hash, is_blocked, reason_code, record_owner_release, require_receipt, Gate, GateError,
    MockChat, Outbox, ReleaseError, RELEASE_RAIL, RELEASE_REF_PREFIX,
};
pub use intake::{receive, IntakeError, Received, REFUSED_BUNDLE_MISMATCH};
pub use isolation::{
    Capabilities, Enforcer, GrantError, Isolation, Operation, StartError, ISOLATION_LOST,
    ISOLATION_UNAVAILABLE,
};
pub use ledger_bridge::{
    append_audit, append_decision, audit_body, audit_counts_of, audit_of, audit_suite_of,
    decision_body, decision_of, decisions_for, AuditResult, BridgeError, DecisionRecord,
    OwnerDecision, AUDITOR_POSITION,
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
pub use retry::{
    FlowOutcome, HeldDraft, HeldInbox, Reason, RetryError, RetryFlow, TryRetryError, HELD_REASON,
};
pub use sandbox::{
    strip, BlockKind, Declared, DenySandbox, Fault, Profile, Registry, Removed, Requested, Sandbox,
    ToolPort, SANDBOX_CLOSED, SANDBOX_POSITION, SANDBOX_STARTED,
};
pub use sanitize::{
    check_auditor_payload, strip_builder_notes, tag_untrusted, Pattern, PayloadError, Tagged,
};
pub use score::{
    judge, score, Check, CheckSet, Checks, CopyResult, FailReason, Judgement, Score,
    MIN_MUTATION_SCORE,
};
pub use test_run::{
    is_synthetic_id, run_candidate, synthetic_records, Candidate, Job, MockConnector, RecordResult,
    RunError, Synthetic, TestRun, SYNTHETIC_IDS,
};
pub use verdict_copy::{jargon_in, owner_lines, risk_from_raw, AuditSummary, Lang, Risk};
pub use version_audit::{
    audit_stored_version, audit_version, verify_activation, verify_bundle_audit,
    verify_owner_approval, verify_stored_version_audit, verify_version_audit, workflow_hash,
    AuditOutcome, BoundAudit, VersionAuditError,
};
