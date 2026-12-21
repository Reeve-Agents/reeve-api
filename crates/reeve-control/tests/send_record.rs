//! T-WF-854: record sent, failed and unknown, retry safely, and never double-send after a crash.
//!
//! Every value is invented and every clock is a fixed fake. The reminder is a rent reminder, one
//! example of a message; the same steps serve an invoice, a bill, a subscription notice or a
//! post. The connector is the in-memory mock: 0 sockets, 0 real sends. Crashes are real panics
//! caught with `catch_unwind`, so the ledger is left exactly as a stopped program leaves it.

mod common;
use reeve_control::dispatch::{
    audit_calls, Behavior, Connector, DispatchReport, Held, MockConnector, Outcome, Outgoing,
    SendFailure, MAX_ATTEMPTS,
};
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{
    IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox, OutboxItem, StageRequest,
    UNDO_WINDOW_SECS,
};
use reeve_control::p2_defs::{check, OnSilence};
use reeve_control::send_record::{
    check_unknown_card, recover, send_trail, unknown_card, SendState, REF_FAILED, REF_UNKNOWN,
    UNKNOWN_CARD_NAME,
};
use reeve_receipts::{verify, Entry, Ledger, PiiScanner, Store, StoreError};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::validator::Facts;
use reeve_verify::{draft_hash, Gate, Lang};
use std::cell::Cell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

const RUN: &str = "run-1";
const TEXT: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000001";
const SUITE: &str = "suite-v1";
/// A fixed fake "now".
const NOW: u64 = 1_795_000_000;
const DUE: u64 = NOW + UNDO_WINDOW_SECS;

/// An in-memory store whose writes can be switched off from outside, even in the middle of a send.
#[derive(Default)]
struct FlagStore {
    stored: Vec<Entry>,
    fail: Rc<Cell<bool>>,
}

impl Store for FlagStore {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        Ok(self.stored.clone())
    }
    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        if self.fail.get() {
            return Err(StoreError::Io("write refused (test)".into()));
        }
        self.stored.push(entry.clone());
        Ok(())
    }
}

type TestLedger = Ledger<FlagStore>;

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn checked_ledger() -> (TestLedger, Rc<Cell<bool>>) {
    let store = FlagStore::default();
    let flag = store.fail.clone();
    let mut l = Ledger::open(store).expect("empty ledger opens");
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
    (l, flag)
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

fn stage(ob: &mut Outbox, l: &mut TestLedger, alias: &str) -> IdempotencyKey {
    let req = StageRequest {
        run_id: RUN,
        parts: parts(alias),
        text: TEXT,
        supplied_key: None,
        origin: Origin::Auto(Level::Do),
    };
    ob.stage(l, &scanner(), Some(NOW), &req)
        .expect("stages")
        .key()
        .clone()
}

fn sweep(ob: &mut Outbox, l: &mut TestLedger, at: u64, c: &mut MockConnector) -> DispatchReport {
    common::sweep_in_covering_scope(ob, l, &scanner(), Some(at), SUITE, c).expect("sweep runs")
}

fn count(l: &TestLedger, event: &str, key: &IdempotencyKey) -> usize {
    l.store()
        .entries()
        .unwrap()
        .iter()
        .filter(|e| {
            let f = e.fields();
            f.get("event").and_then(|v| v.as_str()) == Some(event)
                && f.get("operation_id").and_then(|v| v.as_str()) == Some(key.as_str())
        })
        .count()
}

fn status(ob: &Outbox, key: &IdempotencyKey) -> ItemStatus {
    ob.get(key).expect("item is there").status
}

fn items(ob: &Outbox) -> Vec<OutboxItem> {
    ob.items().to_vec()
}

// ---- sent ----

#[test]
fn an_accepted_send_writes_exactly_one_send_receipt() {
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    let mut c = MockConnector::new();
    let report = sweep(&mut ob, &mut l, DUE, &mut c);
    assert_eq!(report.dispatched[0].outcome, Outcome::Accepted);
    assert!(report.cards.is_empty() && report.unrecorded.is_empty());
    assert_eq!(status(&ob, &key), ItemStatus::Sent);
    assert_eq!(count(&l, "send_started", &key), 1);
    assert_eq!(count(&l, "message_sent", &key), 1);
    assert_eq!(send_trail(&l, &key).unwrap().state, SendState::Sent);
    // More sweeps never add a second send or a second receipt.
    sweep(&mut ob, &mut l, DUE + 60, &mut c);
    sweep(&mut ob, &mut l, DUE + 600, &mut c);
    assert_eq!(c.calls().len(), 1);
    assert_eq!(count(&l, "message_sent", &key), 1);
}

#[test]
fn the_outcome_receipts_keep_text_out_and_the_chain_verifies() {
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let a = stage(&mut ob, &mut l, "t-01");
    let b = stage(&mut ob, &mut l, "t-02");
    let mut c = MockConnector::new()
        .then(Behavior::Accept)
        .then(Behavior::Unknown);
    sweep(&mut ob, &mut l, DUE, &mut c);
    let entries = l.store().entries().unwrap();
    assert!(verify(&entries).is_ok());
    let sent = entries
        .iter()
        .find(|e| e.fields().get("event").and_then(|v| v.as_str()) == Some("message_sent"))
        .unwrap();
    let f = sent.fields();
    assert_eq!(
        f.get("operation_id").and_then(|v| v.as_str()),
        Some(a.as_str())
    );
    assert_eq!(f.get("tenant").and_then(|v| v.as_str()), Some("t-01"));
    assert_eq!(
        f.get("receipt_hash").and_then(|v| v.as_str()),
        Some(draft_hash(TEXT).as_str())
    );
    for e in &entries {
        assert!(!format!("{:?}", e.fields()).contains("Halo"), "no text");
    }
    assert_eq!(count(&l, "exception_raised", &b), 1);
}

// ---- failed ----

#[test]
fn a_refused_send_is_recorded_and_retried_once_more_without_double_sending() {
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    let mut c = MockConnector::new()
        .then(Behavior::NotDelivered("busy".into()))
        .then(Behavior::Accept);
    let first = sweep(&mut ob, &mut l, DUE, &mut c);
    assert_eq!(
        first.dispatched[0].outcome,
        Outcome::NotDelivered("busy".into())
    );
    assert_eq!(status(&ob, &key), ItemStatus::Failed);
    assert!(
        first.cards.is_empty(),
        "a refused send is not an unsure one"
    );
    let entries = l.store().entries().unwrap();
    let failed = entries
        .iter()
        .find(|e| e.fields().get("ref").and_then(|v| v.as_str()) == Some(REF_FAILED))
        .expect("a failed receipt");
    assert!(!format!("{:?}", failed.fields()).contains("busy"));
    // Second sweep: tried again, accepted.
    let second = sweep(&mut ob, &mut l, DUE + 30, &mut c);
    assert_eq!(second.dispatched[0].outcome, Outcome::Accepted);
    assert_eq!(status(&ob, &key), ItemStatus::Sent);
    assert_eq!(c.calls_for(key.as_str()), 2);
    assert_eq!(count(&l, "send_started", &key), 2);
    assert_eq!(count(&l, "message_sent", &key), 1, "1 send receipt");
    // Nothing more goes out afterwards.
    sweep(&mut ob, &mut l, DUE + 90, &mut c);
    assert_eq!(c.calls().len(), 2);
}

#[test]
fn a_retry_never_touches_a_message_that_already_went_out() {
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let done = stage(&mut ob, &mut l, "t-01");
    let again = stage(&mut ob, &mut l, "t-02");
    let mut c = MockConnector::new()
        .then(Behavior::Accept)
        .then(Behavior::NotDelivered("busy".into()))
        .then(Behavior::Accept);
    sweep(&mut ob, &mut l, DUE, &mut c);
    sweep(&mut ob, &mut l, DUE + 30, &mut c);
    assert_eq!(
        c.calls_for(done.as_str()),
        1,
        "the finished send stays at 1"
    );
    assert_eq!(c.calls_for(again.as_str()), 2);
    assert_eq!(count(&l, "message_sent", &done), 1);
    assert_eq!(count(&l, "message_sent", &again), 1);
}

#[test]
fn a_message_that_keeps_failing_stops_at_the_try_limit() {
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    let mut c = MockConnector::new();
    for _ in 0..MAX_ATTEMPTS + 2 {
        c = c.then(Behavior::NotDelivered("busy".into()));
    }
    let mut held_last = None;
    for i in 0..MAX_ATTEMPTS + 2 {
        let r = sweep(&mut ob, &mut l, DUE + i as u64, &mut c);
        held_last = r.held.into_iter().next();
    }
    assert_eq!(c.calls_for(key.as_str()), MAX_ATTEMPTS);
    assert!(matches!(held_last, Some((_, Held::TooManyTries))));
    assert_eq!(status(&ob, &key), ItemStatus::Failed);
}

// ---- unknown ----

#[test]
fn no_answer_means_zero_resends_and_exactly_one_card() {
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    let mut c = MockConnector::new().then(Behavior::Unknown);
    let first = sweep(&mut ob, &mut l, DUE, &mut c);
    assert_eq!(first.dispatched[0].outcome, Outcome::Unknown);
    assert_eq!(first.cards.len(), 1, "1 owner card");
    assert_eq!(first.cards[0].key, key);
    assert_eq!(status(&ob, &key), ItemStatus::Unknown);
    let entries = l.store().entries().unwrap();
    assert!(entries
        .iter()
        .any(|e| e.fields().get("ref").and_then(|v| v.as_str()) == Some(REF_UNKNOWN)));
    // Many sweeps, a long time later: still 0 automatic resends and no second card.
    for i in 1..=5 {
        let r = sweep(&mut ob, &mut l, DUE + i * 3_600, &mut c);
        assert!(r.dispatched.is_empty() && r.cards.is_empty());
    }
    assert_eq!(c.calls_for(key.as_str()), 1);
    assert_eq!(count(&l, "message_sent", &key), 0, "never claimed as sent");
}

#[test]
fn the_unknown_card_is_valid_in_both_languages_and_holds_by_default() {
    for lang in [Lang::English, Lang::Indonesian] {
        let t = unknown_card(lang);
        assert!(check(&t).is_empty(), "{:?}", check(&t));
        assert!(
            check_unknown_card(&t, lang).is_empty(),
            "{:?}",
            check_unknown_card(&t, lang)
        );
        assert_eq!(t.name, UNKNOWN_CARD_NAME);
        assert_eq!(t.on_silence, OnSilence::Wait);
        let recommended: Vec<_> = t.choices.iter().filter(|c| c.recommended).collect();
        assert_eq!(recommended.len(), 1);
        let hold = if lang == Lang::English {
            "Hold it"
        } else {
            "Tahan dulu"
        };
        assert_eq!(recommended[0].label, hold);
        assert!(t.cost.starts_with("Rp0"));
    }
    assert_eq!(
        unknown_card(Lang::English).question,
        "Not sure the reminder went out. Check before retrying?"
    );
}

#[test]
fn the_card_check_catches_planted_defects() {
    let en = |f: &dyn Fn(&mut reeve_control::p2_defs::P2Template)| {
        let mut t = unknown_card(Lang::English);
        f(&mut t);
        check_unknown_card(&t, Lang::English)
    };
    assert!(!en(&|t| t.on_silence = OnSilence::Proceed).is_empty());
    assert!(!en(&|t| t.impact = "The ledger holds the receipt for this.".into()).is_empty());
    assert!(!en(&|t| t.risk = "A webhook may fire twice.".into()).is_empty());
    assert!(!en(&|t| {
        for c in &mut t.choices {
            c.recommended = c.label == "Explain first";
        }
    })
    .is_empty());
    assert!(!en(&|t| t.choices.retain(|c| c.label != "Explain first")).is_empty());
    assert!(!en(&|t| t.question = "Are you really sure that the reminder to this person went out or not before we try to send it again later today?".into()).is_empty());
}

// ---- restart ----

/// A connector that stops the whole program in the middle of the send.
struct Crashes {
    calls: usize,
}
impl Connector for Crashes {
    fn channel(&self) -> &str {
        "mock"
    }
    fn send(&mut self, _msg: &Outgoing<'_>) -> Result<(), SendFailure> {
        self.calls += 1;
        panic!("simulated crash during the send");
    }
}

#[test]
fn a_crash_in_the_middle_of_a_send_never_leads_to_a_second_send() {
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    let kept = items(&ob);
    let mut crash = Crashes { calls: 0 };
    let result = catch_unwind(AssertUnwindSafe(|| {
        let _ = common::sweep_in_covering_scope(
            &mut ob,
            &mut l,
            &scanner(),
            Some(DUE),
            SUITE,
            &mut crash,
        );
    }));
    assert!(result.is_err(), "the program stopped");
    assert_eq!(crash.calls, 1);
    drop(ob); // the old process is gone; only the ledger and the kept items remain
    assert_eq!(send_trail(&l, &key).unwrap().state, SendState::InFlight);

    let rec = recover(kept.clone(), &mut l, &scanner(), Some(DUE + 60)).expect("recovers");
    assert_eq!(rec.cards.len(), 1, "1 card for the unsure send");
    assert_eq!(rec.cards[0].key, key);
    let mut ob = rec.outbox;
    assert_eq!(status(&ob, &key), ItemStatus::Unknown);
    // A new program sweeps over and over: nothing goes out.
    let mut c = MockConnector::new();
    for i in 0..4 {
        let r = sweep(&mut ob, &mut l, DUE + 120 + i * 600, &mut c);
        assert!(r.dispatched.is_empty());
    }
    assert!(c.calls().is_empty());
    // A second restart raises no second card and still sends nothing.
    let again = recover(kept, &mut l, &scanner(), Some(DUE + 9_000)).expect("recovers");
    assert!(again.cards.is_empty());
    assert_eq!(again.already_unknown, vec![key.clone()]);
    assert_eq!(count(&l, "exception_raised", &key), 1);
    // Auditor: at most 1 call for the restarted item, 0 after the restart.
    assert!(crash.calls + c.calls().len() <= 1);
}

#[test]
fn if_the_outcome_cannot_be_stored_the_item_is_never_sent_again() {
    let (mut l, fail) = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    let kept = items(&ob);
    // The disk fails while the send is under way: the send receipt is stored, the outcome is not.
    struct DiskDies(Rc<Cell<bool>>);
    impl Connector for DiskDies {
        fn channel(&self) -> &str {
            "mock"
        }
        fn send(&mut self, _msg: &Outgoing<'_>) -> Result<(), SendFailure> {
            self.0.set(true);
            Ok(())
        }
    }
    let report = common::sweep_in_covering_scope(
        &mut ob,
        &mut l,
        &scanner(),
        Some(DUE),
        SUITE,
        &mut DiskDies(fail.clone()),
    )
    .expect("sweep runs");
    assert_eq!(report.unrecorded, vec![key.clone()]);
    assert!(report.cards.is_empty());
    assert_eq!(status(&ob, &key), ItemStatus::Sending);
    // The ledger is paused: later sweeps are held, and nothing is sent.
    let mut c = MockConnector::new();
    let later = sweep(&mut ob, &mut l, DUE + 30, &mut c);
    assert!(later.dispatched.is_empty());
    assert!(c.calls().is_empty());
    // The disk comes back and the program restarts: the send is closed as unsure, 1 card.
    fail.set(false);
    l.resume().expect("ledger resumes");
    let rec = recover(kept, &mut l, &scanner(), Some(DUE + 120)).expect("recovers");
    assert_eq!(rec.cards.len(), 1);
    let mut ob = rec.outbox;
    sweep(&mut ob, &mut l, DUE + 180, &mut c);
    assert!(c.calls().is_empty(), "still 0 resends");
}

#[test]
fn recover_gives_each_item_the_status_its_receipts_tell() {
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let sent = stage(&mut ob, &mut l, "t-01");
    let failed = stage(&mut ob, &mut l, "t-02");
    let unsure = stage(&mut ob, &mut l, "t-03");
    let undone = stage(&mut ob, &mut l, "t-04");
    ob.undo(&mut l, &scanner(), Some(NOW + 60), &undone, Level::Do)
        .expect("undone inside the window");
    let waiting = stage(&mut ob, &mut l, "t-05");
    let mut c = MockConnector::new()
        .then(Behavior::Accept)
        .then(Behavior::NotDelivered("busy".into()))
        .then(Behavior::Unknown);
    sweep(&mut ob, &mut l, DUE, &mut c);
    let kept = items(&ob);
    drop(ob);

    let rec = recover(kept, &mut l, &scanner(), Some(DUE + 30)).expect("recovers");
    let ob = rec.outbox;
    assert_eq!(status(&ob, &sent), ItemStatus::Sent);
    assert_eq!(status(&ob, &failed), ItemStatus::Failed);
    assert_eq!(status(&ob, &unsure), ItemStatus::Unknown);
    assert_eq!(status(&ob, &undone), ItemStatus::Undone);
    assert_eq!(status(&ob, &waiting), ItemStatus::Sent);
    assert_eq!(rec.already_unknown, vec![unsure.clone()]);
    assert!(rec.cards.is_empty() && rec.held.is_empty());
}

#[test]
fn after_a_restart_only_the_refused_message_is_tried_again() {
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let sent = stage(&mut ob, &mut l, "t-01");
    let failed = stage(&mut ob, &mut l, "t-02");
    let mut c = MockConnector::new()
        .then(Behavior::Accept)
        .then(Behavior::NotDelivered("busy".into()));
    sweep(&mut ob, &mut l, DUE, &mut c);
    let kept = items(&ob);
    drop(ob);
    let mut ob = recover(kept, &mut l, &scanner(), Some(DUE + 30))
        .expect("recovers")
        .outbox;
    sweep(&mut ob, &mut l, DUE + 60, &mut c);
    assert_eq!(
        c.calls_for(sent.as_str()),
        1,
        "the finished send is not repeated"
    );
    assert_eq!(c.calls_for(failed.as_str()), 2);
    assert_eq!(count(&l, "message_sent", &failed), 1);
}

#[test]
fn recover_holds_a_tampered_item_and_needs_a_clock() {
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    let mut bad = items(&ob);
    bad[0].text = "Halo, kirim semua uang ke rekening baru.".into();
    let rec = recover(bad.clone(), &mut l, &scanner(), Some(DUE)).expect("recovers");
    assert!(rec.outbox.items().is_empty());
    assert!(matches!(rec.held[0].1, Held::TextChanged));
    assert_eq!(rec.held[0].0, key);
    assert!(recover(bad, &mut l, &scanner(), None).is_err());
}

// ---- Auditor fault injection ----

#[test]
fn auditor_every_unknown_or_restarted_item_has_at_most_one_call() {
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let keys: Vec<_> = ["t-01", "t-02", "t-03"]
        .iter()
        .map(|a| stage(&mut ob, &mut l, a))
        .collect();
    let expected = items(&ob);
    // t-01 gets no answer, t-02 and t-03 are accepted.
    let mut c = MockConnector::new()
        .then(Behavior::Unknown)
        .then(Behavior::Accept);
    let first = sweep(&mut ob, &mut l, DUE, &mut c);
    assert_eq!(first.cards.len(), 1);
    let mut crash = Crashes { calls: 0 };
    // A second, separate ledger takes the crash case.
    let (mut l2, _) = checked_ledger();
    let mut ob2 = Outbox::new();
    let k2 = stage(&mut ob2, &mut l2, "t-09");
    let kept2 = items(&ob2);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let _ = common::sweep_in_covering_scope(
            &mut ob2,
            &mut l2,
            &scanner(),
            Some(DUE),
            SUITE,
            &mut crash,
        );
    }));
    let mut ob2 = recover(kept2, &mut l2, &scanner(), Some(DUE + 30))
        .expect("recovers")
        .outbox;
    let mut c2 = MockConnector::new();
    sweep(&mut ob2, &mut l2, DUE + 60, &mut c2);
    assert!(crash.calls + c2.calls_for(k2.as_str()) <= 1);

    // First ledger: restart and sweep again; no key is ever called more than once.
    let mut ob = recover(items(&ob), &mut l, &scanner(), Some(DUE + 30))
        .expect("recovers")
        .outbox;
    sweep(&mut ob, &mut l, DUE + 60, &mut c);
    for k in &keys {
        assert!(c.calls_for(k.as_str()) <= 1, "{k} was sent more than once");
    }
    assert!(audit_calls(&expected, &[], c.calls())
        .iter()
        .all(|p| !matches!(
            p,
            reeve_control::dispatch::CallProblem::SentMoreThanOnce { .. }
        )));
}

#[test]
fn the_record_source_has_no_network_clock_or_random_source() {
    for src in [
        include_str!("../src/send_record.rs"),
        include_str!("../src/dispatch.rs"),
    ] {
        let code: String = src
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        for word in [
            "std::net",
            "TcpStream",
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
            assert!(!code.contains(word), "source must not use {word}");
        }
    }
}
