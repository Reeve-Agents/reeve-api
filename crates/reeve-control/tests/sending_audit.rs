//! Auditor attacks on the sending path (T-CT-850, T-CT-851, T-CT-852, T-DC-850, T-CN-850,
//! T-WF-854): an open approval card, what the cards promise, a call for a held message and the
//! exact second the window closes. Every value is invented and every clock is a fixed fake.

mod common;

use reeve_control::dispatch::{
    audit_calls, Behavior, CallProblem, DispatchReport, MockConnector, RecordedCall,
};
use reeve_control::erasure::Holder;
use reeve_control::erasure_holders::Messages;
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{ItemStatus, KeyParts, Origin, Outbox, OutboxItem, StageRequest};
use reeve_control::outbox_gate::{
    approve_card, check_approve_card, check_window_payload, window_payload, Answer, AskDesk,
    Submit, Submitted, WindowPayload,
};
use reeve_control::send_record::recover;
use reeve_receipts::{Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::validator::Facts;
use reeve_verify::{Gate, Lang};

const RUN: &str = "run-1";
const TEXT: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000001";
const SUITE: &str = "suite-v1";
const NOW: u64 = 1_795_000_000;

type TestLedger = Ledger<MemoryStore>;

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn ledger() -> TestLedger {
    let mut l = Ledger::open(MemoryStore::default()).expect("empty ledger opens");
    let facts = Facts {
        prices: vec![1_250_000],
        max_length: 300,
        ..Facts::default()
    };
    Gate::new(&facts)
        .check(&mut l, &scanner(), "2026-12-01T09:00:00.000Z", RUN, TEXT)
        .expect("the sample draft passes");
    append_audit(
        &mut l,
        &scanner(),
        &AuditResult {
            at: "2026-12-01T09:01:00.000Z",
            run_id: RUN,
            version_hash: VERSION,
            passed: true,
            score: 100,
            counts: Some((1, 1)),
            suite_version: Some(SUITE),
        },
    )
    .expect("audit recorded");
    l
}

fn parts(class: ActionClass) -> KeyParts {
    KeyParts {
        workflow_id: "rent-reminders".into(),
        version_hash: VERSION.into(),
        tenant_alias: "t-01".into(),
        action_class: class,
        due_slot: "2027-01".into(),
    }
}

fn submit(class: ActionClass, level: Level, unusual: bool) -> Submit<'static> {
    Submit {
        run_id: RUN,
        parts: parts(class),
        text: TEXT,
        supplied_key: None,
        level,
        unusual,
        lang: Lang::English,
        subject: "the rent reminder",
        recipient: "Room K01",
    }
}

fn sweep(ob: &mut Outbox, l: &mut TestLedger, at: u64, c: &mut MockConnector) -> DispatchReport {
    common::sweep_in_covering_scope(ob, l, &scanner(), Some(at), SUITE, c).expect("a sweep")
}

/// One item staged by itself at `level`.
fn staged(l: &mut TestLedger, level: Level) -> (Outbox, OutboxItem) {
    let mut ob = Outbox::new();
    let req = StageRequest {
        run_id: RUN,
        parts: parts(ActionClass::OutboundMessage),
        text: TEXT,
        supplied_key: None,
        origin: Origin::Auto(level),
    };
    ob.stage(l, &scanner(), Some(NOW), &req).expect("stages");
    let item = ob.items()[0].clone();
    (ob, item)
}

/// The card says "nothing goes out before you say yes". The next check finds the same message
/// with more trust, or no longer unusual: it must not go out while the card is unanswered.
#[test]
fn a_message_with_an_open_card_is_not_sent_by_a_later_check() {
    let later = [
        (Level::Do, false),
        (Level::DoAndReport, false),
        (Level::AskIfUnusual, false),
    ];
    for (level, unusual) in later {
        let mut l = ledger();
        let (mut desk, mut ob) = (AskDesk::new(), Outbox::new());
        let class = ActionClass::OutboundMessage;
        let first = submit(class, Level::AskIfUnusual, true);
        let Ok(Submitted::Asked(key)) = desk.submit(&mut ob, &mut l, &scanner(), Some(NOW), &first)
        else {
            panic!("expected a question");
        };

        let again = submit(class, level, unusual);
        let got = desk.submit(&mut ob, &mut l, &scanner(), Some(NOW + 60), &again);
        assert_eq!(
            got.expect("a second check"),
            Submitted::AlreadyAsked(key.clone()),
            "{level:?}"
        );
        let mut c = MockConnector::new();
        sweep(&mut ob, &mut l, NOW + 5_000, &mut c);
        assert!(c.calls().is_empty(), "{level:?}: sent with the card open");

        desk.answer(
            &mut ob,
            &mut l,
            &scanner(),
            Some(NOW + 6_000),
            &key,
            Answer::DontSend,
        )
        .expect("the card was still open");
        sweep(&mut ob, &mut l, NOW + 20_000, &mut c);
        assert!(c.calls().is_empty(), "{level:?}: sent after Don't send");
    }
}

fn payload(item: &OutboxItem, lang: Lang) -> WindowPayload {
    window_payload(item, Some(NOW + 1), lang, "the rent reminder", "Room K01").expect("waiting")
}

/// An undo drops one level (BR-002). Only a step that lands on "ask if unusual" or "ask" asks
/// again, so the card must not promise a question to a step that will run by itself.
#[test]
fn the_waiting_card_does_not_promise_a_question_that_will_not_come() {
    for level in [Level::Do, Level::DoAndReport] {
        assert!(level.one_lower() != Level::Ask);
        let (_, item) = staged(&mut ledger(), level);
        let en = payload(&item, Lang::English);
        let id = payload(&item, Lang::Indonesian);
        assert!(!en.template.risk.contains("asks you first"), "{level:?}");
        assert!(!id.template.risk.contains("bertanya dulu"), "{level:?}");
        assert!(en.template.risk.contains("less on its own"), "{level:?}");
        assert!(check_window_payload(&en).is_empty());
        assert!(check_window_payload(&id).is_empty());
    }
    let (_, item) = staged(&mut ledger(), Level::AskIfUnusual);
    assert!(payload(&item, Lang::English)
        .template
        .risk
        .contains("asks you first next time"));
}

/// A refund or a late fee is never allowed to run alone, and an unusual case is asked although
/// the step has earned its trust. "Explain first" must be true for those too.
#[test]
fn explain_first_does_not_say_the_right_is_still_to_be_earned() {
    for lang in [Lang::English, Lang::Indonesian] {
        let card = approve_card(lang, "the refund", "Room K01");
        let why = card.template.explain_first.to_lowercase();
        assert!(!why.contains("earned"), "{why}");
        assert!(!why.contains("belum dipercaya"), "{why}");
        assert!(check_approve_card(&card).is_empty());
    }
}

/// The checker for "no unexpected call" must also see a call for a message that was held.
#[test]
fn a_call_for_a_held_message_is_reported() {
    let (_, item) = staged(&mut ledger(), Level::Do);
    let call = RecordedCall {
        idempotency_key: item.key.0.clone(),
        tenant_alias: "t-01".into(),
        action_class: "outbound_message".into(),
        text: TEXT.into(),
    };
    let held = [item.key.clone()];
    let got = audit_calls(std::slice::from_ref(&item), &held, &[call]);
    assert_eq!(
        got,
        [CallProblem::CalledWhileHeld {
            key: item.key.0.clone()
        }]
    );
}

#[test]
fn the_window_closes_for_the_card_and_for_undo_at_the_same_second() {
    let mut l = ledger();
    let (mut ob, item) = staged(&mut l, Level::Do);
    let card = |at| {
        window_payload(
            &item,
            Some(at),
            Lang::English,
            "the rent reminder",
            "Room K01",
        )
    };
    let last = card(NOW + 599).expect("still shown at 09:59");
    assert_eq!((last.remaining_secs, last.remaining_minutes), (1, 1));
    assert!(card(NOW + 600).is_none(), "closed at 10:00");

    let late = ob.undo(&mut l, &scanner(), Some(NOW + 600), &item.key, Level::Do);
    assert!(late.is_err(), "10:00 is already too late");
    let undone = ob
        .undo(&mut l, &scanner(), Some(NOW + 599), &item.key, Level::Do)
        .expect("09:59 is in time");
    assert_eq!(undone.level_after, Level::DoAndReport);
    let receipts = l
        .store()
        .entries()
        .expect("readable")
        .iter()
        .filter(|e| e.fields().get("event").and_then(|v| v.as_str()) == Some("outbox_undone"))
        .count();
    assert_eq!(receipts, 1);
    let mut c = MockConnector::new();
    sweep(&mut ob, &mut l, NOW + 600, &mut c);
    assert!(c.calls().is_empty());
}

/// A refused message did not go out, so the refusal to cancel it must not say it was sent.
#[test]
fn a_refused_message_is_not_called_sent() {
    let mut l = ledger();
    let (mut ob, item) = staged(&mut l, Level::Do);
    let mut c = MockConnector::new().then(Behavior::NotDelivered("busy".into()));
    sweep(&mut ob, &mut l, NOW + 600, &mut c);
    let no = ob
        .undo(&mut l, &scanner(), Some(NOW + 700), &item.key, Level::Do)
        .expect_err("the window is closed");
    let en = no.owner_message(Lang::English);
    assert!(en.contains("did not go out"), "{en}");
    assert!(!no
        .owner_message(Lang::Indonesian)
        .starts_with("Sudah terkirim"));
}

/// Two copies of the program over one ledger: the one that did not send still shows the message
/// as waiting, and must take the ledger's word, not its own.
#[test]
fn a_second_copy_does_not_send_what_the_first_one_sent() {
    let mut l = ledger();
    let (mut first, item) = staged(&mut l, Level::Do);
    let mut second = recover(vec![item], &mut l, &scanner(), Some(NOW + 1)).expect("clock");
    let mut c = MockConnector::new();
    sweep(&mut first, &mut l, NOW + 600, &mut c);
    let report = sweep(&mut second.outbox, &mut l, NOW + 700, &mut c);
    assert_eq!(c.calls().len(), 1);
    assert_eq!(report.held.len(), 1);
}

/// A send with no answer stays one call, whatever happens next: more sweeps, the same message
/// queued again, or a restart from the items as they were before the send.
#[test]
fn a_send_with_no_answer_is_never_tried_again() {
    let mut l = ledger();
    let (mut ob, before) = staged(&mut l, Level::Do);
    let mut c = MockConnector::new().then(Behavior::Unknown);
    let report = sweep(&mut ob, &mut l, NOW + 600, &mut c);
    assert_eq!(report.cards.len(), 1);
    assert!(report.cards[0].english.choices[0].recommended, "hold");
    for at in [NOW + 700, NOW + 90_000] {
        assert!(sweep(&mut ob, &mut l, at, &mut c).cards.is_empty());
    }
    let mut back = recover(vec![before], &mut l, &scanner(), Some(NOW + 100_000)).expect("clock");
    assert!(back.cards.is_empty(), "the card was raised already");
    assert_eq!(back.already_unknown.len(), 1);
    sweep(&mut back.outbox, &mut l, NOW + 200_000, &mut c);
    assert_eq!(c.calls().len(), 1);
}

/// Erasing a customer ends a refused message before it is tried again, and leaves the record of a
/// message that did go out as it is.
#[test]
fn an_erasure_ends_a_refused_message_and_does_not_unsay_a_sent_one() {
    for (answer, want) in [
        (Behavior::NotDelivered("busy".into()), ItemStatus::Undone),
        (Behavior::Accept, ItemStatus::Sent),
    ] {
        let mut l = ledger();
        let (mut ob, _) = staged(&mut l, Level::Do);
        let mut c = MockConnector::new().then(answer);
        sweep(&mut ob, &mut l, NOW + 600, &mut c);
        let mut ask = AskDesk::new();
        let mut part = Messages {
            outbox: &mut ob,
            ask: &mut ask,
        };
        Holder::<MemoryStore>::erase(&mut part, "t-01", &mut l, &scanner(), NOW + 700)
            .expect("erased");
        sweep(&mut ob, &mut l, NOW + 800, &mut c);
        assert_eq!(c.calls().len(), 1);
        assert_eq!(ob.items()[0].status, want);
        assert!(ob.items()[0].text.is_empty());
    }
}

/// The cancel is written down, so a restart does not bring the refused message back. A copy of
/// the program that did not see the send does not call a sent message cancelled.
#[test]
fn what_an_erasure_ends_stays_ended_and_another_copys_send_is_not_cancelled() {
    let erase = |ob: &mut Outbox, l: &mut TestLedger| {
        let mut ask = AskDesk::new();
        let mut part = Messages {
            outbox: ob,
            ask: &mut ask,
        };
        Holder::<MemoryStore>::erase(&mut part, "t-01", l, &scanner(), NOW + 700).expect("erased");
    };

    let mut l = ledger();
    let (mut ob, before) = staged(&mut l, Level::Do);
    let mut c = MockConnector::new().then(Behavior::NotDelivered("busy".into()));
    sweep(&mut ob, &mut l, NOW + 600, &mut c);
    erase(&mut ob, &mut l);
    let back = recover(vec![before], &mut l, &scanner(), Some(NOW + 800)).expect("clock");
    assert_eq!(back.outbox.items()[0].status, ItemStatus::Undone);

    let mut l = ledger();
    let (mut first, item) = staged(&mut l, Level::Do);
    let mut second = recover(vec![item], &mut l, &scanner(), Some(NOW + 1)).expect("clock");
    sweep(&mut first, &mut l, NOW + 600, &mut MockConnector::new());
    erase(&mut second.outbox, &mut l);
    assert_ne!(second.outbox.items()[0].status, ItemStatus::Undone);
}
