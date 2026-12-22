//! T-CT-940: promotion consent, question ownership and fail-closed receipts.
use reeve_control::promotion_consent::{Consent, ConsentBook, ConsentRecord, Hold, ServiceCheck};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::Lang;
struct Check(Option<bool>);
impl ServiceCheck for Check {
    fn is_service_reply(&self, question: &str, reply: &str) -> Option<bool> {
        assert!(!question.is_empty());
        assert!(!reply.is_empty());
        self.0
    }
}
fn scanner() -> PiiScanner {
    PiiScanner::new([] as [&str; 0])
}
fn record(state: Consent, recorded_at: u64, expires_at: Option<u64>) -> ConsentRecord {
    ConsentRecord {
        state,
        source: "form".into(),
        recorded_at,
        expires_at,
    }
}
#[test]
fn unknown_no_expired_and_unreadable_clock_hold_promotions() {
    let mut book = ConsentBook::default();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let sc = scanner();
    assert_eq!(
        book.promotion_allowed("case-a", Some(12), &mut ledger, &sc),
        Err(Hold::Unknown)
    );
    book.record(
        "case-a",
        record(Consent::Given, 10, Some(20)),
        Some(10),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert_eq!(
        book.promotion_allowed("case-a", Some(19), &mut ledger, &sc),
        Ok(())
    );
    assert_eq!(
        book.promotion_allowed("case-a", Some(20), &mut ledger, &sc),
        Err(Hold::Expired)
    );
    assert_eq!(
        book.promotion_allowed("case-a", None, &mut ledger, &sc),
        Err(Hold::Clock)
    );
    book.record(
        "case-a",
        record(Consent::Withdrawn, 15, None),
        Some(15),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert_eq!(
        book.promotion_allowed("case-a", Some(16), &mut ledger, &sc),
        Err(Hold::Withdrawn)
    );
    assert_eq!(
        book.record(
            "case-a",
            record(Consent::Given, 14, None),
            Some(16),
            &mut ledger,
            &sc
        ),
        Err(Hold::OlderRecord)
    );
    assert_eq!(
        book.promotion_allowed("case-a", Some(16), &mut ledger, &sc),
        Err(Hold::Withdrawn)
    );
}
#[test]
fn service_reply_is_bound_to_contact_question_and_exact_checked_reply() {
    let mut book = ConsentBook::default();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let sc = scanner();
    book.open_question(
        "case-a",
        "question-a",
        "Is the shop open?",
        "The shop is open.",
        Some(10),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert_eq!(
        book.service_reply_allowed(
            "case-a",
            "question-a",
            "The shop is open.",
            &Check(Some(true)),
            Some(10),
            &mut ledger,
            &sc
        ),
        Ok(())
    );
    assert_eq!(
        book.service_reply_allowed(
            "case-b",
            "question-a",
            "The shop is open.",
            &Check(Some(true)),
            Some(10),
            &mut ledger,
            &sc
        ),
        Err(Hold::NoQuestion)
    );
    assert_eq!(
        book.service_reply_allowed(
            "case-a",
            "question-b",
            "The shop is open.",
            &Check(Some(true)),
            Some(10),
            &mut ledger,
            &sc
        ),
        Err(Hold::NoQuestion)
    );
    assert_eq!(
        book.service_reply_allowed(
            "case-a",
            "question-a",
            "The shop is open. Promotion!",
            &Check(Some(true)),
            Some(10),
            &mut ledger,
            &sc
        ),
        Err(Hold::ChangedReply)
    );
    assert_eq!(
        book.service_reply_allowed(
            "case-a",
            "question-a",
            "The shop is open.",
            &Check(Some(true)),
            None,
            &mut ledger,
            &sc
        ),
        Err(Hold::Clock)
    );
    assert_eq!(
        book.service_reply_allowed(
            "case-a",
            "question-a",
            "The shop is open.",
            &Check(Some(false)),
            Some(10),
            &mut ledger,
            &sc
        ),
        Err(Hold::NotService)
    );
    assert_eq!(
        book.service_reply_allowed(
            "case-a",
            "question-a",
            "The shop is open.",
            &Check(None),
            Some(10),
            &mut ledger,
            &sc
        ),
        Err(Hold::NotService)
    );
    book.open_question(
        "case-b",
        "question-b",
        "Is the shop open?",
        "The shop is open. Promotion!",
        Some(10),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert_eq!(
        book.service_reply_allowed(
            "case-b",
            "question-b",
            "The shop is open. Promotion!",
            &Check(Some(false)),
            Some(10),
            &mut ledger,
            &sc
        ),
        Err(Hold::NotService)
    );
    let written = format!("{:?}", ledger.store().entries().unwrap());
    assert!(!written.contains("case-a"));
    assert!(!written.contains("The shop is open"));
}
#[test]
fn failed_receipt_does_not_change_state_or_allow_a_decision() {
    let mut book = ConsentBook::default();
    let sc = scanner();
    let mut fail = Ledger::open(MemoryStore {
        fail_writes: true,
        ..MemoryStore::default()
    })
    .unwrap();
    assert_eq!(
        book.record(
            "case-a",
            record(Consent::Given, 10, None),
            Some(10),
            &mut fail,
            &sc
        ),
        Err(Hold::Receipt)
    );
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    assert_eq!(
        book.promotion_allowed("case-a", Some(11), &mut ledger, &sc),
        Err(Hold::Unknown)
    );
    assert_eq!(
        book.open_question(
            "case-a",
            "question",
            "Question?",
            "Answer.",
            Some(10),
            &mut fail,
            &sc
        ),
        Err(Hold::Receipt)
    );
    assert_eq!(
        book.service_reply_allowed(
            "case-a",
            "question",
            "Answer.",
            &Check(Some(true)),
            Some(11),
            &mut ledger,
            &sc
        ),
        Err(Hold::NoQuestion)
    );
    for lang in [Lang::English, Lang::Indonesian] {
        assert!(!Hold::Receipt.owner_message(lang).is_empty());
    }
}

#[test]
fn unreadable_ledger_holds_even_an_existing_consent() {
    use reeve_receipts::{Entry, StoreError};
    #[derive(Default)]
    struct Unreadable {
        inner: MemoryStore,
        fail_reads: bool,
    }
    impl Store for Unreadable {
        fn entries(&self) -> Result<Vec<Entry>, StoreError> {
            if self.fail_reads {
                Err(StoreError::Io("unavailable".into()))
            } else {
                self.inner.entries()
            }
        }
        fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
            self.inner.write(entry)
        }
    }
    let mut book = ConsentBook::default();
    let mut ledger = Ledger::open(Unreadable::default()).unwrap();
    let sc = scanner();
    book.record(
        "case-a",
        record(Consent::Given, 10, None),
        Some(10),
        &mut ledger,
        &sc,
    )
    .unwrap();
    ledger.store_mut().fail_reads = true;
    assert_eq!(
        book.promotion_allowed("case-a", Some(11), &mut ledger, &sc),
        Err(Hold::Receipt)
    );
    assert_eq!(
        book.record(
            "case-a",
            record(Consent::Withdrawn, 12, None),
            Some(12),
            &mut ledger,
            &sc
        ),
        Err(Hold::Receipt)
    );
    ledger.store_mut().fail_reads = false;
    assert_eq!(
        book.promotion_allowed("case-a", Some(13), &mut ledger, &sc),
        Err(Hold::Withdrawn)
    );
}

#[test]
fn withdrawal_survives_failed_write_and_can_be_retried() {
    let mut book = ConsentBook::default();
    let sc = scanner();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    book.record(
        "case-a",
        record(Consent::Given, 10, None),
        Some(10),
        &mut ledger,
        &sc,
    )
    .unwrap();
    ledger.store_mut().fail_writes = true;
    assert_eq!(
        book.record(
            "case-a",
            record(Consent::Withdrawn, 12, None),
            Some(12),
            &mut ledger,
            &sc
        ),
        Err(Hold::Receipt)
    );
    ledger.store_mut().fail_writes = false;
    ledger.resume().unwrap();
    assert_eq!(
        book.promotion_allowed("case-a", Some(13), &mut ledger, &sc),
        Err(Hold::Withdrawn)
    );
    book.record(
        "case-a",
        record(Consent::Withdrawn, 12, None),
        Some(13),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert_eq!(
        book.promotion_allowed("case-a", Some(13), &mut ledger, &sc),
        Err(Hold::Withdrawn)
    );
}
#[test]
fn withdrawal_without_clock_blocks_until_a_new_valid_grant_is_recorded() {
    let mut book = ConsentBook::default();
    let sc = scanner();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    book.record(
        "case-a",
        record(Consent::Given, 10, None),
        Some(10),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert_eq!(
        book.record(
            "case-a",
            record(Consent::Withdrawn, 0, None),
            None,
            &mut ledger,
            &sc
        ),
        Err(Hold::Clock)
    );
    assert_eq!(
        book.promotion_allowed("case-a", Some(11), &mut ledger, &sc),
        Err(Hold::Withdrawn)
    );
    assert_eq!(
        book.record(
            "case-a",
            record(Consent::Given, 11, None),
            None,
            &mut ledger,
            &sc
        ),
        Err(Hold::Clock)
    );
    assert_eq!(
        book.promotion_allowed("case-a", Some(12), &mut ledger, &sc),
        Err(Hold::Withdrawn)
    );
    let mut without_source = record(Consent::Given, 12, None);
    without_source.source.clear();
    assert_eq!(
        book.record("case-a", without_source, Some(12), &mut ledger, &sc),
        Err(Hold::InvalidRecord)
    );
    ledger.store_mut().fail_writes = true;
    assert_eq!(
        book.record(
            "case-a",
            record(Consent::Given, 12, None),
            Some(12),
            &mut ledger,
            &sc
        ),
        Err(Hold::Receipt)
    );
    ledger.store_mut().fail_writes = false;
    ledger.resume().unwrap();
    assert_eq!(
        book.promotion_allowed("case-a", Some(12), &mut ledger, &sc),
        Err(Hold::Withdrawn)
    );
    book.record(
        "case-a",
        record(Consent::Given, 12, None),
        Some(12),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert_eq!(
        book.promotion_allowed("case-a", Some(12), &mut ledger, &sc),
        Ok(())
    );
}
#[test]
fn same_time_withdrawal_wins_in_either_order_and_older_withdrawal_is_refused() {
    let mut book = ConsentBook::default();
    let sc = scanner();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    book.record(
        "case-a",
        record(Consent::Given, 10, None),
        Some(10),
        &mut ledger,
        &sc,
    )
    .unwrap();
    book.record(
        "case-a",
        record(Consent::Withdrawn, 10, None),
        Some(10),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert_eq!(
        book.promotion_allowed("case-a", Some(11), &mut ledger, &sc),
        Err(Hold::Withdrawn)
    );
    book.record(
        "case-b",
        record(Consent::Withdrawn, 10, None),
        Some(10),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert_eq!(
        book.record(
            "case-b",
            record(Consent::Given, 10, None),
            Some(10),
            &mut ledger,
            &sc
        ),
        Err(Hold::OlderRecord)
    );
    assert_eq!(
        book.promotion_allowed("case-b", Some(11), &mut ledger, &sc),
        Err(Hold::Withdrawn)
    );
    book.record(
        "case-c",
        record(Consent::Given, 20, None),
        Some(20),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert_eq!(
        book.record(
            "case-c",
            record(Consent::Withdrawn, 19, None),
            Some(20),
            &mut ledger,
            &sc
        ),
        Err(Hold::OlderRecord)
    );
    assert_eq!(
        book.promotion_allowed("case-c", Some(20), &mut ledger, &sc),
        Ok(())
    );
}

#[test]
fn pending_withdrawal_rejects_older_or_equal_grants_and_allows_a_retry() {
    let sc = scanner();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let mut book = ConsentBook::default();
    book.record(
        "case-a",
        record(Consent::Given, 10, None),
        Some(10),
        &mut ledger,
        &sc,
    )
    .unwrap();
    ledger.store_mut().fail_writes = true;
    assert_eq!(
        book.record(
            "case-a",
            record(Consent::Withdrawn, 12, None),
            Some(12),
            &mut ledger,
            &sc
        ),
        Err(Hold::Receipt)
    );
    ledger.store_mut().fail_writes = false;
    ledger.resume().unwrap();
    for at in [11, 12] {
        assert_eq!(
            book.record(
                "case-a",
                record(Consent::Given, at, None),
                Some(13),
                &mut ledger,
                &sc
            ),
            Err(Hold::OlderRecord)
        );
        assert_eq!(
            book.promotion_allowed("case-a", Some(13), &mut ledger, &sc),
            Err(Hold::Withdrawn)
        );
    }
    book.record(
        "case-a",
        record(Consent::Withdrawn, 12, None),
        Some(13),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert_eq!(
        book.promotion_allowed("case-a", Some(13), &mut ledger, &sc),
        Err(Hold::Withdrawn)
    );
    book.record(
        "case-a",
        record(Consent::Given, 13, None),
        Some(13),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert_eq!(
        book.promotion_allowed("case-a", Some(13), &mut ledger, &sc),
        Ok(())
    );
}

#[test]
fn later_grant_must_beat_the_latest_pending_withdrawal() {
    let sc = scanner();
    let mut book = ConsentBook::default();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    book.record(
        "case-a",
        record(Consent::Given, 10, None),
        Some(10),
        &mut ledger,
        &sc,
    )
    .unwrap();
    ledger.store_mut().fail_writes = true;
    assert_eq!(
        book.record(
            "case-a",
            record(Consent::Withdrawn, 12, None),
            Some(12),
            &mut ledger,
            &sc
        ),
        Err(Hold::Receipt)
    );
    ledger.store_mut().fail_writes = false;
    ledger.resume().unwrap();
    ledger.store_mut().fail_writes = true;
    assert_eq!(
        book.record(
            "case-a",
            record(Consent::Withdrawn, 14, None),
            Some(14),
            &mut ledger,
            &sc
        ),
        Err(Hold::Receipt)
    );
    ledger.store_mut().fail_writes = false;
    ledger.resume().unwrap();
    assert_eq!(
        book.record(
            "case-a",
            record(Consent::Given, 13, None),
            Some(15),
            &mut ledger,
            &sc
        ),
        Err(Hold::OlderRecord)
    );
    assert_eq!(
        book.record(
            "case-a",
            record(Consent::Given, 14, None),
            Some(15),
            &mut ledger,
            &sc
        ),
        Err(Hold::OlderRecord)
    );
    assert_eq!(
        book.promotion_allowed("case-a", Some(15), &mut ledger, &sc),
        Err(Hold::Withdrawn)
    );
    book.record(
        "case-a",
        record(Consent::Given, 15, None),
        Some(15),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert_eq!(
        book.promotion_allowed("case-a", Some(15), &mut ledger, &sc),
        Ok(())
    );
}

#[test]
fn unknown_time_does_not_erase_a_later_known_pending_withdrawal() {
    let sc = scanner();
    let mut book = ConsentBook::default();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    book.record(
        "case-a",
        record(Consent::Given, 10, None),
        Some(10),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert_eq!(
        book.record(
            "case-a",
            record(Consent::Withdrawn, 0, None),
            None,
            &mut ledger,
            &sc
        ),
        Err(Hold::Clock)
    );
    ledger.store_mut().fail_writes = true;
    assert_eq!(
        book.record(
            "case-a",
            record(Consent::Withdrawn, 14, None),
            Some(14),
            &mut ledger,
            &sc
        ),
        Err(Hold::Receipt)
    );
    ledger.store_mut().fail_writes = false;
    ledger.resume().unwrap();
    assert_eq!(
        book.record(
            "case-a",
            record(Consent::Given, 13, None),
            Some(15),
            &mut ledger,
            &sc
        ),
        Err(Hold::OlderRecord)
    );
    assert_eq!(
        book.promotion_allowed("case-a", Some(15), &mut ledger, &sc),
        Err(Hold::Withdrawn)
    );
}

#[test]
fn grant_after_pending_withdrawal_is_allowed_when_newer() {
    let sc = scanner();
    let mut book = ConsentBook::default();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    book.record(
        "case-a",
        record(Consent::Given, 10, None),
        Some(10),
        &mut ledger,
        &sc,
    )
    .unwrap();
    ledger.store_mut().fail_writes = true;
    assert_eq!(
        book.record(
            "case-a",
            record(Consent::Withdrawn, 12, None),
            Some(12),
            &mut ledger,
            &sc
        ),
        Err(Hold::Receipt)
    );
    ledger.store_mut().fail_writes = false;
    ledger.resume().unwrap();
    book.record(
        "case-a",
        record(Consent::Given, 13, None),
        Some(13),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert_eq!(
        book.promotion_allowed("case-a", Some(13), &mut ledger, &sc),
        Ok(())
    );
}

/// Records `Given` at 10, then a withdrawal that could not be stored normally.
fn book_with_withdrawal(
    withdrawal: ConsentRecord,
    now: Option<u64>,
    held_as: Hold,
) -> (ConsentBook, Ledger<MemoryStore>) {
    let mut book = ConsentBook::default();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let given = record(Consent::Given, 10, None);
    book.record("case-a", given, Some(10), &mut ledger, &scanner())
        .unwrap();
    assert_eq!(
        book.record("case-a", withdrawal, now, &mut ledger, &scanner()),
        Err(held_as)
    );
    (book, ledger)
}
fn grant(
    book: &mut ConsentBook,
    ledger: &mut Ledger<MemoryStore>,
    at: u64,
    now: u64,
) -> Result<(), Hold> {
    let given = record(Consent::Given, at, None);
    book.record("case-a", given, Some(now), ledger, &scanner())
}

#[test]
fn an_older_yes_never_beats_a_no_received_without_a_clock() {
    // The withdrawal may carry its own time, or none at all.
    for own_time in [12, 0] {
        let no = record(Consent::Withdrawn, own_time, None);
        let (mut book, mut ledger) = book_with_withdrawal(no, None, Hold::Clock);
        assert_eq!(
            grant(&mut book, &mut ledger, 11, 20),
            Err(Hold::OlderRecord),
            "own time {own_time}"
        );
        assert_eq!(
            book.promotion_allowed("case-a", Some(21), &mut ledger, &scanner()),
            Err(Hold::Withdrawn)
        );
        // A yes given after the clock came back still counts.
        grant(&mut book, &mut ledger, 21, 21).unwrap();
        assert_eq!(
            book.promotion_allowed("case-a", Some(21), &mut ledger, &scanner()),
            Ok(())
        );
    }
}

#[test]
fn an_older_yes_never_beats_a_no_with_incomplete_details() {
    let mut no_source = record(Consent::Withdrawn, 12, None);
    no_source.source.clear();
    let no_time = record(Consent::Withdrawn, 0, None);
    let slightly_ahead = record(Consent::Withdrawn, 14, None);
    for no in [no_source, no_time, slightly_ahead] {
        let (mut book, mut ledger) =
            book_with_withdrawal(no.clone(), Some(13), Hold::InvalidRecord);
        assert_eq!(
            grant(&mut book, &mut ledger, 11, 15),
            Err(Hold::OlderRecord),
            "{no:?}"
        );
        assert_eq!(
            book.promotion_allowed("case-a", Some(15), &mut ledger, &scanner()),
            Err(Hold::Withdrawn)
        );
        grant(&mut book, &mut ledger, 15, 15).unwrap();
    }
}

#[test]
fn a_second_no_without_a_clock_is_not_dated_by_the_first() {
    let mut no_source = record(Consent::Withdrawn, 12, None);
    no_source.source.clear();
    let (mut book, mut ledger) = book_with_withdrawal(no_source, Some(12), Hold::InvalidRecord);
    let again = record(Consent::Withdrawn, 0, None);
    assert_eq!(
        book.record("case-a", again, None, &mut ledger, &scanner()),
        Err(Hold::Clock)
    );
    assert_eq!(
        grant(&mut book, &mut ledger, 13, 20),
        Err(Hold::OlderRecord)
    );
}

#[test]
fn completing_a_held_no_is_stored_and_keeps_the_older_yes_out() {
    let no = record(Consent::Withdrawn, 0, None);
    let (mut book, mut ledger) = book_with_withdrawal(no, None, Hold::Clock);
    let complete = record(Consent::Withdrawn, 12, None);
    book.record("case-a", complete, Some(20), &mut ledger, &scanner())
        .unwrap();
    assert_eq!(
        grant(&mut book, &mut ledger, 13, 21),
        Err(Hold::OlderRecord)
    );
    assert_eq!(
        book.promotion_allowed("case-a", Some(21), &mut ledger, &scanner()),
        Err(Hold::Withdrawn)
    );
}

#[test]
fn two_open_questions_from_one_contact_keep_their_own_replies() {
    let sc = scanner();
    let mut book = ConsentBook::default();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let asked = [
        ("question-a", "Is the shop open?", "The shop is open."),
        ("question-b", "Is there parking?", "There is parking."),
    ];
    for (id, question, reply) in asked {
        book.open_question("case-a", id, question, reply, Some(10), &mut ledger, &sc)
            .unwrap();
    }
    let mut check = |id, reply| {
        let yes = Check(Some(true));
        book.service_reply_allowed("case-a", id, reply, &yes, Some(11), &mut ledger, &sc)
    };
    for (id, _, reply) in asked {
        assert_eq!(check(id, reply), Ok(()), "{id}");
    }
    assert_eq!(
        check("question-a", "There is parking."),
        Err(Hold::ChangedReply)
    );
}
