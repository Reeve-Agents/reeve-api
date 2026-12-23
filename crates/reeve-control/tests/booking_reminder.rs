//! T-CN-947 (BP-4.3.3, BP-4.3.3.1, BP-4.3.3.2, F-CN-15, F-CN-03, SEQ-CN-15, BR-031): remind a
//! customer one day before a booking, and offer a new time after a no-show.
//!
//! Made-up customers (aliases only), made-up dates and clocks. Mock only: 0 sockets, 0 real sends.

mod common;

use reeve_control::booking_reminder::{
    offer_new_time, plan_new_time, remind, stage, withdraw, Booking, BookingError, BookingStatus,
    Consent, Kind, ReminderDesk, ReminderTemplate, Skip, NEW_TIME_WORKFLOW, REMINDER_WORKFLOW,
};
use reeve_control::dispatch::{dispatch_due_in_scope, Behavior, Held, MockConnector, MOCK_CHANNEL};
use reeve_control::global_pause::{self, PasskeyRecord};
use reeve_control::limits::Level;
use reeve_control::outbox::{ItemStatus, Outbox, Queued, UndoRefused};
use reeve_control::role::Role;
use reeve_control::workflow_scope::{ApprovedScope, ScopeBook, ScopeLimits};
use reeve_receipts::{Entry, Ledger, MemoryStore, PiiScanner, Store, StoreError};
use reeve_verify::ledger_bridge::{append_audit, append_decision, AuditResult, DecisionRecord};
use reeve_verify::{Lang, OwnerDecision};

/// 2026-11-18 18:06 in WIB.
const NOW: u64 = 1_795_000_000;
const TODAY: &str = "2026-11-18";
const TOMORROW: &str = "2026-11-19";
const SUITE: &str = "suite-v1";
const RUN: &str = "booking-run-1";
const VER_REMIND: &str = "00000000000000000000000000000000000000000000000000000000000000a1";
const VER_NEW_TIME: &str = "00000000000000000000000000000000000000000000000000000000000000b2";
const PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-fake-1",
};

type TestLedger = Ledger<MemoryStore>;

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

/// A ledger where both workflows passed the Auditor and the owner approved them.
fn ledger() -> TestLedger {
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    for (wf, ver, run) in [
        (REMINDER_WORKFLOW, VER_REMIND, "audit-r"),
        (NEW_TIME_WORKFLOW, VER_NEW_TIME, "audit-n"),
    ] {
        append_audit(
            &mut l,
            &scanner(),
            &AuditResult {
                at: "2026-11-01T09:01:00.000Z",
                run_id: run,
                version_hash: ver,
                passed: true,
                score: 100,
                counts: Some((1, 1)),
                suite_version: Some(SUITE),
            },
        )
        .unwrap();
        append_decision(
            &mut l,
            &scanner(),
            &DecisionRecord {
                at: "2026-11-01T09:02:00.000Z",
                rulebook_id: wf,
                version_hash: ver,
                credential_id: "cred-fake-1",
                decision: OwnerDecision::Approved,
            },
        )
        .unwrap();
    }
    l
}

fn desk_with_both() -> ReminderDesk {
    let mut d = ReminderDesk::new();
    d.set(ReminderTemplate::proposed(Lang::English));
    d.set(ReminderTemplate::proposed(Lang::Indonesian));
    d
}

fn approve(desk: &ReminderDesk, l: &mut TestLedger, lang: Lang) {
    desk.approve_text(l, &scanner(), Some(NOW), Role::Owner, Some(PASSKEY), lang)
        .expect("the owner approves the text");
}

fn booking(
    alias: &str,
    date: &str,
    status: BookingStatus,
    consent: Consent,
    lang: Lang,
) -> Booking {
    Booking {
        alias: alias.to_string(),
        date: date.to_string(),
        status,
        consent,
        lang,
    }
}

fn due_booking(alias: &str) -> Booking {
    booking(
        alias,
        TOMORROW,
        BookingStatus::Booked,
        Consent::Given,
        Lang::English,
    )
}

fn remind_one(
    desk: &ReminderDesk,
    outbox: &mut Outbox,
    l: &mut TestLedger,
    b: &Booking,
) -> Result<Queued, BookingError> {
    remind(desk, outbox, l, &scanner(), Some(NOW), RUN, VER_REMIND, b)
}

fn sweep(outbox: &mut Outbox, l: &mut TestLedger, mock: &mut MockConnector) -> usize {
    let at = NOW + 601;
    let report = common::sweep_in_covering_scope(outbox, l, &scanner(), Some(at), SUITE, mock)
        .expect("the sweep runs");
    report.dispatched.len()
}

fn ledger_text(l: &TestLedger) -> String {
    l.store()
        .entries()
        .unwrap()
        .iter()
        .map(|e| format!("{:?}", e.fields()))
        .collect::<Vec<_>>()
        .join("\n")
}

// --- reminder: the happy path ---

#[test]
fn a_reminder_is_staged_one_day_before_and_sent_once_through_scoped_dispatch() {
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    let queued = remind_one(&desk, &mut outbox, &mut l, &due_booking("K01")).unwrap();
    assert!(matches!(queued, Queued::New(_)));
    assert_eq!(outbox.items().len(), 1);
    let text = outbox.items()[0].text.clone();
    assert!(text.contains(TOMORROW));
    assert!(text.to_lowercase().contains("confirm") && text.to_lowercase().contains("cancel"));
    assert!(text.to_lowercase().contains("made with ai assistance"));

    let mut mock = MockConnector::new();
    assert_eq!(sweep(&mut outbox, &mut l, &mut mock), 1);
    assert_eq!(mock.calls().len(), 1);
    assert_eq!(mock.calls()[0].tenant_alias, "K01");
    assert_eq!(mock.calls()[0].text, text);
    assert_eq!(outbox.items()[0].status, ItemStatus::Sent);
}

#[test]
fn the_customer_is_reminded_once_even_if_the_run_repeats() {
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    let b = due_booking("K01");
    let first = remind_one(&desk, &mut outbox, &mut l, &b).unwrap();
    let again = remind_one(&desk, &mut outbox, &mut l, &b).unwrap();
    assert!(matches!(first, Queued::New(_)));
    assert!(matches!(again, Queued::Duplicate(_)));
    assert_eq!(outbox.items().len(), 1);

    let mut mock = MockConnector::new();
    assert_eq!(sweep(&mut outbox, &mut l, &mut mock), 1);
    // A later run after the send adds nothing and sends nothing.
    let after = remind_one(&desk, &mut outbox, &mut l, &b).unwrap();
    assert!(matches!(after, Queued::Duplicate(_)));
    assert_eq!(sweep(&mut outbox, &mut l, &mut mock), 0);
    assert_eq!(mock.calls().len(), 1);
}

#[test]
fn an_indonesian_customer_gets_the_indonesian_text() {
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::Indonesian);
    let mut outbox = Outbox::new();
    let b = booking(
        "K02",
        TOMORROW,
        BookingStatus::Booked,
        Consent::Given,
        Lang::Indonesian,
    );
    remind_one(&desk, &mut outbox, &mut l, &b).unwrap();
    let text = outbox.items()[0].text.to_lowercase();
    assert!(text.contains("konfirmasi") && text.contains("batal"));
    assert!(text.contains("dibuat dengan bantuan ai"));
}

// --- reminder: who is not reminded ---

#[test]
fn only_the_day_before_is_reminded() {
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    for date in [TODAY, "2026-11-20", "2026-12-18", "2026-11-17"] {
        let b = booking(
            "K01",
            date,
            BookingStatus::Booked,
            Consent::Given,
            Lang::English,
        );
        let err = remind_one(&desk, &mut outbox, &mut l, &b).unwrap_err();
        assert!(
            matches!(err, BookingError::Skipped(Skip::NotTheDayBefore)),
            "{date}"
        );
    }
    assert!(outbox.items().is_empty());
}

#[test]
fn a_bad_date_is_refused_and_nothing_is_sent() {
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    for date in ["2026-02-30", "tomorrow", "2026-13-01", "2026-11-1", ""] {
        let b = booking(
            "K01",
            date,
            BookingStatus::Booked,
            Consent::Given,
            Lang::English,
        );
        let err = remind_one(&desk, &mut outbox, &mut l, &b).unwrap_err();
        assert!(
            matches!(err, BookingError::Skipped(Skip::BadDate)),
            "{date}"
        );
    }
    assert!(outbox.items().is_empty());
}

#[test]
fn a_cancelled_booking_is_not_reminded() {
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    let b = booking(
        "K01",
        TOMORROW,
        BookingStatus::Cancelled,
        Consent::Given,
        Lang::English,
    );
    let err = remind_one(&desk, &mut outbox, &mut l, &b).unwrap_err();
    assert!(matches!(err, BookingError::Skipped(Skip::Cancelled)));
    assert!(outbox.items().is_empty());
    assert!(ledger_text(&l).contains("booking_skipped_cancelled"));
}

#[test]
fn a_customer_without_consent_is_not_reminded() {
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    for consent in [Consent::Withdrawn, Consent::Unknown] {
        let b = booking(
            "K01",
            TOMORROW,
            BookingStatus::Booked,
            consent,
            Lang::English,
        );
        let err = remind_one(&desk, &mut outbox, &mut l, &b).unwrap_err();
        assert!(matches!(err, BookingError::Skipped(Skip::NoConsent)));
    }
    assert!(outbox.items().is_empty());
}

// --- reminder: the approval of the text ---

#[test]
fn an_unapproved_text_is_never_sent() {
    let mut l = ledger();
    let desk = desk_with_both();
    let mut outbox = Outbox::new();
    let err = remind_one(&desk, &mut outbox, &mut l, &due_booking("K01")).unwrap_err();
    assert!(matches!(err, BookingError::Skipped(Skip::TextNotApproved)));
    assert!(outbox.items().is_empty());
    // Approving one language does not approve the other.
    approve(&desk, &mut l, Lang::English);
    let b = booking(
        "K02",
        TOMORROW,
        BookingStatus::Booked,
        Consent::Given,
        Lang::Indonesian,
    );
    let err = remind_one(&desk, &mut outbox, &mut l, &b).unwrap_err();
    assert!(matches!(err, BookingError::Skipped(Skip::TextNotApproved)));
}

#[test]
fn changing_the_text_after_approval_stops_the_reminders_until_it_is_approved_again() {
    let mut l = ledger();
    let mut desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    remind_one(&desk, &mut outbox, &mut l, &due_booking("K01")).unwrap();

    let changed = ReminderTemplate::custom(
        Lang::English,
        "Hello! See you on {date}. Reply CONFIRM to keep it or CANCEL to cancel it. Made with AI assistance.",
    )
    .unwrap();
    desk.set(changed);
    assert!(!desk.is_approved(&l, Lang::English));
    let err = remind_one(&desk, &mut outbox, &mut l, &due_booking("K03")).unwrap_err();
    assert!(matches!(err, BookingError::Skipped(Skip::TextNotApproved)));
    assert_eq!(outbox.items().len(), 1, "nothing new was staged");

    approve(&desk, &mut l, Lang::English);
    assert!(desk.is_approved(&l, Lang::English));
    remind_one(&desk, &mut outbox, &mut l, &due_booking("K03")).unwrap();
    assert!(outbox.items()[1].text.starts_with("Hello!"));
}

#[test]
fn a_later_decline_stops_the_reminders() {
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    desk.decline_text(
        &mut l,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        Lang::English,
    )
    .unwrap();
    assert!(!desk.is_approved(&l, Lang::English));
    let mut outbox = Outbox::new();
    let err = remind_one(&desk, &mut outbox, &mut l, &due_booking("K01")).unwrap_err();
    assert!(matches!(err, BookingError::Skipped(Skip::TextNotApproved)));
}

#[test]
fn only_the_owner_with_a_passkey_can_approve_the_text() {
    let mut l = ledger();
    let desk = desk_with_both();
    let go = |l: &mut TestLedger, role, key| {
        desk.approve_text(l, &scanner(), Some(NOW), role, key, Lang::English)
    };
    assert!(matches!(
        go(&mut l, Role::Viewer, Some(PASSKEY)),
        Err(BookingError::WrongRole)
    ));
    assert!(matches!(
        go(&mut l, Role::Owner, None),
        Err(BookingError::NoPasskey)
    ));
    let bad = PasskeyRecord {
        credential_id: "bad key!",
    };
    assert!(matches!(
        go(&mut l, Role::Owner, Some(bad)),
        Err(BookingError::NoPasskey)
    ));
    let no_clock = desk.approve_text(
        &mut l,
        &scanner(),
        None,
        Role::Owner,
        Some(PASSKEY),
        Lang::English,
    );
    assert!(matches!(no_clock, Err(BookingError::ClockUnavailable)));
    assert!(!desk.is_approved(&l, Lang::English));
}

#[test]
fn a_template_needs_the_date_the_label_and_both_reply_options() {
    let bad = |t: &str| ReminderTemplate::custom(Lang::English, t).unwrap_err();
    assert!(matches!(
        bad("See you. Reply CONFIRM or CANCEL. Made with AI assistance."),
        BookingError::BadTemplate(_)
    ));
    assert!(matches!(
        bad("See you {date}. Reply CONFIRM or CANCEL."),
        BookingError::BadTemplate(_)
    ));
    assert!(matches!(
        bad("See you {date}. Reply CONFIRM. Made with AI assistance."),
        BookingError::BadTemplate(_)
    ));
    assert!(matches!(
        bad("{date} {date}. Reply CONFIRM or CANCEL. Made with AI assistance."),
        BookingError::BadTemplate(_)
    ));
    let long = format!(
        "{{date}} {} CONFIRM CANCEL Made with AI assistance.",
        "x".repeat(500)
    );
    assert!(matches!(bad(&long), BookingError::BadTemplate(_)));
}

#[test]
fn a_text_that_fails_the_check_is_not_staged() {
    let mut l = ledger();
    let mut desk = ReminderDesk::new();
    // Passes the template rules, but links to a domain the owner never allowed.
    desk.set(
        ReminderTemplate::custom(
            Lang::English,
            "Pay at https://example.invalid/pay for {date}. Reply CONFIRM or CANCEL. Made with AI assistance.",
        )
        .unwrap(),
    );
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    let err = remind_one(&desk, &mut outbox, &mut l, &due_booking("K01")).unwrap_err();
    assert!(matches!(err, BookingError::Gate(_)), "{err}");
    assert!(outbox.items().is_empty());
}

// --- new time after a no-show ---

#[test]
fn a_no_show_gets_a_gentle_offer_without_any_approval_card() {
    let mut l = ledger();
    let mut outbox = Outbox::new();
    for (alias, lang) in [("K01", Lang::English), ("K02", Lang::Indonesian)] {
        let b = booking(alias, TODAY, BookingStatus::NoShow, Consent::Given, lang);
        let q = offer_new_time(
            &mut outbox,
            &mut l,
            &scanner(),
            Some(NOW),
            RUN,
            VER_NEW_TIME,
            &b,
        )
        .unwrap();
        assert!(matches!(q, Queued::New(_)));
    }
    assert_eq!(outbox.items().len(), 2);
    for item in outbox.items() {
        let t = item.text.to_lowercase();
        for scold in [
            "fail",
            "must",
            "late",
            "penalty",
            "fee",
            "charged",
            "wajib",
            "denda",
            "salah",
            "gagal",
            "terlambat",
        ] {
            assert!(!t.contains(scold), "no scolding word `{scold}` in `{t}`");
        }
        assert!(t.contains("new time") || t.contains("waktu baru"));
        assert!(t.contains("made with ai assistance") || t.contains("dibuat dengan bantuan ai"));
        assert!(matches!(
            item.origin,
            reeve_control::outbox::Origin::Auto(Level::Do)
        ));
    }
    let mut mock = MockConnector::new();
    assert_eq!(sweep(&mut outbox, &mut l, &mut mock), 2);
}

#[test]
fn the_new_time_offer_goes_out_once_and_only_to_a_real_no_show() {
    let mut l = ledger();
    let mut outbox = Outbox::new();
    let go = |outbox: &mut Outbox, l: &mut TestLedger, b: &Booking| {
        offer_new_time(outbox, l, &scanner(), Some(NOW), RUN, VER_NEW_TIME, b)
    };
    let miss = booking(
        "K01",
        "2026-11-16",
        BookingStatus::NoShow,
        Consent::Given,
        Lang::English,
    );
    assert!(matches!(
        go(&mut outbox, &mut l, &miss).unwrap(),
        Queued::New(_)
    ));
    assert!(matches!(
        go(&mut outbox, &mut l, &miss).unwrap(),
        Queued::Duplicate(_)
    ));

    let old = booking(
        "K02",
        "2026-11-10",
        BookingStatus::NoShow,
        Consent::Given,
        Lang::English,
    );
    assert!(matches!(
        go(&mut outbox, &mut l, &old).unwrap_err(),
        BookingError::Skipped(Skip::NotANoShow)
    ));
    let future = booking(
        "K03",
        TOMORROW,
        BookingStatus::NoShow,
        Consent::Given,
        Lang::English,
    );
    assert!(matches!(
        go(&mut outbox, &mut l, &future).unwrap_err(),
        BookingError::Skipped(Skip::NotANoShow)
    ));
    let came = booking(
        "K04",
        TODAY,
        BookingStatus::Booked,
        Consent::Given,
        Lang::English,
    );
    assert!(matches!(
        go(&mut outbox, &mut l, &came).unwrap_err(),
        BookingError::Skipped(Skip::NotANoShow)
    ));
    let cancelled = booking(
        "K05",
        TODAY,
        BookingStatus::Cancelled,
        Consent::Given,
        Lang::English,
    );
    assert!(matches!(
        go(&mut outbox, &mut l, &cancelled).unwrap_err(),
        BookingError::Skipped(Skip::Cancelled)
    ));
    let no_consent = booking(
        "K06",
        TODAY,
        BookingStatus::NoShow,
        Consent::Withdrawn,
        Lang::English,
    );
    assert!(matches!(
        go(&mut outbox, &mut l, &no_consent).unwrap_err(),
        BookingError::Skipped(Skip::NoConsent)
    ));
    assert_eq!(outbox.items().len(), 1);
}

#[test]
fn the_plan_has_its_own_workflow_and_key_per_booking() {
    let b = booking(
        "K01",
        TODAY,
        BookingStatus::NoShow,
        Consent::Given,
        Lang::English,
    );
    let p = plan_new_time(NOW, VER_NEW_TIME, &b).unwrap();
    assert_eq!(p.kind, Kind::NewTime);
    assert_eq!(p.parts.workflow_id, NEW_TIME_WORKFLOW);
    assert_eq!(p.parts.due_slot, TODAY);
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    let r = desk
        .plan_reminder(&l, NOW, VER_REMIND, &due_booking("K01"))
        .unwrap();
    assert_eq!(r.kind, Kind::Reminder);
    assert_eq!(r.parts.workflow_id, REMINDER_WORKFLOW);
    assert_ne!(r.parts.workflow_id, p.parts.workflow_id);
}

// --- scoped dispatch, pause, withdraw ---

#[test]
fn a_message_outside_the_approved_scope_is_held() {
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    remind_one(&desk, &mut outbox, &mut l, &due_booking("K01")).unwrap();
    remind_one(&desk, &mut outbox, &mut l, &due_booking("K02")).unwrap();

    // The owner approved the scope for K01 only.
    let scope = ApprovedScope::new(
        REMINDER_WORKFLOW,
        "booking reminders",
        VER_REMIND,
        &["outbound_message"],
        &[MOCK_CHANNEL],
        &["K01"],
        ScopeLimits {
            max_messages: 10,
            max_amount: 0,
            max_level: Level::Do,
        },
    );
    let mut book = ScopeBook::new();
    book.approve(
        &mut l,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        scope,
    )
    .expect("scope approved");
    let mut mock = MockConnector::new();
    let report = dispatch_due_in_scope(
        &mut outbox,
        &mut l,
        &scanner(),
        Some(NOW + 601),
        SUITE,
        &mut mock,
        &mut book,
    )
    .unwrap();
    assert_eq!(report.dispatched.len(), 1);
    assert_eq!(report.held.len(), 1);
    assert_eq!(mock.calls().len(), 1);
    assert_eq!(mock.calls()[0].tenant_alias, "K01");
}

#[test]
fn without_an_approved_scope_nothing_leaves() {
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    remind_one(&desk, &mut outbox, &mut l, &due_booking("K01")).unwrap();
    let mut book = ScopeBook::new();
    let mut mock = MockConnector::new();
    let report = dispatch_due_in_scope(
        &mut outbox,
        &mut l,
        &scanner(),
        Some(NOW + 601),
        SUITE,
        &mut mock,
        &mut book,
    )
    .unwrap();
    assert!(report.dispatched.is_empty());
    assert_eq!(report.held.len(), 1);
    assert!(mock.calls().is_empty());
}

#[test]
fn the_global_pause_holds_reminders() {
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    remind_one(&desk, &mut outbox, &mut l, &due_booking("K01")).unwrap();
    global_pause::pause(&mut l, &scanner(), Some(NOW + 5), Role::Owner).unwrap();
    let mut mock = MockConnector::new();
    let report = common::sweep_in_covering_scope(
        &mut outbox,
        &mut l,
        &scanner(),
        Some(NOW + 601),
        SUITE,
        &mut mock,
    )
    .unwrap();
    assert!(report.dispatched.is_empty());
    assert!(report.held.iter().any(|(_, h)| matches!(h, Held::Paused)));
    assert!(mock.calls().is_empty());
}

#[test]
fn a_booking_cancelled_inside_the_window_takes_the_reminder_back() {
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    let Queued::New(key) = remind_one(&desk, &mut outbox, &mut l, &due_booking("K01")).unwrap()
    else {
        panic!("a new message")
    };
    withdraw(&mut outbox, &mut l, &scanner(), Some(NOW + 60), &key).expect("taken back");
    let mut mock = MockConnector::new();
    assert_eq!(sweep(&mut outbox, &mut l, &mut mock), 0);
    assert!(mock.calls().is_empty());
    assert!(matches!(
        withdraw(&mut outbox, &mut l, &scanner(), Some(NOW + 61), &key),
        Err(UndoRefused::AlreadyUndone)
    ));
}

#[test]
fn after_the_window_the_reminder_cannot_be_taken_back() {
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    let Queued::New(key) = remind_one(&desk, &mut outbox, &mut l, &due_booking("K01")).unwrap()
    else {
        panic!("a new message")
    };
    let late = withdraw(&mut outbox, &mut l, &scanner(), Some(NOW + 700), &key);
    assert!(matches!(late, Err(UndoRefused::TooLate)));
}

#[test]
fn a_connector_refusal_leaves_no_second_send() {
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    remind_one(&desk, &mut outbox, &mut l, &due_booking("K01")).unwrap();
    let mut mock = MockConnector::new().then(Behavior::NotDelivered("down".into()));
    assert_eq!(sweep(&mut outbox, &mut l, &mut mock), 1);
    assert_eq!(mock.calls().len(), 1);
}

// --- receipts and safety ---

#[test]
fn staging_without_a_clock_is_refused() {
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    let r = remind(
        &desk,
        &mut outbox,
        &mut l,
        &scanner(),
        None,
        RUN,
        VER_REMIND,
        &due_booking("K01"),
    );
    assert!(matches!(r, Err(BookingError::ClockUnavailable)));
    assert!(outbox.items().is_empty());
}

#[test]
fn receipts_carry_codes_and_hashes_never_the_text() {
    let mut l = ledger();
    let desk = desk_with_both();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    remind_one(&desk, &mut outbox, &mut l, &due_booking("K01")).unwrap();
    let b = booking(
        "K09",
        TOMORROW,
        BookingStatus::Cancelled,
        Consent::Given,
        Lang::English,
    );
    let _ = remind_one(&desk, &mut outbox, &mut l, &b);
    let all = ledger_text(&l);
    assert!(all.contains("reminder"));
    assert!(!all.contains("Reply CONFIRM"));
    assert!(!all.contains("a booking on"));
    assert!(!all.contains("Ani Contoh"));
}

#[test]
fn staging_a_raw_text_needs_the_same_checks() {
    // `stage` is the one door: a planned message with a text that was never validated is refused
    // when the text breaks the Validator.
    let mut l = ledger();
    let mut outbox = Outbox::new();
    let mut p = plan_new_time(
        NOW,
        VER_NEW_TIME,
        &booking(
            "K01",
            TODAY,
            BookingStatus::NoShow,
            Consent::Given,
            Lang::English,
        ),
    )
    .unwrap();
    p.text = "Visit https://example.invalid/pay now".to_string();
    let r = stage(&mut outbox, &mut l, &scanner(), Some(NOW), RUN, &p);
    assert!(r.is_err());
    assert!(outbox.items().is_empty());
}

#[test]
fn a_reminder_taken_back_for_a_cancel_does_not_use_up_the_day() {
    let desk = desk_with_both();
    let b = due_booking("K01");
    for restart in [false, true] {
        let mut l = ledger();
        approve(&desk, &mut l, Lang::English);
        let mut outbox = Outbox::new();
        // Booked, reminded, cancelled; then booked and cancelled once more the same day.
        for round in 0..2 {
            let queued = remind_one(&desk, &mut outbox, &mut l, &b).unwrap();
            let Queued::New(key) = queued else {
                panic!("round {round}, restart {restart}: {queued:?}");
            };
            withdraw(&mut outbox, &mut l, &scanner(), Some(NOW + 60), &key).unwrap();
            if restart {
                outbox = Outbox::new();
            }
        }
        // The booking that stands gets exactly one reminder, also when asked twice.
        let queued = remind_one(&desk, &mut outbox, &mut l, &b).unwrap();
        assert!(matches!(queued, Queued::New(_)), "{queued:?}");
        let again = remind_one(&desk, &mut outbox, &mut l, &b).unwrap();
        assert!(matches!(again, Queued::Duplicate(_)), "{again:?}");
        let mut mock = MockConnector::new();
        assert_eq!(sweep(&mut outbox, &mut l, &mut mock), 1);
        let after = remind_one(&desk, &mut Outbox::new(), &mut l, &b).unwrap();
        assert!(matches!(after, Queued::Duplicate(_)), "{after:?}");
    }
}

#[test]
fn the_owners_own_undo_of_a_reminder_stays_final() {
    let desk = desk_with_both();
    let b = due_booking("K01");
    let mut l = ledger();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    let Ok(Queued::New(key)) = remind_one(&desk, &mut outbox, &mut l, &b) else {
        panic!("a new message");
    };
    outbox
        .undo(&mut l, &scanner(), Some(NOW + 60), &key, Level::Do)
        .unwrap();
    // A later cancel finds nothing to take back and does not reopen the day.
    let late = withdraw(&mut outbox, &mut l, &scanner(), Some(NOW + 61), &key);
    assert!(matches!(late, Err(UndoRefused::AlreadyUndone)));
    for outbox in [&mut outbox, &mut Outbox::new()] {
        let queued = remind_one(&desk, outbox, &mut l, &b).unwrap();
        assert!(matches!(queued, Queued::Duplicate(_)), "{queued:?}");
    }
}

/// Refuses the one write after `fail_after` good ones.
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

#[test]
fn a_take_back_that_fails_halfway_does_not_queue_a_second_reminder() {
    let desk = desk_with_both();
    let b = due_booking("K01");
    let mut l = ledger();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    let Ok(Queued::New(key)) = remind_one(&desk, &mut outbox, &mut l, &b) else {
        panic!("a new message");
    };
    // The first write of the take-back is saved, the undo itself is not.
    let store = FlakyStore {
        inner: std::mem::take(l.store_mut()),
        fail_after: Some(1),
    };
    let mut flaky = Ledger::open(store).unwrap();
    let failed = withdraw(&mut outbox, &mut flaky, &scanner(), Some(NOW + 60), &key);
    assert!(matches!(failed, Err(UndoRefused::Receipt(_))), "{failed:?}");
    let mut l = Ledger::open(std::mem::take(&mut flaky.store_mut().inner)).unwrap();
    let queued = remind_one(&desk, &mut outbox, &mut l, &b).unwrap();
    assert!(matches!(queued, Queued::Duplicate(_)), "{queued:?}");
    assert_eq!(outbox.items().len(), 1);
}

// ---- held too long (T-PL-955): a pause, or a program that was off ----

/// 2026-11-19 00:00 in WIB: the day of the booking.
const BOOKING_DAY: u64 = 1_795_021_200;

fn sweep_at(outbox: &mut Outbox, l: &mut TestLedger, mock: &mut MockConnector, at: u64) -> usize {
    common::sweep_in_covering_scope(outbox, l, &scanner(), Some(at), SUITE, mock)
        .expect("the sweep runs")
        .dispatched
        .len()
}

#[test]
fn a_reminder_held_until_the_day_of_the_booking_is_not_sent() {
    let desk = desk_with_both();
    let mut l = ledger();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    remind_one(&desk, &mut outbox, &mut l, &due_booking("K01")).unwrap();

    // Nothing ran until the afternoon of the booking: the appointment may be going on, or over.
    let mut mock = MockConnector::new();
    let afternoon = BOOKING_DAY + 14 * 3_600;
    assert_eq!(sweep_at(&mut outbox, &mut l, &mut mock, afternoon), 0);
    assert_eq!(outbox.items()[0].status, ItemStatus::Undone);
    assert!(ledger_text(&l).contains("date_passed"));
    assert_eq!(sweep_at(&mut outbox, &mut l, &mut mock, afternoon + 60), 0);
}

#[test]
fn a_reminder_held_until_late_on_the_day_before_still_goes() {
    let desk = desk_with_both();
    let mut l = ledger();
    approve(&desk, &mut l, Lang::English);
    let mut outbox = Outbox::new();
    remind_one(&desk, &mut outbox, &mut l, &due_booking("K01")).unwrap();

    let mut mock = MockConnector::new();
    assert_eq!(
        sweep_at(&mut outbox, &mut l, &mut mock, BOOKING_DAY - 60),
        1
    );
}

#[test]
fn a_new_time_offer_held_past_its_days_is_not_sent() {
    let mut l = ledger();
    let mut outbox = Outbox::new();
    let miss = booking(
        "K01",
        "2026-11-16",
        BookingStatus::NoShow,
        Consent::Given,
        Lang::English,
    );
    offer_new_time(
        &mut outbox,
        &mut l,
        &scanner(),
        Some(NOW),
        RUN,
        VER_NEW_TIME,
        &miss,
    )
    .unwrap();

    // Three days after the 16th is the 19th. On the 20th the offer is over.
    let mut mock = MockConnector::new();
    let too_late = BOOKING_DAY + 86_400 + 3_600;
    assert_eq!(sweep_at(&mut outbox, &mut l, &mut mock, too_late), 0);
    assert_eq!(outbox.items()[0].status, ItemStatus::Undone);
}
