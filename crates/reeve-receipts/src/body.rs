//! What a ledger entry can say. Mirrors `LedgerBody` in `packages/receipts/src/index.ts`.
//!
//! Only pseudonymised data goes in: aliases like `K03`, hashes and run ids, never a real name,
//! phone number or email. Optional fields that are `None` are left out, as TypeScript leaves out
//! `undefined`, so both sides hash the same bytes. Amounts and counts are whole numbers.
//!
//! The INC-1 lifecycle events map onto these kinds: audit verdict is `receipt`, passkey approval is
//! `approval`, mock send and failure are `operation` events, and the steps that are not rail actions
//! (schedule start or skip, validator check, outbox stage or undo) are `lifecycle` events.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Body {
    /// An audited run.
    Receipt {
        at: String,
        receipt_hash: String,
        run_id: String,
        verdict: String,
        /// Audit score, a whole number from 0 to 100. Left out when there is none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        score: Option<i64>,
        /// Who gave the verdict, a short code such as "Auditor". Left out when there is none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<String>,
        /// How many mistakes the Auditor planted for this check. Left out on older receipts and on
        /// receipts that are not an audit. Only written together with `caught`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        planted: Option<i64>,
        /// How many of the planted mistakes the Auditor found. Never more than `planted`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caught: Option<i64>,
        /// Audit suite version bound to this receipt. Left out on older receipts.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        suite_version: Option<String>,
    },
    /// A Merkle root over the receipts so far.
    Anchor(AnchorBody),
    /// An owner decision on a version, signed with a passkey. No `outcome` means approved.
    Approval {
        at: String,
        rulebook_id: String,
        receipt_hash: String,
        credential_id: String,
        /// Stable key for a held approval settlement.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        settlement_key: Option<String>,
        /// Left out when the owner approved. Always read it before treating an entry as approval.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome: Option<ApprovalOutcome>,
    },
    /// What the Operator did on a rail (or refused to do).
    Operation(OperationBody),
    /// One traced agent turn.
    Decision(DecisionBody),
    /// A step of a run that is not a rail action.
    Lifecycle(LifecycleBody),
}

/// What the owner decided when it was not a plain yes. Same names as `outcome` in TypeScript.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalOutcome {
    Declined,
    ChangeRequested,
}

/// Mirrors `LifecycleBody` in TypeScript. `reason` is a short code ("paused", "quiet_hours",
/// "duplicate"), never free text and never personal data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LifecycleBody {
    pub at: String,
    pub run_id: String,
    pub event: LifecycleEvent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt_hash: Option<String>,
}

/// Same names as the `event` union in TypeScript `LifecycleBody`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleEvent {
    ScheduleStarted,
    ScheduleSkipped,
    ValidatorPassed,
    ValidatorFailed,
    OutboxStaged,
    OutboxUndone,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnchorBody {
    pub at: String,
    pub merkle_root: String,
    pub leaves: i64,
    /// Where it was published: "local-ledger" or a chain name.
    pub anchor: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chain_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tx: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explorer: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionBody {
    pub at: String,
    pub workspace: String,
    pub run_id: String,
    pub agent: String,
    pub conversation_id: String,
    pub trace_hash: String,
    /// What was decided, in one word.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// Action class for the autonomy ladder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_class: Option<String>,
    /// Who it is about, as an alias.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationBody {
    pub at: String,
    pub operation_id: String,
    pub rail: String,
    pub event: OperationEvent,
    /// Alias of the person it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tenant: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#ref: Option<String>,
    /// For message events: how the message travels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    pub receipt_hash: String,
    /// Approved recipe version for a blocked message, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe_version_hash: Option<String>,
}

/// Same names as the `event` union in TypeScript `OperationBody`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationEvent {
    InvoiceCreated,
    PaymentReceived,
    MessageLogged,
    /// Stored BEFORE a message or invoice goes to a sender (write-ahead).
    SendStarted,
    MessageSent,
    /// The owner sends from their own app; Reeve only made the link.
    MessagePrepared,
    /// The owner says they sent it. Reeve cannot see that app: this is the owner's word.
    MessageSentByOwner,
    ReplyReceived,
    ReplyActioned,
    ExceptionRaised,
    RefundIssued,
    CreditKept,
    Blocked,
    RulesUpgraded,
}
