//! T-CN-945: take a booking. Auditor check: two customers book one slot at once.

mod common;

use common::restart::{check_restarts, RestartWorld};

use reeve_connectors::{CredentialRef, FakePermissionStore};
use reeve_control::autonomy::{record_run, RunOutcome};
use reeve_control::booking_change::{CancelRule, Changes, Moved};
use reeve_control::booking_reminder::{
    remind, Booking, BookingStatus, Consent, ReminderDesk, ReminderTemplate,
};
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
use reeve_control::outbox::{Outbox, Queued};
use reeve_control::outbox_gate::{Answer, AskDesk, Submitted};
use reeve_control::role::Role;
use reeve_control::send_record::recover;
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
fn a_time_that_has_passed_is_refused_as_passed_even_when_it_is_outside_the_hours() {
    // T-VF-944: 07:00 today is both past and before the approved hours; the owner is told it has
    // passed, and nothing is booked.
    let mut w = world();
    let early = NOW as i64 - 8 * HOUR;
    let result = w.take(&request("req-past", "cust-a", early));
    assert!(
        matches!(result, Err(TakeError::Held(Hold::Past))),
        "{result:?}"
    );
    assert!(w.bookings.get("req-past").unwrap().is_none());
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
    // The restart emptied the book, and the time is still the first customer's.
    assert!(matches!(
        w.take(&request("req-b", "cust-b", TEN)),
        Ok(Taken::Unavailable(_))
    ));
    assert!(asked(w.take(&request("req-a", "cust-a", TEN))));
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

// ---- audit (Worker 7): the same bookings with and without a restart, and with a half-done cancel ----

#[derive(Debug)]
enum Step {
    /// The customer's request arrives: request id, customer, start.
    Take(&'static str, &'static str, i64),
    /// These requests arrive again, then the owner approves every open card.
    Approve(&'static [(&'static str, &'static str, i64)]),
    Cancel(&'static str),
    Move(&'static str, i64),
    /// The daily reminder run. All these bookings are tomorrow.
    Remind,
    /// Everything that is due goes out.
    Sweep,
}

/// Saved: the ledger, the queued messages, the owner's calendar, and the owner's own list of
/// bookings, which is what a caller loads a booking from.
struct Diary {
    w: World,
    list: std::collections::BTreeMap<&'static str, (&'static str, i64)>,
}

impl World {
    /// The program starts again and rebuilds the queue from the messages it kept.
    fn restart_with_queue(&mut self) {
        let items = self.outbox.items().to_vec();
        let back = recover(items, &mut self.ledger, &self.scanner, Some(self.now)).unwrap();
        assert!(back.held.is_empty() && back.cards.is_empty(), "{back:?}");
        self.bookings = Arc::default();
        self.ask = AskDesk::new();
        self.outbox = back.outbox;
    }

    fn load(&mut self, id: &str, alias: &str, start: i64) {
        let slot = slot(start);
        let booking = Booking {
            alias: alias.into(),
            date: slot.display().unwrap()[..10].into(),
            status: BookingStatus::Booked,
            consent: Consent::Given,
            lang: Lang::English,
        };
        self.bookings.book(
            id,
            booking,
            slot,
            &[],
            Some(self.now as i64),
            &mut self.ledger,
            &self.scanner,
        );
    }
}

impl Diary {
    fn take(&mut self, id: &'static str, alias: &'static str, start: i64) -> String {
        match self.w.take(&request(id, alias, start)) {
            Ok(Taken::Unavailable(free)) => {
                let free: Vec<_> = free.iter().filter_map(Slot::display).collect();
                format!("not free, but {free:?}")
            }
            Ok(done) => {
                self.list.entry(id).or_insert((alias, start));
                done.owner_message(Lang::English).into()
            }
            Err(why) => why.owner_message(Lang::English),
        }
    }

    fn remind(&mut self) -> Vec<String> {
        let ids: Vec<_> = self.list.keys().copied().collect();
        ids.iter().for_each(|id| self.load(id));
        let mut desk = ReminderDesk::new();
        desk.set(ReminderTemplate::proposed(Lang::English));
        let w = &mut self.w;
        let mut queued = Vec::new();
        for id in ids {
            let Some((booking, _)) = w.bookings.get(id).unwrap() else {
                continue;
            };
            if booking.status != BookingStatus::Booked {
                continue;
            }
            let got = remind(
                &desk,
                &mut w.outbox,
                &mut w.ledger,
                &w.scanner,
                Some(w.now),
                "run-reminder",
                VERSION,
                &booking,
            )
            .unwrap();
            if matches!(got, Queued::New(_)) {
                queued.push(format!("reminder for {}", booking.alias));
            }
        }
        queued
    }

    fn load(&mut self, id: &str) {
        if self.w.bookings.get(id).unwrap().is_none() {
            let (alias, start) = self.list[id];
            self.w.load(id, alias, start);
        }
    }
}

impl RestartWorld for Diary {
    type Step = Step;

    fn new() -> Self {
        let mut w = world();
        let mut desk = ReminderDesk::new();
        desk.set(ReminderTemplate::proposed(Lang::English));
        let passkey = PasskeyRecord {
            credential_id: "cred-fake-owner-1",
        };
        desk.approve_text(
            &mut w.ledger,
            &w.scanner,
            Some(NOW),
            Role::Owner,
            Some(passkey),
            Lang::English,
        )
        .unwrap();
        Diary {
            w,
            list: Default::default(),
        }
    }

    fn restarted(mut self) -> Self {
        self.w.restart_with_queue();
        self
    }

    fn step(&mut self, step: &Step) -> Vec<String> {
        match step {
            Step::Take(id, alias, start) => vec![self.take(id, alias, *start)],
            Step::Approve(requests) => {
                for (id, alias, start) in *requests {
                    self.take(id, alias, *start);
                }
                self.w.approve_all();
                vec![]
            }
            Step::Remind => self.remind(),
            Step::Cancel(id) => {
                self.load(id);
                vec![format!("{:?}", self.w.changes().cancel(id, None))]
            }
            Step::Move(id, start) => {
                self.load(id);
                let moved = self.w.changes().move_to(id, slot(*start), &[]);
                if matches!(moved, Ok(Moved::Moved { .. })) {
                    self.list.get_mut(id).unwrap().1 = *start;
                }
                vec![format!("{moved:?}")]
            }
            // The order of messages to different customers does not matter.
            Step::Sweep => {
                let mut sent = self.w.sweep();
                sent.sort();
                sent
            }
        }
    }

    /// An open card is lost in a restart and asked again; `outbox_gate.rs` tests that.
    fn open(&self) -> Vec<String> {
        vec![]
    }
}

#[test]
fn bookings_go_the_same_with_a_restart_at_any_point() {
    use Step::{Approve, Cancel, Move, Remind, Sweep, Take};
    let steps = [
        Take("req-a", "cust-a", TEN),
        Take("req-b", "cust-b", TEN),
        Take("req-b2", "cust-b", TEN + HOUR),
        Approve(&[("req-a", "cust-a", TEN), ("req-b2", "cust-b", TEN + HOUR)]),
        Remind,
        Cancel("req-a"),
        Remind,
        Sweep,
        Take("req-a", "cust-a", TEN),
        Take("req-c", "cust-c", TEN),
        Move("req-b2", TEN),
        Move("req-b2", TEN + 2 * HOUR),
        Take("req-d", "cust-d", TEN + HOUR),
        Take("req-a2", "cust-a", TEN + 3 * HOUR),
        Remind,
        Remind,
        Approve(&[
            ("req-c", "cust-c", TEN),
            ("req-d", "cust-d", TEN + HOUR),
            ("req-a2", "cust-a", TEN + 3 * HOUR),
        ]),
        Sweep,
        Take("req-b2", "cust-b", TEN + HOUR),
        Take("req-c", "cust-c", TEN),
        Cancel("req-a"),
        Cancel("req-b2"),
        Take("req-e", "cust-e", TEN + 2 * HOUR),
        Sweep,
    ];
    check_restarts::<Diary>(&steps, &[]);
    // The steps are worth comparing.
    let mut d = Diary::new();
    let seen: Vec<_> = steps.iter().map(|s| d.step(s)).collect();
    assert_eq!(seen[4], ["reminder for cust-a", "reminder for cust-b"]);
    assert!(seen[6].is_empty());
    // Only the customer who still has a booking hears about it.
    assert_eq!(seen[7].len(), 2, "{seen:#?}");
    // The new booking after the cancel gets its own reminder, once.
    let fresh = [
        "reminder for cust-a",
        "reminder for cust-c",
        "reminder for cust-d",
    ];
    let mut again = seen[14].clone();
    again.sort();
    assert_eq!(again, fresh);
    assert!(seen[15].is_empty());
    assert_eq!(seen[17].len(), 6, "{seen:#?}");
    assert!(seen[23].is_empty(), "{seen:#?}");
}

#[test]
fn a_cancel_cut_off_halfway_still_takes_the_confirmation_back_after_a_restart() {
    let mut w = world();
    assert!(asked(w.take(&request("req-a", "cust-a", TEN))));
    w.approve_all();
    // The cancel is written down, the taking back of the confirmation is not.
    w.ledger.store_mut().fail_after = Some(1);
    let cut = w.changes().cancel("req-a", None).unwrap();
    assert_eq!(cut.confirmation, MessageFate::MayBeOut);
    w.ledger.resume().unwrap();
    w.restart_with_queue();

    let again = w.changes().cancel("req-a", None).unwrap();
    assert!(again.already);
    assert_eq!(again.confirmation, MessageFate::Stopped);
    assert!(w.sweep().is_empty(), "a cancelled booking was confirmed");
}

#[test]
fn a_move_cut_off_halfway_still_takes_the_old_confirmation_back() {
    for restart in [false, true] {
        let mut w = world();
        assert!(asked(w.take(&request("req-a", "cust-a", TEN))));
        w.approve_all();
        w.ledger.store_mut().fail_after = Some(1);
        let to = slot(TEN + HOUR);
        let cut = w.changes().move_to("req-a", to.clone(), &[]).unwrap();
        assert!(matches!(
            cut,
            Moved::Moved {
                confirmation: MessageFate::MayBeOut,
                ..
            }
        ));
        w.ledger.resume().unwrap();
        if restart {
            w.restart_with_queue();
            w.load("req-a", "cust-a", TEN + HOUR);
        }
        let again = w.changes().move_to("req-a", to.clone(), &[]).unwrap();
        assert!(matches!(
            again,
            Moved::Moved {
                confirmation: MessageFate::Stopped,
                ..
            }
        ));
        let third = w.changes().move_to("req-a", to, &[]).unwrap();
        assert_eq!(third, Moved::AlreadyThere);
        assert!(w.sweep().is_empty(), "the old time was confirmed");
    }
    // A booking that never moved keeps its confirmation.
    let mut w = world();
    assert!(asked(w.take(&request("req-a", "cust-a", TEN))));
    w.approve_all();
    let same = w.changes().move_to("req-a", slot(TEN), &[]).unwrap();
    assert_eq!(same, Moved::AlreadyThere);
    assert_eq!(w.sweep().len(), 1);
}

#[test]
fn midnight_in_each_zone_is_one_time_in_the_book_and_the_message_names_the_zone() {
    // 2027-01-16 00:30 WITA is 2027-01-15 23:30 WIB, and 01:30 WIT.
    let start = TEN - 10 * HOUR - HOUR / 2;
    for (zone, shown) in [
        (TimeZone::Wib, "2027-01-15 23:30 WIB"),
        (TimeZone::Wita, "2027-01-16 00:30 WITA"),
        (TimeZone::Wit, "2027-01-16 01:30 WIT"),
    ] {
        let mut w = world();
        w.hours = ApprovedHours::new();
        w.hours.set(Role::Owner, 0, 24 * 60).unwrap();
        let near = Slot {
            timezone: zone,
            length_minutes: 30,
            ..slot(start)
        };
        let first = Request {
            slot: near.clone(),
            ..request("req-a", "cust-a", start)
        };
        assert!(asked(w.take(&first)));
        for other in [TimeZone::Wib, TimeZone::Wita, TimeZone::Wit] {
            let second = Request {
                slot: Slot {
                    timezone: other,
                    ..near.clone()
                },
                ..request("req-b", "cust-b", start)
            };
            assert!(matches!(w.take(&second), Ok(Taken::Unavailable(_))));
        }
        w.approve_all();
        let sent = w.sweep();
        assert!(sent[0].contains(shown), "{}", sent[0]);
    }
}

#[test]
fn a_room_written_with_a_space_is_the_same_room() {
    let mut w = world();
    assert!(asked(w.take(&request("req-a", "cust-a", TEN))));
    let second = Request {
        slot: Slot {
            owner: "room ".into(),
            ..slot(TEN)
        },
        ..request("req-b", "cust-b", TEN)
    };
    let got = w.take(&second);
    assert!(!matches!(got, Ok(Taken::Confirming(_))), "{got:?}");
}
