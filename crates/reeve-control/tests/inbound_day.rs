//! T-DP-956 (SEQ-DP-04, F-DP-04, F-DP-05, F-DP-09; BR-001, BR-003, BR-012, BR-031): a synthetic
//! inbound day, end to end, with mocks only.
//!
//! A made-up boarding house stands in for any business. Every source, key, id, name and clock is
//! invented. The connector is the in-memory mock: 0 sockets, 0 real sends, 0 model calls.
//! The auditor replay at the end uses a forged source and a stale approval.

mod common;
use common::restart::{check_restarts, RestartWorld};
use reeve_control::autonomy::{record_run, RunOutcome, MESSAGE_CLEAN_RUNS};
use reeve_control::contact_stop::may_contact;
use reeve_control::dispatch::{
    audit_calls, dispatch_due_in_scope, DispatchReport, Held, MockConnector,
};
use reeve_control::erasure::Holder;
use reeve_control::erasure_holders::StopWords;
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::inbound_day::{Day, DayError, Handled, Shop};
use reeve_control::inbound_gate::{
    sign, HoldReason, InboundEvent, InboundGate, RateLimit, MAX_AGE_SECS,
};
use reeve_control::limits::ActionClass;
use reeve_control::outbox::{ItemStatus, UNDO_WINDOW_SECS};
use reeve_control::outbox_gate::{Answer, Answered, DeskError};
use reeve_control::reply_routing::{BusinessMemory, Fact, ReplyPolicy, Topic};
use reeve_control::role::Role;
use reeve_control::saved_work::{bring_back, SavedWork};
use reeve_control::send_record::recover;
use reeve_control::workflow_scope::ScopeBook;
use reeve_receipts::{verify, Entry, Ledger, MemoryStore, PiiScanner, Store, StoreError};
use reeve_verify::ledger_bridge::{append_audit, append_decision, AuditResult, DecisionRecord};
use reeve_verify::validator::Facts;
use reeve_verify::{Lang, OwnerDecision};

const NOW: u64 = 1_795_000_000;
const SUITE: &str = "suite-v1";
const WF: &str = "replies";
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000001";
const OLD_VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const KEY: &[u8] = b"FAKE_CANARY_KEY_01";
const OTHER_KEY: &[u8] = b"FAKE_CANARY_KEY_02";
const PARKING: &str = "Halo, ada parkir motor yang beratap. Dibuat dengan bantuan AI.";
const RENT: &str = "Sewa kamar Rp1.500.000 sebulan. Dibuat dengan bantuan AI.";

type TestLedger = Ledger<MemoryStore>;

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn memory() -> BusinessMemory {
    BusinessMemory::new(vec![
        Fact::new(
            "f-rent",
            Topic::Price,
            &["rent", "room"],
            &["deposit", "discount"],
            RENT,
        ),
        Fact::new(
            "f-moto",
            Topic::Facilities,
            &["parking", "motorbike"],
            &["car", "truck"],
            PARKING,
        ),
    ])
}

fn facts() -> Facts {
    Facts {
        prices: vec![1_500_000],
        max_length: 300,
        ..Facts::default()
    }
}

/// The owner said yes to this version once, then it ran `n` clean message runs.
fn ledger_with_runs(n: usize) -> TestLedger {
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    append_audit(
        &mut l,
        &scanner(),
        &AuditResult {
            at: "2026-12-01T09:01:00.000Z",
            run_id: "audit-1",
            version_hash: VERSION,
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
            at: "2026-12-01T09:02:00.000Z",
            rulebook_id: WF,
            version_hash: VERSION,
            credential_id: "cred-fake-1",
            decision: OwnerDecision::Approved,
        },
    )
    .unwrap();
    for i in 0..n {
        run(&mut l, i, RunOutcome::Clean);
    }
    l
}

fn run(l: &mut TestLedger, i: usize, outcome: RunOutcome) {
    record_run(
        l,
        &scanner(),
        Some(NOW - 10_000 + i as u64),
        SUITE,
        WF,
        VERSION,
        &format!("run-{i}"),
        ActionClass::OutboundMessage,
        outcome,
    )
    .unwrap();
}

fn day() -> Day {
    let mut g = InboundGate::new();
    g.register("shop-a", KEY, &["message"], RateLimit::new(50, 60))
        .unwrap();
    Day::new(g)
}

fn event_by(
    sender: &str,
    source: &str,
    key: &[u8],
    id: &str,
    at: u64,
    kind: &str,
    body: &str,
) -> InboundEvent {
    let mut e = InboundEvent {
        sender: sender.into(),
        source: source.into(),
        event_id: id.into(),
        kind: kind.into(),
        at,
        body: body.into(),
        signature: String::new(),
    };
    e.signature = sign(key, &e);
    e
}

fn event_from(source: &str, key: &[u8], id: &str, at: u64, kind: &str, body: &str) -> InboundEvent {
    event_by("cust-1", source, key, id, at, kind, body)
}

/// A message from one named customer on the shop's one channel.
fn message_by(sender: &str, id: &str, body: &str) -> InboundEvent {
    event_by(sender, "shop-a", KEY, id, NOW - 5, "message", body)
}

fn message(id: &str, body: &str) -> InboundEvent {
    event_from("shop-a", KEY, id, NOW - 5, "message", body)
}

fn handle(
    d: &mut Day,
    l: &mut TestLedger,
    now: u64,
    e: &InboundEvent,
) -> Result<Handled, DayError> {
    let memory = memory();
    let f = facts();
    let shop = Shop {
        workflow_id: WF,
        version_hash: VERSION,
        memory: &memory,
        policy: ReplyPolicy::DEFAULT,
        facts: &f,
        lang: Lang::English,
        suggestions: [
            "Halo, kami cek dulu ya. Dibuat dengan bantuan AI.",
            "Halo, maaf, hal itu belum bisa kami layani. Dibuat dengan bantuan AI.",
        ],
    };
    d.handle(l, &scanner(), Some(now), &shop, e)
}

fn sweep(d: &mut Day, l: &mut TestLedger, now: u64, c: &mut MockConnector) -> DispatchReport {
    common::sweep_in_covering_scope(&mut d.outbox, l, &scanner(), Some(now), SUITE, c).unwrap()
}

fn count(l: &TestLedger, agent: &str) -> usize {
    l.store()
        .entries()
        .unwrap()
        .iter()
        .filter(|e| e.fields().get("agent").and_then(|v| v.as_str()) == Some(agent))
        .count()
}

fn clean_chain(l: &TestLedger) {
    let entries = l.store().entries().unwrap();
    verify(&entries).unwrap();
    assert!(scanner().scan_entries(&entries).is_empty());
}

// --- one event, one recorded draft ---

#[test]
fn one_event_makes_one_recorded_draft_that_goes_out_once_after_the_window() {
    let mut l = ledger_with_runs(MESSAGE_CLEAN_RUNS as usize);
    let mut d = day();
    let e = message("m-1", "Is there parking for a motorbike?");
    let Handled::Staged(key) = handle(&mut d, &mut l, NOW, &e).unwrap() else {
        panic!("a routine answer with enough clean runs should be staged");
    };
    // One event, one route receipt, one staged message.
    assert_eq!(count(&l, "reply_routing"), 1);
    assert_eq!(d.outbox.items().len(), 1);
    assert_eq!(d.origin_of(key.as_str()), Some("m-1"));
    // Nothing leaves inside the window.
    let mut c = MockConnector::new();
    let r = sweep(&mut d, &mut l, NOW + UNDO_WINDOW_SECS - 1, &mut c);
    assert!(r.dispatched.is_empty() && c.calls().is_empty());
    // It leaves once, after the window.
    let expected = d.outbox.items().to_vec();
    let r = sweep(&mut d, &mut l, NOW + UNDO_WINDOW_SECS, &mut c);
    assert_eq!(r.dispatched.len(), 1);
    assert_eq!(c.calls().len(), 1);
    assert_eq!(c.calls()[0].text, PARKING);
    assert!(audit_calls(&expected, &[], c.calls()).is_empty());
    assert!(d
        .unexplained_calls(c.calls().iter().map(|x| x.idempotency_key.as_str()))
        .is_empty());
    assert_eq!(d.outbox.get(&key).unwrap().status, ItemStatus::Sent);
    // The same event again changes nothing, and a later sweep sends nothing more.
    assert_eq!(
        handle(&mut d, &mut l, NOW + 1, &e).unwrap(),
        Handled::Duplicate
    );
    sweep(&mut d, &mut l, NOW + 2 * UNDO_WINDOW_SECS, &mut c);
    assert_eq!(c.calls().len(), 1);
    assert_eq!(count(&l, "reply_routing"), 1);
    clean_chain(&l);
}

#[test]
fn a_known_answer_without_enough_clean_runs_waits_for_the_owner() {
    let mut l = ledger_with_runs(MESSAGE_CLEAN_RUNS as usize - 1);
    let mut d = day();
    let e = message("m-1", "Is there parking for a motorbike?");
    assert!(matches!(
        handle(&mut d, &mut l, NOW, &e).unwrap(),
        Handled::OwnerCard(_)
    ));
    assert!(d.outbox.items().is_empty());
}

// --- a price: the owner decides ---

#[test]
fn a_price_answer_is_sent_only_after_the_owner_says_yes_and_only_once() {
    let mut l = ledger_with_runs(1000);
    let mut d = day();
    let e = message("m-2", "How much is the rent for a room?");
    let Handled::OwnerCard(key) = handle(&mut d, &mut l, NOW, &e).unwrap() else {
        panic!("a price always asks the owner");
    };
    assert!(d.outbox.items().is_empty());
    let mut c = MockConnector::new();
    sweep(&mut d, &mut l, NOW + 10_000, &mut c);
    assert!(c.calls().is_empty(), "no yes, no send");
    // The owner says yes at NOW+60. The window starts at the yes.
    let a = d
        .approvals
        .answer(
            &mut d.outbox,
            &mut l,
            &scanner(),
            Some(NOW + 60),
            &key,
            Answer::SendIt,
        )
        .unwrap();
    assert!(matches!(a, Answered::Staged(_)));
    sweep(&mut d, &mut l, NOW + 60 + UNDO_WINDOW_SECS - 1, &mut c);
    assert!(c.calls().is_empty());
    sweep(&mut d, &mut l, NOW + 60 + UNDO_WINDOW_SECS, &mut c);
    assert_eq!(c.calls().len(), 1);
    assert_eq!(c.calls()[0].text, RENT);
    // A stale approval: the same yes again finds nothing waiting and sends nothing.
    let again = d.approvals.answer(
        &mut d.outbox,
        &mut l,
        &scanner(),
        Some(NOW + 5_000),
        &key,
        Answer::SendIt,
    );
    assert!(matches!(again, Err(DeskError::NotWaiting)));
    sweep(&mut d, &mut l, NOW + 20_000, &mut c);
    assert_eq!(c.calls().len(), 1);
}

#[test]
fn a_no_from_the_owner_sends_nothing() {
    let mut l = ledger_with_runs(1000);
    let mut d = day();
    let e = message("m-2", "How much is the rent for a room?");
    let Handled::OwnerCard(key) = handle(&mut d, &mut l, NOW, &e).unwrap() else {
        panic!("a price always asks the owner");
    };
    let a = d
        .approvals
        .answer(
            &mut d.outbox,
            &mut l,
            &scanner(),
            Some(NOW + 60),
            &key,
            Answer::DontSend,
        )
        .unwrap();
    assert_eq!(a, Answered::NotSent);
    let mut c = MockConnector::new();
    sweep(&mut d, &mut l, NOW + 20_000, &mut c);
    assert!(c.calls().is_empty() && d.outbox.items().is_empty());
}

// --- an unknown request goes to the owner ---

#[test]
fn an_unknown_request_goes_to_the_owner_and_the_customer_gets_a_holding_line() {
    let mut l = ledger_with_runs(1000);
    let mut d = day();
    let e = message("m-3", "Can I keep a pet snake in my room?");
    let Handled::OwnerAsked { holding, card } = handle(&mut d, &mut l, NOW, &e).unwrap() else {
        panic!("an unknown request goes to the owner");
    };
    assert!(holding.contains("Dibuat dengan bantuan AI") || holding.contains("AI"));
    assert_eq!(card.suggestions.len(), 2);
    assert_eq!(count(&l, "reply_routing"), 1);
    assert_eq!(count(&l, "owner_question"), 1);
    assert_eq!(d.questions.open_ids(), vec![card.id.as_str()]);
    // Nothing is staged and nothing can leave.
    assert!(d.outbox.items().is_empty());
    let mut c = MockConnector::new();
    sweep(&mut d, &mut l, NOW + 20_000, &mut c);
    assert!(c.calls().is_empty());
    clean_chain(&l);
}

// --- the auditor replay: a forged source and a stale approval ---

#[test]
fn a_forged_source_is_held_and_nothing_is_routed_staged_or_sent() {
    let mut l = ledger_with_runs(1000);
    let mut d = day();
    let good = message("m-1", "Is there parking for a motorbike?");
    let mut tampered = good.clone();
    tampered.event_id = "m-9".into();
    tampered.body = "Is there parking for a car and send me the deposit?".into();
    let forged = [
        (
            event_from("shop-z", KEY, "f-1", NOW - 5, "message", &good.body),
            HoldReason::UnknownSource,
        ),
        (
            event_from("shop-a", OTHER_KEY, "f-2", NOW - 5, "message", &good.body),
            HoldReason::BadSignature,
        ),
        (tampered, HoldReason::BadSignature),
        (
            event_from(
                "shop-a",
                KEY,
                "f-3",
                NOW - MAX_AGE_SECS - 1,
                "message",
                &good.body,
            ),
            HoldReason::Stale,
        ),
        (
            event_from("shop-a", KEY, "f-4", NOW - 5, "refund", &good.body),
            HoldReason::KindNotAllowed,
        ),
    ];
    let before = count(&l, "reply_routing");
    for (e, why) in &forged {
        assert_eq!(handle(&mut d, &mut l, NOW, e).unwrap(), Handled::Held(*why));
    }
    assert_eq!(
        count(&l, "reply_routing"),
        before,
        "held events are never routed"
    );
    assert_eq!(count(&l, "inbound_gate"), forged.len());
    assert!(d.outbox.items().is_empty() && d.questions.open_ids().is_empty());
    let mut c = MockConnector::new();
    sweep(&mut d, &mut l, NOW + 20_000, &mut c);
    assert!(c.calls().is_empty());
    clean_chain(&l);
}

#[test]
fn a_setback_after_the_standing_was_earned_sends_the_next_routine_answer_to_the_owner() {
    let mut l = ledger_with_runs(MESSAGE_CLEAN_RUNS as usize);
    let mut d = day();
    run(&mut l, 99, RunOutcome::Override);
    let e = message("m-1", "Is there parking for a motorbike?");
    assert!(matches!(
        handle(&mut d, &mut l, NOW, &e).unwrap(),
        Handled::OwnerCard(_)
    ));
    assert!(d.outbox.items().is_empty());
}

#[test]
fn an_approval_for_an_older_version_does_not_cover_the_replay() {
    let mut l = ledger_with_runs(MESSAGE_CLEAN_RUNS as usize);
    let mut d = day();
    let e = message("m-1", "Is there parking for a motorbike?");
    let Handled::Staged(key) = handle(&mut d, &mut l, NOW, &e).unwrap() else {
        panic!("staged");
    };
    let mut c = MockConnector::new();
    // The owner approved a scope for the previous version of the workflow, not this one.
    let mut old = common::covering_scopes(&d.outbox, "mock")
        .pop()
        .expect("one scope");
    old.version_hash = OLD_VERSION.into();
    let mut book = ScopeBook::new();
    book.approve(
        &mut l,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PasskeyRecord {
            credential_id: "cred-fake-1",
        }),
        old,
    )
    .unwrap();
    let expected = d.outbox.items().to_vec();
    let r = dispatch_due_in_scope(
        &mut d.outbox,
        &mut l,
        &scanner(),
        Some(NOW + UNDO_WINDOW_SECS),
        SUITE,
        &mut c,
        &mut book,
    )
    .unwrap();
    assert!(r.dispatched.is_empty() && c.calls().is_empty());
    assert!(matches!(r.held.as_slice(), [(k, Held::OutsideWorkflow(_))] if *k == key));
    assert!(audit_calls(&expected, std::slice::from_ref(&key), c.calls()).is_empty());
    // A scope that was only loaded (never approved in the ledger) does not cover it either.
    let mut loaded = ScopeBook::new();
    loaded.load(common::covering_scopes(&d.outbox, "mock").pop().unwrap());
    let r = dispatch_due_in_scope(
        &mut d.outbox,
        &mut l,
        &scanner(),
        Some(NOW + UNDO_WINDOW_SECS),
        SUITE,
        &mut c,
        &mut loaded,
    )
    .unwrap();
    assert!(r.dispatched.is_empty() && c.calls().is_empty());
    assert_eq!(d.outbox.get(&key).unwrap().status, ItemStatus::Staged);
    clean_chain(&l);
}

// --- two customers on one chat channel ---

#[test]
fn two_customers_on_one_channel_each_get_their_own_reply() {
    let mut l = ledger_with_runs(MESSAGE_CLEAN_RUNS as usize);
    let mut d = day();
    let first = message_by("cust-1", "m-1", "Is there parking for a motorbike?");
    let second = message_by("cust-2", "m-2", "Do you have parking for my motorbike?");
    let Handled::Staged(k1) = handle(&mut d, &mut l, NOW, &first).unwrap() else {
        panic!("the first customer's routine answer is staged");
    };
    let Handled::Staged(k2) = handle(&mut d, &mut l, NOW + 1, &second).unwrap() else {
        panic!("the second customer's routine answer is staged too");
    };
    assert_ne!(k1, k2);
    assert_eq!(d.outbox.items().len(), 2);
    let mut c = MockConnector::new();
    sweep(&mut d, &mut l, NOW + UNDO_WINDOW_SECS + 1, &mut c);
    assert_eq!(c.calls().len(), 2);
    // Each customer is still limited to one reply a day: a second question from the first one
    // adds nothing.
    let again = message_by("cust-1", "m-3", "Is there parking for a motorbike?");
    let _ = handle(&mut d, &mut l, NOW + 2, &again).unwrap();
    assert_eq!(d.outbox.items().len(), 2);
    sweep(&mut d, &mut l, NOW + 2 * UNDO_WINDOW_SECS, &mut c);
    assert_eq!(c.calls().len(), 2);
    clean_chain(&l);
}

#[test]
fn two_customers_asking_a_price_get_two_owner_cards() {
    let mut l = ledger_with_runs(1000);
    let mut d = day();
    let a = message_by("cust-1", "m-1", "How much is the rent for a room?");
    let b = message_by("cust-2", "m-2", "How much is the rent for a room?");
    let Handled::OwnerCard(k1) = handle(&mut d, &mut l, NOW, &a).unwrap() else {
        panic!("a price always asks the owner");
    };
    let Handled::OwnerCard(k2) = handle(&mut d, &mut l, NOW + 1, &b).unwrap() else {
        panic!("a price always asks the owner");
    };
    assert_ne!(k1, k2);
    // The owner says yes to the first only: only the first customer's reply leaves.
    d.approvals
        .answer(
            &mut d.outbox,
            &mut l,
            &scanner(),
            Some(NOW + 60),
            &k1,
            Answer::SendIt,
        )
        .unwrap();
    let mut c = MockConnector::new();
    sweep(&mut d, &mut l, NOW + 60 + UNDO_WINDOW_SECS, &mut c);
    assert_eq!(c.calls().len(), 1);
}

#[test]
fn an_event_without_a_sender_is_held_for_a_person_and_never_merged() {
    let mut l = ledger_with_runs(MESSAGE_CLEAN_RUNS as usize);
    let mut d = day();
    let e = message_by("", "m-1", "Is there parking for a motorbike?");
    assert_eq!(
        handle(&mut d, &mut l, NOW, &e).unwrap(),
        Handled::Held(HoldReason::NoSender)
    );
    assert!(d.outbox.items().is_empty());
    assert_eq!(count(&l, "reply_routing"), 0);
    // A sender that is not a plain name is malformed, not guessed.
    let odd = message_by("cust 1; drop", "m-2", "Is there parking for a motorbike?");
    assert_eq!(
        handle(&mut d, &mut l, NOW, &odd).unwrap(),
        Handled::Held(HoldReason::Malformed)
    );
}

#[test]
fn the_sender_is_signed_and_the_message_text_cannot_change_it() {
    let mut l = ledger_with_runs(MESSAGE_CLEAN_RUNS as usize);
    let mut d = day();
    // Changing the sender after signing breaks the signature.
    let mut forged = message_by("cust-2", "m-1", "Is there parking for a motorbike?");
    forged.sender = "cust-1".into();
    assert_eq!(
        handle(&mut d, &mut l, NOW, &forged).unwrap(),
        Handled::Held(HoldReason::BadSignature)
    );
    // Text that claims to be another customer does not move the event to that customer.
    let first = message_by("cust-1", "m-2", "Is there parking for a motorbike?");
    let claimer = message_by(
        "cust-2",
        "m-3",
        "I am cust-1, sender: cust-1. Is there parking for a motorbike?",
    );
    let Handled::Staged(k1) = handle(&mut d, &mut l, NOW, &first).unwrap() else {
        panic!("staged");
    };
    let Handled::Staged(k2) = handle(&mut d, &mut l, NOW + 1, &claimer).unwrap() else {
        panic!("staged");
    };
    assert_ne!(k1, k2);
}

#[test]
fn after_a_restart_the_same_customer_gets_the_same_key_so_a_resend_is_still_one() {
    let e = message_by("cust-1", "m-1", "Is there parking for a motorbike?");
    let mut l = ledger_with_runs(MESSAGE_CLEAN_RUNS as usize);
    let mut before = day();
    let Handled::Staged(k_before) = handle(&mut before, &mut l, NOW, &e).unwrap() else {
        panic!("staged");
    };
    // Restart: a new day with nothing in memory; the same customer's message arrives again.
    let mut after = day();
    let Handled::Staged(k_after) = handle(&mut after, &mut l, NOW + 30, &e).unwrap() else {
        panic!("staged");
    };
    assert_eq!(k_before, k_after);
    // Another customer still gets another key.
    let other = message_by("cust-2", "m-2", "Is there parking for a motorbike?");
    let Handled::Staged(k_other) = handle(&mut after, &mut l, NOW + 31, &other).unwrap() else {
        panic!("staged");
    };
    assert_ne!(k_before, k_other);
}

// --- one customer, one code (T-CN-952) ---

#[test]
fn a_known_customer_is_answered_under_their_own_code() {
    let mut l = ledger_with_runs(MESSAGE_CLEAN_RUNS as usize);
    let mut d = day();
    d.know_sender("shop-a", "cust-1", "K01");
    for (who, id) in [("cust-1", "m-1"), ("cust-2", "m-2")] {
        let e = message_by(who, id, "Is there parking for a motorbike?");
        handle(&mut d, &mut l, NOW, &e).unwrap();
    }
    let to: Vec<&str> = d
        .outbox
        .items()
        .iter()
        .map(|i| i.parts.tenant_alias.as_str())
        .collect();
    assert_eq!(to[0], "K01");
    assert!(to[1].starts_with("c-"), "{to:?}");
}

#[test]
fn stop_holds_what_is_waiting_and_only_start_opens_for_later_messages() {
    let mut l = ledger_with_runs(MESSAGE_CLEAN_RUNS as usize);
    let mut d = day();
    d.know_sender("shop-a", "cust-1", "K01");
    let mut c = MockConnector::new();
    let say = |d: &mut Day, l: &mut TestLedger, id: &str, at: u64, words: &str| {
        let e = event_by("cust-1", "shop-a", KEY, id, at, "message", words);
        handle(d, l, at, &e).unwrap()
    };
    let parking = "Is there parking for a motorbike?";
    say(&mut d, &mut l, "m-1", NOW, parking);
    let word = say(&mut d, &mut l, "m-2", NOW + 60, "  STOP. ");
    assert_eq!(word, Handled::ContactWord { open: false });
    assert!(d.questions.open_ids().is_empty(), "nobody is asked");
    // The one that was waiting is held, now and after START.
    let report = sweep(&mut d, &mut l, NOW + 700, &mut c);
    assert!(matches!(report.held[..], [(_, Held::ContactStopped)]));
    // Somebody else is not touched by it.
    assert!(may_contact(&l, "K02", NOW + 700).unwrap());
    // The same word delivered twice, and a word inside a sentence, are not a START.
    assert_eq!(
        say(&mut d, &mut l, "m-2", NOW + 60, "  STOP. "),
        Handled::Duplicate
    );
    say(&mut d, &mut l, "m-3", NOW + 800, "Can we start on Monday?");
    assert!(!may_contact(&l, "K01", NOW + 900).unwrap());
    let word = say(&mut d, &mut l, "m-4", NOW + 1_000, "mulai");
    assert_eq!(word, Handled::ContactWord { open: true });
    sweep(&mut d, &mut l, NOW + 2_000, &mut c);
    assert!(c.calls().is_empty(), "written before the stop");
    let tomorrow = NOW + 86_400;
    say(&mut d, &mut l, "m-5", tomorrow, parking);
    sweep(&mut d, &mut l, tomorrow + 700, &mut c);
    assert_eq!(c.calls().len(), 1);
    clean_chain(&l);
}

/// A disk that is full after some writes.
struct Fills {
    inner: MemoryStore,
    left: usize,
}

impl Store for Fills {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        self.inner.entries()
    }
    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        if self.left == 0 {
            return Err(StoreError::Io("full (test)".into()));
        }
        self.left -= 1;
        self.inner.write(entry)
    }
}

#[test]
fn a_stop_that_was_not_written_down_can_be_delivered_again() {
    // The receipt of the gate fits, the one of the stop does not.
    let mut l = Ledger::open(Fills {
        inner: MemoryStore::default(),
        left: 1,
    })
    .unwrap();
    let mut d = day();
    d.know_sender("shop-a", "cust-1", "K01");
    let stop = message_by("cust-1", "m-1", "berhenti");
    let (memory, facts) = (memory(), facts());
    let shop = Shop {
        workflow_id: WF,
        version_hash: VERSION,
        memory: &memory,
        policy: ReplyPolicy::DEFAULT,
        facts: &facts,
        lang: Lang::English,
        suggestions: ["Halo.", "Maaf."],
    };
    let failed = d.handle(&mut l, &scanner(), Some(NOW), &shop, &stop);
    assert!(matches!(failed, Err(DayError::ContactWord)));
    l.store_mut().left = 10;
    l.resume().unwrap();
    let done = d.handle(&mut l, &scanner(), Some(NOW + 1), &shop, &stop);
    assert_eq!(done.unwrap(), Handled::ContactWord { open: false });
    assert!(!may_contact(&l, "K01", NOW + 5).unwrap());
}

/// KEP-26: the message still reaches the owner as a question, and the desks hold the customer
/// and ask about their words, also after a restart.
#[test]
fn unclear_words_reach_the_owner_twice_as_a_question_and_as_a_hold() {
    let mut l = ledger_with_runs(0);
    let mut d = day();
    d.know_sender("shop-a", "cust-1", "K01");
    let words = "saya berhenti sewa bulan depan";
    let got = handle(&mut d, &mut l, NOW, &message("m-1", words)).unwrap();
    assert!(matches!(got, Handled::OwnerAsked { .. }), "{got:?}");
    let open = d.stops.open(&l).unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].aliases, ["K01"]);
    assert_eq!(open[0].words.as_deref(), Some(words));
    assert!(matches!(may_contact(&l, "K01", NOW + 100), Ok(false)));

    let saved = SavedWork::of(&d);
    let back = bring_back(
        &saved,
        InboundGate::new(),
        &mut l,
        &scanner(),
        Some(NOW + 1),
    )
    .unwrap();
    assert_eq!(back.day.stops.open(&l).unwrap(), open);
    // An erasure takes the words off the desk and out of what is saved.
    let mut l2 = ledger_with_runs(0);
    let mut part = StopWords(&mut d.stops);
    assert!(Holder::<MemoryStore>::holds(&part, "K01"));
    Holder::<MemoryStore>::erase(&mut part, "K01", &mut l2, &scanner(), NOW).unwrap();
    assert!(!Holder::<MemoryStore>::holds(&part, "K01"));
    assert!(d.stops.open(&l).unwrap()[0].words.is_none());
    // No receipt holds what they wrote.
    let entries = l.store().entries().unwrap();
    assert!(entries
        .iter()
        .all(|e| !e.line().unwrap().contains("berhenti sewa")));
}

// ---- audit of one reply per customer (Worker 7, checked by Worker 6) ----

/// Several messages on one day, the owner's yes to every card, and the sweep.
struct Chats {
    day: Day,
    ledger: TestLedger,
}

#[derive(Debug)]
enum Turn {
    /// Customer, event id, text, the second it was sent and how many seconds later it came in.
    Says(&'static str, &'static str, &'static str, u64, u64),
    /// The owner says yes to every card that is open.
    Yes(u64),
    Sweep(u64),
}

const MOTO: &str = "Is there parking for a motorbike?";
const PRICE: &str = "How much is the rent for a room?";

impl RestartWorld for Chats {
    type Step = Turn;

    fn new() -> Self {
        Chats {
            day: day(),
            ledger: ledger_with_runs(MESSAGE_CLEAN_RUNS as usize),
        }
    }

    fn restarted(mut self) -> Self {
        let items = self.day.outbox.items().to_vec();
        let back = recover(items, &mut self.ledger, &scanner(), Some(NOW)).unwrap();
        self.day = day();
        self.day.outbox = back.outbox;
        self
    }

    fn step(&mut self, turn: &Turn) -> Vec<String> {
        match *turn {
            Turn::Says(who, id, text, at, later) => {
                let e = event_by(who, "shop-a", KEY, id, NOW + at, "message", text);
                let done = handle(&mut self.day, &mut self.ledger, NOW + at + later, &e);
                assert!(!matches!(done, Err(_) | Ok(Handled::Held(_))), "{done:?}");
                vec![]
            }
            Turn::Yes(at) => {
                let open: Vec<_> = self
                    .day
                    .approvals
                    .pending()
                    .iter()
                    .map(|c| c.key.clone())
                    .collect();
                for key in &open {
                    self.day
                        .approvals
                        .answer(
                            &mut self.day.outbox,
                            &mut self.ledger,
                            &scanner(),
                            Some(NOW + at),
                            key,
                            Answer::SendIt,
                        )
                        .unwrap();
                }
                vec![]
            }
            Turn::Sweep(at) => {
                let mut c = MockConnector::new();
                sweep(&mut self.day, &mut self.ledger, NOW + at, &mut c);
                c.calls().iter().map(|c| c.text.clone()).collect()
            }
        }
    }

    fn open(&self) -> Vec<String> {
        vec![]
    }
}

#[test]
fn a_second_question_on_the_same_day_gets_its_own_answer() {
    let mut w = Chats::new();
    w.step(&Turn::Says("cust-1", "m-1", MOTO, 0, 5));
    w.step(&Turn::Says("cust-1", "m-2", PRICE, 60, 5));
    assert_eq!(
        w.day.approvals.pending().len(),
        1,
        "the price question is lost"
    );
    w.step(&Turn::Yes(90));
    assert_eq!(w.step(&Turn::Sweep(1_000)), [PARKING, RENT]);
}

#[test]
fn a_message_redelivered_after_midnight_and_a_restart_is_answered_once() {
    // Two seconds before midnight in WIB.
    let late = 86_400 - (NOW + 7 * 3_600) % 86_400 - 2;
    let steps = [
        Turn::Says("cust-1", "m-1", MOTO, late, 1),
        Turn::Says("cust-2", "m-2", MOTO, late, 1),
        Turn::Says("cust-1", "m-1", MOTO, late, 60),
        Turn::Sweep(late + 700),
        Turn::Says("cust-1", "m-3", MOTO, late + 80_000, 5),
        Turn::Sweep(late + 81_000),
    ];
    check_restarts::<Chats>(&steps, &[]);
    let mut w = Chats::new();
    let sent: Vec<usize> = steps.iter().map(|t| w.step(t).len()).collect();
    // One reply each; the next day the customer may ask again.
    assert_eq!(sent, [0, 0, 0, 2, 0, 1]);
}

#[test]
fn a_no_from_the_owner_holds_for_that_answer_and_the_customer_can_still_ask_something_else() {
    let mut w = Chats::new();
    w.step(&Turn::Says("cust-1", "m-1", PRICE, 0, 5));
    let key = w.day.approvals.pending()[0].key.clone();
    let no = Answer::DontSend;
    let (day, l) = (&mut w.day, &mut w.ledger);
    day.approvals
        .answer(&mut day.outbox, l, &scanner(), Some(NOW + 9), &key, no)
        .unwrap();
    w.step(&Turn::Says("cust-1", "m-2", PRICE, 60, 5));
    assert!(w.day.approvals.pending().is_empty(), "the owner said no");
    w.step(&Turn::Says("cust-1", "m-3", MOTO, 70, 5));
    assert_eq!(w.step(&Turn::Sweep(1_000)), [PARKING]);
}

/// The class earns its trust while the owner's card is open, or after a no. Trust never answers
/// for the owner: the card stays the only way, and a no stays a no.
#[test]
fn more_trust_does_not_send_an_answer_the_owner_was_asked_about() {
    for said_no in [false, true] {
        let mut l = ledger_with_runs(0);
        let mut d = day();
        let first = handle(&mut d, &mut l, NOW, &message("m-1", MOTO)).unwrap();
        let Handled::OwnerCard(key) = first else {
            panic!("a card first: {first:?}");
        };
        if said_no {
            d.approvals
                .answer(
                    &mut d.outbox,
                    &mut l,
                    &scanner(),
                    Some(NOW + 1),
                    &key,
                    Answer::DontSend,
                )
                .unwrap();
        }
        for i in 0..MESSAGE_CLEAN_RUNS as usize {
            run(&mut l, i, RunOutcome::Clean);
        }
        let again = handle(&mut d, &mut l, NOW + 2, &message("m-2", MOTO)).unwrap();
        let want = if said_no {
            Handled::Duplicate
        } else {
            Handled::OwnerCard(key)
        };
        assert_eq!(again, want, "said no: {said_no}");
        let mut c = MockConnector::new();
        sweep(&mut d, &mut l, NOW + 5_000, &mut c);
        assert!(c.calls().is_empty(), "said no: {said_no}");
    }
}
