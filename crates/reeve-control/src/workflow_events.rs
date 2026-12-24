//! T-WF-940 (F-WF-03, F-CN-12, SEQ-CN-12, SEQ-WF-03, BP-2.1.1.1, BP-3.1.1.1, BP-4.1.1; BR-011):
//! the incoming-message trigger. A mock form, chat or order event reaches the automation that
//! listens for it, through the one inbound gate and nowhere else.
//!
//! ```text
//! signed event -> inbound gate (known source, signature, fresh, kind, once, rate)
//!                  '-> accepted -> who listens for (source, kind)?
//!                                   |-> nobody          -> held for a person (never guessed)
//!                                   |-> not live yet    -> parked, nothing runs
//!                                   |-> lead            -> lead capture
//!                                   |-> order           -> order receive
//!                                   '-> customer message -> reply routing (inbound day)
//! ```
//!
//! This module joins pieces that exist. The gate is the one inside [`Day`]; lead capture, order
//! receive and reply routing take the event the gate accepted (`ingest_admitted`,
//! `receive_admitted`, `Day::handle_accepted`). There is no second intake path, and no new way to
//! send: a message still leaves only through the outbox and a scoped sweep.
//!
//! An event is data. It never picks its own automation: the owner's subscription for the pair
//! `(source, kind)` does. A kind nobody listens for is held for a person with one receipt, even
//! when the source may send it. A schedule is not an event trigger and is refused here.
//!
//! Library only: no network, no clock of its own (time comes in as Unix seconds), no model calls.
//! All sources, people and orders in the tests are invented.

use crate::inbound_day::{plain, Day, DayError, Handled, Shop};
use crate::inbound_gate::{
    Accepted, GateError, HoldReason, InboundEvent, Verdict, MAX_HELD, WORKSPACE,
};
use crate::lead_capture::{LeadChannel, LeadFlowError, LeadIngestOutcome, LeadWorkflow};
use crate::order_receive::{OrderReceiveError, OrderReceiver, ReceiveOutcome};
use crate::order_record::OrderSource;
use crate::run_start::WorkflowState;
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, short_id, Body, DecisionBody, GuardError, Ledger,
    PiiScanner, Store,
};
use reeve_verify::Lang;
use reeve_workflow::triggers::Trigger;
use serde_json::json;
use std::collections::BTreeMap;
use std::fmt;

/// The agent name on this module's receipts.
pub const AGENT: &str = "event_router";

/// What an automation does with the event it listens for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Capture a lead from a form or chat.
    Lead(LeadChannel),
    /// Capture an order from a form, chat or marketplace.
    Order(OrderSource),
    /// A customer message: reply routing decides what happens next.
    Message,
}

/// One automation that listens for one kind of event from one source.
#[derive(Debug, PartialEq, Eq)]
pub struct Subscription {
    pub workflow_id: String,
    /// Only an `Active` automation receives events. A draft or retired one parks them.
    pub state: WorkflowState,
    /// How it starts: a message, a form or a webhook. Never a schedule.
    pub trigger: Trigger,
    pub target: Target,
}

/// Why a person has to look at an event that got through the gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersonHold {
    /// The source may send this kind, but no automation listens for it.
    NoAutomation,
    /// The body is not in the shape the automation reads.
    UnreadableBody,
    /// The automation is a draft or switched off, so nothing ran.
    AutomationNotLive,
}

impl PersonHold {
    fn code(self) -> &'static str {
        match self {
            PersonHold::NoAutomation => "held_no_automation_for_kind",
            PersonHold::UnreadableBody => "held_unreadable_body",
            PersonHold::AutomationNotLive => "held_automation_not_live",
        }
    }
}

/// One event waiting for a person, kept without its body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    pub why: PersonHold,
    /// The source name, shortened and hashed.
    pub source_hash: String,
    pub kind: String,
    pub at: u64,
}

/// What happened to one event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivered {
    /// The gate refused it. Nothing was routed.
    Held(HoldReason),
    /// Seen before. Nothing happened.
    Duplicate,
    /// Over the source's rate. It waits at this place in line.
    Waiting(usize),
    /// Dropped because the gate is full.
    Dropped,
    /// A person has to look; nothing ran.
    ForPerson(PersonHold),
    Lead {
        workflow_id: String,
        outcome: LeadIngestOutcome,
    },
    Order {
        workflow_id: String,
        outcome: ReceiveOutcome,
    },
    Message {
        workflow_id: String,
        handled: Handled,
    },
}

/// Why an event could not be routed. Nothing was sent in any of these cases.
#[derive(Debug)]
pub enum HubError {
    Gate(GateError),
    /// A schedule is not an event trigger.
    ScheduleTrigger,
    /// This source and kind already have an automation.
    AlreadySubscribed,
    Lead(LeadFlowError),
    Order(OrderReceiveError),
    Day(DayError),
    Receipt(GuardError),
}

impl fmt::Display for HubError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HubError::Gate(e) => write!(f, "gate: {e}"),
            HubError::ScheduleTrigger => write!(f, "a schedule is not an event trigger"),
            HubError::AlreadySubscribed => {
                write!(f, "this source and kind already have an automation")
            }
            HubError::Lead(e) => write!(f, "lead: {e}"),
            HubError::Order(e) => write!(f, "order: {e}"),
            HubError::Day(e) => write!(f, "message: {e}"),
            HubError::Receipt(e) => write!(f, "receipt: {e:?}"),
        }
    }
}

impl std::error::Error for HubError {}

/// The owner's events for one workspace: the door, the automations that listen at it, and what
/// they have captured. Fields are public so the owner's answers and the sweep use the same desks.
pub struct EventHub {
    owner: String,
    pub day: Day,
    pub leads: LeadWorkflow,
    pub orders: OrderReceiver,
    subs: BTreeMap<(String, String), Subscription>,
    waiting: Vec<Waiting>,
    waiting_total: u32,
}

impl EventHub {
    /// Start empty (`KEP-17`). `day` owns the one inbound gate.
    pub fn new(owner: &str, day: Day) -> Result<EventHub, HubError> {
        Ok(EventHub {
            owner: owner.to_string(),
            day,
            leads: LeadWorkflow::new(owner).map_err(HubError::Lead)?,
            orders: OrderReceiver::new(owner).map_err(HubError::Order)?,
            subs: BTreeMap::new(),
            waiting: vec![],
            waiting_total: 0,
        })
    }

    /// Let an automation listen for `kind` from `source`. A schedule, or a second automation for
    /// the same pair, is refused.
    pub fn subscribe(
        &mut self,
        source: &str,
        kind: &str,
        sub: Subscription,
    ) -> Result<(), HubError> {
        if matches!(sub.trigger, Trigger::Schedule { .. }) {
            return Err(HubError::ScheduleTrigger);
        }
        let key = (source.to_string(), kind.to_string());
        if self.subs.contains_key(&key) {
            return Err(HubError::AlreadySubscribed);
        }
        self.subs.insert(key, sub);
        Ok(())
    }

    /// Events a person has to look at, oldest first (bounded; the count below is not).
    pub fn waiting(&self) -> &[Waiting] {
        &self.waiting
    }

    pub fn waiting_total(&self) -> u32 {
        self.waiting_total
    }

    /// Take one event through the gate and on to the automation that listens for it.
    pub fn receive<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        shop: &Shop<'_>,
        event: &InboundEvent,
    ) -> Result<Delivered, HubError> {
        let accepted = match self
            .day
            .gate
            .admit(ledger, scanner, now, event)
            .map_err(HubError::Gate)?
        {
            Verdict::Accepted(a) => a,
            Verdict::Held(r) => return Ok(Delivered::Held(r)),
            Verdict::Duplicate => return Ok(Delivered::Duplicate),
            Verdict::Queued { position } => return Ok(Delivered::Waiting(position)),
            Verdict::Dropped => return Ok(Delivered::Dropped),
        };
        let done = self.deliver(ledger, scanner, now, shop, &accepted, &event.body);
        if done.is_err() {
            self.day.gate.forget(&accepted);
        }
        done
    }

    /// Hand on the events that waited out a burst, oldest first. They come from the same gate and
    /// take the same road as a fresh event.
    pub fn release<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        shop: &Shop<'_>,
    ) -> Result<Vec<Delivered>, HubError> {
        let released = self
            .day
            .gate
            .release(ledger, scanner, now)
            .map_err(HubError::Gate)?;
        let mut out = Vec::with_capacity(released.len());
        for (i, a) in released.iter().enumerate() {
            match self.deliver(ledger, scanner, now, shop, a, &plain(a)) {
                Ok(done) => out.push(done),
                Err(e) => {
                    // This one and the ones after it wait again, in the same order.
                    for left in released[i..].iter().rev() {
                        self.day.gate.put_back(left, plain(left));
                    }
                    return Err(e);
                }
            }
        }
        Ok(out)
    }

    fn deliver<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        shop: &Shop<'_>,
        a: &Accepted,
        body: &str,
    ) -> Result<Delivered, HubError> {
        let key = (a.source().to_string(), a.kind().to_string());
        let Some((workflow_id, state, target)) = self
            .subs
            .get(&key)
            .map(|s| (s.workflow_id.clone(), s.state, s.target))
        else {
            return self.hold(ledger, scanner, now, a, PersonHold::NoAutomation);
        };
        if state != WorkflowState::Active {
            return self.hold(ledger, scanner, now, a, PersonHold::AutomationNotLive);
        }
        match target {
            Target::Lead(channel) => {
                match self.leads.ingest_admitted(
                    &self.owner,
                    channel,
                    a,
                    body,
                    now,
                    ledger,
                    scanner,
                ) {
                    Ok(outcome) => Ok(Delivered::Lead {
                        workflow_id,
                        outcome,
                    }),
                    Err(LeadFlowError::MalformedPayload) => {
                        self.hold(ledger, scanner, now, a, PersonHold::UnreadableBody)
                    }
                    Err(e) => Err(HubError::Lead(e)),
                }
            }
            Target::Order(source) => {
                match self.orders.receive_admitted(
                    &self.owner,
                    source,
                    a,
                    body,
                    now,
                    ledger,
                    scanner,
                ) {
                    Ok(outcome) => Ok(Delivered::Order {
                        workflow_id,
                        outcome,
                    }),
                    Err(OrderReceiveError::MalformedPayload) => {
                        self.hold(ledger, scanner, now, a, PersonHold::UnreadableBody)
                    }
                    Err(e) => Err(HubError::Order(e)),
                }
            }
            Target::Message => {
                let handled = self
                    .day
                    .handle_accepted(ledger, scanner, now, shop, a)
                    .map_err(HubError::Day)?;
                Ok(Delivered::Message {
                    workflow_id,
                    handled,
                })
            }
        }
    }

    /// Keep the event for a person, with one receipt and no body.
    fn hold<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        now: Option<u64>,
        a: &Accepted,
        why: PersonHold,
    ) -> Result<Delivered, HubError> {
        let at = now.unwrap_or_default();
        let source_hash = short_id(&sha256_hex(a.source().as_bytes()), 16);
        let trace = sha256_hex(
            canonical_json(&json!({
                "source": a.source(),
                "event": a.event_id(),
                "kind": a.kind(),
                "result": why.code(),
            }))
            .unwrap_or_default()
            .as_bytes(),
        );
        let body = Body::Decision(DecisionBody {
            at: wib_timestamp(at as i64),
            workspace: WORKSPACE.to_string(),
            run_id: format!("route-{}", short_id(&trace, 16)),
            agent: AGENT.to_string(),
            conversation_id: source_hash.clone(),
            trace_hash: trace,
            action: Some(why.code().to_string()),
            action_class: None,
            subject: None,
        });
        append_checked(ledger, scanner, &body).map_err(HubError::Receipt)?;
        self.waiting_total = self.waiting_total.saturating_add(1);
        if self.waiting.len() >= MAX_HELD {
            self.waiting.remove(0);
        }
        self.waiting.push(Waiting {
            why,
            source_hash,
            kind: a.kind().to_string(),
            at: a.at(),
        });
        Ok(Delivered::ForPerson(why))
    }

    /// Plain lines for the owner: what the gate noticed, plus what no automation could take.
    /// Numbers only, never the text of an event.
    pub fn notice(&self, lang: Lang) -> Vec<String> {
        let mut out = self.day.gate.notice(lang);
        if self.waiting_total > 0 {
            let n = self.waiting_total;
            out.push(if lang == Lang::English {
                format!("{n} message(s) came from a known sender but no automation could take them. They are waiting for you in \"Needs a look\". Nothing was done with them.")
            } else {
                format!("{n} pesan datang dari pengirim yang dikenal, tetapi belum ada otomatisasi yang bisa mengurusnya. Pesan itu menunggu Anda di \"Perlu dilihat\". Belum ada yang dilakukan.")
            });
        }
        out
    }
}
