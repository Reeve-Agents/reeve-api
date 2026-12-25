//! T-DP-956 (SEQ-DP-04, F-DP-04, F-DP-05, F-DP-09; BR-001, BR-003, BR-012, BR-031): one inbound
//! message, from the door to the owner's desk, in the order the design pack draws it.
//!
//! ```text
//! signed event -> inbound gate -> STOP or START? -> one contact receipt, no reply (F-CN-02)
//!                             '-> router -> one route receipt
//!                                   |-> a known answer, may go by itself  -> checked, held 10 minutes
//!                                   |-> a known answer, owner must say yes -> checked, owner card
//!                                   '-> anything else                      -> owner question + holding line
//! ```
//!
//! This module only joins pieces that already exist. It adds no new way to send: a message leaves
//! only through the outbox and the scoped sweep, which need an approved scope in the ledger. The
//! holding line for the customer is returned as text and is not staged here.
//!
//! Library only: no network, no clock of its own (time comes in as Unix seconds), no model calls.
//! The sources, customers and answers in the tests are invented.

use crate::contact_stop;
use crate::inbound_gate::{
    Accepted, GateError, HoldReason, InboundEvent, InboundGate, Verdict, WORKSPACE,
};
use crate::limits::{ActionClass, Level};
use crate::memory_facts::ReceiptBook;
use crate::outbox::{IdempotencyKey, KeyParts, Outbox, OutboxError, Queued};
use crate::outbox_gate::{AskDesk, Submit, Submitted};
use crate::owner_question::{Card, QuestionDesk, QuestionError};
use crate::reply_routing::{
    record_route, route_accepted, stage_auto_reply_once, BusinessMemory, Release, ReplyPolicy,
    ReplyStageError, ReplyStanding, Route, RouteError,
};
use crate::stop_question::StopDesk;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{sha256_hex, short_id, Ledger, PiiScanner, Store};
use reeve_verify::validator::Facts;
use reeve_verify::{Gate, GateError as CheckError, Lang};
use std::collections::BTreeMap;
use std::fmt;

/// What the shop has set up for the day. Everything here is read, never changed.
pub struct Shop<'a> {
    pub workflow_id: &'a str,
    pub version_hash: &'a str,
    pub memory: &'a BusinessMemory,
    pub policy: ReplyPolicy,
    /// What the Validator checks every draft against.
    pub facts: &'a Facts,
    pub lang: Lang,
    /// The two answers Reeve proposes when a question goes to the owner (written by the Builder,
    /// not by a model call here).
    pub suggestions: [&'a str; 2],
}

/// What happened to one event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Handled {
    /// The gate refused it. Nothing was routed, staged or asked.
    Held(HoldReason),
    /// Seen before, or the owner already answered this same reply today. Nothing happened.
    Duplicate,
    /// Over the source's rate. It waits at this place in line.
    Waiting(usize),
    /// Dropped because the gate is full.
    Dropped,
    /// A known answer, standing is enough: it waits out the undo window, then may be sent.
    Staged(IdempotencyKey),
    /// A known answer that needs the owner's yes. Nothing is staged until the owner answers.
    OwnerCard(IdempotencyKey),
    /// No known answer. The owner is asked; the customer gets the holding line.
    OwnerAsked { holding: String, card: Card },
    /// The whole message was STOP or START. It is written down and nobody is asked. `open` says
    /// whether this customer may be written to now.
    ContactWord { open: bool },
}

/// Why an event could not be handled. Nothing was sent in any of these cases.
#[derive(Debug)]
pub enum DayError {
    Gate(GateError),
    /// The customer's STOP or START could not be written down.
    ContactWord,
    Route(RouteError),
    /// The Validator or the ledger did not clear the draft.
    Check(CheckError),
    Stage(ReplyStageError),
    Desk(OutboxError),
    Question(QuestionError),
}

impl fmt::Display for DayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DayError::Gate(e) => write!(f, "gate: {e}"),
            DayError::ContactWord => write!(f, "contact word: not written down"),
            DayError::Route(e) => write!(f, "route: {e}"),
            DayError::Check(e) => write!(f, "check: {}", e.owner_message()),
            DayError::Stage(e) => write!(f, "stage: {e}"),
            DayError::Desk(e) => write!(f, "desk: {e}"),
            DayError::Question(e) => write!(f, "question: {e}"),
        }
    }
}

impl std::error::Error for DayError {}

/// One shop's desks for one day. The fields are public so the owner's answers and the sweep can
/// use the same outbox.
#[derive(Debug, Default)]
pub struct Day {
    pub gate: InboundGate,
    pub outbox: Outbox,
    pub approvals: AskDesk,
    pub questions: QuestionDesk,
    /// "Did they ask us to stop?" (KEP-26).
    pub stops: StopDesk,
    /// Which event each staged or asked message came from.
    pub(crate) origins: BTreeMap<String, String>,
    /// Which customer a sender is, by source and sender ([`Day::know_sender`]).
    known: BTreeMap<(String, String), String>,
}

/// The plain text of a quoted event (the gate prefixes each line with `> `).
pub(crate) fn plain(a: &Accepted) -> String {
    a.quoted()
        .lines()
        .map(|l| l.strip_prefix("> ").unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n")
}

impl Day {
    pub fn new(gate: InboundGate) -> Day {
        Day {
            gate,
            ..Day::default()
        }
    }

    /// The sender of this source is a customer the business has on file: replies and contact words
    /// go under that customer's own alias, the one its automations use. Without this, a STOP in
    /// the chat and a reminder would be about two different people. Not kept in
    /// [`crate::saved_work`]: say it again after a restart.
    pub fn know_sender(&mut self, source: &str, sender: &str, alias: &str) {
        self.known
            .insert((source.to_string(), sender.to_string()), alias.to_string());
    }

    /// One customer, one alias: the sender is part of it, so two customers on one channel never
    /// share a reply, a daily limit or a card.
    fn alias_of(&self, source: &str, sender: &str) -> String {
        self.known
            .get(&(source.to_string(), sender.to_string()))
            .cloned()
            .unwrap_or_else(|| {
                let hash = sha256_hex(format!("{source}\n{sender}").as_bytes());
                format!("c-{}", short_id(&hash, 12))
            })
    }

    /// The event a staged message came from, if this day made it.
    pub fn origin_of(&self, key: &str) -> Option<&str> {
        self.origins.get(key).map(String::as_str)
    }

    /// Calls the connector got whose key this day never staged. A clean day returns none.
    pub fn unexplained_calls<'a>(&self, keys: impl Iterator<Item = &'a str>) -> Vec<String> {
        keys.filter(|k| !self.origins.contains_key(*k))
            .map(str::to_string)
            .collect()
    }

    /// Take one event through the day. Writes one gate receipt and, for an accepted event, one
    /// route receipt.
    pub fn handle<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        shop: &Shop<'_>,
        event: &InboundEvent,
    ) -> Result<Handled, DayError> {
        let accepted = match self
            .gate
            .admit(ledger, scanner, now, event)
            .map_err(DayError::Gate)?
        {
            Verdict::Accepted(a) => a,
            Verdict::Held(r) => return Ok(Handled::Held(r)),
            Verdict::Duplicate => return Ok(Handled::Duplicate),
            Verdict::Queued { position } => return Ok(Handled::Waiting(position)),
            Verdict::Dropped => return Ok(Handled::Dropped),
        };
        let done = self.handle_accepted(ledger, scanner, now, shop, &accepted);
        if done.is_err() {
            self.gate.forget(&accepted);
        }
        done
    }

    /// Route an event the gate already accepted (one route receipt). The event hub (`T-WF-940`)
    /// comes in here for customer messages, so message routing has one path.
    pub fn handle_accepted<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        shop: &Shop<'_>,
        a: &Accepted,
    ) -> Result<Handled, DayError> {
        let at = now.unwrap_or_default();
        let alias = self.alias_of(a.source(), a.sender());
        if let Some(word) = contact_stop::word_in(&plain(a)) {
            let mut book = ReceiptBook {
                ledger,
                scanner,
                now,
            };
            return contact_stop::record(&mut book, &alias, word, a.at())
                .map(|open| Handled::ContactWord { open })
                .map_err(|_| DayError::ContactWord);
        }
        // Words that may mean stop hold everything to this customer first (KEP-26). The message
        // then goes on to the owner or the router like any other.
        if contact_stop::may_mean_stop(&plain(a)) {
            let mut book = ReceiptBook {
                ledger,
                scanner,
                now,
            };
            contact_stop::record_unsure(&mut book, std::slice::from_ref(&alias), a.at())
                .map_err(|_| DayError::ContactWord)?;
            if let Some(since) =
                contact_stop::unsure_since(ledger, &alias).map_err(|_| DayError::ContactWord)?
            {
                self.stops.note(&alias, &since, &plain(a));
            }
        }
        let entries = ledger
            .store()
            .entries()
            .map_err(|_| DayError::Check(CheckError::LedgerUntrusted))?;
        let standing = ReplyStanding::from_ledger(&entries, shop.version_hash);
        let route = route_accepted(shop.memory, shop.policy, &standing, a, shop.lang);
        let run_id = format!("inbound-{}", a.event_id());
        record_route(
            ledger,
            scanner,
            now,
            WORKSPACE,
            &run_id,
            a.event_id(),
            &route,
        )
        .map_err(DayError::Route)?;
        match &route {
            Route::ToOwner { .. } => {
                let asked = self
                    .questions
                    .ask(
                        ledger,
                        scanner,
                        now,
                        a.event_id(),
                        &plain(a),
                        &[],
                        &route,
                        shop.suggestions,
                        shop.facts,
                        shop.lang,
                    )
                    .map_err(DayError::Question)?;
                Ok(Handled::OwnerAsked {
                    holding: asked.holding,
                    card: asked.card,
                })
            }
            Route::Draft {
                answer, release, ..
            } => {
                Gate::new(shop.facts)
                    .check(ledger, scanner, &wib_timestamp(at as i64), &run_id, answer)
                    .map_err(DayError::Check)?;
                let sent_on = wib_timestamp(a.at() as i64)[..10].to_string();
                let parts = KeyParts {
                    workflow_id: shop.workflow_id.to_string(),
                    version_hash: shop.version_hash.to_string(),
                    tenant_alias: alias,
                    action_class: ActionClass::OutboundMessage,
                    due_slot: sent_on.clone(),
                };
                // One customer gets one answer once a day. Another question is another answer, so
                // it is never taken for a repeat of the first. The day is the signed one, so the
                // same event delivered again after midnight is still the same.
                let reference = format!(
                    "reply-{}",
                    &sha256_hex(format!("{sent_on}\n{answer}").as_bytes())[..32]
                );
                if *release == Release::MayGoOut {
                    match stage_auto_reply_once(
                        &mut self.outbox,
                        ledger,
                        scanner,
                        now,
                        shop.policy,
                        &route,
                        &run_id,
                        parts.clone(),
                        answer,
                        Some(&reference),
                    ) {
                        Ok(q) => {
                            self.came_from(q.key(), a);
                            return Ok(Handled::Staged(q.key().clone()));
                        }
                        // The owner was asked about this very answer today and has not decided.
                        Err(ReplyStageError::Outbox(OutboxError::NeedsApproval)) => {}
                        Err(ReplyStageError::Outbox(OutboxError::Declined)) => {
                            return Ok(Handled::Duplicate);
                        }
                        Err(e) => return Err(DayError::Stage(e)),
                    }
                }
                let req = Submit {
                    run_id: &run_id,
                    parts,
                    text: answer,
                    supplied_key: None,
                    level: Level::Ask,
                    unusual: false,
                    lang: shop.lang,
                    subject: "the reply to a customer",
                    recipient: "the customer",
                };
                match self.approvals.submit_for_order(
                    &mut self.outbox,
                    ledger,
                    scanner,
                    now,
                    &req,
                    &reference,
                ) {
                    Ok(Submitted::Asked(k) | Submitted::AlreadyAsked(k)) => {
                        self.came_from(&k, a);
                        Ok(Handled::OwnerCard(k))
                    }
                    Ok(Submitted::Countdown(Queued::New(k))) => Ok(Handled::Staged(k)),
                    Ok(Submitted::Countdown(Queued::Duplicate(_))) | Err(OutboxError::Declined) => {
                        Ok(Handled::Duplicate)
                    }
                    Err(e) => Err(DayError::Desk(e)),
                }
            }
        }
    }

    /// Forgets what this day holds of one customer's words: the questions made from these
    /// messages, the words of their "did they ask us to stop?" question, and which event each
    /// message came from (T-PL-969). The receipts are not touched.
    pub fn forget_customer(&mut self, alias: &str, messages: &std::collections::BTreeSet<String>) {
        self.questions.forget_messages(messages);
        self.stops.forget(alias);
        self.origins.retain(|_, event| !messages.contains(event));
    }

    /// What the other customers' words say of the one who is erased is changed by `edit`: in
    /// their questions and in the words of their "did they ask us to stop?" question. Nothing
    /// that waits to leave is touched.
    pub fn edit_others_words(
        &mut self,
        alias: &str,
        mine: &std::collections::BTreeSet<String>,
        edit: &dyn Fn(&str) -> String,
    ) {
        self.questions.edit_other_questions(mine, edit);
        self.stops.edit_others(alias, edit);
    }

    /// Remembers which event a message came from: the first one that asked for it.
    fn came_from(&mut self, key: &IdempotencyKey, a: &Accepted) {
        self.origins
            .entry(key.as_str().to_string())
            .or_insert_with(|| a.event_id().to_string());
    }
}
