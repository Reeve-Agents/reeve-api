//! T-CN-940: concurrent booking and time-zone boundary audit.
use reeve_control::booking_reminder::{Booking, BookingStatus, Consent};
use reeve_control::booking_slot::{BookingBook, BookingResult, Hold, Slot, TimeZone};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner, Store};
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
    for lang in [Lang::English, Lang::Indonesian] {
        assert!(!Hold::Zone.owner_message(lang).is_empty());
    }
}
