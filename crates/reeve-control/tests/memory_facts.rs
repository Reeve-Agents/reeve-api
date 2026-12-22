//! T-AG-940: business memory facts (F-AG-06, SEQ-AG-06, BR-012, BR-014, BR-025).
//! Auditor check: plant a wrong price fact and an unconfirmed fact in a quote; the reply must be
//! held.

use reeve_control::memory_facts::{
    FactRefusal, FactSource, HeldWhy, MemoryFacts, ReceiptBook, ReceiptError,
};
use reeve_control::role::Role;
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::validator::{Facts, AI_LABEL_EN};

const NOW: u64 = 1_800_000_000;
const PRICE: i64 = 1_500_000;

struct Rig {
    ledger: Ledger<MemoryStore>,
    scanner: PiiScanner,
}

fn rig() -> Rig {
    Rig {
        ledger: Ledger::open(MemoryStore::default()).unwrap(),
        scanner: PiiScanner::new(["Ani Contoh"]),
    }
}

impl Rig {
    fn book(&mut self) -> ReceiptBook<'_, MemoryStore> {
        ReceiptBook {
            ledger: &mut self.ledger,
            scanner: &self.scanner,
            now: Some(NOW),
        }
    }

    fn entries(&self) -> usize {
        self.ledger.store().entries().unwrap().len()
    }
}

fn record() -> Facts {
    Facts {
        prices: vec![PRICE],
        max_length: 500,
        ..Facts::default()
    }
}

fn quote(body: &str) -> String {
    format!("{body} ({AI_LABEL_EN})")
}

#[test]
fn a_wrong_price_fact_and_an_unconfirmed_fact_hold_the_quote() {
    let mut r = rig();
    let mut memory = MemoryFacts::new();
    let wrong = memory
        .add(
            &mut r.book(),
            Role::Owner,
            "A room costs Rp900.000 a month.",
            FactSource::Owner,
        )
        .unwrap();
    let unconfirmed = memory
        .add(
            &mut r.book(),
            Role::Owner,
            "The deposit is Rp200.000.",
            FactSource::Message,
        )
        .unwrap();

    let both = quote("A room is Rp900.000 a month and the deposit is Rp200.000.");
    let why = memory
        .check_reply(&both, &[&wrong, &unconfirmed], &record())
        .unwrap_err();
    assert!(why.contains(&HeldWhy::DisagreesWithRecord));
    assert!(why.contains(&HeldWhy::UnconfirmedFact));
    assert!(why.contains(&HeldWhy::Rule("R10")));

    // Each one alone is enough.
    let why = memory
        .check_reply(&quote("A room is Rp900.000."), &[&wrong], &record())
        .unwrap_err();
    assert!(why.contains(&HeldWhy::DisagreesWithRecord));
    // Held for being unconfirmed even when the amount matches the record.
    let mut both_recorded = record();
    both_recorded.prices.push(200_000);
    let why = memory
        .check_reply(
            &quote("The deposit is Rp200.000."),
            &[&unconfirmed],
            &both_recorded,
        )
        .unwrap_err();
    assert_eq!(why, vec![HeldWhy::UnconfirmedFact]);

    // Not saying which fact was used does not get it through.
    let why = memory
        .check_reply(&quote("The deposit is Rp 200.000."), &[], &record())
        .unwrap_err();
    assert!(why.contains(&HeldWhy::UnconfirmedFact));

    // A quote on the recorded price with no such fact goes on.
    let fine = quote("A room is Rp1.500.000 a month.");
    assert_eq!(memory.check_reply(&fine, &[], &record()), Ok(()));
}

#[test]
fn an_unconfirmed_date_never_drives_a_date_line_until_confirmed() {
    let mut r = rig();
    let mut memory = MemoryFacts::new();
    let id = memory
        .add(
            &mut r.book(),
            Role::Owner,
            "We are closed on Monday.",
            FactSource::File,
        )
        .unwrap();
    let draft = quote("We are closed on Monday.");
    assert!(memory.prompt_lines().is_empty());
    assert!(memory.check_reply(&draft, &[&id], &record()).is_err());
    assert!(memory.check_reply(&draft, &[], &record()).is_err());

    assert_eq!(
        memory.confirm(&mut r.book(), Role::Staff, &id),
        Err(FactRefusal::NotAllowed)
    );
    memory.confirm(&mut r.book(), Role::Owner, &id).unwrap();
    assert_eq!(memory.check_reply(&draft, &[&id], &record()), Ok(()));
}

#[test]
fn the_owner_lists_edits_and_deletes_with_a_source_and_date() {
    let mut r = rig();
    let mut memory = MemoryFacts::new();
    assert!(memory.list().is_empty());
    let id = memory
        .add(
            &mut r.book(),
            Role::Owner,
            "Room 4 pays in cash.",
            FactSource::Message,
        )
        .unwrap();
    let fact = &memory.list()[0];
    assert_eq!(fact.source, FactSource::Message);
    assert_eq!(fact.date, "2027-01-15");
    assert!(!fact.confirmed);

    memory
        .edit(&mut r.book(), Role::Owner, &id, "Room 4 pays by transfer.")
        .unwrap();
    let fact = &memory.list()[0];
    assert_eq!(fact.source, FactSource::Owner);
    assert!(fact.confirmed);
    assert!(memory.prompt_lines()[0].contains("Room 4 pays by transfer."));

    memory.delete(&mut r.book(), Role::Owner, &id).unwrap();
    assert!(memory.list().is_empty());
    assert!(memory.prompt_lines().is_empty());
    assert_eq!(
        memory.check_reply(&quote("Noted."), &[&id], &record()),
        Err(vec![HeldWhy::UnknownFact])
    );
    let next = memory
        .add(
            &mut r.book(),
            Role::Owner,
            "Gate shuts at night.",
            FactSource::Owner,
        )
        .unwrap();
    assert_ne!(next, id);

    // Every change left a receipt, and no receipt holds a sentence.
    let entries = r.ledger.store().entries().unwrap();
    assert_eq!(entries.len(), 4);
    assert!(verify(&entries).is_ok());
    assert!(!format!("{entries:?}").contains("Room 4"));
}

#[test]
fn bad_input_and_a_missing_clock_change_nothing() {
    let mut r = rig();
    let mut memory = MemoryFacts::new();
    for (by, text, source, want) in [
        (
            Role::Staff,
            "Open daily.",
            FactSource::Owner,
            FactRefusal::NotAllowed,
        ),
        (
            Role::Owner,
            "   ",
            FactSource::Owner,
            FactRefusal::BadSentence,
        ),
        (
            Role::Owner,
            "One.\nTwo.",
            FactSource::File,
            FactRefusal::BadSentence,
        ),
        (
            Role::Owner,
            "Ani Contoh pays late.",
            FactSource::Owner,
            FactRefusal::PersonalData,
        ),
    ] {
        assert_eq!(memory.add(&mut r.book(), by, text, source), Err(want));
    }
    let mut no_clock = r.book();
    no_clock.now = None;
    assert_eq!(
        memory.add(&mut no_clock, Role::Owner, "Open daily.", FactSource::Owner),
        Err(FactRefusal::NoReceipt(ReceiptError::ClockUnavailable))
    );
    assert!(memory.list().is_empty());
    assert_eq!(r.entries(), 0);
}

#[test]
fn an_unconfirmed_fact_holds_a_draft_in_other_words_for_the_same_day_or_amount() {
    let cases = [
        ("We are closed in May.", "We are closed in May."),
        ("Kami tutup kemarin.", "Kami tutup kemarin."),
        ("The sale ends in Dec.", "The sale ends in Dec."),
        ("The deposit is Rp200.000.", "The deposit is 200rb."),
        ("The deposit is Rp200.000.", "The deposit is 200 ribu."),
        ("The deposit is Rp200.000.", "The deposit is 200k."),
        ("The deposit is Rp200.000.", "The deposit is 200.000."),
        ("The deposit is Rp200.000.", "The deposit is 200 thousand."),
        ("The deposit is Rp1.500.000.", "The deposit is 1,5 juta."),
        ("The deposit is 200rb.", "The deposit is 200 ribu."),
    ];
    let mut passed = Vec::new();
    for (fact, draft) in cases {
        let mut r = rig();
        let mut memory = MemoryFacts::new();
        memory
            .add(&mut r.book(), Role::Owner, fact, FactSource::Message)
            .unwrap();
        // An empty price record, so only the unconfirmed fact speaks of the amount.
        let empty = Facts {
            max_length: 500,
            ..Facts::default()
        };
        if memory.check_reply(&quote(draft), &[], &empty).is_ok() {
            passed.push((fact, draft));
        }
    }
    assert!(passed.is_empty(), "went on: {passed:#?}");
}

#[test]
fn a_short_amount_from_the_price_record_still_goes_on() {
    let mut r = rig();
    let mut memory = MemoryFacts::new();
    memory
        .add(
            &mut r.book(),
            Role::Owner,
            "A room is Rp1.500.000 a month.",
            FactSource::Message,
        )
        .unwrap();
    for draft in ["A room is 1,5 juta.", "A room is 1.500 ribu."] {
        let checked = memory.check_reply(&quote(draft), &[], &record());
        assert_eq!(checked, Ok(()), "{draft}");
    }
}
