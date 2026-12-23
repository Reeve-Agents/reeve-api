import os
os.chdir(os.path.dirname(os.path.abspath(__file__))+"/../crates/reeve-control")
def ed(f,rs,add=""):
    s=open(f).read()
    for a,b in rs:
        assert s.count(a)==1,(f,s.count(a),a); s=s.replace(a,b)
    open(f,"w").write(s+add)
ed("tests/form_booking.rs",[
("    ledger: Ledger<FlakyStore>,\n    scanner: PiiScanner,\n}\n","    ledger: Ledger<FlakyStore>,\n    scanner: PiiScanner,\n    now: u64,\n}\n"),
("            ledger,\n            scanner,\n        }\n    }\n\n    fn submit(&mut self, event: &InboundEvent) -> Result<FormOutcome, FormError> {\n","            ledger,\n            scanner,\n            now: NOW,\n        }\n    }\n\n    fn submit(&mut self, event: &InboundEvent) -> Result<FormOutcome, FormError> {\n        self.at_the_desk(|form, desks, gate, offered, run| {\n            form.submit(desks, gate, event, offered, run)\n        })\n    }\n\n    /// The entries that waited out a burst.\n    fn release(&mut self) -> Vec<Result<FormOutcome, FormError>> {\n        self.at_the_desk(|form, desks, gate, offered, run| form.release(desks, gate, offered, run))\n            .unwrap()\n    }\n\n    fn at_the_desk<T>(\n        &mut self,\n        act: impl FnOnce(\n            &mut FormBooking,\n            &mut Desks<'_, FlakyStore>,\n            &mut InboundGate,\n            &[Slot],\n            &Run<'_>,\n        ) -> T,\n    ) -> T {\n"),
("            now: Some(NOW),\n        };\n        let offered","            now: Some(self.now),\n        };\n        let offered"),
("        self.form\n            .submit(&mut desks, &mut self.gate, event, &offered, &run)\n","        act(&mut self.form, &mut desks, &mut self.gate, &offered, &run)\n"),
],'''
// ---- independent audit (T-CN-950) ----

const OTHER_PHONE: &str = "081233334444";

fn other_person(id: &str) -> InboundEvent {
    event(
        id,
        body(
            OTHER_PHONE,
            TEN + HOUR,
            json!({"display_name": "Rina Umpama"}),
        ),
    )
}

fn alias(result: Result<FormOutcome, FormError>) -> String {
    match result {
        Ok(FormOutcome::Booked { alias, .. }) => alias,
        other => panic!("expected a booking, got {other:?}"),
    }
}

#[test]
fn a_new_customer_never_gets_the_name_of_one_from_before_a_restart() {
    let mut w = World::new();
    let before = alias(w.submit(&plain("f-1")));
    w.restart();
    // A STOP, a no and an erased record are kept under the name, so it must not be given again.
    assert_ne!(alias(w.submit(&other_person("f-2"))), before);
}

#[test]
fn a_form_cut_off_at_any_step_is_finished_after_a_restart_also_behind_another_customer() {
    for write in 0..12 {
        let mut w = World::new();
        w.ledger.store_mut().fail_after = Some(write);
        let cut = w.submit(&plain("f-1")).is_err();
        w.restart();
        let other = alias(w.submit(&other_person("f-2")));
        let again = w.submit(&plain("f-1"));
        if cut {
            assert_ne!(alias(again), other, "write {write}");
        } else {
            assert!(matches!(again, Ok(FormOutcome::Repeated)), "write {write}");
        }
    }
}

#[test]
fn a_form_that_waited_out_a_burst_is_booked_and_is_not_lost() {
    let mut w = World::new();
    w.gate = InboundGate::new();
    w.gate
        .register("mock-form", KEY, &[KIND, "note"], RateLimit::new(1, 60))
        .unwrap();
    assert!(booked(&w.submit(&plain("f-1"))));
    let mut note = plain("n-1");
    note.kind = "note".into();
    note.signature = sign(KEY, &note);
    let unreadable = event("f-3", "{}".into());
    for waits in [&other_person("f-2"), &note, &unreadable] {
        assert!(matches!(w.submit(waits), Ok(FormOutcome::Queued)));
    }
    assert!(w.release().is_empty(), "not its turn yet");

    // A step that fails leaves it waiting in line.
    w.now = NOW + 61;
    w.ledger.store_mut().fail_after = Some(2);
    assert!(matches!(w.release().as_slice(), [Err(_)]));
    w.reopen();
    let done = w.release();
    assert!(matches!(done.as_slice(), [one] if booked(one)), "{done:?}");
    assert_eq!((w.customers(), w.ask.pending().len()), (2, 2));

    // Something for another automation stays in line for it, and does not hold up the rest.
    for turn in 2..5 {
        w.now = NOW + 61 * turn;
        for left in w.release() {
            assert!(matches!(left, Err(FormError::Unreadable)), "{left:?}");
        }
    }
    assert_eq!(w.gate.counts().queued_now, 1);
    assert_eq!((w.customers(), w.ask.pending().len()), (2, 2));
}

#[test]
fn a_time_the_customer_moved_away_from_can_be_asked_again() {
    let mut w = World::new();
    assert!(booked(&w.submit(&plain("f-1"))));
    let id = w.first_id();
    let to = Slot {
        owner: "room".into(),
        start_utc: TEN + 3 * HOUR,
        length_minutes: 60,
        timezone: TimeZone::Wib,
    };
    Changes {
        book: &w.bookings,
        rule: &w.rule,
        outbox: &mut w.outbox,
        ask: &mut w.ask,
        ledger: &mut w.ledger,
        scanner: &w.scanner,
        now: Some(NOW as i64),
    }
    .move_to(&id, to, &[])
    .unwrap();
    let again = w.submit(&plain("f-2"));
    assert!(booked(&again), "{again:?}");
    assert!(matches!(
        w.submit(&plain("f-3")),
        Ok(FormOutcome::Repeated)
    ));
}

#[test]
fn a_time_out_of_range_or_in_the_past_books_nothing() {
    for start in [i64::MIN, -1, NOW as i64 - HOUR, i64::MAX - 1, i64::MAX] {
        let mut w = World::new();
        let result = w.submit(&event("f-1", body(PHONE, start, json!({}))));
        assert!(!booked(&result), "{start}: {result:?}");
        assert!(w.ask.pending().is_empty() && w.outbox.items().is_empty());
    }
}

#[test]
fn the_same_phone_written_another_way_is_the_same_person_asking_again() {
    let mut w = World::new();
    assert!(booked(&w.submit(&plain("f-1"))));
    for (n, phone) in ["+62 812-1111-2222", "62 81211112222", "0812 1111 2222"]
        .iter()
        .enumerate()
    {
        let again = w.submit(&event(&format!("f-1{n}"), body(phone, TEN, json!({}))));
        assert!(matches!(again, Ok(FormOutcome::Repeated)), "{phone}");
    }
    assert_eq!((w.customers(), w.ask.pending().len()), (1, 1));
}
''')
ed("tests/quote_send.rs",[],'''
// ---- independent audit (T-DP-947) ----

#[test]
fn a_quote_that_would_arrive_after_its_last_day_is_never_offered_or_sent() {
    // The message waits ten minutes, so it must still be good when that is over.
    let mut w = World::new();
    let mut short = draft(3);
    short.valid_until = NOW + 600;
    assert_eq!(
        w.prepare(&short).unwrap(),
        Prepared::Held(QuoteHold::Expired)
    );
    short.valid_until = NOW + 700;
    let card = w.card(&short);
    w.now = NOW + 200;
    assert!(matches!(
        w.approve(&card.version),
        Err(QuoteSendError::Held(QuoteHold::Expired))
    ));
    assert!(w.sweep().is_empty());
}

#[test]
fn two_quotes_for_one_customer_both_go_and_an_edit_stops_only_its_own() {
    let mut w = World::new();
    let mut other = draft(5);
    other.quote_id = "q-70".into();
    let (a, b) = (w.card(&draft(3)), w.card(&other));
    w.approve(&a.version).unwrap();
    w.approve(&b.version).unwrap();
    let new = w.card(&draft(4));
    w.approve(&new.version).unwrap();
    let mut sent = w.sweep();
    sent.sort();
    assert_eq!(sent, [new.text, b.text]);
}

#[test]
fn a_discount_limit_that_drops_after_the_card_is_seen_at_the_yes() {
    let mut w = World::new();
    let mut cut = draft(3);
    cut.discount = 4_000;
    let card = w.card(&cut);
    w.limit = Some(3_999);
    assert!(matches!(
        w.approve(&card.version),
        Err(QuoteSendError::Held(QuoteHold::LimitExceeded))
    ));
    assert!(w.sweep().is_empty());
}
''')
ed("tests/customer_record.rs",[],'''
// ---- independent audit: one name is one person, also after a restart ----

#[test]
fn a_name_given_by_an_import_or_a_form_is_never_given_again_after_a_restart() {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let sc = scanner();
    let lead = |n: u32| LeadInput {
        source: RecordSource::Form,
        source_label: "web-form-1".into(),
        source_event_id: format!("evt-{n}"),
        display_name: "Sari Contoh".into(),
        phone: Some(format!("0812345678{n:02}")),
        email: None,
        note: None,
    };
    let mut names = Vec::new();
    for round in 0..3 {
        // The book is memory only; the ledger stays.
        let mut book = CustomerBook::new(OWNER).unwrap();
        let made = book
            .capture_lead(OWNER, lead(round), Some(NOW), &mut ledger, &sc)
            .unwrap();
        assert!(matches!(made, CaptureOutcome::Created { .. }));
        let rows: Vec<ImportRow> = (0..3)
            .map(|n| ImportRow {
                row_number: n,
                display_name: "Budi Contoh".into(),
                phone: Some(format!("08129999{round}{n:03}")),
                email: None,
                note: None,
                source_label: "contacts.csv".into(),
            })
            .collect();
        let preview = book.preview_import(OWNER, &rows).unwrap();
        book.confirm_import(
            OWNER,
            Role::Owner,
            &preview,
            &preview.preview_id,
            Some(NOW),
            &mut ledger,
            &sc,
        )
        .unwrap();
        names.extend(book.list(OWNER).unwrap().iter().map(|r| r.alias.clone()));
    }
    let given: std::collections::BTreeSet<_> = names.iter().collect();
    assert_eq!((names.len(), given.len()), (12, 12), "{names:?}");
}
''')
