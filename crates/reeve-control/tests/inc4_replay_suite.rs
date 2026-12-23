//! T-VF-941: independent Auditor suite for duplicate events (F-VF-01, F-CN-12, F-WF-06; BR-011,
//! BR-031). A lead, an order, a booking form, a customer question and a sale each arrive again: at
//! once, between other events, after an hour and after a restart. Each must leave one record, and
//! at most one message to the customer.
//!
//! How the suite stays independent of the code it checks:
//! - It drives the public API as a shop would: every event is signed and handed over, the owner says
//!   yes to every card, and the sweep runs after every delivery.
//! - It judges from the outside: how many records there are before and after, and which calls the
//!   mock connector saw. It never trusts a "duplicate" answer.
//! - Two planted shops do it wrong: one gives a repeated event a new id, one forgets its records.
//!   The suite must catch both for every kind of event.
//! - A restart is what `reeve` does: the receipts, the saved work (waiting messages, cards, open
//!   questions) and the books of customers and orders come back; the gate's list of events it has
//!   seen, the form's list of who asked for which time and the stock book are gone.
//!
//! A repeat is stopped by more than one guard on most paths (the gate, the book, the outbox key).
//! A defect in one guard alone is therefore not seen by anybody; the suite is judged by planting
//! defects in the real code, see `docs/06-design/delivery/INC-4-auditor-suites.md`.
//!
//! Everything is invented: a made-up bakery, fake keys, a fixed clock, 0 sockets, 0 real sends.

mod common;

use reeve_connectors::{CredentialRef, FakePermissionStore};
use reeve_control::booking_slot::{BookingBook, Slot, TimeZone};
use reeve_control::booking_take as take;
use reeve_control::calendar_boundary::{consent_request, ApprovedHours, MockCalendar};
use reeve_control::connector_consent::grant_consent;
use reeve_control::dispatch::MockConnector;
use reeve_control::form_booking::{FormBooking, FormOutcome, FormSettings, KIND};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::inbound_day::{Day, Shop};
use reeve_control::inbound_gate::{sign, InboundEvent, InboundGate, RateLimit};
use reeve_control::lead_capture::LeadChannel;
use reeve_control::limits::Level;
use reeve_control::memory_facts::ReceiptBook;
use reeve_control::order_confirm::{self as confirm, ConfirmBook};
use reeve_control::order_receive::ReceiveOutcome;
use reeve_control::order_record::OrderSource;
use reeve_control::outbox_gate::Answer;
use reeve_control::reply_routing::{BusinessMemory, Fact, ReplyPolicy, Topic};
use reeve_control::role::Role;
use reeve_control::run_start::WorkflowState;
use reeve_control::saved_work::{bring_back, SavedWork};
use reeve_control::stock_rules::StockBook;
use reeve_control::workflow_events::{Delivered, EventHub, Subscription, Target};
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::validator::Facts;
use reeve_verify::Lang;
use reeve_workflow::triggers::Trigger;
use serde_json::json;
use std::collections::BTreeSet;

const T: u64 = 1_800_000_000;
/// 2027-01-16 10:00 WIB.
const TEN: i64 = 1_800_068_400;
const OWNER: &str = "owner-bakery-synth";
const KEY: &[u8] = b"mock-shop-signing-key-32-bytes!!";
const VERSION: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const SUITE: &str = "suite-1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Lead,
    Order,
    Booking,
    Question,
    Sale,
}

const KINDS: [Kind; 5] = [
    Kind::Lead,
    Kind::Order,
    Kind::Booking,
    Kind::Question,
    Kind::Sale,
];

impl Kind {
    /// Messages one event of this kind may cause: a new lead and a sale cause none by themselves.
    fn messages(self) -> usize {
        match self {
            Kind::Lead | Kind::Sale => 0,
            Kind::Order | Kind::Booking | Kind::Question => 1,
        }
    }
}

/// What the shop under test does wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Plant {
    Nothing,
    /// A repeated event is handed over under a new id: the repeat key is skipped.
    NewId,
    /// The records are gone before a repeated event arrives.
    Forgets,
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Sari Contoh", "Rina Contoh"])
}

struct World {
    hub: EventHub,
    form: FormBooking,
    bookings: BookingBook,
    calendar: MockCalendar,
    hours: ApprovedHours,
    permissions: FakePermissionStore,
    stock: StockBook,
    confirms: ConfirmBook,
    ledger: Ledger<MemoryStore>,
    now: u64,
}

fn gate() -> InboundGate {
    let mut gate = InboundGate::new();
    let kinds = ["lead", "order", "message", KIND];
    gate.register("mock-shop", KEY, &kinds, RateLimit::new(100, 60))
        .unwrap();
    gate
}

fn hub() -> EventHub {
    let mut hub = EventHub::new(OWNER, Day::new(gate())).unwrap();
    for (kind, id, trigger, target) in [
        (
            "lead",
            "wf-leads",
            Trigger::Form,
            Target::Lead(LeadChannel::Form),
        ),
        (
            "order",
            "wf-orders",
            Trigger::Form,
            Target::Order(OrderSource::Form),
        ),
        ("message", "wf-replies", Trigger::Message, Target::Message),
    ] {
        let sub = Subscription {
            workflow_id: id.into(),
            state: WorkflowState::Active,
            trigger,
            target,
        };
        hub.subscribe("mock-shop", kind, sub).unwrap();
    }
    hub
}

fn form() -> FormBooking {
    let settings = FormSettings {
        resource: "room".into(),
        length_minutes: 60,
        lang: Lang::English,
    };
    FormBooking::new(OWNER, settings).unwrap()
}

impl World {
    fn new(now: u64) -> World {
        let sc = scanner();
        let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
        append_audit(
            &mut ledger,
            &sc,
            &AuditResult {
                at: "2027-01-01T09:00:00.000Z",
                run_id: "audit-shop",
                version_hash: VERSION,
                passed: true,
                score: 100,
                counts: Some((1, 1)),
                suite_version: Some(SUITE),
            },
        )
        .unwrap();
        let mut permissions = FakePermissionStore::default();
        grant_consent(
            &mut permissions,
            &mut ledger,
            &sc,
            Some(now),
            Role::Owner,
            Some(PasskeyRecord {
                credential_id: "cred-fake-owner-1",
            }),
            &consent_request(),
            CredentialRef::new("vault-ref:calendar-fake-1").unwrap(),
            &["booking-confirmation"],
        )
        .unwrap();
        let mut hours = ApprovedHours::new();
        hours.set(Role::Owner, 9 * 60, 17 * 60).unwrap();
        let mut w = World {
            hub: hub(),
            form: form(),
            bookings: BookingBook::default(),
            calendar: MockCalendar::new(),
            hours,
            permissions,
            stock: StockBook::new(),
            confirms: ConfirmBook::new(),
            ledger,
            now,
        };
        w.count_stock(20);
        w
    }

    fn count_stock(&mut self, count: u32) {
        let sc = scanner();
        let mut receipts = ReceiptBook {
            ledger: &mut self.ledger,
            scanner: &sc,
            now: Some(self.now),
        };
        self.stock
            .set_count(&mut receipts, Role::Owner, "Sourdough", count)
            .unwrap();
    }

    /// The program ends and starts again, as `reeve` does: the receipts are read, the waiting
    /// messages, cards and open questions come back from the saved work, the shelf is counted
    /// again, and the books of customers and orders are read from the state file. Whatever the
    /// program keeps only in memory is gone: the gate's list of events it has seen, the form's
    /// list of who asked for which time, the stock book.
    fn restart(&mut self) {
        let left = self.stock.on_hand("Sourdough").unwrap();
        let saved = SavedWork::of(&self.hub.day);
        let back =
            bring_back(&saved, gate(), &mut self.ledger, &scanner(), Some(self.now)).unwrap();
        assert!(back.left_out.is_empty(), "{:?}", back.left_out);
        self.hub.day = back.day;
        self.form = form();
        self.bookings = BookingBook::default();
        self.calendar = MockCalendar::new();
        self.stock = StockBook::new();
        self.confirms = ConfirmBook::new();
        self.count_stock(left);
    }

    /// Records of this kind the shop holds now. For a question, the answers that were made for it
    /// (the routing receipt is written for every message looked at, so it is not a record).
    fn records(&self, kind: Kind) -> u32 {
        let n = match kind {
            Kind::Lead => self.hub.leads.customers().len(),
            Kind::Order => self.hub.orders.orders().len(),
            Kind::Booking => self.form.leads().customers().len(),
            Kind::Question => self
                .hub
                .day
                .outbox
                .items()
                .iter()
                .filter(|i| i.parts.workflow_id == "wf-replies")
                .count(),
            Kind::Sale => 20 - self.stock.on_hand("Sourdough").unwrap() as usize,
        };
        u32::try_from(n).unwrap()
    }

    fn hand_over(&mut self, kind: Kind, id: &str) {
        let sc = scanner();
        let now = Some(self.now);
        let (name, body) = match kind {
            Kind::Lead => (
                "lead",
                json!({"display_name": "Rina Contoh", "phone": "081200000009"}).to_string(),
            ),
            Kind::Order => (
                "order",
                json!({
                    // The shop's own order number, so it repeats with the event.
                    "external_order_ref": format!("EXT-{id}"),
                    "customer_alias": "K01",
                    "delivery_address": "Jl. Contoh 1",
                    "items": [{"item_name": "Sourdough", "quantity": 1, "unit_price_rupiah": 45_000}],
                })
                .to_string(),
            ),
            Kind::Booking => (
                KIND,
                json!({
                    "display_name": "Sari Contoh",
                    // A form under a new id counts as a new request only for another person.
                    "phone": format!("08121111{:04}", id.len()),
                    "start_utc": TEN + 3_600 * (id.len() as i64 - 4),
                    "zone": "WIB",
                    "agree_to_messages": true,
                })
                .to_string(),
            ),
            Kind::Question => ("message", "Is there parking for a motorbike?".to_string()),
            Kind::Sale => {
                let mut receipts = ReceiptBook {
                    ledger: &mut self.ledger,
                    scanner: &sc,
                    now,
                };
                self.stock
                    .sold(&mut receipts, id, "Sourdough", 1)
                    .unwrap();
                return;
            }
        };
        let mut event = InboundEvent {
            sender: "cust-1".into(),
            source: "mock-shop".into(),
            event_id: id.into(),
            kind: name.into(),
            at: self.now,
            body,
            signature: String::new(),
        };
        event.signature = sign(KEY, &event);
        if kind == Kind::Booking {
            self.submit_form(&event);
            return;
        }
        let memory = BusinessMemory::new(vec![Fact::new(
            "f-moto",
            Topic::Facilities,
            &["parking", "motorbike"],
            &["car", "truck"],
            "Ya, ada parkir motor gratis di depan. Dibuat dengan bantuan AI.",
        )]);
        let facts = Facts {
            max_length: 300,
            ..Facts::default()
        };
        let shop = Shop {
            workflow_id: "wf-replies",
            version_hash: VERSION,
            memory: &memory,
            policy: ReplyPolicy::DEFAULT,
            facts: &facts,
            lang: Lang::English,
            suggestions: [
                "Halo, kami cek dulu ya. Dibuat dengan bantuan AI.",
                "Halo, maaf, belum bisa kami layani. Dibuat dengan bantuan AI.",
            ],
        };
        let done = self.hub.receive(&mut self.ledger, &sc, now, &shop, &event);
        if let Ok(Delivered::Order {
            outcome: ReceiveOutcome::Captured { order, .. },
            ..
        }) = done
        {
            let mut desks = confirm::Desks {
                stock: &mut self.stock,
                outbox: &mut self.hub.day.outbox,
                ask: &mut self.hub.day.approvals,
                ledger: &mut self.ledger,
                scanner: &sc,
                now,
            };
            let run = confirm::Run {
                run_id: "run-order",
                version_hash: VERSION,
                level: Level::Do,
                lang: Lang::English,
            };
            self.confirms.confirm(&mut desks, &order, &run).unwrap();
        }
    }

    fn submit_form(&mut self, event: &InboundEvent) {
        let sc = scanner();
        let mut desks = take::Desks {
            bookings: &self.bookings,
            calendar: &mut self.calendar,
            hours: &self.hours,
            permissions: &self.permissions,
            business_zone: TimeZone::Wib,
            outbox: &mut self.hub.day.outbox,
            ask: &mut self.hub.day.approvals,
            ledger: &mut self.ledger,
            scanner: &sc,
            now: Some(self.now),
        };
        let offered: Vec<Slot> = (0..6)
            .map(|n| Slot {
                owner: "room".into(),
                start_utc: TEN + 3_600 * n,
                length_minutes: 60,
                timezone: TimeZone::Wib,
            })
            .collect();
        let run = take::Run {
            run_id: "run-form",
            version_hash: VERSION,
            level: Level::Do,
        };
        let done = self
            .form
            .submit(&mut desks, &mut self.hub.day.gate, event, &offered, &run);
        assert!(
            !matches!(done, Ok(FormOutcome::HeldAtGate(_)) | Err(_)) || self.now > T,
            "{done:?}"
        );
    }

    /// The owner says yes to every card, then everything due goes out. The mock's calls come back.
    fn yes_and_sweep(&mut self) -> Vec<String> {
        let sc = scanner();
        let day = &mut self.hub.day;
        let keys: Vec<_> = day
            .approvals
            .pending()
            .iter()
            .map(|c| c.key.clone())
            .collect();
        for key in keys {
            let yes = Answer::SendIt;
            day.approvals
                .answer(
                    &mut day.outbox,
                    &mut self.ledger,
                    &sc,
                    Some(self.now),
                    &key,
                    yes,
                )
                .unwrap();
        }
        let mut mock = MockConnector::new();
        common::sweep_in_covering_scope(
            &mut day.outbox,
            &mut self.ledger,
            &sc,
            Some(self.now + 601),
            SUITE,
            &mut mock,
        )
        .unwrap();
        let call = |c: &reeve_control::dispatch::RecordedCall| c.text.clone();
        mock.calls().iter().map(call).collect()
    }
}

/// When a repeat comes in, measured from the delivery before it.
#[derive(Debug, Clone, Copy)]
enum Again {
    AtOnce,
    AfterTheOthers,
    AfterAnHour,
    AfterARestart,
}

const AGAIN: [Again; 5] = [
    Again::AtOnce,
    Again::AfterTheOthers,
    Again::AfterAnHour,
    Again::AfterARestart,
    Again::AtOnce,
];

/// Runs the shop and says what an outside observer finds wrong. Empty means clean.
fn audit(plant: Plant) -> BTreeSet<(Kind, &'static str)> {
    let mut found = BTreeSet::new();
    for kind in KINDS {
        let mut w = World::new(T);
        let (mut records, mut messages) = (0, 0);
        let mut deliver = |w: &mut World, id: &str| {
            let before = w.records(kind);
            w.hand_over(kind, id);
            messages += w.yes_and_sweep().len();
            records += w.records(kind) - before;
        };
        deliver(&mut w, "ev-1");
        for (n, again) in AGAIN.iter().enumerate() {
            match again {
                Again::AtOnce => {}
                Again::AfterTheOthers => {
                    for other in KINDS.into_iter().filter(|k| *k != kind) {
                        // Other events, once. Their messages leave before the repeat comes.
                        w.hand_over(other, "ev-other");
                        w.yes_and_sweep();
                    }
                }
                Again::AfterAnHour => w.now += 3_600,
                Again::AfterARestart => w.restart(),
            }
            if plant == Plant::Forgets {
                w = World::new(w.now);
            }
            let id = match plant {
                Plant::NewId => "ev-1".to_string() + &"x".repeat(n + 1),
                _ => "ev-1".to_string(),
            };
            deliver(&mut w, &id);
        }
        if records != 1 {
            found.insert((kind, "more than one record"));
        }
        if messages != kind.messages() {
            found.insert((kind, "not one message"));
        }
        let entries = w.ledger.store().entries().unwrap();
        verify(&entries).unwrap();
        assert!(scanner().scan_entries(&entries).is_empty());
    }
    found
}

#[test]
fn every_repeated_event_leaves_one_record_and_one_message() {
    assert_eq!(audit(Plant::Nothing), BTreeSet::new());
}

#[test]
fn a_repeat_that_skips_its_key_is_caught_for_every_kind_of_event() {
    for plant in [Plant::NewId, Plant::Forgets] {
        let found = audit(plant);
        for kind in KINDS {
            // A question that comes again under a new id is still told from its words (the shop
            // answers "already asked"), so the new id alone does not double it.
            if plant == Plant::NewId && kind == Kind::Question {
                assert!(
                    !found.contains(&(kind, "more than one record")),
                    "{found:?}"
                );
                continue;
            }
            assert!(
                found.contains(&(kind, "more than one record")),
                "{plant:?}: {found:?}"
            );
            if kind.messages() > 0 {
                assert!(
                    found.contains(&(kind, "not one message")),
                    "{plant:?}: {found:?}"
                );
            }
        }
    }
}
