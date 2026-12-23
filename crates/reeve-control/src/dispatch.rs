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
//! **Scope first.** Each item gets a [`crate::workflow_scope::ScopeProof`] from the approved scope
//! (BR-031) before the connector is called, and real connectors send only through
//! [`Connector::send_scoped`] with that proof. A direct `send` on them is refused (`scope_required`).
//!
//! **No network lives here.** The trait is the only door out, and [`MockConnector`] keeps its
//! calls in memory. [`audit_calls`] is the Auditor check: it catches a call without a key, a call
//! nobody expected, a message that changed on the way, a second call for one key and a due item
//! that was never sent. The same trait fits a rent reminder, an invoice, a bill or a post.
//! Library only: no clock of its own (time comes in as Unix seconds), no model calls.

use crate::connector_consent::{check_connector_call, ConnectorBlock};
use crate::connector_health::{check_ledger_health, HealthBlock};
use crate::contact_stop::{end_message, may_contact, stopped_after, unsure_since};
use crate::global_pause::{check_call_start, PauseBlock};
use crate::limits::Level;
use crate::outbox::{
    class_name, undo_run_id, IdempotencyKey, ItemStatus, Origin, Outbox, OutboxItem,
};
use crate::self_check::{check_workflow_call, SelfCheckBlock};
pub use crate::send_record::MAX_ATTEMPTS;
use crate::send_record::{operation, record_outcome, send_trail, SendState, UnknownCard};
use crate::workflow_scope::{messages_in_run, MessagePlan, ScopeBook, ScopeProof, ScopeRefusal};
use reeve_receipts::{write_ahead_checked, GuardError, Ledger, OperationEvent, PiiScanner, Store};
use reeve_verify::{draft_hash, Lang};
use std::collections::VecDeque;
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

/// The only way out of the outbox.
///
/// **A connector that reaches a real service sends only in [`Connector::send_scoped`].** That
/// method needs a [`ScopeProof`], and a proof only comes from [`ScopeBook::prove_message`], which
/// [`dispatch_due_in_scope`] calls right before each send. So nothing can start a send without an
/// approved scope that covers that very message (BR-031). Such a connector leaves
/// [`Connector::send`] as a refusal: a direct call there sends nothing and touches no transport.
/// A mock that only records calls may keep its work in `send`; the default `send_scoped` then
/// forwards to it.
pub trait Connector {
    /// How the message travels, written on the receipt (for example `mock`).
    fn channel(&self) -> &str;
    /// Send one message with no scope proof. Real connectors refuse here (`scope_required`) and
    /// never touch their transport. Mocks that reach nothing may record the call.
    fn send(&mut self, msg: &Outgoing<'_>) -> Result<(), SendFailure>;
    /// Whether messages to this alias travel through this connector. A sweep leaves the others
    /// alone: they belong to another connector. By default there is only one.
    fn takes(&self, _alias: &str) -> bool {
        true
    }
    /// Other aliases on file with the same phone number or address as `alias`. A STOP that any of
    /// them holds covers this message too.
    fn same_person(&self, _alias: &str) -> Vec<String> {
        Vec::new()
    }
    /// Send one message that an approved scope covers. Called at most once per item in one sweep,
    /// only by the scoped dispatch. The default forwards to [`Connector::send`], which is right
    /// for a mock; a connector with a real transport overrides this and refuses in `send`.
    fn send_scoped(&mut self, msg: &Outgoing<'_>, _proof: &ScopeProof) -> Result<(), SendFailure> {
        self.send(msg)
    }
}

/// The answer a connector with a real transport gives to a direct [`Connector::send`] call.
pub const SCOPE_REQUIRED: &str = "scope_required";
/// The answer when the proof does not cover this message.
pub const SCOPE_MISMATCH: &str = "scope_mismatch";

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
    /// The automation failed its scheduled self-check and no passing check has followed
    /// (T-DP-922). The message stays staged and goes out once a check passes.
    SelfCheckFailed,
    /// The self-check state cannot be read, so nothing starts (fail closed, T-DP-922).
    SelfCheckUnreadable,
    /// The connector was revoked or disconnected (T-CN-921). Nothing was sent.
    ConnectorRevoked,
    /// The connector was blocked as suspect (T-CN-921). Nothing was sent.
    ConnectorSuspectBlocked,
    /// The connector consent state cannot be verified, so nothing starts (fail closed, T-CN-921).
    ConnectorUnreadable,
    /// The connector health is unknown or unverified (T-CN-924). Nothing was sent.
    ConnectorHealthUnknown,
    /// The connector sign-in expired (T-CN-924). Nothing was sent.
    ConnectorExpired,
    /// The connector failed its health check (T-CN-924). Nothing was sent.
    ConnectorUnhealthy,
    /// The connector hit its per-minute rate limit (T-CN-924). Remaining sends wait.
    ConnectorRateLimited,
    /// What the message says is over: it waited past its day (T-PL-955). It is not sent.
    DatePassed,
    /// The customer said STOP, or said it after this message was written (F-CN-02). It is not sent.
    ContactStopped,
    /// The customer wrote words that may mean stop, and the owner has not answered (KEP-26).
    ContactUnsure,
    /// The record of who said STOP cannot be read, so nothing goes out (fail closed, F-CN-02).
    ContactUnreadable,
    /// A quote that was not looked at again just before this sweep (T-DP-947). It stays queued
    /// until [`crate::quote_send::QuoteDesk::check_due`] has done so.
    NotCheckedAgain,
    /// The message goes beyond the approved workflow (T-CT-014, BR-031). Nothing was sent. The
    /// refusal holds the receipt state and the owner's decision card.
    OutsideWorkflow(Box<ScopeRefusal>),
}

impl Held {
    /// Plain words for the owner, in English or Indonesian.
    pub fn owner_message(&self, lang: Lang) -> &'static str {
        let en = lang == Lang::English;
        match self {
            Held::OutsideWorkflow(refusal) => refusal.owner_message(lang),
            Held::Paused => {
                if en {
                    "Automations are paused, so nothing was sent."
                } else {
                    "Otomatisasi sedang dijeda, jadi tidak ada yang dikirim."
                }
            }
            Held::SelfCheckFailed => SelfCheckBlock::Held.owner_message(lang),
            Held::SelfCheckUnreadable => SelfCheckBlock::Unreadable.owner_message(lang),
            Held::ConnectorRevoked => ConnectorBlock::Revoked.owner_message(lang),
            Held::ConnectorSuspectBlocked => ConnectorBlock::SuspectBlocked.owner_message(lang),
            Held::ConnectorUnreadable => ConnectorBlock::Unreadable.owner_message(lang),
            Held::ConnectorHealthUnknown => HealthBlock::Unknown.owner_message(lang),
            Held::ConnectorExpired => HealthBlock::Expired.owner_message(lang),
            Held::ConnectorUnhealthy => HealthBlock::Unhealthy.owner_message(lang),
            Held::ConnectorRateLimited => HealthBlock::RateLimited {
                retry_after_secs: 0,
            }
            .owner_message(lang),
            Held::DatePassed => {
                if en {
                    "The date in this message has passed, so it was not sent."
                } else {
                    "Tanggal dalam pesan ini sudah lewat, jadi tidak dikirim."
                }
            }
            Held::ContactStopped => {
                if en {
                    "This customer asked for no more messages, so nothing was sent."
                } else {
                    "Pelanggan ini meminta tidak dikirimi pesan lagi, jadi tidak ada yang dikirim."
                }
            }
            Held::NotCheckedAgain => {
                if en {
                    "This quote is looked at once more before it goes. Nothing was sent yet."
                } else {
                    "Penawaran ini diperiksa sekali lagi sebelum dikirim. Belum ada yang dikirim."
                }
            }
            Held::ContactUnsure => {
                if en {
                    "This waits for your answer: did the customer ask us to stop?"
                } else {
                    "Ini menunggu jawaban Anda: apakah pelanggan meminta kami berhenti?"
                }
            }
            Held::ContactUnreadable
            | Held::PauseUnreadable
            | Held::LedgerUntrusted
            | Held::Receipt(_) => {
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

/// From when what a queued message says is over, for the messages that say so themselves.
fn over_from(item: &OutboxItem) -> Option<u64> {
    crate::booking_reminder::over_from(&item.parts).or_else(|| {
        let order_ref = item.order_ref.as_deref()?;
        crate::quote_followup::over_from(order_ref)
    })
}

/// True when the receipts say no send of this message can have reached anybody.
fn never_left<S: Store>(ledger: &Ledger<S>, key: &IdempotencyKey) -> bool {
    let state = send_trail(ledger, key).map(|t| t.state);
    matches!(state, Some(SendState::NotStarted | SendState::Failed))
}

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

/// Send every item whose window has closed, once, and only inside the approved workflow and a
/// passing audit (T-CT-014, BR-031, T-VF-900). `now` is Unix seconds; `None` means no clock.
///
/// This is the **only** way to send due items: there is no sweep without the scope gate. Right
/// after the global pause check, each message must match the approved workflow and a passing audit
/// receipt for `expected_suite_version`: its version, suite version, step, channel, recipient and
/// limits. A message that does not is held with [`Held::OutsideWorkflow`] (an unaudited version
/// shows as `Violation::NotAudited`), one receipt is stored, and the owner gets one decision card.
/// A workflow with no approved scope in the `book`, or whose approval is not in the ledger, sends
/// nothing (fail closed). The pause still wins.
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
        book,
    )
}

fn sweep<S: Store, C: Connector>(
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    expected_suite_version: &str,
    connector: &mut C,
    book: &mut ScopeBook,
) -> Result<DispatchReport, DispatchError> {
    let now = now.ok_or(DispatchError::ClockUnavailable)?;
    // Fixed at the start: a message refused in this sweep is not tried again in this sweep.
    let mut todo: Vec<OutboxItem> = outbox.due(now).into_iter().cloned().collect();
    todo.extend(outbox.failed().into_iter().cloned());
    todo.retain(|item| connector.takes(&item.parts.tenant_alias));
    let mut report = DispatchReport::default();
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
        // T-DP-922: a failed scheduled self-check holds this automation's calls until a check passes.
        if let Err(block) = check_workflow_call(ledger, &item.parts.workflow_id) {
            let why = match block {
                SelfCheckBlock::Held => Held::SelfCheckFailed,
                SelfCheckBlock::Unreadable => Held::SelfCheckUnreadable,
            };
            report.held.push((item.key.clone(), why));
            continue;
        }
        // T-CN-921: a revoked or suspect-blocked connector stops queued work at once.
        if let Err(block) =
            check_connector_call(ledger, connector.channel(), &item.parts.workflow_id)
        {
            let why = match block {
                ConnectorBlock::NotGranted | ConnectorBlock::Revoked => Held::ConnectorRevoked,
                ConnectorBlock::SuspectBlocked => Held::ConnectorSuspectBlocked,
                ConnectorBlock::Unreadable => Held::ConnectorUnreadable,
            };
            report.held.push((item.key.clone(), why));
            continue;
        }
        // T-CN-924: an unhealthy, expired, rate-limited, or unknown connector holds sends.
        if let Err(block) =
            check_ledger_health(ledger, now, connector.channel(), &item.parts.workflow_id)
        {
            let why = match block {
                HealthBlock::Unknown => Held::ConnectorHealthUnknown,
                HealthBlock::Expired => Held::ConnectorExpired,
                HealthBlock::Revoked => Held::ConnectorRevoked,
                HealthBlock::SuspectBlocked => Held::ConnectorSuspectBlocked,
                HealthBlock::Unhealthy | HealthBlock::ClockUnavailable => Held::ConnectorUnhealthy,
                HealthBlock::RateLimited { .. } => Held::ConnectorRateLimited,
                HealthBlock::Unreadable => Held::ConnectorUnreadable,
            };
            report.held.push((item.key.clone(), why));
            continue;
        }
        // F-CN-02: a customer's STOP is read from the ledger, so it also holds after a restart.
        let mut contact = may_contact(ledger, &item.parts.tenant_alias, item.staged_at);
        for other in connector.same_person(&item.parts.tenant_alias) {
            if matches!(contact, Ok(true)) {
                contact = may_contact(ledger, &other, item.staged_at);
            }
        }
        match contact {
            Ok(true) => {}
            Ok(false) => {
                let mut people = vec![item.parts.tenant_alias.clone()];
                people.extend(connector.same_person(&item.parts.tenant_alias));
                let unsure = people
                    .iter()
                    .any(|a| matches!(unsure_since(ledger, a), Ok(Some(_))));
                let why = if unsure {
                    Held::ContactUnsure
                } else {
                    // A message that was waiting when they said it never leaves, so it stops
                    // waiting and the owner can read why. When that cannot be written down it
                    // stays held, and the next sweep tries again.
                    let waiting = people
                        .iter()
                        .any(|a| matches!(stopped_after(ledger, a, item.staged_at), Ok(true)));
                    if waiting && end_message(ledger, scanner, now, &item).is_ok() {
                        outbox.mark(&item.key, ItemStatus::Undone);
                    }
                    Held::ContactStopped
                };
                report.held.push((item.key.clone(), why));
                continue;
            }
            Err(_) => {
                report
                    .held
                    .push((item.key.clone(), Held::ContactUnreadable));
                continue;
            }
        }
        // T-DP-947: a quote can wait past its undo time, and be wrong by then.
        if item.parts.workflow_id == crate::quote_send::WORKFLOW && item.checked_at != Some(now) {
            report.held.push((item.key.clone(), Held::NotCheckedAgain));
            continue;
        }
        // T-PL-955: a pause or a program that was off can hold a message past its day. Looked at
        // here, right before it would leave; only one that never started to leave can end.
        if over_from(&item).is_some_and(|from| now >= from) && never_left(ledger, &item.key) {
            // When the end cannot be written down it stays held, and the next sweep tries again.
            let _ = outbox.withdraw(ledger, scanner, now, &item.key, "date_passed");
            report.held.push((item.key.clone(), Held::DatePassed));
            continue;
        }
        let proof = {
            let channel = connector.channel().to_string();
            let level = match &item.origin {
                Origin::Auto(level) => *level,
                Origin::OwnerApproved(_) => Level::Ask,
            };
            // The run's count comes from the ledger, over every sweep (BR-031, KEP-17). It is
            // read here and the send receipt is written below, under the same `&mut ledger`.
            let sent_in_run = messages_in_run(ledger, &item.key);
            let plan = MessagePlan {
                key: item.key.as_str(),
                workflow_id: &item.parts.workflow_id,
                version_hash: &item.parts.version_hash,
                step: class_name(item.parts.action_class),
                channel: &channel,
                recipient: &item.parts.tenant_alias,
                sent_in_run,
                level,
            };
            // The proof is the only thing that lets a real connector send (BR-031).
            match book.prove_message(ledger, scanner, now, expected_suite_version, &plan) {
                Ok(proof) => proof,
                Err(refusal) => {
                    report
                        .held
                        .push((item.key.clone(), Held::OutsideWorkflow(refusal)));
                    continue;
                }
            }
        };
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
        match write_ahead_checked(ledger, scanner, &body, |_| {
            connector.send_scoped(&msg, &proof)
        }) {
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
    /// A call for a message the sweep said it held.
    CalledWhileHeld { key: String },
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
        if n > 0 && held.contains(&item.key) {
            problems.push(CallProblem::CalledWhileHeld {
                key: item.key.0.clone(),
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
