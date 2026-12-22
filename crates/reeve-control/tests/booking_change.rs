//! T-CN-946: change or cancel a booking.
use reeve_control::booking_change::{
    Answered, CancelRule, Cancelled, ChangeError, Changes, DepositAnswer, Moved, Timing,
};
use reeve_control::booking_reminder::{self, Booking, BookingStatus, Consent, ReminderDesk};
use reeve_control::booking_slot::{BookingBook, BookingResult, Hold, Slot, TimeZone};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::order_confirm::MessageFate;
use reeve_control::outbox::{ItemStatus, Outbox};
use reeve_control::outbox_gate::AskDesk;
use reeve_control::role::Role;
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::Lang;

const PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-owner-1",
};
const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;
/// 2027-01-10 09:00 WIB.
const NOW: i64 = 1_799_546_400;
/// The same clock time two days later.
const SOON: i64 = NOW + 2 * DAY;
const VERSION: &str = "abababababababababababababababababababababababababababababababab";

struct World {
    book: BookingBook,
    rule: CancelRule,
    outbox: Outbox,
    ask: AskDesk,
    ledger: Ledger<MemoryStore>,
    scanner: PiiScanner,
    now: i64,
}

impl World {
    fn new(notice_hours: Option<u32>) -> World {
        let mut rule = CancelRule::new();
        if let Some(hours) = notice_hours {
            rule.set(Role::Owner, hours).unwrap();
        }
        World {
            book: BookingBook::default(),
            rule,
            outbox: Outbox::new(),
            ask: AskDesk::new(),
            ledger: Ledger::open(MemoryStore::default()).unwrap(),
            scanner: PiiScanner::new([] as [&str; 0]),
            now: NOW,
        }
    }

    /// The process starts again: only the ledger survives.
    fn restart(&mut self) {
        self.book = BookingBook::default();
        self.outbox = Outbox::new();
    }

    fn changes(&mut self) -> Changes<'_, MemoryStore> {
        Changes {
            book: &self.book,
            rule: &self.rule,
            outbox: &mut self.outbox,
            ask: &mut self.ask,
            ledger: &mut self.ledger,
            scanner: &self.scanner,
            now: Some(self.now),
        }
    }

    fn book(&mut self, id: &str, start: i64) -> BookingResult {
        let slot = slot(start);
        let booking = Booking {
            alias: "cust-01".into(),
            date: slot.display().unwrap()[..10].into(),
            status: BookingStatus::Booked,
            consent: Consent::Given,
            lang: Lang::English,
        };
        self.book.book(
            id,
            booking,
            slot,
            &[],
            Some(self.now),
            &mut self.ledger,
            &self.scanner,
        )
    }

    fn cancel(&mut self, id: &str, deposit: Option<u64>) -> Cancelled {
        self.changes().cancel(id, deposit).unwrap()
    }

    fn answer(&mut self, answer: DepositAnswer) -> Result<Answered, ChangeError> {
        self.changes()
            .answer_deposit("b1", 150_000, answer, Role::Owner, Some(PASSKEY))
    }

    fn start_of(&self, id: &str) -> i64 {
        self.book.get(id).unwrap().unwrap().1.start_utc
    }

    fn receipts(&self) -> usize {
        let entries = self.ledger.store().entries().unwrap();
        verify(&entries).unwrap();
        entries.len()
    }

    /// Stages the reminder that goes the day before `id`.
    fn remind(&mut self, id: &str) {
        let (booking, slot) = self.book.get(id).unwrap().unwrap();
        let mut desk = ReminderDesk::new();
        desk.set(booking_reminder::ReminderTemplate::proposed(Lang::English));
        let now = Some(u64::try_from(slot.start_utc - DAY).unwrap());
        desk.approve_text(
            &mut self.ledger,
            &self.scanner,
            now,
            Role::Owner,
            Some(PASSKEY),
            Lang::English,
        )
        .unwrap();
        booking_reminder::remind(
            &desk,
            &mut self.outbox,
            &mut self.ledger,
            &self.scanner,
            now,
            "run-1",
            VERSION,
            &booking,
        )
        .unwrap();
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

fn advised(cancelled: &Cancelled) -> String {
    let choices = cancelled.ask.unwrap().choices(Lang::English);
    let mut marked = choices.iter().filter(|(_, c)| c.recommended);
    let label = marked.next().unwrap().1.label.clone();
    assert!(marked.next().is_none());
    label
}

#[test]
fn cancel_in_time_frees_the_slot_and_the_refund_still_waits_for_the_owner() {
    let mut w = World::new(Some(24));
    assert_eq!(w.book("b1", SOON), BookingResult::Booked);

    let done = w.cancel("b1", Some(150_000));
    assert_eq!(done.timing, Timing::InTime);
    assert_eq!(advised(&done), "Refund");
    assert_eq!(
        done.ask.unwrap().question(Lang::English),
        "Refund this deposit of Rp150,000? The customer cancelled in time."
    );
    assert_eq!(w.book("b2", SOON), BookingResult::Booked);

    // Only the owner or a manager, with a passkey, can answer.
    let staff = w.changes().answer_deposit(
        "b1",
        150_000,
        DepositAnswer::Refund,
        Role::Staff,
        Some(PASSKEY),
    );
    assert_eq!(staff, Err(ChangeError::NotAllowed));
    let bare = w
        .changes()
        .answer_deposit("b1", 150_000, DepositAnswer::Refund, Role::Owner, None);
    assert_eq!(bare, Err(ChangeError::NoPasskey));
    assert!(w.cancel("b1", Some(150_000)).ask.is_some());
    assert_eq!(w.answer(DepositAnswer::Refund), Ok(Answered::Recorded));
}

#[test]
fn cancel_twice_changes_nothing_and_keeps_the_first_answer_to_timing() {
    let mut w = World::new(Some(24));
    w.book("b1", SOON);
    let first = w.cancel("b1", Some(150_000));
    let receipts = w.receipts();

    // The second request arrives when it would no longer be in time.
    w.now = SOON - HOUR;
    let second = w.cancel("b1", Some(150_000));
    assert!(second.already);
    assert_eq!((second.timing, second.ask), (Timing::InTime, first.ask));
    assert_eq!(w.receipts(), receipts);

    let other_amount = w.changes().cancel("b1", Some(1_000));
    assert_eq!(other_amount, Err(ChangeError::Held(Hold::Invalid)));
}

#[test]
fn late_or_no_rule_still_asks_and_no_deposit_asks_nothing() {
    let mut late = World::new(Some(72));
    late.book("b1", SOON);
    let done = late.cancel("b1", Some(150_000));
    assert_eq!(
        (done.timing, advised(&done).as_str()),
        (Timing::Late, "Keep it")
    );

    let mut unset = World::new(None);
    unset.book("b1", SOON);
    let done = unset.cancel("b1", Some(150_000));
    assert_eq!(
        (done.timing, advised(&done).as_str()),
        (Timing::NoRule, "Not yet")
    );

    let mut none = World::new(Some(24));
    none.book("b1", SOON);
    assert_eq!(none.cancel("b1", None).ask, None);

    let mut exact = World::new(Some(48));
    exact.book("b1", SOON);
    assert_eq!(exact.cancel("b1", None).timing, Timing::InTime);
}

#[test]
fn after_a_restart_the_cancel_and_the_deposit_answer_still_hold() {
    let mut w = World::new(Some(24));
    w.book("b1", SOON);
    let first = w.cancel("b1", Some(150_000));

    w.restart();
    // Loading the old record again does not bring the booking back.
    assert_eq!(w.book("b1", SOON), BookingResult::Held(Hold::Cancelled));
    let again = w.cancel("b1", Some(150_000));
    assert_eq!((again.already, again.ask), (true, first.ask));
    assert_eq!(w.answer(DepositAnswer::NotYet), Ok(Answered::StillOpen));
    assert_eq!(w.answer(DepositAnswer::Keep), Ok(Answered::Recorded));

    w.restart();
    assert_eq!(w.cancel("b1", Some(150_000)).ask, None);
    let receipts = w.receipts();
    assert_eq!(w.answer(DepositAnswer::Keep), Ok(Answered::AlreadyRecorded));
    assert_eq!(
        w.answer(DepositAnswer::Refund),
        Err(ChangeError::AlreadyDecided)
    );
    assert_eq!(w.receipts(), receipts);
}

#[test]
fn moving_onto_a_taken_time_keeps_the_old_one_booked() {
    let mut w = World::new(Some(24));
    w.book("b1", SOON);
    w.book("b2", SOON + 2 * HOUR);
    let free = slot(SOON + 4 * HOUR);

    let moved = w.changes().move_to(
        "b1",
        slot(SOON + 2 * HOUR),
        &[slot(SOON + 2 * HOUR), free.clone()],
    );
    assert_eq!(moved, Ok(Moved::Unavailable(vec![free])));
    assert_eq!(w.start_of("b1"), SOON);
    assert!(matches!(w.book("b3", SOON), BookingResult::Unavailable(_)));
}

#[test]
fn a_move_frees_the_old_time_once_and_holds_after_a_restart() {
    let mut w = World::new(Some(24));
    w.book("b1", SOON);
    let to = slot(SOON + DAY);
    let moved = w.changes().move_to("b1", to.clone(), &[]);
    assert!(matches!(moved, Ok(Moved::Moved { .. })));
    assert_eq!(w.start_of("b1"), SOON + DAY);
    assert!(matches!(
        w.book("b2", SOON + DAY),
        BookingResult::Unavailable(_)
    ));
    let receipts = w.receipts();
    let again = w.changes().move_to("b1", to, &[]);
    assert_eq!(again, Ok(Moved::AlreadyThere));
    assert_eq!(w.receipts(), receipts);
    assert_eq!(w.book("b3", SOON), BookingResult::Booked);

    w.restart();
    assert_eq!(w.book("b1", SOON), BookingResult::Held(Hold::Moved));
    // Another customer: the new time is still held, the one left behind is not.
    assert!(matches!(
        w.book("b4", SOON + DAY),
        BookingResult::Unavailable(_)
    ));
    assert_eq!(w.book("b1", SOON + DAY), BookingResult::AlreadyBooked);
}

#[test]
fn a_late_move_does_not_buy_an_in_time_cancel() {
    let mut w = World::new(Some(72));
    w.book("b1", SOON);
    w.changes()
        .move_to("b1", slot(SOON + 30 * DAY), &[])
        .unwrap();
    let done = w.cancel("b1", Some(150_000));
    assert_eq!(
        (done.timing, advised(&done).as_str()),
        (Timing::Late, "Keep it")
    );
}

#[test]
fn a_change_that_cannot_be_recorded_does_not_happen() {
    let mut w = World::new(Some(24));
    w.book("b1", SOON);
    w.ledger.store_mut().fail_writes = true;
    let moved = w.changes().move_to("b1", slot(SOON + DAY), &[]);
    assert_eq!(moved, Err(ChangeError::Held(Hold::Receipt)));
    let cancelled = w.changes().cancel("b1", None);
    assert_eq!(cancelled, Err(ChangeError::Held(Hold::Receipt)));
    let (booking, held) = w.book.get("b1").unwrap().unwrap();
    assert_eq!(
        (booking.status, held.start_utc),
        (BookingStatus::Booked, SOON)
    );

    w.ledger.store_mut().fail_writes = false;
    w.ledger.resume().unwrap();
    assert!(!w.cancel("b1", None).already);
}

#[test]
fn a_waiting_reminder_is_taken_back_unless_the_day_still_has_a_booking() {
    let mut w = World::new(Some(1));
    w.book("b1", SOON);
    w.remind("b1");
    w.now = SOON - DAY;
    assert!(!w.cancel("b1", None).reminder_may_go);
    assert_eq!(w.outbox.items()[0].status, ItemStatus::Undone);
    // A new booking that day gets its own reminder.
    w.book("b3", SOON);
    w.remind("b3");
    assert_eq!(w.outbox.items().len(), 2);
    assert_eq!(w.outbox.items()[1].status, ItemStatus::Staged);

    let mut two = World::new(Some(1));
    two.book("b1", SOON);
    two.book("b2", SOON + 2 * HOUR);
    two.remind("b1");
    two.now = SOON - DAY;
    two.cancel("b1", None);
    assert_eq!(two.outbox.items()[0].status, ItemStatus::Staged);

    let mut moved = World::new(Some(1));
    moved.book("b1", SOON);
    moved.remind("b1");
    moved.now = SOON - DAY;
    let done = moved.changes().move_to("b1", slot(SOON + DAY), &[]);
    assert_eq!(
        done,
        Ok(Moved::Moved {
            reminder_may_go: false,
            confirmation: MessageFate::NoneWaiting
        })
    );
    assert_eq!(moved.outbox.items()[0].status, ItemStatus::Undone);

    // Past its undo time the reminder can no longer be taken back, and the owner is told.
    let mut late = World::new(Some(1));
    late.book("b1", SOON);
    late.remind("b1");
    late.now = SOON - DAY + HOUR;
    assert!(late.cancel("b1", None).reminder_may_go);
    assert!(late.cancel("b1", None).reminder_may_go);
}

#[test]
fn after_a_restart_only_the_times_freed_before_it_are_free() {
    let mut w = World::new(Some(24));
    w.book("b1", SOON);
    w.book("b2", SOON + 2 * HOUR);
    w.cancel("b1", None);
    w.restart();
    assert_eq!(w.book("b3", SOON), BookingResult::Booked);
    assert!(matches!(
        w.book("b4", SOON + 2 * HOUR),
        BookingResult::Unavailable(_)
    ));
    // A move onto a time booked before the restart is refused.
    let moved = w.changes().move_to("b3", slot(SOON + 2 * HOUR), &[]);
    assert_eq!(moved, Ok(Moved::Unavailable(vec![])));
}
