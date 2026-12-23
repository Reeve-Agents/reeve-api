//! T-VF-944: tests that close the gaps a planted defect found in the INC-4 mock connectors and
//! booking code. Each test here failed to exist when its planted defect (see
//! `docs/06-design/delivery/INC-4-planted-defects.md`) was run, so the defect survived.
//!
//! Every value is invented. No network, no real message, no model call.

mod common;

use reeve_connectors::{CredentialRef, FakePermissionStore};
use reeve_control::booking_change::{CancelRule, ChangeError, Changes, DepositAnswer};
use reeve_control::booking_reminder::{Booking, BookingStatus, Consent};
use reeve_control::booking_slot::{BookingBook, BookingResult, Hold, Slot, TimeZone};
use reeve_control::calendar_boundary::{
    consent_request as calendar_consent, ApprovedHours, CalendarBoundary, CalendarRefusal,
    MockCalendar, Slot as DaySlot,
};
use reeve_control::connector_consent::grant_consent;
use reeve_control::dispatch::Outgoing;
use reeve_control::files_boundary::{
    consent_request as files_consent, FileRefusal, FilesBoundary, FolderGrants, MockDrive,
};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::memory_facts::ReceiptBook;
use reeve_control::outbox::Outbox;
use reeve_control::outbox_gate::AskDesk;
use reeve_control::role::Role;
use reeve_receipts::{Entry, Ledger, MemoryStore, PiiScanner, Store, StoreError};
use reeve_verify::{ExternalPseudonymiser, Lang};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-fake-owner-1",
};
const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;
/// 2027-01-10 09:00 WIB.
const NOW: i64 = 1_799_546_400;

fn scanner() -> PiiScanner {
    PiiScanner::new([] as [&str; 0])
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).unwrap()
}

fn slot_of(owner: &str, start: i64, minutes: u32) -> Slot {
    Slot {
        owner: owner.into(),
        start_utc: start,
        length_minutes: minutes,
        timezone: TimeZone::Wib,
    }
}

fn room(start: i64) -> Slot {
    slot_of("room", start, 60)
}

fn booking_for(slot: &Slot, alias: &str) -> Booking {
    Booking {
        alias: alias.into(),
        date: slot.display().unwrap()[..10].into(),
        status: BookingStatus::Booked,
        consent: Consent::Given,
        lang: Lang::English,
    }
}

fn book(
    book: &BookingBook,
    ledger: &mut Ledger<MemoryStore>,
    id: &str,
    slot: Slot,
    alternatives: &[Slot],
    now: i64,
) -> BookingResult {
    let booking = booking_for(&slot, "cust-01");
    book.book(
        id,
        booking,
        slot,
        alternatives,
        Some(now),
        ledger,
        &scanner(),
    )
}

// ---- booking slot (T-CN-940) -------------------------------------------------------------

#[test]
fn a_time_that_has_passed_cannot_be_booked() {
    let b = BookingBook::default();
    let mut l = ledger();
    let past = room(NOW - HOUR);
    assert_eq!(
        book(&b, &mut l, "p1", past, &[], NOW),
        BookingResult::Held(Hold::Past)
    );
    assert!(b.get("p1").unwrap().is_none());
}

#[test]
fn a_booking_whose_date_is_not_the_date_of_its_time_is_refused() {
    let b = BookingBook::default();
    let mut l = ledger();
    let slot = room(NOW + DAY);
    let mut wrong = booking_for(&slot, "cust-01");
    wrong.date = "2000-01-01".into();
    let result = b.book("d1", wrong, slot, &[], Some(NOW), &mut l, &scanner());
    assert_eq!(result, BookingResult::Held(Hold::Invalid));
    assert!(b.get("d1").unwrap().is_none());
}

#[test]
fn a_time_with_no_length_is_refused() {
    let b = BookingBook::default();
    let mut l = ledger();
    let empty = slot_of("room", NOW + DAY, 0);
    assert_eq!(
        book(&b, &mut l, "z1", empty, &[], NOW),
        BookingResult::Held(Hold::Invalid)
    );
}

#[test]
fn free_times_never_include_one_that_has_passed() {
    let b = BookingBook::default();
    let l = ledger();
    let offered = [room(NOW - HOUR), room(NOW + HOUR)];
    assert_eq!(b.open(&offered, NOW, &l).unwrap(), vec![room(NOW + HOUR)]);
}

#[test]
fn another_room_is_never_offered_as_a_new_time() {
    let b = BookingBook::default();
    let mut l = ledger();
    assert_eq!(
        book(&b, &mut l, "a", room(NOW + DAY), &[], NOW),
        BookingResult::Booked
    );
    let other_room = slot_of("other-room", NOW + 2 * DAY, 60);
    let same_room = room(NOW + 3 * DAY);
    let result = book(
        &b,
        &mut l,
        "b",
        room(NOW + DAY),
        &[other_room, same_room.clone()],
        NOW,
    );
    assert_eq!(result, BookingResult::Unavailable(vec![same_room]));
}

#[test]
fn after_a_restart_a_time_in_the_receipts_is_not_offered_as_a_new_time() {
    let mut l = ledger();
    let first = BookingBook::default();
    assert_eq!(
        book(&first, &mut l, "a", room(NOW + DAY), &[], NOW),
        BookingResult::Booked
    );
    assert_eq!(
        book(&first, &mut l, "x", room(NOW + 2 * DAY), &[], NOW),
        BookingResult::Booked
    );
    // The program starts again: only the receipts are left.
    let restarted = BookingBook::default();
    let held_in_receipts = room(NOW + 2 * DAY);
    let free = room(NOW + 3 * DAY);
    let result = book(
        &restarted,
        &mut l,
        "c",
        room(NOW + DAY),
        &[held_in_receipts, free.clone()],
        NOW,
    );
    assert_eq!(result, BookingResult::Unavailable(vec![free]));
}

// ---- change or cancel (T-CN-946) ---------------------------------------------------------

struct Desk {
    book: BookingBook,
    rule: CancelRule,
    outbox: Outbox,
    ask: AskDesk,
    ledger: Ledger<MemoryStore>,
    scanner: PiiScanner,
}

impl Desk {
    fn new() -> Desk {
        let mut rule = CancelRule::new();
        rule.set(Role::Owner, 24).unwrap();
        Desk {
            book: BookingBook::default(),
            rule,
            outbox: Outbox::new(),
            ask: AskDesk::new(),
            ledger: ledger(),
            scanner: scanner(),
        }
    }

    fn changes(&mut self, now: i64) -> Changes<'_, MemoryStore> {
        Changes {
            book: &self.book,
            rule: &self.rule,
            outbox: &mut self.outbox,
            ask: &mut self.ask,
            ledger: &mut self.ledger,
            scanner: &self.scanner,
            now: Some(now),
        }
    }

    fn booked(&mut self, id: &str, start: i64) {
        assert_eq!(
            book(&self.book, &mut self.ledger, id, room(start), &[], NOW),
            BookingResult::Booked
        );
    }
}

#[test]
fn a_booking_that_has_started_cannot_be_cancelled() {
    let mut d = Desk::new();
    d.booked("b1", NOW + HOUR);
    let started = NOW + 2 * HOUR;
    assert_eq!(
        d.changes(started).cancel("b1", None).err(),
        Some(ChangeError::Held(Hold::Past))
    );
}

#[test]
fn a_booking_cannot_be_moved_to_a_time_that_has_passed() {
    let mut d = Desk::new();
    d.booked("b1", NOW + 2 * DAY);
    let result = d.changes(NOW).move_to("b1", room(NOW - HOUR), &[]);
    assert_eq!(result.err(), Some(ChangeError::Held(Hold::Past)));
    assert_eq!(d.book.get("b1").unwrap().unwrap().1, room(NOW + 2 * DAY));
}

#[test]
fn staff_and_viewers_cannot_set_the_free_cancel_time_but_a_manager_can() {
    let mut rule = CancelRule::new();
    assert_eq!(rule.set(Role::Staff, 24), Err(ChangeError::NotAllowed));
    assert_eq!(rule.set(Role::Viewer, 24), Err(ChangeError::NotAllowed));
    assert_eq!(rule.set(Role::Manager, 24), Ok(()));
}

#[test]
fn a_refund_cannot_be_answered_for_a_booking_that_had_no_deposit() {
    let mut d = Desk::new();
    d.booked("b1", NOW + 3 * DAY);
    let done = d.changes(NOW).cancel("b1", None).unwrap();
    assert!(done.ask.is_none(), "no deposit, so no refund question");
    let answer =
        d.changes(NOW)
            .answer_deposit("b1", 0, DepositAnswer::Refund, Role::Owner, Some(PASSKEY));
    assert_eq!(answer.err(), Some(ChangeError::Held(Hold::Invalid)));
}

// ---- calendar (T-CN-944) -----------------------------------------------------------------

const CAL_NOW: u64 = 1_800_000_000;
const CAL_DAY: &str = "2027-02-01";

fn day_slot(start_minute: u16, end_minute: u16) -> DaySlot {
    DaySlot {
        date: CAL_DAY.into(),
        start: start_minute,
        end: end_minute,
    }
}

#[test]
fn an_event_that_ends_a_little_after_closing_is_not_created() {
    let scanner = PiiScanner::new(["Ani Contoh"]);
    let mut store = FakePermissionStore::default();
    let mut ledger = ledger();
    grant_consent(
        &mut store,
        &mut ledger,
        &scanner,
        Some(CAL_NOW),
        Role::Owner,
        Some(PASSKEY),
        &calendar_consent(),
        CredentialRef::new("vault-ref:calendar-fake-1").unwrap(),
        &["wf-1"],
    )
    .unwrap();
    let mut hours = ApprovedHours::new();
    hours.set(Role::Owner, 9 * 60, 17 * 60).unwrap();
    let mut calendar = MockCalendar::new();
    let mut cal = CalendarBoundary {
        calendar: &mut calendar,
        hours: &hours,
        store: &store,
        book: ReceiptBook {
            ledger: &mut ledger,
            scanner: &scanner,
            now: Some(CAL_NOW + 5),
        },
        workflow_id: "wf-1",
    };
    let over = day_slot(16 * 60, 17 * 60 + 20);
    assert_eq!(cal.is_free(&over), Ok(false));
    assert_eq!(
        cal.create("booking-1", over, "Visit"),
        Err(CalendarRefusal::OutsideHours)
    );
    // The last minute that is allowed still works.
    assert!(cal
        .create("booking-2", day_slot(16 * 60, 17 * 60), "Visit")
        .is_ok());
    assert_eq!(calendar.len(), 1);
}

// ---- files (T-CN-942) --------------------------------------------------------------------

/// A store that stops writing when its switch is turned on.
#[derive(Debug, Default)]
struct SwitchStore {
    inner: MemoryStore,
    broken: Arc<AtomicBool>,
}

impl Store for SwitchStore {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        self.inner.entries()
    }

    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        if self.broken.load(Ordering::SeqCst) {
            return Err(StoreError::Io("write refused (test)".into()));
        }
        self.inner.write(entry)
    }
}

#[test]
fn a_file_is_not_read_when_the_receipt_cannot_be_written() {
    let scanner = PiiScanner::new(["Ani Contoh"]);
    let broken = Arc::new(AtomicBool::new(false));
    let mut ledger = Ledger::open(SwitchStore {
        inner: MemoryStore::default(),
        broken: broken.clone(),
    })
    .unwrap();
    let mut store = FakePermissionStore::default();
    grant_consent(
        &mut store,
        &mut ledger,
        &scanner,
        Some(CAL_NOW),
        Role::Owner,
        Some(PASSKEY),
        &files_consent(),
        CredentialRef::new("vault-ref:files-fake-1").unwrap(),
        &["wf-1"],
    )
    .unwrap();
    let mut drive = MockDrive::new();
    drive.add_folder("fld-prices", 10_000);
    drive.put("fld-prices", "prices.csv", "item,price\nbread,12000\n");
    let mut grants = FolderGrants::new();
    grants.grant_read("fld-prices");
    let pseudo = ExternalPseudonymiser::new();
    broken.store(true, Ordering::SeqCst);
    let mut files = FilesBoundary {
        drive: &mut drive,
        grants: &grants,
        store: &store,
        ledger: &mut ledger,
        scanner: &scanner,
        pseudonymiser: &pseudo,
        now: Some(CAL_NOW + 5),
        workflow_id: "wf-1",
    };
    // No receipt, no action: the owner gets a plain refusal and no text.
    let read = files.read("fld-prices", "prices.csv");
    assert_eq!(read, Err(FileRefusal::ReceiptFailed));
    let listed = files.list("fld-prices");
    assert_eq!(listed.err(), Some(FileRefusal::ReceiptFailed));
}

// ---- scope proof (BR-031) ----------------------------------------------------------------

#[test]
fn a_scope_proof_covers_one_channel_one_message_one_person_and_one_step() {
    let msg = Outgoing {
        idempotency_key: "idem_a",
        tenant_alias: "sheet-1",
        action_class: "other",
        text: "one approved text",
    };
    let proof = common::proof_for(&msg, "sheets");
    assert!(proof.covers("sheets", "idem_a", "sheet-1", "other"));
    assert!(
        !proof.covers("files", "idem_a", "sheet-1", "other"),
        "channel"
    );
    assert!(
        !proof.covers("sheets", "idem_b", "sheet-1", "other"),
        "message"
    );
    assert!(
        !proof.covers("sheets", "idem_a", "sheet-2", "other"),
        "person"
    );
    assert!(
        !proof.covers("sheets", "idem_a", "sheet-1", "always_ask"),
        "step"
    );
}
