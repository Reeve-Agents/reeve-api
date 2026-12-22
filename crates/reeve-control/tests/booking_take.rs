//! T-CN-945: take a booking. Auditor check: two customers book one slot at once.

mod common;

use reeve_connectors::{CredentialRef, FakePermissionStore};
use reeve_control::autonomy::{record_run, RunOutcome};
use reeve_control::booking_change::{CancelRule, Changes, Moved};
use reeve_control::booking_reminder::Consent;
use reeve_control::booking_slot::{BookingBook, Hold, Slot, TimeZone};
use reeve_control::booking_take::{Desks, Request, Run, Silent, TakeError, Taken};
use reeve_control::calendar_boundary::{
    consent_request, ApprovedHours, CalendarRefusal, MockCalendar, Slot as CalendarSlot,
};
use reeve_control::connector_consent::grant_consent;
use reeve_control::dispatch::{Behavior, MockConnector};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::limits::{ActionClass, Level};
use reeve_control::order_confirm::MessageFate;
use reeve_control::outbox::Outbox;
use reeve_control::outbox_gate::{Answer, AskDesk, Submitted};
use reeve_control::role::Role;
use reeve_control::unknown_answer::{Reply, UnknownAnswer, UnknownDesk};
use reeve_receipts::{Entry, Ledger, MemoryStore, PiiScanner, Store, StoreError};
use reeve_verify::ledger_bridge::{append_audit, append_decision, AuditResult, DecisionRecord};
use reeve_verify::{Lang, OwnerDecision};
use std::sync::{Arc, Barrier};

/// 2027-01-15 15:00 WIB.
const NOW: u64 = 1_800_000_000;
/// 2027-01-16 10:00 WIB.
const TEN: i64 = 1_800_068_400;
const HOUR: i64 = 3_600;
const VERSION: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const SUITE: &str = "suite-1";

/// A memory store that refuses one write: the one after `fail_after` more have been stored.
#[derive(Debug, Default)]
struct FlakyStore {
    inner: MemoryStore,
    fail_after: Option<u32>,
}

impl Store for FlakyStore {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        self.inner.entries()
    }

    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        if self.fail_after == Some(0) {
            self.fail_after = None;
            return Err(StoreError::Io("write refused (test)".into()));
        }
        self.fail_after = self.fail_after.map(|left| left - 1);
        self.inner.write(entry)
    }
}

fn slot(start: i64) -> Slot {
    Slot {
        owner: "room".into(),
        start_utc: start,
        length_minutes: 60,
        timezone: TimeZone::Wib,
    }
}

fn request<'a>(id: &'a str, alias: &'a str, start: i64) -> Request<'a> {
    Request {
        request_id: id,
        alias,
        slot: slot(start),
        consent: Consent::Given,
        lang: Lang::English,
    }
}

struct World {
    bookings: Arc<BookingBook>,
    rule: CancelRule,
    calendar: MockCalendar,
    hours: ApprovedHours,
    permissions: FakePermissionStore,
    outbox: Outbox,
    ask: AskDesk,
    ledger: Ledger<FlakyStore>,
    scanner: PiiScanner,
    now: u64,
}

impl World {
    fn new(bookings: Arc<BookingBook>) -> Self {
        let scanner = PiiScanner::new(["Sari Contoh"]);
        let mut ledger = Ledger::open(FlakyStore::default()).unwrap();
        let mut permissions = FakePermissionStore::default();
        grant_consent(
            &mut permissions,
            &mut ledger,
            &scanner,
            Some(NOW),
            Role::Owner,
            Some(PasskeyRecord {
                credential_id: "cred-fake-owner-1",
            }),
            &consent_request(),
            CredentialRef::new("vault-ref:calendar-fake-1").unwrap(),
            &["booking-confirmation"],
        )
        .unwrap();
        append_audit(
            &mut ledger,
            &scanner,
            &AuditResult {
                at: "2027-01-01T09:00:00.000Z",
                run_id: "audit-booking",
                version_hash: VERSION,
                passed: true,
                score: 100,
                counts: Some((1, 1)),
                suite_version: Some(SUITE),
            },
        )
        .unwrap();
        let mut hours = ApprovedHours::new();
        hours.set(Role::Owner, 9 * 60, 17 * 60).unwrap();
        World {
            bookings,
            rule: CancelRule::new(),
            calendar: MockCalendar::new(),
            hours,
            permissions,
            outbox: Outbox::default(),
            ask: AskDesk::new(),
            ledger,
            scanner,
            now: NOW,
        }
    }

    fn desks(&mut self) -> Desks<'_, FlakyStore> {
        Desks {
            bookings: &self.bookings,
            calendar: &mut self.calendar,
            hours: &self.hours,
            permissions: &self.permissions,
            business_zone: TimeZone::Wib,
            outbox: &mut self.outbox,
            ask: &mut self.ask,
            ledger: &mut self.ledger,
            scanner: &self.scanner,
            now: Some(self.now),
        }
    }

    fn changes(&mut self) -> Changes<'_, FlakyStore> {
        Changes {
            book: &self.bookings,
            rule: &self.rule,
            outbox: &mut self.outbox,
            ask: &mut self.ask,
            ledger: &mut self.ledger,
            scanner: &self.scanner,
            now: Some(self.now as i64),
        }
    }

    fn take(&mut self, request: &Request<'_>) -> Result<Taken, TakeError> {
        let offered = [slot(TEN), slot(TEN + HOUR), slot(TEN + 2 * HOUR)];
        let run = Run {
            run_id: "run-booking",
            version_hash: VERSION,
            level: Level::Do,
        };
        self.desks().take(request, &offered, &run)
    }

    /// Everything held in memory is gone; the ledger stays.
    fn restart(&mut self) {
        self.bookings = Arc::default();
        self.calendar = MockCalendar::new();
        self.outbox = Outbox::default();
        self.ask = AskDesk::new();
    }

    fn approve_all(&mut self) {
        let keys: Vec<_> = self.ask.pending().iter().map(|p| p.key.clone()).collect();
        for key in keys {
            self.ask
                .answer(
                    &mut self.outbox,
                    &mut self.ledger,
                    &self.scanner,
                    Some(self.now),
                    &key,
                    Answer::SendIt,
                )
                .unwrap();
        }
    }

    fn sweep(&mut self) -> Vec<String> {
        let mut mock = MockConnector::new();
        common::sweep_in_covering_scope(
            &mut self.outbox,
            &mut self.ledger,
            &self.scanner,
            Some(self.now + 601),
            SUITE,
            &mut mock,
        )
        .unwrap();
        mock.calls().iter().map(|c| c.text.clone()).collect()
    }
}

fn world() -> World {
    World::new(Arc::default())
}

fn asked(result: Result<Taken, TakeError>) -> bool {
    matches!(result, Ok(Taken::Confirming(Submitted::Asked(_))))
}

fn asked_or_waiting(result: Result<Taken, TakeError>) -> bool {
    matches!(result, Ok(Taken::Confirming(_)))
}

#[test]
fn two_customers_book_one_slot_at_once_and_only_one_is_confirmed() {
    for _ in 0..50 {
        let bookings: Arc<BookingBook> = Arc::default();
        let gate = Arc::new(Barrier::new(2));
        // Separate calendars and outboxes: only the shared booking book can stop the second one.
        let handles: Vec<_> = [("req-a", "cust-a"), ("req-b", "cust-b")]
            .into_iter()
            .map(|(id, alias)| {
                let mut w = World::new(bookings.clone());
                let gate = gate.clone();
                std::thread::spawn(move || {
                    gate.wait();
                    let result = w.take(&request(id, alias, TEN));
                    w.approve_all();
                    let booked = w.bookings.get(id).unwrap().is_some();
                    (result, w.sweep().len(), booked)
                })
            })
            .collect();
        let mut won = 0;
        for handle in handles {
            match handle.join().unwrap() {
                (Ok(Taken::Confirming(_)), 1, true) => won += 1,
                (Ok(Taken::Unavailable(free)), 0, false) => {
                    assert_eq!(free, [slot(TEN + HOUR), slot(TEN + 2 * HOUR)]);
                }
                other => panic!("unexpected {other:?}"),
            }
        }
        assert_eq!(won, 1);
    }
}

#[test]
fn a_taken_time_is_refused_with_the_times_still_free() {
    let mut w = world();
    assert!(asked(w.take(&request("req-a", "cust-a", TEN))));
    let Ok(Taken::Unavailable(free)) = w.take(&request("req-b", "cust-b", TEN)) else {
        panic!("the slot was taken twice");
    };
    assert_eq!(free, [slot(TEN + HOUR), slot(TEN + 2 * HOUR)]);
    w.approve_all();
    let sent = w.sweep();
    assert_eq!(sent.len(), 1);
    assert!(
        sent[0].starts_with("Your booking is confirmed for 2027-01-16 10:00 WIB."),
        "{}",
        sent[0]
    );
}

#[test]
fn one_customer_with_two_bookings_on_one_day_gets_two_confirmations() {
    let mut w = world();
    assert!(asked(w.take(&request("req-1", "cust-a", TEN))));
    assert!(asked(w.take(&request("req-2", "cust-a", TEN + HOUR))));
    w.approve_all();
    assert_eq!(w.sweep().len(), 2);
}

#[test]
fn the_same_event_twice_books_once_and_asks_once() {
    let mut w = world();
    let event = request("req-a", "cust-a", TEN);
    assert!(asked(w.take(&event)));
    assert!(matches!(
        w.take(&event),
        Ok(Taken::Confirming(Submitted::AlreadyAsked(_)))
    ));
    assert!(w.bookings.get("req-a").unwrap().is_some());
    w.approve_all();
    assert_eq!(w.take(&event).unwrap(), Taken::AlreadyHandled);
    assert_eq!(w.sweep().len(), 1);
    assert_eq!(w.take(&event).unwrap(), Taken::AlreadyHandled);
    assert!(w.sweep().is_empty());
}

#[test]
fn a_restart_does_not_send_twice_and_says_when_a_message_may_be_lost() {
    let event = request("req-a", "cust-a", TEN);

    // Unanswered card: asked again, nothing sent by itself.
    let mut w = world();
    assert!(asked(w.take(&event)));
    w.restart();
    assert!(asked(w.take(&event)));
    assert!(w.sweep().is_empty());

    // Sent before the restart: not sent again.
    w.approve_all();
    assert_eq!(w.sweep().len(), 1);
    w.restart();
    assert_eq!(w.take(&event).unwrap(), Taken::AlreadyHandled);
    assert!(w.ask.pending().is_empty());
    assert!(w.sweep().is_empty());

    // Approved but still in the undo window at the restart: the owner is told.
    let mut w = world();
    assert!(asked(w.take(&event)));
    w.approve_all();
    w.restart();
    assert_eq!(
        w.take(&event).unwrap(),
        Taken::NotTold(Silent::MayNotHaveArrived)
    );
    assert!(w.sweep().is_empty());
}

#[test]
fn a_changed_event_or_a_lost_time_after_a_restart_is_raised_not_sent() {
    let mut w = world();
    assert!(asked(w.take(&request("req-a", "cust-a", TEN))));
    w.restart();
    assert!(matches!(
        w.take(&request("req-a", "cust-a", TEN + HOUR)),
        Err(TakeError::Changed)
    ));
    // Not covered: the restart forgot the booking, so another customer can take the time.
    assert!(asked(w.take(&request("req-b", "cust-b", TEN))));
    assert!(matches!(
        w.take(&request("req-a", "cust-a", TEN)),
        Err(TakeError::TimeLost)
    ));
    assert_eq!(w.ask.pending().len(), 1);
}

#[test]
fn the_confirmation_waits_for_the_owner_until_it_has_earned_it() {
    let mut w = world();
    append_decision(
        &mut w.ledger,
        &w.scanner,
        &DecisionRecord {
            at: "2027-01-01T09:01:00.000Z",
            rulebook_id: "booking-confirmation",
            version_hash: VERSION,
            credential_id: "cred-fake-owner-1",
            decision: OwnerDecision::Approved,
        },
    )
    .unwrap();
    for run in 0..20 {
        record_run(
            &mut w.ledger,
            &w.scanner,
            Some(NOW + run),
            SUITE,
            "booking-confirmation",
            VERSION,
            &format!("clean-{run}"),
            ActionClass::OutboundMessage,
            RunOutcome::Clean,
        )
        .unwrap();
    }
    assert!(matches!(
        w.take(&request("req-a", "cust-a", TEN)),
        Ok(Taken::Confirming(Submitted::Countdown(_)))
    ));
    assert_eq!(w.sweep().len(), 1);
}

#[test]
fn no_consent_books_without_a_message_and_bad_times_change_nothing() {
    let mut w = world();
    let mut quiet = request("req-a", "cust-a", TEN);
    quiet.consent = Consent::Unknown;
    assert_eq!(w.take(&quiet).unwrap(), Taken::NotTold(Silent::NoConsent));
    assert!(w.bookings.get("req-a").unwrap().is_some());
    assert!(w.ask.pending().is_empty());

    // 20:00 is outside the booking hours; yesterday is past.
    assert!(matches!(
        w.take(&request("req-b", "cust-b", TEN + 10 * HOUR)),
        Err(TakeError::Calendar(_))
    ));
    assert!(matches!(
        w.take(&request("req-c", "cust-c", TEN - 48 * HOUR)),
        Err(TakeError::Held(_))
    ));
    // A name that could never be queued books nothing.
    assert!(matches!(
        w.take(&request("req-d", "not a name", TEN + HOUR)),
        Err(TakeError::Message(_))
    ));
    assert!(w.bookings.get("req-a").unwrap().is_some());
    assert!(w.bookings.get("req-b").unwrap().is_none());
    assert!(w.bookings.get("req-d").unwrap().is_none());
}

#[test]
fn a_cancel_stops_a_confirmation_that_has_not_left_and_frees_the_time() {
    let event = request("req-a", "cust-a", TEN);
    let cancelled = |w: &mut World| w.changes().cancel("req-a", None).unwrap().confirmation;

    // With the owner: the card closes, and another customer can take the time.
    let mut w = world();
    assert!(asked(w.take(&event)));
    assert_eq!(cancelled(&mut w), MessageFate::Stopped);
    assert!(w.ask.pending().is_empty());
    assert!(matches!(
        w.take(&event),
        Err(TakeError::Held(Hold::Cancelled))
    ));
    assert!(asked(w.take(&request("req-b", "cust-b", TEN))));
    // A cancelled booking does not come back after a restart.
    w.restart();
    assert!(matches!(
        w.take(&event),
        Err(TakeError::Held(Hold::Cancelled))
    ));

    // Still counting down.
    let mut w = world();
    assert!(asked(w.take(&event)));
    w.approve_all();
    assert_eq!(cancelled(&mut w), MessageFate::Stopped);
    assert_eq!(cancelled(&mut w), MessageFate::NoneWaiting);
    assert!(w.sweep().is_empty());

    // Already sent: the owner is told.
    let mut w = world();
    assert!(asked(w.take(&event)));
    w.approve_all();
    w.sweep();
    assert_eq!(cancelled(&mut w), MessageFate::MayBeOut);
}

#[test]
fn a_cancel_also_stops_a_confirmation_queued_again() {
    let mut w = world();
    assert!(asked(w.take(&request("req-a", "cust-a", TEN))));
    let key = w.ask.pending()[0].key.clone();
    w.approve_all();
    let mut unsure = MockConnector::new().then(Behavior::Unknown);
    common::sweep_in_covering_scope(
        &mut w.outbox,
        &mut w.ledger,
        &w.scanner,
        Some(NOW + 601),
        SUITE,
        &mut unsure,
    )
    .unwrap();
    assert_eq!(unsure.calls().len(), 1);
    let mut desk = UnknownDesk::new();
    desk.raise(&w.outbox, &w.ledger, &key).unwrap();
    w.now = NOW + 4_000;
    let reply = Reply {
        key: &key,
        role: Role::Owner,
        answer: UnknownAnswer::SendItAgain,
    };
    desk.answer(&mut w.outbox, &mut w.ledger, &w.scanner, Some(w.now), reply)
        .unwrap();

    let cancelled = w.changes().cancel("req-a", None).unwrap();
    // The first one may have arrived; the second must not leave.
    assert_eq!(cancelled.confirmation, MessageFate::MayBeOut);
    assert!(w.sweep().is_empty());
}

#[test]
fn a_move_stops_the_old_time_and_the_offers_follow_the_book() {
    let mut w = world();
    let event = request("req-a", "cust-a", TEN);
    assert!(asked(w.take(&event)));
    let moved = w.changes().move_to("req-a", slot(TEN + HOUR), &[]).unwrap();
    assert!(matches!(
        moved,
        Moved::Moved {
            confirmation: MessageFate::Stopped,
            ..
        }
    ));
    assert!(w.ask.pending().is_empty());
    assert!(matches!(w.take(&event), Err(TakeError::Held(Hold::Moved))));
    let offered = [slot(TEN), slot(TEN + HOUR), slot(TEN + 2 * HOUR)];
    assert_eq!(
        w.desks().free_times(&offered).unwrap(),
        [slot(TEN), slot(TEN + 2 * HOUR)]
    );
    assert!(asked(w.take(&request("req-b", "cust-b", TEN))));
}

#[test]
fn the_owners_own_calendar_entry_and_unset_hours_block_a_booking() {
    let mut w = world();
    w.calendar.seed(
        CalendarSlot {
            date: "2027-01-16".into(),
            start: 10 * 60,
            end: 11 * 60,
        },
        "Dentist",
    );
    let Ok(Taken::Unavailable(free)) = w.take(&request("req-a", "cust-a", TEN)) else {
        panic!("booked over the owner's own entry");
    };
    assert_eq!(free, [slot(TEN + HOUR), slot(TEN + 2 * HOUR)]);

    let mut w = world();
    w.hours = ApprovedHours::new();
    assert!(matches!(
        w.take(&request("req-a", "cust-a", TEN)),
        Err(TakeError::Calendar(CalendarRefusal::NoApprovedHours))
    ));
    assert!(w.bookings.get("req-a").unwrap().is_none());
}

#[test]
fn a_failed_record_write_at_any_step_is_finished_by_taking_again() {
    let event = request("req-a", "cust-a", TEN);
    for restart in [false, true] {
        let mut failures = 0;
        for write in 0..8 {
            let mut w = world();
            w.ledger.store_mut().fail_after = Some(write);
            failures += usize::from(w.take(&event).is_err());
            // The ledger stops writing after a failed write until it is opened again.
            let store = std::mem::take(w.ledger.store_mut());
            w.ledger = Ledger::open(FlakyStore {
                fail_after: None,
                ..store
            })
            .unwrap();
            if restart {
                w.restart();
            }
            assert!(asked_or_waiting(w.take(&event)), "write {write}");
            assert!(w.bookings.get("req-a").unwrap().is_some(), "write {write}");
            w.approve_all();
            assert_eq!(w.sweep().len(), 1, "write {write}");
        }
        // Booking, time record, check and question each have a write that can fail.
        assert!(failures >= 4, "{failures}");
    }
}
