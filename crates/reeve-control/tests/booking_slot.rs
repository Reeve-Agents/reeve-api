//! T-CN-940: concurrent booking and time-zone boundary audit.
use reeve_control::booking_reminder::{Booking, BookingStatus, Consent};
use reeve_control::booking_slot::{BookingBook, BookingResult, Hold, Slot, TimeZone};
use reeve_receipts::{append_checked, Body, DecisionBody, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::Lang;
use std::sync::{Arc, Barrier};
fn scanner() -> PiiScanner {
    PiiScanner::new([] as [&str; 0])
}
fn booking(alias: &str, date: &str) -> Booking {
    Booking {
        alias: alias.into(),
        date: date.into(),
        status: BookingStatus::Booked,
        consent: Consent::Given,
        lang: Lang::English,
    }
}
fn slot(start: i64, minutes: u32, zone: TimeZone) -> Slot {
    Slot {
        owner: "room".into(),
        start_utc: start,
        length_minutes: minutes,
        timezone: zone,
    }
}
fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).unwrap()
}
#[test]
fn same_instant_in_two_zones_and_midnight_crossing_are_one_slot() {
    let book = BookingBook::default();
    let mut ledger = ledger();
    let sc = scanner();
    let wib = slot(59_400, 60, TimeZone::Wib);
    let wita = slot(59_400, 60, TimeZone::Wita);
    assert_eq!(wib.display().unwrap(), "1970-01-01T23:30:00 WIB");
    assert_eq!(wita.display().unwrap(), "1970-01-02T00:30:00 WITA");
    assert_eq!(
        book.book(
            "first",
            booking("a", "1970-01-01"),
            wib,
            &[],
            Some(0),
            &mut ledger,
            &sc
        ),
        BookingResult::Booked
    );
    assert_eq!(
        book.book(
            "second",
            booking("b", "1970-01-02"),
            wita,
            &[],
            Some(0),
            &mut ledger,
            &sc
        ),
        BookingResult::Unavailable(vec![])
    );
    assert!(matches!(TimeZone::parse("other"), Err(Hold::Zone)));
}
#[test]
fn two_threads_compete_for_one_slot() {
    let book = Arc::new(BookingBook::default());
    let gate = Arc::new(Barrier::new(2));
    let handles: Vec<_> = ["a", "b"]
        .into_iter()
        .map(|id| {
            let book = book.clone();
            let gate = gate.clone();
            std::thread::spawn(move || {
                let mut ledger = ledger();
                gate.wait();
                book.book(
                    id,
                    booking(id, "1970-01-01"),
                    slot(60_000, 30, TimeZone::Wib),
                    &[],
                    Some(0),
                    &mut ledger,
                    &scanner(),
                )
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(
        results
            .iter()
            .filter(|r| **r == BookingResult::Booked)
            .count(),
        1
    );
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, BookingResult::Unavailable(_)))
            .count(),
        1
    );
}
#[test]
fn alternatives_exclude_past_conflicts_and_overlap_but_allow_back_to_back() {
    let book = BookingBook::default();
    let mut ledger = ledger();
    let sc = scanner();
    assert_eq!(
        book.book(
            "one",
            booking("a", "1970-01-01"),
            slot(10_000, 30, TimeZone::Wib),
            &[],
            Some(5_000),
            &mut ledger,
            &sc
        ),
        BookingResult::Booked
    );
    let candidates = [
        slot(4_999, 10, TimeZone::Wib),
        slot(10_200, 10, TimeZone::Wib),
        slot(11_800, 10, TimeZone::Wib),
        slot(15_400, 10, TimeZone::Wita),
    ];
    let result = book.book(
        "two",
        booking("b", "1970-01-01"),
        slot(10_000, 60, TimeZone::Wib),
        &candidates,
        Some(5_000),
        &mut ledger,
        &sc,
    );
    assert_eq!(
        result,
        BookingResult::Unavailable(vec![candidates[3].clone()])
    );
    assert_eq!(
        book.book(
            "three",
            booking("c", "1970-01-01"),
            slot(11_800, 30, TimeZone::Wib),
            &[],
            Some(5_000),
            &mut ledger,
            &sc
        ),
        BookingResult::Booked
    );
}
#[test]
fn receipt_failure_prevents_booking_and_receipts_hide_booking_data() {
    let book = BookingBook::default();
    let sc = scanner();
    let s = slot(10_000, 30, TimeZone::Wib);
    let mut failed = Ledger::open(MemoryStore {
        fail_writes: true,
        ..MemoryStore::default()
    })
    .unwrap();
    assert_eq!(
        book.book(
            "private-reference",
            booking("private-alias", "1970-01-01"),
            s.clone(),
            &[],
            Some(0),
            &mut failed,
            &sc
        ),
        BookingResult::Held(Hold::Receipt)
    );
    let mut ledger = ledger();
    assert_eq!(
        book.book(
            "private-reference",
            booking("private-alias", "1970-01-01"),
            s,
            &[],
            Some(0),
            &mut ledger,
            &sc
        ),
        BookingResult::Booked
    );
    let (saved, saved_slot) = book.get("private-reference").unwrap().unwrap();
    assert_eq!(saved.alias, "private-alias");
    assert_eq!(saved_slot.timezone, TimeZone::Wib);
    let entries = format!("{:?}", ledger.store().entries().unwrap());
    assert!(!entries.contains("private-alias"));
    assert!(!entries.contains("private-reference"));
    // The person or room booked is only a hash.
    assert!(!entries.contains("room"));
    for lang in [Lang::English, Lang::Indonesian] {
        assert!(!Hold::Zone.owner_message(lang).is_empty());
    }
}
/// One customer's booking through a book that may have just been started again.
fn take(
    book: &BookingBook,
    ledger: &mut Ledger<MemoryStore>,
    id: &str,
    alias: &str,
    wanted: Slot,
) -> BookingResult {
    let date = wanted.display().unwrap()[..10].to_string();
    let free = [slot(90_000, 30, TimeZone::Wib)];
    book.book(
        id,
        booking(alias, &date),
        wanted,
        &free,
        Some(0),
        ledger,
        &scanner(),
    )
}
#[test]
fn a_restart_does_not_give_a_booked_time_to_a_second_customer() {
    let mut ledger = ledger();
    let held = slot(36_000, 60, TimeZone::Wib);
    let first = take(
        &BookingBook::default(),
        &mut ledger,
        "one",
        "a",
        held.clone(),
    );
    assert_eq!(first, BookingResult::Booked);

    let restarted = BookingBook::default();
    let offered = [held.clone(), slot(39_600, 30, TimeZone::Wib)];
    assert_eq!(
        restarted.open(&offered, 0, &ledger).unwrap(),
        [offered[1].clone()]
    );
    for wanted in [
        held.clone(),
        slot(37_800, 60, TimeZone::Wib),
        slot(36_000, 30, TimeZone::Wita),
    ] {
        let refused = take(&restarted, &mut ledger, "two", "b", wanted);
        assert!(
            matches!(refused, BookingResult::Unavailable(_)),
            "{refused:?}"
        );
    }
    // Another room is free, and the first customer's own record loads again.
    let other = Slot {
        owner: "other-room".into(),
        ..held.clone()
    };
    assert_eq!(
        take(&restarted, &mut ledger, "three", "c", other),
        BookingResult::Booked
    );
    for (alias, wanted) in [("b", held.clone()), ("a", slot(50_000, 60, TimeZone::Wib))] {
        let changed = take(&restarted, &mut ledger, "one", alias, wanted);
        assert_eq!(changed, BookingResult::Held(Hold::Invalid));
    }
    assert_eq!(
        take(&restarted, &mut ledger, "one", "a", held),
        BookingResult::AlreadyBooked
    );
    assert!(restarted.get("one").unwrap().is_some());
}
#[test]
fn a_record_that_cannot_be_read_offers_and_books_nothing() {
    let held = slot(36_000, 60, TimeZone::Wib);
    let mut broken = ledger();
    take(
        &BookingBook::default(),
        &mut broken,
        "one",
        "a",
        held.clone(),
    );
    broken.store_mut().stored.clear();
    broken.store_mut().stored.extend({
        // A booking receipt that does not say which time it holds.
        let mut other = ledger();
        append_checked(
            &mut other,
            &scanner(),
            &Body::Decision(DecisionBody {
                at: "1970-01-01T07:00:00+07:00".into(),
                workspace: "bookings".into(),
                run_id: "run".into(),
                agent: "booking_slot".into(),
                conversation_id: "booking".into(),
                trace_hash: "hash".into(),
                action: Some("slot_booked".into()),
                action_class: None,
                subject: None,
            }),
        )
        .unwrap();
        other.store().entries().unwrap()
    });
    let restarted = BookingBook::default();
    assert_eq!(
        restarted.open(std::slice::from_ref(&held), 0, &broken),
        Err(Hold::Receipt)
    );
    assert_eq!(
        take(&restarted, &mut broken, "two", "b", held),
        BookingResult::Held(Hold::Receipt)
    );
}
