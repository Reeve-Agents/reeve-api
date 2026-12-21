//! T-WF-855: the owner's answer to the "not sure it went out" card.
//!
//! Every value is invented and every clock is a fixed fake. The reminder is a rent reminder, one
//! example of a message; the same steps serve an invoice, a bill, a subscription notice or a
//! post. The connector is the in-memory mock: 0 sockets, 0 real sends.

mod common;
use reeve_control::dispatch::{audit_calls, Behavior, Held, MockConnector, Outcome, MAX_ATTEMPTS};
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{
    IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox, OutboxItem, StageRequest,
    UNDO_WINDOW_SECS,
};
use reeve_control::p2_defs::OnSilence;
use reeve_control::role::Role;
use reeve_control::send_record::{
    check_unknown_card, recover, send_trail, unknown_card, SendState,
};
use reeve_control::unknown_answer::{
    answer_trail, AnswerError, AnswerTrail, Answered, Raised, Reply, UnknownAnswer, UnknownDesk,
};
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::validator::Facts;
use reeve_verify::{draft_hash, Gate, Lang};

const RUN: &str = "run-1";
const TEXT: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000001";
const SUITE: &str = "suite-v1";
/// A fixed fake "now".
const NOW: u64 = 1_795_000_000;
const DUE: u64 = NOW + UNDO_WINDOW_SECS;
/// A fixed fake time for the owner's answer, a little after the unsure send.
const ANSWER_AT: u64 = DUE + 3_600;

type L = Ledger<MemoryStore>;

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn checked_ledger() -> L {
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

fn parts(alias: &str) -> KeyParts {
    KeyParts {
        workflow_id: "rent-reminders".into(),
        version_hash: VERSION.into(),
        tenant_alias: alias.into(),
        action_class: ActionClass::OutboundMessage,
        due_slot: "2027-01".into(),
    }
}

/// A message whose send got no answer: `Unknown`, one card, one connector call.
fn unsure(alias: &str) -> (Outbox, L, MockConnector, IdempotencyKey) {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let req = StageRequest {
        run_id: RUN,
        parts: parts(alias),
        text: TEXT,
        supplied_key: None,
        origin: Origin::Auto(Level::Do),
    };
    let key = ob
        .stage(&mut l, &scanner(), Some(NOW), &req)
        .expect("stages")
        .key()
        .clone();
    let mut c = MockConnector::new().then(Behavior::Unknown);
    let report =
        common::sweep_in_covering_scope(&mut ob, &mut l, &scanner(), Some(DUE), SUITE, &mut c)
            .expect("sweep");
    assert_eq!(report.dispatched[0].outcome, Outcome::Unknown);
    assert_eq!(report.cards.len(), 1);
    (ob, l, c, key)
}

fn open_desk(ob: &Outbox, l: &L, key: &IdempotencyKey) -> UnknownDesk {
    let mut desk = UnknownDesk::new();
    assert_eq!(desk.raise(ob, l, key).unwrap(), Raised::Opened);
    desk
}

fn reply(
    desk: &mut UnknownDesk,
    ob: &mut Outbox,
    l: &mut L,
    key: &IdempotencyKey,
    role: Role,
    a: UnknownAnswer,
) -> Result<Answered, AnswerError> {
    desk.answer(
        ob,
        l,
        &scanner(),
        Some(ANSWER_AT),
        Reply {
            key,
            role,
            answer: a,
        },
    )
}

fn count(l: &L, event: &str, r#ref: Option<&str>, key: &IdempotencyKey) -> usize {
    l.store()
        .entries()
        .unwrap()
        .iter()
        .filter(|e| {
            let f = e.fields();
            f.get("event").and_then(|v| v.as_str()) == Some(event)
                && f.get("operation_id").and_then(|v| v.as_str()) == Some(key.as_str())
                && r#ref.is_none_or(|r| f.get("ref").and_then(|v| v.as_str()) == Some(r))
        })
        .count()
}

fn status(ob: &Outbox, key: &IdempotencyKey) -> ItemStatus {
    ob.get(key).expect("item is there").status
}

fn chain_ok(l: &L) {
    verify(&l.store().entries().unwrap()).expect("chain verifies");
}

// ---- hold it ----

#[test]
fn hold_it_keeps_the_message_closed_and_writes_a_receipt() {
    let (mut ob, mut l, mut c, key) = unsure("t-01");
    let mut desk = open_desk(&ob, &l, &key);
    let done = reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::HoldIt,
    );
    assert_eq!(done.unwrap(), Answered::Held);
    assert_eq!(count(&l, "exception_raised", Some("owner_hold"), &key), 1);
    assert_eq!(send_trail(&l, &key).unwrap().state, SendState::Unknown);
    assert_eq!(status(&ob, &key), ItemStatus::Unknown);
    // Even a late sweep sends nothing.
    let r = common::sweep_in_covering_scope(
        &mut ob,
        &mut l,
        &scanner(),
        Some(ANSWER_AT + 9_999),
        SUITE,
        &mut c,
    )
    .unwrap();
    assert!(r.dispatched.is_empty());
    assert_eq!(c.calls().len(), 1);
    chain_ok(&l);
}

#[test]
fn holding_twice_is_refused_with_a_plain_reason() {
    let (mut ob, mut l, _c, key) = unsure("t-01");
    let mut desk = open_desk(&ob, &l, &key);
    reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Manager,
        UnknownAnswer::HoldIt,
    )
    .unwrap();
    let err = reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::HoldIt,
    )
    .unwrap_err();
    assert!(matches!(err, AnswerError::AlreadyHolding));
    assert!(!err.owner_message(Lang::English).is_empty());
    assert!(!err.owner_message(Lang::Indonesian).is_empty());
    assert_eq!(count(&l, "exception_raised", Some("owner_hold"), &key), 1);
    assert_eq!(count(&l, "blocked", Some("answer_repeat"), &key), 1);
}

#[test]
fn silence_means_hold_and_the_question_stays_open() {
    let (mut ob, mut l, c, key) = unsure("t-01");
    let mut desk = open_desk(&ob, &l, &key);
    desk.on_silence(&ob, &mut l, &scanner(), Some(ANSWER_AT), &key)
        .unwrap();
    assert_eq!(count(&l, "exception_raised", Some("owner_silent"), &key), 1);
    assert_eq!(c.calls().len(), 1, "silence never sends again");
    assert_eq!(status(&ob, &key), ItemStatus::Unknown);
    assert_eq!(desk.open_keys().len(), 1, "asked again at the next check");
    // The owner can still answer afterwards.
    let done = reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::ItWasSent,
    );
    assert_eq!(done.unwrap(), Answered::RecordedSent);
    chain_ok(&l);
}

#[test]
fn the_card_default_on_silence_is_to_hold() {
    for lang in [Lang::English, Lang::Indonesian] {
        let card = unknown_card(lang);
        assert_eq!(card.on_silence, OnSilence::Wait);
        let rec: Vec<_> = card.choices.iter().filter(|c| c.recommended).collect();
        assert_eq!(rec.len(), 1);
        assert_eq!(rec[0].label, UnknownAnswer::HoldIt.label(lang));
    }
}

// ---- it was sent ----

#[test]
fn it_was_sent_records_sent_and_never_resends() {
    let (mut ob, mut l, mut c, key) = unsure("t-01");
    let mut desk = open_desk(&ob, &l, &key);
    let done = reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::ItWasSent,
    );
    assert_eq!(done.unwrap(), Answered::RecordedSent);
    assert_eq!(
        count(&l, "message_sent_by_owner", Some("owner_said_sent"), &key),
        1
    );
    assert_eq!(count(&l, "message_sent", None, &key), 0);
    assert_eq!(send_trail(&l, &key).unwrap().state, SendState::Sent);
    assert_eq!(status(&ob, &key), ItemStatus::Sent);
    assert_eq!(answer_trail(&l, &key).unwrap(), AnswerTrail::SaidSent);
    assert!(desk.open_keys().is_empty());
    let r = common::sweep_in_covering_scope(
        &mut ob,
        &mut l,
        &scanner(),
        Some(ANSWER_AT + 9_999),
        SUITE,
        &mut c,
    )
    .unwrap();
    assert!(r.dispatched.is_empty());
    assert_eq!(c.calls().len(), 1, "no connector call for this answer");
    chain_ok(&l);
}

// ---- send it again ----

#[test]
fn send_it_again_makes_exactly_one_new_attempt_under_a_new_key() {
    let (mut ob, mut l, mut c, key) = unsure("t-01");
    let mut desk = open_desk(&ob, &l, &key);
    let done = reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::SendItAgain,
    )
    .unwrap();
    let Answered::SendAgain {
        new_key,
        already_queued,
    } = done
    else {
        panic!("expected a new send");
    };
    assert!(!already_queued);
    assert_ne!(new_key, key);
    // The link receipt on the old key and the staged receipt on the new key.
    let link = format!("resend_as:{}", new_key.as_str());
    assert_eq!(count(&l, "exception_raised", Some(&link), &key), 1);
    assert_eq!(
        answer_trail(&l, &key).unwrap(),
        AnswerTrail::Resent(new_key.as_str().into())
    );
    let staged = l
        .store()
        .entries()
        .unwrap()
        .into_iter()
        .find(|e| {
            let f = e.fields();
            f.get("event").and_then(|v| v.as_str()) == Some("outbox_staged")
                && f.get("operation_id").and_then(|v| v.as_str()) == Some(new_key.as_str())
        })
        .expect("the new staged receipt");
    let reason = staged
        .fields()
        .get("reason")
        .and_then(|v| v.as_str())
        .unwrap()
        .to_string();
    assert_eq!(reason, format!("resend_of:{}", key.as_str()));
    // Nothing goes out before the undo window closes.
    let early = common::sweep_in_covering_scope(
        &mut ob,
        &mut l,
        &scanner(),
        Some(ANSWER_AT + 1),
        SUITE,
        &mut c,
    )
    .unwrap();
    assert!(early.dispatched.is_empty());
    assert_eq!(c.calls().len(), 1);
    // After the window: exactly one send, under the new key, with the same text.
    let at = ANSWER_AT + UNDO_WINDOW_SECS;
    let mut c2 = MockConnector::new();
    let expected: Vec<OutboxItem> = ob.due(at).into_iter().cloned().collect();
    assert_eq!(expected.len(), 1);
    let r = common::sweep_in_covering_scope(&mut ob, &mut l, &scanner(), Some(at), SUITE, &mut c2)
        .unwrap();
    assert_eq!(r.dispatched.len(), 1);
    assert_eq!(r.dispatched[0].outcome, Outcome::Accepted);
    assert_eq!(c2.calls_for(new_key.as_str()), 1);
    assert_eq!(c2.calls_for(key.as_str()), 0);
    assert_eq!(c2.calls()[0].text, TEXT);
    assert_eq!(draft_hash(&c2.calls()[0].text), draft_hash(TEXT));
    assert_eq!(status(&ob, &new_key), ItemStatus::Sent);
    // The old unsure send is untouched and is never sent again.
    assert_eq!(status(&ob, &key), ItemStatus::Unknown);
    let again = common::sweep_in_covering_scope(
        &mut ob,
        &mut l,
        &scanner(),
        Some(at + 99_999),
        SUITE,
        &mut c2,
    )
    .unwrap();
    assert!(again.dispatched.is_empty());
    assert_eq!(c2.calls().len(), 1);
    assert!(audit_calls(&expected, &[], c2.calls()).is_empty());
    chain_ok(&l);
}

#[test]
fn a_resend_that_fails_is_not_tried_a_second_time() {
    let (mut ob, mut l, _c, key) = unsure("t-01");
    let mut desk = open_desk(&ob, &l, &key);
    let Answered::SendAgain { new_key, .. } = reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::SendItAgain,
    )
    .unwrap() else {
        panic!("expected a new send");
    };
    const { assert!(MAX_ATTEMPTS > 1) };
    let mut c2 = MockConnector::new().then(Behavior::NotDelivered("refused".into()));
    let at = ANSWER_AT + UNDO_WINDOW_SECS;
    common::sweep_in_covering_scope(&mut ob, &mut l, &scanner(), Some(at), SUITE, &mut c2).unwrap();
    let later = common::sweep_in_covering_scope(
        &mut ob,
        &mut l,
        &scanner(),
        Some(at + 5_000),
        SUITE,
        &mut c2,
    )
    .unwrap();
    assert_eq!(
        c2.calls_for(new_key.as_str()),
        1,
        "one new attempt, no more"
    );
    assert!(later
        .held
        .iter()
        .any(|(k, why)| k == &new_key && matches!(why, Held::TooManyTries)));
    chain_ok(&l);
}

#[test]
fn a_resend_with_no_answer_raises_its_own_card() {
    let (mut ob, mut l, _c, key) = unsure("t-01");
    let mut desk = open_desk(&ob, &l, &key);
    let Answered::SendAgain { new_key, .. } = reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::SendItAgain,
    )
    .unwrap() else {
        panic!("expected a new send");
    };
    let mut c2 = MockConnector::new().then(Behavior::Unknown);
    let at = ANSWER_AT + UNDO_WINDOW_SECS;
    let r = common::sweep_in_covering_scope(&mut ob, &mut l, &scanner(), Some(at), SUITE, &mut c2)
        .unwrap();
    assert_eq!(r.cards.len(), 1);
    assert_eq!(desk.raise(&ob, &l, &new_key).unwrap(), Raised::Opened);
    assert_eq!(c2.calls().len(), 1);
}

#[test]
fn answering_send_again_twice_in_a_row_queues_one_message() {
    let (mut ob, mut l, _c, key) = unsure("t-01");
    let mut desk = open_desk(&ob, &l, &key);
    reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::SendItAgain,
    )
    .unwrap();
    let err = reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::SendItAgain,
    )
    .unwrap_err();
    assert!(matches!(err, AnswerError::AlreadyAnswered));
    assert_eq!(ob.items().len(), 2, "the old item and one new item");
    assert_eq!(count(&l, "blocked", Some("answer_repeat"), &key), 1);
}

#[test]
fn a_draft_that_is_no_longer_cleared_is_not_sent_again() {
    let (mut ob, mut l, c, key) = unsure("t-01");
    let mut desk = open_desk(&ob, &l, &key);
    // A ledger with no passing check for this run: the resend is refused.
    let mut empty = Ledger::open(MemoryStore::default()).unwrap();
    let err = desk
        .answer(
            &mut ob,
            &mut empty,
            &scanner(),
            Some(ANSWER_AT),
            Reply {
                key: &key,
                role: Role::Owner,
                answer: UnknownAnswer::SendItAgain,
            },
        )
        .unwrap_err();
    assert!(matches!(
        err,
        AnswerError::NotWaiting | AnswerError::CouldNotQueue(_)
    ));
    assert_eq!(ob.items().len(), 1);
    assert_eq!(c.calls().len(), 1);
    let _ = &mut l;
}

// ---- explain first ----

#[test]
fn explain_first_changes_nothing_and_keeps_the_question_open() {
    let (mut ob, mut l, c, key) = unsure("t-01");
    let mut desk = open_desk(&ob, &l, &key);
    let done = reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::ExplainFirst,
    );
    assert_eq!(done.unwrap(), Answered::Explained);
    assert_eq!(
        count(&l, "exception_raised", Some("owner_asked_why"), &key),
        1
    );
    assert_eq!(send_trail(&l, &key).unwrap().state, SendState::Unknown);
    assert_eq!(desk.open_keys().len(), 1);
    assert_eq!(c.calls().len(), 1);
    // The owner can still decide afterwards.
    let done = reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::HoldIt,
    );
    assert_eq!(done.unwrap(), Answered::Held);
}

// ---- wrong role ----

#[test]
fn staff_and_viewers_cannot_answer() {
    for role in [Role::Staff, Role::Viewer] {
        for a in [
            UnknownAnswer::HoldIt,
            UnknownAnswer::ItWasSent,
            UnknownAnswer::SendItAgain,
            UnknownAnswer::ExplainFirst,
        ] {
            let (mut ob, mut l, c, key) = unsure("t-01");
            let mut desk = open_desk(&ob, &l, &key);
            let err = reply(&mut desk, &mut ob, &mut l, &key, role, a).unwrap_err();
            assert!(matches!(err, AnswerError::WrongRole));
            assert!(err
                .owner_message(Lang::English)
                .contains("owner or a manager"));
            assert!(err
                .owner_message(Lang::Indonesian)
                .contains("pemilik atau manajer"));
            assert_eq!(count(&l, "blocked", Some("answer_wrong_role"), &key), 1);
            assert_eq!(send_trail(&l, &key).unwrap().state, SendState::Unknown);
            assert_eq!(ob.items().len(), 1);
            assert_eq!(c.calls().len(), 1);
            assert_eq!(desk.open_keys().len(), 1, "the question stays open");
            chain_ok(&l);
        }
    }
}

#[test]
fn only_owner_and_manager_may_decide() {
    assert!(Role::Owner.may_decide() && Role::Manager.may_decide());
    assert!(!Role::Staff.may_decide() && !Role::Viewer.may_decide());
}

// ---- stale and repeat answers ----

#[test]
fn an_answer_to_a_question_that_was_never_raised_is_stale() {
    let (mut ob, mut l, c, key) = unsure("t-01");
    let mut desk = UnknownDesk::new();
    let err = reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::SendItAgain,
    )
    .unwrap_err();
    assert!(matches!(err, AnswerError::NotWaiting));
    assert!(!err.owner_message(Lang::English).is_empty());
    assert_eq!(count(&l, "blocked", Some("answer_not_waiting"), &key), 1);
    assert_eq!(ob.items().len(), 1);
    assert_eq!(c.calls().len(), 1);
}

#[test]
fn an_answer_for_a_key_nobody_knows_is_refused_without_a_receipt() {
    let (mut ob, mut l, _c, _key) = unsure("t-01");
    let other = IdempotencyKey::derive(&parts("t-99")).unwrap();
    let mut desk = UnknownDesk::new();
    let before = l.store().entries().unwrap().len();
    let err = reply(
        &mut desk,
        &mut ob,
        &mut l,
        &other,
        Role::Owner,
        UnknownAnswer::HoldIt,
    )
    .unwrap_err();
    assert!(matches!(err, AnswerError::NotWaiting));
    assert_eq!(l.store().entries().unwrap().len(), before);
    assert!(matches!(
        desk.raise(&ob, &l, &other),
        Err(AnswerError::NotWaiting)
    ));
}

#[test]
fn a_question_cannot_be_raised_for_a_message_that_is_not_unsure() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let req = StageRequest {
        run_id: RUN,
        parts: parts("t-01"),
        text: TEXT,
        supplied_key: None,
        origin: Origin::Auto(Level::Do),
    };
    let key = ob
        .stage(&mut l, &scanner(), Some(NOW), &req)
        .unwrap()
        .key()
        .clone();
    let mut c = MockConnector::new();
    common::sweep_in_covering_scope(&mut ob, &mut l, &scanner(), Some(DUE), SUITE, &mut c).unwrap();
    let mut desk = UnknownDesk::new();
    assert!(matches!(
        desk.raise(&ob, &l, &key),
        Err(AnswerError::NotWaiting)
    ));
}

#[test]
fn a_repeat_answer_after_it_was_sent_is_refused() {
    let (mut ob, mut l, c, key) = unsure("t-01");
    let mut desk = open_desk(&ob, &l, &key);
    reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::ItWasSent,
    )
    .unwrap();
    for a in [
        UnknownAnswer::ItWasSent,
        UnknownAnswer::SendItAgain,
        UnknownAnswer::HoldIt,
    ] {
        let err = reply(&mut desk, &mut ob, &mut l, &key, Role::Manager, a).unwrap_err();
        assert!(matches!(err, AnswerError::AlreadyAnswered));
    }
    assert_eq!(count(&l, "message_sent_by_owner", None, &key), 1);
    assert_eq!(count(&l, "blocked", Some("answer_repeat"), &key), 3);
    assert_eq!(ob.items().len(), 1);
    assert_eq!(c.calls().len(), 1);
    chain_ok(&l);
}

#[test]
fn it_was_sent_after_send_again_is_refused() {
    let (mut ob, mut l, _c, key) = unsure("t-01");
    let mut desk = open_desk(&ob, &l, &key);
    reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::SendItAgain,
    )
    .unwrap();
    let err = reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::ItWasSent,
    )
    .unwrap_err();
    assert!(matches!(err, AnswerError::AlreadyAnswered));
    assert_eq!(count(&l, "message_sent_by_owner", None, &key), 0);
}

#[test]
fn an_answer_is_stale_when_the_ledger_says_the_message_is_not_unsure() {
    let (mut ob, mut l, _c, key) = unsure("t-01");
    let mut desk = open_desk(&ob, &l, &key);
    // The send is later confirmed by the connector side, so the question is out of date.
    let item: OutboxItem = ob.get(&key).unwrap().clone();
    let _ = item;
    reeve_receipts::append_checked(
        &mut l,
        &scanner(),
        &reeve_receipts::Body::Operation(reeve_receipts::OperationBody {
            at: "2027-01-01T10:00:00.000+07:00".into(),
            operation_id: key.as_str().into(),
            rail: "mock".into(),
            event: reeve_receipts::OperationEvent::MessageSent,
            tenant: Some("t-01".into()),
            amount: None,
            r#ref: None,
            channel: Some("mock".into()),
            receipt_hash: draft_hash(TEXT),
            recipe_version_hash: None,
        }),
    )
    .unwrap();
    let err = reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::SendItAgain,
    )
    .unwrap_err();
    assert!(matches!(err, AnswerError::NotWaiting));
    assert_eq!(ob.items().len(), 1);
}

// ---- restart ----

#[test]
fn a_restart_does_not_reopen_a_question_that_was_settled() {
    let (mut ob, mut l, _c, key) = unsure("t-01");
    let mut desk = open_desk(&ob, &l, &key);
    reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::ItWasSent,
    )
    .unwrap();
    // Restart: pending answers are in memory only, the ledger is the memory.
    let items = ob.items().to_vec();
    let rec = recover(items, &mut l, &scanner(), Some(ANSWER_AT + 10)).unwrap();
    let mut desk2 = UnknownDesk::new();
    for k in &rec.already_unknown {
        let _ = desk2.raise(&rec.outbox, &l, k);
    }
    assert!(desk2.open_keys().is_empty());
    assert!(matches!(
        desk2.raise(&rec.outbox, &l, &key),
        Err(AnswerError::AlreadyAnswered)
    ));
}

#[test]
fn a_restart_keeps_an_open_question_open_and_still_holding() {
    let (mut ob, mut l, _c, key) = unsure("t-01");
    let mut desk = open_desk(&ob, &l, &key);
    reply(
        &mut desk,
        &mut ob,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::HoldIt,
    )
    .unwrap();
    let items = ob.items().to_vec();
    let mut rec = recover(items, &mut l, &scanner(), Some(ANSWER_AT + 10)).unwrap();
    assert_eq!(rec.already_unknown, vec![key.clone()]);
    let mut desk2 = UnknownDesk::new();
    assert_eq!(desk2.raise(&rec.outbox, &l, &key).unwrap(), Raised::Opened);
    let err = reply(
        &mut desk2,
        &mut rec.outbox,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::HoldIt,
    )
    .unwrap_err();
    assert!(matches!(err, AnswerError::AlreadyHolding));
    let done = reply(
        &mut desk2,
        &mut rec.outbox,
        &mut l,
        &key,
        Role::Owner,
        UnknownAnswer::ItWasSent,
    );
    assert_eq!(done.unwrap(), Answered::RecordedSent);
}

// ---- other guards ----

#[test]
fn without_a_clock_nothing_changes() {
    let (mut ob, mut l, _c, key) = unsure("t-01");
    let mut desk = open_desk(&ob, &l, &key);
    let before = l.store().entries().unwrap().len();
    let err = desk
        .answer(
            &mut ob,
            &mut l,
            &scanner(),
            None,
            Reply {
                key: &key,
                role: Role::Owner,
                answer: UnknownAnswer::SendItAgain,
            },
        )
        .unwrap_err();
    assert!(matches!(err, AnswerError::ClockUnavailable));
    assert_eq!(l.store().entries().unwrap().len(), before);
}

#[test]
fn receipts_never_hold_the_message_text_and_chain_verifies() {
    for (i, alias) in ["t-01", "t-02", "t-03"].into_iter().enumerate() {
        let (mut ob, mut l, _c, key) = unsure(alias);
        let mut desk = open_desk(&ob, &l, &key);
        let a = [
            UnknownAnswer::HoldIt,
            UnknownAnswer::ItWasSent,
            UnknownAnswer::SendItAgain,
        ][i];
        reply(&mut desk, &mut ob, &mut l, &key, Role::Owner, a).expect("answer is accepted");
        for e in l.store().entries().unwrap() {
            let raw = format!("{:?}", e.fields());
            assert!(
                !raw.contains("Halo, sewa"),
                "the text never reaches a receipt"
            );
        }
        chain_ok(&l);
    }
}

#[test]
fn labels_round_trip_and_the_cards_stay_plain() {
    for lang in [Lang::English, Lang::Indonesian] {
        let card = unknown_card(lang);
        assert!(check_unknown_card(&card, lang).is_empty());
        for a in [
            UnknownAnswer::HoldIt,
            UnknownAnswer::ItWasSent,
            UnknownAnswer::SendItAgain,
            UnknownAnswer::ExplainFirst,
        ] {
            assert!(card.choices.iter().any(|c| c.label == a.label(lang)));
            assert_eq!(UnknownAnswer::from_label(a.label(lang)), Some(a));
        }
    }
    assert_eq!(UnknownAnswer::from_label("Whatever"), None);
}

#[test]
fn every_refusal_has_plain_words_in_both_languages() {
    let all = [
        AnswerError::WrongRole,
        AnswerError::NotWaiting,
        AnswerError::AlreadyAnswered,
        AnswerError::AlreadyHolding,
        AnswerError::ClockUnavailable,
        AnswerError::LedgerUntrusted,
    ];
    for e in &all {
        for lang in [Lang::English, Lang::Indonesian] {
            let text = e.owner_message(lang).to_lowercase();
            assert!(!text.is_empty());
            for bad in [
                "idem_",
                "ledger",
                "receipt",
                "connector",
                "outbox",
                "hash",
                "key",
            ] {
                assert!(!text.contains(bad), "{text} has {bad}");
            }
        }
    }
}
