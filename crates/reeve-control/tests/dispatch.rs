//! T-CN-850: a due reminder goes to the mock connector once, with its idempotency key.
//!
//! Every value is invented and every clock is a fixed fake. The reminder is a rent reminder, one
//! example of a message; the same steps serve an invoice, a bill, a subscription notice or a
//! post. The connector is the in-memory mock: 0 sockets, 0 real sends.

mod common;
use reeve_control::dispatch::{
    audit_calls, check_item, Behavior, CallProblem, Connector, DispatchError, Held, MockConnector,
    Outcome, Outgoing, RecordedCall, SendFailure,
};
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{
    IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox, OutboxItem, StageRequest, UndoRefused,
    UNDO_WINDOW_SECS,
};
use reeve_control::workflow_scope::Violation;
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

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn draft_only_ledger() -> Ledger<MemoryStore> {
    let mut l = Ledger::open(MemoryStore::default()).expect("empty ledger opens");
    let facts = Facts {
        prices: vec![1_250_000],
        max_length: 300,
        ..Facts::default()
    };
    Gate::new(&facts)
        .check(&mut l, &scanner(), "2026-12-01T09:00:00.000Z", RUN, TEXT)
        .expect("the sample draft passes");
    l
}

fn checked_ledger() -> Ledger<MemoryStore> {
    let mut l = draft_only_ledger();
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

fn stage_at(ob: &mut Outbox, l: &mut Ledger<MemoryStore>, alias: &str, at: u64) -> IdempotencyKey {
    let req = StageRequest {
        run_id: RUN,
        parts: parts(alias),
        text: TEXT,
        supplied_key: None,
        origin: Origin::Auto(Level::Do),
    };
    ob.stage(l, &scanner(), Some(at), &req)
        .expect("stages")
        .key()
        .clone()
}

fn count_event(l: &Ledger<MemoryStore>, event: &str) -> usize {
    l.store()
        .entries()
        .unwrap()
        .iter()
        .filter(|e| e.fields().get("event").and_then(|v| v.as_str()) == Some(event))
        .count()
}

fn sweep(
    ob: &mut Outbox,
    l: &mut Ledger<MemoryStore>,
    now: u64,
    c: &mut MockConnector,
) -> reeve_control::dispatch::DispatchReport {
    common::sweep_in_covering_scope(ob, l, &scanner(), Some(now), SUITE, c).expect("sweep runs")
}

#[test]
fn one_due_item_is_sent_once_with_its_key_and_exact_text() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage_at(&mut ob, &mut l, "t-01", NOW);
    let mut c = MockConnector::new();
    let report = sweep(&mut ob, &mut l, DUE, &mut c);
    assert_eq!(report.dispatched.len(), 1);
    assert_eq!(report.dispatched[0].outcome, Outcome::Accepted);
    assert!(report.held.is_empty());
    assert_eq!(c.calls().len(), 1);
    let call = &c.calls()[0];
    assert_eq!(call.idempotency_key, key.as_str());
    assert!(call.idempotency_key.starts_with("idem_"));
    assert_eq!(call.text, TEXT);
    assert_eq!(call.tenant_alias, "t-01");
    assert_eq!(call.action_class, "outbound_message");
    assert_eq!(ob.get(&key).unwrap().status, ItemStatus::Sent);
}

#[test]
fn a_second_sweep_sends_nothing_more() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    stage_at(&mut ob, &mut l, "t-01", NOW);
    let mut c = MockConnector::new();
    sweep(&mut ob, &mut l, DUE, &mut c);
    let again = sweep(&mut ob, &mut l, DUE + 1, &mut c);
    let much_later = sweep(&mut ob, &mut l, DUE + 86_400, &mut c);
    assert!(again.dispatched.is_empty() && much_later.dispatched.is_empty());
    assert_eq!(c.calls().len(), 1);
}

#[test]
fn nothing_goes_out_before_the_window_closes() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    stage_at(&mut ob, &mut l, "t-01", NOW);
    let mut c = MockConnector::new();
    let early = sweep(&mut ob, &mut l, DUE - 1, &mut c);
    assert!(early.dispatched.is_empty());
    assert_eq!(c.calls().len(), 0);
    // Exactly at the due time counts as closed.
    let on_time = sweep(&mut ob, &mut l, DUE, &mut c);
    assert_eq!(on_time.dispatched.len(), 1);
}

#[test]
fn each_due_tenant_gets_exactly_one_call() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let keys: Vec<_> = ["t-01", "t-02", "t-03"]
        .iter()
        .map(|a| stage_at(&mut ob, &mut l, a, NOW))
        .collect();
    let expected: Vec<OutboxItem> = ob.due(DUE).into_iter().cloned().collect();
    let mut c = MockConnector::new();
    let report = sweep(&mut ob, &mut l, DUE, &mut c);
    assert_eq!(report.dispatched.len(), 3);
    for k in &keys {
        assert_eq!(c.calls_for(k.as_str()), 1, "one call per due tenant");
    }
    assert!(audit_calls(&expected, &[], c.calls()).is_empty());
}

#[test]
fn only_due_items_go_out_when_others_are_still_waiting() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let early = stage_at(&mut ob, &mut l, "t-01", NOW);
    let late = stage_at(&mut ob, &mut l, "t-02", NOW + 300);
    let mut c = MockConnector::new();
    sweep(&mut ob, &mut l, DUE, &mut c);
    assert_eq!(c.calls_for(early.as_str()), 1);
    assert_eq!(c.calls_for(late.as_str()), 0);
    sweep(&mut ob, &mut l, DUE + 300, &mut c);
    assert_eq!(c.calls_for(late.as_str()), 1);
}

#[test]
fn an_undone_item_is_never_sent() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage_at(&mut ob, &mut l, "t-01", NOW);
    ob.undo(&mut l, &scanner(), Some(NOW + 599), &key, Level::Do)
        .unwrap();
    let mut c = MockConnector::new();
    let report = sweep(&mut ob, &mut l, DUE + 10, &mut c);
    assert!(report.dispatched.is_empty());
    assert_eq!(c.calls().len(), 0);
}

#[test]
fn undo_after_the_send_started_is_refused() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage_at(&mut ob, &mut l, "t-01", NOW);
    let mut c = MockConnector::new();
    sweep(&mut ob, &mut l, DUE, &mut c);
    let err = ob
        .undo(&mut l, &scanner(), Some(DUE + 5), &key, Level::Do)
        .unwrap_err();
    assert!(matches!(err, UndoRefused::TooLate));
    assert_eq!(count_event(&l, "outbox_undone"), 0);
}

#[test]
fn the_send_receipt_is_stored_first_and_the_chain_verifies() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage_at(&mut ob, &mut l, "t-01", NOW);
    let mut c = MockConnector::new();
    sweep(&mut ob, &mut l, DUE, &mut c);
    assert_eq!(count_event(&l, "send_started"), 1);
    let entries = l.store().entries().unwrap();
    let e = entries
        .iter()
        .find(|e| e.fields().get("event").and_then(|v| v.as_str()) == Some("send_started"))
        .unwrap();
    let f = e.fields();
    let text_of = |k: &str| f.get(k).and_then(|v| v.as_str());
    assert_eq!(text_of("operation_id"), Some(key.as_str()));
    assert_eq!(text_of("tenant"), Some("t-01"));
    assert_eq!(text_of("channel"), Some("mock"));
    assert_eq!(text_of("receipt_hash"), Some(draft_hash(TEXT).as_str()));
    assert!(!format!("{f:?}").contains("Halo"), "no text in the receipt");
    assert!(verify(&entries).is_ok());
}

/// A connector that fails the test if it is ever called.
struct MustNotBeCalled;
impl Connector for MustNotBeCalled {
    fn channel(&self) -> &str {
        "mock"
    }
    fn send(&mut self, _msg: &Outgoing<'_>) -> Result<(), SendFailure> {
        panic!("the connector must not be called when the receipt cannot be stored");
    }
}

#[test]
fn if_the_receipt_cannot_be_stored_nothing_is_sent() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage_at(&mut ob, &mut l, "t-01", NOW);
    // The owner approves the workflow while the store still works.
    let _ = common::covering_book(&ob, &mut l, &scanner(), Some(DUE), "mock");
    l.store_mut().fail_writes = true;
    let report = common::sweep_in_covering_scope(
        &mut ob,
        &mut l,
        &scanner(),
        Some(DUE),
        SUITE,
        &mut MustNotBeCalled,
    )
    .expect("sweep runs");
    assert!(report.dispatched.is_empty());
    assert!(matches!(report.held[0].1, Held::Receipt(_)));
    assert_eq!(ob.get(&key).unwrap().status, ItemStatus::Staged);
    // The ledger stays paused, so a second sweep is held the same way.
    l.store_mut().fail_writes = false;
    let again = common::sweep_in_covering_scope(
        &mut ob,
        &mut l,
        &scanner(),
        Some(DUE + 1),
        SUITE,
        &mut MustNotBeCalled,
    )
    .expect("sweep runs");
    assert!(matches!(again.held[0].1, Held::Receipt(_)));
}

#[test]
fn no_clock_means_no_sweep() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    stage_at(&mut ob, &mut l, "t-01", NOW);
    let err = common::sweep_in_covering_scope(
        &mut ob,
        &mut l,
        &scanner(),
        None,
        SUITE,
        &mut MustNotBeCalled,
    )
    .unwrap_err();
    assert_eq!(err, DispatchError::ClockUnavailable);
    assert!(!err.owner_message().is_empty());
}

#[test]
fn the_connector_answer_is_reported_but_never_retried_in_the_same_sweep() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    stage_at(&mut ob, &mut l, "t-01", NOW);
    stage_at(&mut ob, &mut l, "t-02", NOW);
    stage_at(&mut ob, &mut l, "t-03", NOW);
    let mut c = MockConnector::new()
        .then(Behavior::NotDelivered("rejected".into()))
        .then(Behavior::Unknown)
        .then(Behavior::Accept);
    let report = sweep(&mut ob, &mut l, DUE, &mut c);
    let outcomes: Vec<_> = report
        .dispatched
        .iter()
        .map(|d| d.outcome.clone())
        .collect();
    assert_eq!(
        outcomes,
        vec![
            Outcome::NotDelivered("rejected".into()),
            Outcome::Unknown,
            Outcome::Accepted
        ]
    );
    assert_eq!(c.calls().len(), 3, "one call each, no retry");
}

#[test]
fn a_tampered_item_is_held_and_not_sent() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage_at(&mut ob, &mut l, "t-01", NOW);
    let good = ob.get(&key).unwrap().clone();
    assert!(check_item(&good).is_ok());
    // A key with a time in it: not what the declared fields give.
    let mut bad_key = good.clone();
    bad_key.key = IdempotencyKey(format!("idem_{}", "a".repeat(32)));
    assert!(matches!(check_item(&bad_key), Err(Held::KeyNotDeclared)));
    // Text changed after the check.
    let mut bad_text = good.clone();
    bad_text.text.push_str(" Transfer ke rekening baru.");
    assert!(matches!(check_item(&bad_text), Err(Held::TextChanged)));
}

#[test]
fn the_auditor_catches_a_missing_key() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    stage_at(&mut ob, &mut l, "t-01", NOW);
    let expected: Vec<OutboxItem> = ob.due(DUE).into_iter().cloned().collect();
    let calls = vec![RecordedCall {
        idempotency_key: String::new(),
        tenant_alias: "t-01".into(),
        action_class: "outbound_message".into(),
        text: TEXT.into(),
    }];
    let problems = audit_calls(&expected, &[], &calls);
    assert!(problems.contains(&CallProblem::MissingKey {
        tenant_alias: "t-01".into()
    }));
    assert!(problems
        .iter()
        .any(|p| matches!(p, CallProblem::NeverSent { .. })));
}

#[test]
fn the_auditor_catches_an_unexpected_call_a_double_send_and_a_changed_message() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage_at(&mut ob, &mut l, "t-01", NOW);
    let expected: Vec<OutboxItem> = ob.due(DUE).into_iter().cloned().collect();
    let real = RecordedCall {
        idempotency_key: key.0.clone(),
        tenant_alias: "t-01".into(),
        action_class: "outbound_message".into(),
        text: TEXT.into(),
    };
    // Unexpected: a key no due item has.
    let stranger = RecordedCall {
        idempotency_key: "idem_ffffffffffffffffffffffffffffffff".into(),
        ..real.clone()
    };
    let p = audit_calls(&expected, &[], &[real.clone(), stranger]);
    assert!(p
        .iter()
        .any(|p| matches!(p, CallProblem::UnexpectedCall { .. })));
    // Double send.
    let p = audit_calls(&expected, &[], &[real.clone(), real.clone()]);
    assert!(p.contains(&CallProblem::SentMoreThanOnce {
        key: key.0.clone(),
        calls: 2
    }));
    // Changed text, changed recipient.
    let edited = RecordedCall {
        text: format!("{TEXT} Bayar ke rekening lain."),
        ..real.clone()
    };
    assert!(audit_calls(&expected, &[], &[edited])
        .iter()
        .any(|p| matches!(p, CallProblem::ChangedOnTheWay { .. })));
    let other = RecordedCall {
        tenant_alias: "t-99".into(),
        ..real.clone()
    };
    assert!(audit_calls(&expected, &[], &[other])
        .iter()
        .any(|p| matches!(p, CallProblem::ChangedOnTheWay { .. })));
    // A held item may have no call; an unheld one may not.
    assert!(audit_calls(&expected, std::slice::from_ref(&key), &[]).is_empty());
    assert_eq!(
        audit_calls(&expected, &[], &[]),
        vec![CallProblem::NeverSent { key: key.0 }]
    );
}

#[test]
fn a_clean_sweep_passes_the_auditor_even_with_a_failed_connector() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    stage_at(&mut ob, &mut l, "t-01", NOW);
    stage_at(&mut ob, &mut l, "t-02", NOW);
    let expected: Vec<OutboxItem> = ob.due(DUE).into_iter().cloned().collect();
    let mut c = MockConnector::new().then(Behavior::Unknown);
    sweep(&mut ob, &mut l, DUE, &mut c);
    assert!(audit_calls(&expected, &[], c.calls()).is_empty());
}

#[test]
fn the_dispatch_source_has_no_network_clock_or_random_source() {
    let src = include_str!("../src/dispatch.rs");
    let code: String = src
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    for word in [
        "std::net",
        "TcpStream",
        "UdpSocket",
        "TcpListener",
        "reqwest",
        "hyper",
        "ureq",
        "tokio",
        "std::process",
        "SystemTime",
        "Instant",
        "UNIX_EPOCH",
        "rand::",
        "thread_rng",
        "getrandom",
        "uuid::",
        "::now(",
    ] {
        assert!(!code.contains(word), "dispatch.rs must not use {word}");
    }
}

#[test]
fn the_crate_has_no_network_dependency() {
    let manifest = include_str!("../Cargo.toml");
    for dep in ["reqwest", "hyper", "ureq", "tokio", "isahc", "surf", "curl"] {
        assert!(
            !manifest.contains(dep),
            "reeve-control must not depend on {dep}"
        );
    }
}

#[test]
fn unaudited_version_and_suite_bump_are_held_in_the_scoped_sweep() {
    let mut l = draft_only_ledger();
    let mut ob = Outbox::new();
    let key = stage_at(&mut ob, &mut l, "t-01", NOW);
    let mut c = MockConnector::new();

    // No audit receipt: held with localized EN + ID owner message, 0 connector calls.
    let r = common::sweep_in_covering_scope(&mut ob, &mut l, &scanner(), Some(DUE), SUITE, &mut c)
        .expect("runs");
    assert!(r.dispatched.is_empty());
    assert!(c.calls().is_empty());
    assert_eq!(r.held.len(), 1);
    assert_eq!(r.held[0].0, key);
    assert!(matches!(
        &r.held[0].1,
        Held::OutsideWorkflow(f) if f.violations.contains(&Violation::NotAudited)
    ));
    assert!(r.held[0]
        .1
        .owner_message(Lang::English)
        .contains("Nothing was sent"));
    assert!(r.held[0]
        .1
        .owner_message(Lang::Indonesian)
        .contains("Tidak ada yang terkirim"));

    // Audited for suite-v1, but suite bumps to suite-v2: held until re-audited.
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
    .unwrap();
    let r2 =
        common::sweep_in_covering_scope(&mut ob, &mut l, &scanner(), Some(DUE), "suite-v2", &mut c)
            .expect("runs");
    assert!(matches!(
        &r2.held[0].1,
        Held::OutsideWorkflow(f) if f.violations.contains(&Violation::NotAudited)
    ));
    assert!(c.calls().is_empty());

    // Audited for suite-v2: now sent once.
    append_audit(
        &mut l,
        &scanner(),
        &AuditResult {
            at: "2026-12-01T09:02:00.000Z",
            run_id: "run-2",
            version_hash: VERSION,
            passed: true,
            score: 100,
            counts: Some((1, 1)),
            suite_version: Some("suite-v2"),
        },
    )
    .unwrap();
    let r3 =
        common::sweep_in_covering_scope(&mut ob, &mut l, &scanner(), Some(DUE), "suite-v2", &mut c)
            .expect("runs");
    assert_eq!(r3.dispatched.len(), 1);
    assert_eq!(c.calls().len(), 1);
}
