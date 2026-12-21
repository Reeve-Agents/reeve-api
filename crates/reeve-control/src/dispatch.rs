//! T-CN-850: send each due reminder once, through a very small connector trait.
//!
//! When the 10-minute window closes and nobody undid the message, the outbox hands it to a
//! [`Connector`] together with its idempotency key. The steps for one due item:
//!
//! 0. Global pause (T-CT-900, [`crate::global_pause`]): before every item the gate is checked. A
//!    pause, or a pause state that cannot be read, holds the item as it is. Nothing is sent.
//! 1. Check the item: its key is exactly what its declared fields give, and its text is still the
//!    text that passed the check. A bad item is held and nothing is sent.
//! 2. Store the `send_started` receipt first (write-ahead, [`write_ahead_checked`]). If the
//!    receipt cannot be stored, the connector is never called.
//! 3. Call the connector **once**, in the same step that stored the receipt.
//! 4. Mark the item `Sending`, so it never shows as due again.
//! 5. Store what the connector answered (T-WF-854, see [`crate::send_record`]): `message_sent`,
//!    or `exception_raised` for a refused send (`Failed`, may be tried again, at most
//!    [`MAX_ATTEMPTS`]) or a send with no answer (`Unknown`: 0 automatic resends, 1 owner card).
//!
//! Before any send the ledger must agree: the message is staged and no send is under way or
//! finished. A restarted program that is handed the same item again cannot send it twice.
//!
//! **No network lives here.** The trait is the only door out, and [`MockConnector`] keeps its
//! calls in memory. [`audit_calls`] is the Auditor check: it catches a call without a key, a call
//! nobody expected, a message that changed on the way, a second call for one key and a due item
//! that was never sent. The same trait fits a rent reminder, an invoice, a bill or a post.
//! Library only: no clock of its own (time comes in as Unix seconds), no model calls.

use crate::global_pause::{check_call_start, PauseBlock};
use crate::limits::Level;
use crate::outbox::{
    class_name, undo_run_id, IdempotencyKey, ItemStatus, Origin, Outbox, OutboxItem,
};
pub use crate::send_record::MAX_ATTEMPTS;
use crate::send_record::{operation, record_outcome, send_trail, SendState, UnknownCard};
use crate::workflow_scope::{MessagePlan, ScopeBook, ScopeRefusal};
use reeve_receipts::{write_ahead_checked, GuardError, Ledger, OperationEvent, PiiScanner, Store};
use reeve_verify::{draft_hash, verify_version_audit, Lang, VersionAuditError};
use std::collections::{BTreeMap, VecDeque};
use std::fmt;

/// The channel name written on the send receipt for the mock connector.
pub const MOCK_CHANNEL: &str = "mock";

/// What the connector gets for one send. Everything is borrowed from the outbox item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outgoing<'a> {
    /// The idempotency key. A real sender uses it so a retry cannot send twice.
    pub idempotency_key: &'a str,
    /// Who it is for, as an alias (the connector looks up the real contact).
    pub tenant_alias: &'a str,
    /// The kind of action, for example `outbound_message`.
    pub action_class: &'a str,
    /// The exact text that passed the check.
    pub text: &'a str,
}

/// Why a send did not go through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendFailure {
    /// The sender said no before anything left. Safe to try again later.
    NotDelivered(String),
    /// No answer came back after the send started. It may or may not have gone out.
    Unknown,
}

/// The only way out of the outbox. Two methods, no more.
pub trait Connector {
    /// How the message travels, written on the receipt (for example `mock`).
    fn channel(&self) -> &str;
    /// Send one message. Called at most once per item in one sweep.
    fn send(&mut self, msg: &Outgoing<'_>) -> Result<(), SendFailure>;
}

/// What the connector answered for one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Accepted,
    NotDelivered(String),
    Unknown,
}

/// Why an item was held back and not sent.
#[derive(Debug)]
pub enum Held {
    /// The key is not what the declared fields give (a time, random bytes, a typo).
    KeyNotDeclared,
    /// The text changed after it passed the check.
    TextChanged,
    /// The staged receipt is not in the ledger, so the run cannot be tied to the send.
    LedgerUntrusted,
    /// The send receipt could not be stored. Nothing was sent.
    Receipt(GuardError),
    /// The ledger says a send is under way, finished or unsure for this message. Not sent again.
    AlreadyStarted,
    /// A refused message was already tried [`MAX_ATTEMPTS`] times. The owner decides next.
    TooManyTries,
    /// Global pause is on (T-CT-900). The message stays staged and goes out once after restart.
    Paused,
    /// The pause state cannot be read, so nothing starts (fail closed, T-CT-900).
    PauseUnreadable,
    /// No passing audit receipt exists for this workflow version and current suite.
    Unaudited,
    /// The message goes beyond the approved workflow (T-CT-014, BR-031). Nothing was sent. The
    /// refusal holds the receipt state and the owner's decision card.
    OutsideWorkflow(Box<ScopeRefusal>),
}

impl Held {
    /// Plain words for the owner, in English or Indonesian.
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        let en = lang == Lang::English;
        match self {
            Held::Unaudited => {
                if en {
                    "This version has not passed the required check yet, so nothing was sent."
                } else {
                    "Versi ini belum lolos pemeriksaan yang diperlukan, jadi tidak ada yang dikirim."
                }
            }
            Held::OutsideWorkflow(refusal) => refusal.owner_message(lang),
            Held::Paused => {
                if en {
                    "Automations are paused, so nothing was sent."
                } else {
                    "Otomatisasi sedang dijeda, jadi tidak ada yang dikirim."
                }
            }
            Held::PauseUnreadable | Held::LedgerUntrusted | Held::Receipt(_) => {
                if en {
                    "Reeve could not verify the saved record, so nothing was sent."
                } else {
                    "Reeve tidak bisa memverifikasi catatan tersimpan, jadi tidak ada yang dikirim."
                }
            }
            Held::KeyNotDeclared
            | Held::TextChanged
            | Held::AlreadyStarted
            | Held::TooManyTries => {
                if en {
                    "This message stays on hold and nothing was sent."
                } else {
                    "Pesan ini tetap ditahan dan tidak ada yang dikirim."
                }
            }
        }
    }
}

/// One item that was sent to the connector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dispatched {
    pub key: IdempotencyKey,
    pub outcome: Outcome,
}

/// What one sweep did.
#[derive(Debug, Default)]
pub struct DispatchReport {
    /// Items handed to the connector, one call each.
    pub dispatched: Vec<Dispatched>,
    /// Items not sent, with the reason.
    pub held: Vec<(IdempotencyKey, Held)>,
    /// One owner card for each send with no answer. Nothing is sent again for these.
    pub cards: Vec<UnknownCard>,
    /// Sends that were answered but whose outcome receipt could not be stored. They stay
    /// `Sending`, are never sent again, and become `Unknown` at the next restart.
    pub unrecorded: Vec<IdempotencyKey>,
}

/// The sweep could not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchError {
    /// No trusted clock, so nothing is sent.
    ClockUnavailable,
}

impl DispatchError {
    /// Plain words for the owner.
    pub fn owner_message(self) -> &'static str {
        "Reeve cannot tell the time right now, so nothing was sent."
    }
}

impl fmt::Display for DispatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.owner_message())
    }
}

impl std::error::Error for DispatchError {}

/// Check one item before it goes out: key from declared fields, text unchanged.
pub fn check_item(item: &OutboxItem) -> Result<(), Held> {
    if !item.key_is_declared() {
        return Err(Held::KeyNotDeclared);
    }
    if draft_hash(&item.text) != item.text_hash {
        return Err(Held::TextChanged);
    }
    Ok(())
}

/// Send every item whose window has closed, once. `now` is Unix seconds; `None` means no clock.
/// Refuses any version without a passing audit receipt for `expected_suite_version`.
///
/// This sweep has no workflow-scope gate. Production code calls [`dispatch_due_in_scope`], which
/// refuses any message outside the approved workflow (T-CT-014, BR-031).
pub fn dispatch_due<S: Store, C: Connector>(
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    expected_suite_version: &str,
    connector: &mut C,
) -> Result<DispatchReport, DispatchError> {
    sweep(
        outbox,
        ledger,
        scanner,
        now,
        expected_suite_version,
        connector,
        None,
    )
}

/// The same sweep, with the workflow-scope gate on (T-CT-014, BR-031). Right after the global
/// pause check, each message must match the approved workflow and passing audit: its version,
/// suite version, step, channel, recipient and limits. A message that does not is held with
/// [`Held::OutsideWorkflow`], one receipt is stored, and the owner gets one decision card. The
/// pause still wins.
pub fn dispatch_due_in_scope<S: Store, C: Connector>(
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    expected_suite_version: &str,
    connector: &mut C,
    book: &mut ScopeBook,
) -> Result<DispatchReport, DispatchError> {
    sweep(
        outbox,
        ledger,
        scanner,
        now,
        expected_suite_version,
        connector,
        Some(book),
    )
}

fn sweep<S: Store, C: Connector>(
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    expected_suite_version: &str,
    connector: &mut C,
    mut book: Option<&mut ScopeBook>,
) -> Result<DispatchReport, DispatchError> {
    let now = now.ok_or(DispatchError::ClockUnavailable)?;
    // Fixed at the start: a message refused in this sweep is not tried again in this sweep.
    let mut todo: Vec<OutboxItem> = outbox.due(now).into_iter().cloned().collect();
    todo.extend(outbox.failed().into_iter().cloned());
    let mut report = DispatchReport::default();
    // Messages per workflow that passed the scope gate in this sweep.
    let mut passed: BTreeMap<String, u32> = BTreeMap::new();
    for item in todo {
        // T-CT-900: checked before every item, so a pause pressed mid-sweep stops the rest.
        if let Err(block) = check_call_start(ledger) {
            let why = match block {
                PauseBlock::Paused => Held::Paused,
                PauseBlock::Unreadable => Held::PauseUnreadable,
            };
            report.held.push((item.key.clone(), why));
            continue;
        }
        if let Some(book) = book.as_deref_mut() {
            let channel = connector.channel().to_string();
            let level = match &item.origin {
                Origin::Auto(level) => *level,
                Origin::OwnerApproved(_) => Level::Ask,
            };
            let sent_so_far = passed.get(&item.parts.workflow_id).copied().unwrap_or(0);
            let plan = MessagePlan {
                workflow_id: &item.parts.workflow_id,
                version_hash: &item.parts.version_hash,
                step: class_name(item.parts.action_class),
                channel: &channel,
                recipient: &item.parts.tenant_alias,
                sent_so_far,
                level,
            };
            if let Err(refusal) =
                book.check_message(ledger, scanner, now, expected_suite_version, &plan)
            {
                report
                    .held
                    .push((item.key.clone(), Held::OutsideWorkflow(refusal)));
                continue;
            }
            passed.insert(item.parts.workflow_id.clone(), sent_so_far + 1);
        } else {
            let Ok(entries) = ledger.store().entries() else {
                report.held.push((item.key.clone(), Held::LedgerUntrusted));
                continue;
            };
            if let Err(err) =
                verify_version_audit(&entries, &item.parts.version_hash, expected_suite_version)
            {
                let why = match err {
                    VersionAuditError::BrokenLedger => Held::LedgerUntrusted,
                    _ => Held::Unaudited,
                };
                report.held.push((item.key.clone(), why));
                continue;
            }
        }
        if let Err(why) = check_item(&item) {
            report.held.push((item.key.clone(), why));
            continue;
        }
        if undo_run_id(ledger, &item.key).is_none() {
            report.held.push((item.key.clone(), Held::LedgerUntrusted));
            continue;
        }
        let Some(trail) = send_trail(ledger, &item.key) else {
            report.held.push((item.key.clone(), Held::LedgerUntrusted));
            continue;
        };
        let fresh = trail.state == SendState::NotStarted && item.status == ItemStatus::Staged;
        let retry = trail.state == SendState::Failed && item.status == ItemStatus::Failed;
        if !(fresh || retry) {
            report.held.push((item.key.clone(), Held::AlreadyStarted));
            continue;
        }
        if trail.attempts >= item.max_attempts() {
            report.held.push((item.key.clone(), Held::TooManyTries));
            continue;
        }
        let channel = connector.channel().to_string();
        let body = operation(&item, now, OperationEvent::SendStarted, None, &channel);
        let msg = Outgoing {
            idempotency_key: item.key.as_str(),
            tenant_alias: &item.parts.tenant_alias,
            action_class: class_name(item.parts.action_class),
            text: &item.text,
        };
        // The receipt is stored first; the connector runs only after that, once.
        match write_ahead_checked(ledger, scanner, &body, |_| connector.send(&msg)) {
            Ok(answer) => {
                outbox.mark(&item.key, ItemStatus::Sending);
                let (outcome, status) = match answer {
                    Ok(()) => (Outcome::Accepted, ItemStatus::Sent),
                    Err(SendFailure::NotDelivered(why)) => {
                        (Outcome::NotDelivered(why), ItemStatus::Failed)
                    }
                    Err(SendFailure::Unknown) => (Outcome::Unknown, ItemStatus::Unknown),
                };
                match record_outcome(ledger, scanner, now, &item, &channel, status) {
                    Ok(()) => {
                        outbox.mark(&item.key, status);
                        if status == ItemStatus::Unknown {
                            report.cards.push(UnknownCard::for_item(&item));
                        }
                    }
                    Err(_) => report.unrecorded.push(item.key.clone()),
                }
                report.dispatched.push(Dispatched {
                    key: item.key.clone(),
                    outcome,
                });
            }
            Err(e) => report.held.push((item.key.clone(), Held::Receipt(e))),
        }
    }
    Ok(report)
}

/// How the mock answers the next call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Behavior {
    Accept,
    NotDelivered(String),
    Unknown,
}

/// One call the mock saw. Owned copies, so tests can look at them after the sweep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedCall {
    pub idempotency_key: String,
    pub tenant_alias: String,
    pub action_class: String,
    pub text: String,
}

/// A connector that sends nothing and keeps its calls in memory. 0 sockets by construction.
#[derive(Debug, Default)]
pub struct MockConnector {
    calls: Vec<RecordedCall>,
    script: VecDeque<Behavior>,
}

impl MockConnector {
    pub fn new() -> MockConnector {
        MockConnector::default()
    }

    /// Queue the answer for the next call. With an empty queue the mock accepts.
    pub fn then(mut self, b: Behavior) -> MockConnector {
        self.script.push_back(b);
        self
    }

    /// Every call so far, in order.
    pub fn calls(&self) -> &[RecordedCall] {
        &self.calls
    }

    /// How many times this key was sent.
    pub fn calls_for(&self, key: &str) -> usize {
        self.calls
            .iter()
            .filter(|c| c.idempotency_key == key)
            .count()
    }
}

impl Connector for MockConnector {
    fn channel(&self) -> &str {
        MOCK_CHANNEL
    }

    fn send(&mut self, msg: &Outgoing<'_>) -> Result<(), SendFailure> {
        self.calls.push(RecordedCall {
            idempotency_key: msg.idempotency_key.into(),
            tenant_alias: msg.tenant_alias.into(),
            action_class: msg.action_class.into(),
            text: msg.text.into(),
        });
        match self.script.pop_front().unwrap_or(Behavior::Accept) {
            Behavior::Accept => Ok(()),
            Behavior::NotDelivered(why) => Err(SendFailure::NotDelivered(why)),
            Behavior::Unknown => Err(SendFailure::Unknown),
        }
    }
}

/// A problem the Auditor found in the calls a connector saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallProblem {
    /// A call carried no idempotency key.
    MissingKey { tenant_alias: String },
    /// A call whose key matches no due item (a tool call nobody expected).
    UnexpectedCall { key: String },
    /// The same key was sent more than once.
    SentMoreThanOnce { key: String, calls: usize },
    /// The message, the recipient or the action class changed on the way out.
    ChangedOnTheWay { key: String },
    /// A due item that was never sent and was not held.
    NeverSent { key: String },
}

/// Compare the calls with the items that were due. `expected` is taken before the sweep. Items in
/// `held` are allowed to have no call. Empty result means clean: 1 call per due item, exact.
pub fn audit_calls(
    expected: &[OutboxItem],
    held: &[IdempotencyKey],
    calls: &[RecordedCall],
) -> Vec<CallProblem> {
    let mut problems = Vec::new();
    for c in calls {
        if c.idempotency_key.is_empty() {
            problems.push(CallProblem::MissingKey {
                tenant_alias: c.tenant_alias.clone(),
            });
            continue;
        }
        match expected
            .iter()
            .find(|i| i.key.as_str() == c.idempotency_key)
        {
            None => problems.push(CallProblem::UnexpectedCall {
                key: c.idempotency_key.clone(),
            }),
            Some(item) => {
                if item.text != c.text
                    || item.parts.tenant_alias != c.tenant_alias
                    || class_name(item.parts.action_class) != c.action_class
                {
                    problems.push(CallProblem::ChangedOnTheWay {
                        key: c.idempotency_key.clone(),
                    });
                }
            }
        }
    }
    for item in expected {
        let n = calls
            .iter()
            .filter(|c| c.idempotency_key == item.key.as_str())
            .count();
        if n > 1 {
            problems.push(CallProblem::SentMoreThanOnce {
                key: item.key.0.clone(),
                calls: n,
            });
        }
        if n == 0 && !held.contains(&item.key) {
            problems.push(CallProblem::NeverSent {
                key: item.key.0.clone(),
            });
        }
    }
    problems
}
