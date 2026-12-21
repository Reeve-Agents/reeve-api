//! T-CN-926 Auditor suite: retry the mock dispatch safely, at every crash point.
//!
//! The dispatch (BR-031 scoped sweep, T-WF-854 send record) must never send one message
//! twice, whatever stops the program and wherever. This suite does not pick a few crash spots by
//! hand. It counts every ledger write of a normal sweep, then stops the program at each one
//! (just before the write is stored, and just after), and at each connector call (just before
//! it, and just after it, with the answer lost). After each stop it "restarts": it reopens the
//! ledger from what was stored, rebuilds the outbox with `recover`, loads the owner's scope
//! approval from the ledger, and sweeps several more times.
//!
//! Rules asserted for every crash point and every message:
//! - the mock connector was handed the message at most once, counting the run before the stop;
//! - a message with no `send_started` receipt is sent exactly once after the restart;
//! - a message with a `send_started` receipt but no answer receipt ends `Unknown`, is never sent
//!   again and has exactly one owner card;
//! - a message with a `message_sent` receipt stays `Sent`, with one receipt;
//! - the receipt chain still verifies.
//!
//! Every value is invented and every clock is a fixed fake. 0 sockets, 0 real sends. The scope
//! approval uses a fake credential name from the shared test helper.

mod common;
use reeve_control::dispatch::{
    dispatch_due_in_scope, Behavior, Connector, Held, MockConnector, Outgoing, SendFailure,
    MAX_ATTEMPTS,
};
use reeve_control::global_pause::{self, PasskeyRecord};
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{
    IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox, OutboxItem, StageRequest,
    UNDO_WINDOW_SECS,
};
use reeve_control::role::Role;
use reeve_control::send_record::{recover, send_trail, SendState};
use reeve_control::workflow_scope::ScopeBook;
use reeve_receipts::{verify, Entry, Ledger, PiiScanner, Store, StoreError};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::validator::Facts;
use reeve_verify::Gate;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

const RUN: &str = "run-crash";
const TEXT: &str =
    "Halo, tagihan 2027-01 sebesar Rp750.000 jatuh tempo 2027-01-10. Dibuat dengan bantuan AI.";
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000002";
const SUITE: &str = "suite-crash-v1";
const NOW: u64 = 1_795_000_000;
const DUE: u64 = NOW + UNDO_WINDOW_SECS;
const FAKE_PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-fake-1",
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    /// The program stops before the write is stored.
    Before,
    /// The program stops right after the write is stored.
    After,
}

/// A store that lives outside the "process": the entries survive a panic. It can be armed to stop
/// the program at the Nth write counted from arming.
#[derive(Clone)]
struct CrashStore {
    stored: Rc<RefCell<Vec<Entry>>>,
    /// Writes seen since arming. `None` means not armed.
    armed: Rc<Cell<Option<usize>>>,
    stop_at: Rc<Cell<Option<(usize, Phase)>>>,
}

impl CrashStore {
    fn new() -> Self {
        CrashStore {
            stored: Rc::new(RefCell::new(Vec::new())),
            armed: Rc::new(Cell::new(None)),
            stop_at: Rc::new(Cell::new(None)),
        }
    }
    /// Start counting writes; stop at write `k` (1-based) if asked to.
    fn arm(&self, stop_at: Option<(usize, Phase)>) {
        self.armed.set(Some(0));
        self.stop_at.set(stop_at);
    }
    fn disarm(&self) -> usize {
        let n = self.armed.get().unwrap_or(0);
        self.armed.set(None);
        self.stop_at.set(None);
        n
    }
}

impl Store for CrashStore {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        Ok(self.stored.borrow().clone())
    }
    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        let Some(n) = self.armed.get() else {
            self.stored.borrow_mut().push(entry.clone());
            return Ok(());
        };
        let n = n + 1;
        self.armed.set(Some(n));
        match self.stop_at.get() {
            Some((k, Phase::Before)) if k == n => panic!("simulated stop before write {n}"),
            Some((k, Phase::After)) if k == n => {
                self.stored.borrow_mut().push(entry.clone());
                panic!("simulated stop after write {n}");
            }
            _ => {
                self.stored.borrow_mut().push(entry.clone());
                Ok(())
            }
        }
    }
}

/// Which connector call stops the program, and where.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ConnectorStop {
    /// The program stops before the connector is handed the message.
    BeforeHandOver,
    /// The connector took the message, then the program stopped. The answer is lost.
    AfterHandOver,
}

/// Wraps the mock connector. Counts hand-overs per key outside the "process".
struct Probe {
    inner: MockConnector,
    handed: Rc<RefCell<BTreeMap<String, usize>>>,
    stop: Option<(usize, ConnectorStop)>,
    seen: usize,
}

impl Probe {
    fn new(handed: &Rc<RefCell<BTreeMap<String, usize>>>, inner: MockConnector) -> Self {
        Probe {
            inner,
            handed: handed.clone(),
            stop: None,
            seen: 0,
        }
    }
    fn stopping(mut self, call: usize, at: ConnectorStop) -> Self {
        self.stop = Some((call, at));
        self
    }
}

impl Connector for Probe {
    fn channel(&self) -> &str {
        self.inner.channel()
    }
    fn send(&mut self, msg: &Outgoing<'_>) -> Result<(), SendFailure> {
        self.seen += 1;
        let stop = self.stop.filter(|(n, _)| *n == self.seen).map(|(_, s)| s);
        if stop == Some(ConnectorStop::BeforeHandOver) {
            panic!("simulated stop before the hand over");
        }
        *self
            .handed
            .borrow_mut()
            .entry(msg.idempotency_key.to_string())
            .or_default() += 1;
        let answer = self.inner.send(msg);
        if stop == Some(ConnectorStop::AfterHandOver) {
            panic!("simulated stop after the hand over");
        }
        answer
    }
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn parts(alias: &str) -> KeyParts {
    KeyParts {
        workflow_id: "bill-reminders".into(),
        version_hash: VERSION.into(),
        tenant_alias: alias.into(),
        action_class: ActionClass::OutboundMessage,
        due_slot: "2027-01".into(),
    }
}

/// A checked, audited ledger with two staged messages, backed by a store that can crash.
fn world(store: &CrashStore) -> (Ledger<CrashStore>, Outbox, Vec<IdempotencyKey>) {
    let mut l = Ledger::open(store.clone()).expect("empty ledger opens");
    let facts = Facts {
        prices: vec![750_000],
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
    let mut ob = Outbox::new();
    let mut keys = Vec::new();
    for alias in ["t-01", "t-02"] {
        let req = StageRequest {
            run_id: RUN,
            parts: parts(alias),
            text: TEXT,
            supplied_key: None,
            origin: Origin::Auto(Level::Do),
        };
        keys.push(
            ob.stage(&mut l, &scanner(), Some(NOW), &req)
                .expect("stages")
                .key()
                .clone(),
        );
    }
    (l, ob, keys)
}

fn events(store: &CrashStore, event: &str, key: &IdempotencyKey) -> usize {
    store
        .stored
        .borrow()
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

fn handed(map: &Rc<RefCell<BTreeMap<String, usize>>>, key: &IdempotencyKey) -> usize {
    map.borrow().get(key.as_str()).copied().unwrap_or(0)
}

/// One sweep inside an approved scope. The approval is loaded from the ledger when it is there.
fn sweep_once<C: Connector>(
    ob: &mut Outbox,
    l: &mut Ledger<CrashStore>,
    at: u64,
    c: &mut C,
) -> reeve_control::dispatch::DispatchReport {
    common::sweep_in_covering_scope(ob, l, &scanner(), Some(at), SUITE, c).expect("sweep runs")
}

/// What one crash point leaves, after the restart and several more sweeps.
struct Outcome {
    handed: Rc<RefCell<BTreeMap<String, usize>>>,
    outbox: Outbox,
    ledger: Ledger<CrashStore>,
    cards: usize,
}

/// Run the first sweep with the crash armed, restart, and sweep again several times.
fn crash_and_restart(
    store: &CrashStore,
    stop_at: Option<(usize, Phase)>,
    connector_stop: Option<(usize, ConnectorStop)>,
) -> (Outcome, Vec<IdempotencyKey>, bool) {
    let (mut l, mut ob, keys) = world(store);
    // The scope approval is written before the crash is armed: it is the owner's earlier act.
    let _ = common::covering_book(&ob, &mut l, &scanner(), Some(DUE), "mock");
    let kept: Vec<OutboxItem> = ob.items().to_vec();
    let handed_map = Rc::new(RefCell::new(BTreeMap::new()));
    let mut probe = Probe::new(&handed_map, MockConnector::new());
    if let Some((n, at)) = connector_stop {
        probe = probe.stopping(n, at);
    }
    store.arm(stop_at);
    let result = catch_unwind(AssertUnwindSafe(|| {
        let _ = sweep_once(&mut ob, &mut l, DUE, &mut probe);
    }));
    store.disarm();
    let crashed = result.is_err();
    drop((ob, l)); // the old process is gone; only the store and the kept items remain

    // Restart: reopen the ledger from what was stored, rebuild the outbox, sweep again.
    let mut l = Ledger::open(store.clone()).expect("the stored ledger opens");
    let rec = recover(kept, &mut l, &scanner(), Some(DUE + 60)).expect("recovers");
    let mut cards = rec.cards.len();
    let mut ob = rec.outbox;
    let mut probe = Probe::new(&handed_map, MockConnector::new());
    for i in 0..4 {
        let r = sweep_once(&mut ob, &mut l, DUE + 120 + i * 600, &mut probe);
        cards += r.cards.len();
    }
    (
        Outcome {
            handed: handed_map,
            outbox: ob,
            ledger: l,
            cards,
        },
        keys,
        crashed,
    )
}

/// The rules every crash point must keep. `Err` names the first rule that broke.
fn audit(store: &CrashStore, o: &Outcome, keys: &[IdempotencyKey]) -> Result<(), String> {
    verify(&store.stored.borrow()).map_err(|e| format!("chain: {e:?}"))?;
    let mut unknown = 0;
    for key in keys {
        let calls = handed(&o.handed, key);
        let started = events(store, "send_started", key);
        let sent = events(store, "message_sent", key);
        if calls > 1 {
            return Err(format!("{} handed over {calls} times", key.as_str()));
        }
        if started > 1 || sent > 1 {
            return Err(format!(
                "{} has {started} starts, {sent} sent",
                key.as_str()
            ));
        }
        let st = status(&o.outbox, key);
        if started == 0 {
            if calls != 1 || st != ItemStatus::Sent {
                return Err(format!("never started, yet calls={calls} status={st:?}"));
            }
        } else if sent == 1 {
            if st != ItemStatus::Sent {
                return Err(format!("sent receipt but status {st:?}"));
            }
        } else {
            unknown += 1;
            if st != ItemStatus::Unknown {
                return Err(format!("started with no answer but status {st:?}"));
            }
            if events(store, "exception_raised", key) != 1 {
                return Err("an unsure send needs exactly one unknown receipt".into());
            }
        }
    }
    if o.cards != unknown {
        return Err(format!("{} cards for {unknown} unsure sends", o.cards));
    }
    Ok(())
}

/// How many ledger writes a normal two-message sweep makes.
fn normal_write_count() -> usize {
    let store = CrashStore::new();
    let (outcome, keys, crashed) = crash_and_restart(&store, None, None);
    assert!(!crashed);
    audit(&store, &outcome, &keys).expect("a normal run keeps every rule");
    // A normal run: both sent, once, no card.
    for key in &keys {
        assert_eq!(handed(&outcome.handed, key), 1);
        assert_eq!(status(&outcome.outbox, key), ItemStatus::Sent);
    }
    assert_eq!(outcome.cards, 0);
    let dry = CrashStore::new();
    let (mut l, mut ob, _) = world(&dry);
    let _ = common::covering_book(&ob, &mut l, &scanner(), Some(DUE), "mock");
    dry.arm(None);
    let _ = sweep_once(&mut ob, &mut l, DUE, &mut MockConnector::new());
    dry.disarm()
}

#[test]
fn a_normal_sweep_makes_a_known_number_of_writes() {
    // Two messages: a start receipt and an answer receipt each. The count anchors the sweep below.
    assert_eq!(normal_write_count(), 4);
}

#[test]
fn a_stop_at_every_ledger_write_never_sends_a_message_twice() {
    let total = normal_write_count();
    assert!(total >= 4);
    for k in 1..=total {
        for phase in [Phase::Before, Phase::After] {
            let store = CrashStore::new();
            let (outcome, keys, crashed) = crash_and_restart(&store, Some((k, phase)), None);
            assert!(
                crashed,
                "write {k} {phase:?}: the program should have stopped"
            );
            if let Err(why) = audit(&store, &outcome, &keys) {
                panic!("write {k} {phase:?}: {why}");
            }
        }
    }
}

#[test]
fn a_stop_at_every_connector_call_never_sends_a_message_twice() {
    for call in 1..=2 {
        for at in [ConnectorStop::BeforeHandOver, ConnectorStop::AfterHandOver] {
            let store = CrashStore::new();
            let (outcome, keys, crashed) = crash_and_restart(&store, None, Some((call, at)));
            assert!(
                crashed,
                "call {call} {at:?}: the program should have stopped"
            );
            if let Err(why) = audit(&store, &outcome, &keys) {
                panic!("call {call} {at:?}: {why}");
            }
            // The message the connector had in hand is closed as unsure, not sent again.
            let first = &keys[call - 1];
            if call == 1 {
                assert_eq!(status(&outcome.outbox, first), ItemStatus::Unknown);
                assert!(handed(&outcome.handed, first) <= 1);
            }
        }
    }
}

#[test]
fn a_stop_before_the_start_receipt_is_stored_sends_once_after_the_restart() {
    // Write 1 of a sweep is the first message's start receipt. Stopping just before it means the
    // connector was never called, so the restart may and must send it once.
    let store = CrashStore::new();
    let (outcome, keys, crashed) = crash_and_restart(&store, Some((1, Phase::Before)), None);
    assert!(crashed);
    audit(&store, &outcome, &keys).expect("rules hold");
    assert_eq!(handed(&outcome.handed, &keys[0]), 1);
    assert_eq!(status(&outcome.outbox, &keys[0]), ItemStatus::Sent);
    assert_eq!(outcome.cards, 0);
}

#[test]
fn a_stop_after_the_start_receipt_holds_the_message_for_review() {
    let store = CrashStore::new();
    let (outcome, keys, crashed) = crash_and_restart(&store, Some((1, Phase::After)), None);
    assert!(crashed);
    audit(&store, &outcome, &keys).expect("rules hold");
    // The connector never saw it, yet the program cannot know that: held for review, 0 resends.
    assert_eq!(handed(&outcome.handed, &keys[0]), 0);
    assert_eq!(status(&outcome.outbox, &keys[0]), ItemStatus::Unknown);
    assert_eq!(outcome.cards, 1);
    assert_eq!(
        send_trail(&outcome.ledger, &keys[0]).unwrap().state,
        SendState::Unknown
    );
}

#[test]
fn a_stop_after_the_answer_receipt_leaves_it_sent_and_sends_nothing_again() {
    let store = CrashStore::new();
    // Write 2 is the first message's `message_sent` receipt.
    let (outcome, keys, crashed) = crash_and_restart(&store, Some((2, Phase::After)), None);
    assert!(crashed);
    audit(&store, &outcome, &keys).expect("rules hold");
    assert_eq!(handed(&outcome.handed, &keys[0]), 1);
    assert_eq!(status(&outcome.outbox, &keys[0]), ItemStatus::Sent);
    assert_eq!(events(&store, "message_sent", &keys[0]), 1);
    // The second message, never started, goes out once.
    assert_eq!(handed(&outcome.handed, &keys[1]), 1);
}

// ---- retry rules ----

fn plain_world() -> (Ledger<CrashStore>, Outbox, Vec<IdempotencyKey>, CrashStore) {
    let store = CrashStore::new();
    let (l, ob, keys) = world(&store);
    (l, ob, keys, store)
}

#[test]
fn a_retry_reuses_the_same_key_and_goes_through_the_approved_scope() {
    let (mut l, mut ob, keys, store) = plain_world();
    let key = keys[0].clone();
    let handed_map = Rc::new(RefCell::new(BTreeMap::new()));
    let mut probe = Probe::new(
        &handed_map,
        MockConnector::new()
            .then(Behavior::NotDelivered("busy".into()))
            .then(Behavior::Accept)
            .then(Behavior::Accept),
    );
    let _ = sweep_once(&mut ob, &mut l, DUE, &mut probe);
    assert_eq!(
        status(&ob, &key),
        ItemStatus::Failed,
        "t-01 was refused once"
    );
    // The first try used the key the message was staged with.
    assert_eq!(probe.inner.calls()[0].idempotency_key, key.as_str());
    let _ = sweep_once(&mut ob, &mut l, DUE + 30, &mut probe);
    let retried: Vec<_> = probe
        .inner
        .calls()
        .iter()
        .filter(|c| c.idempotency_key == key.as_str())
        .collect();
    assert_eq!(retried.len(), 2, "one refused try, one retry");
    assert_eq!(events(&store, "message_sent", &key), 1);
    // Every attempt checked the approved scope first: the owner's approval is in the ledger.
    assert!(store
        .stored
        .borrow()
        .iter()
        .any(|e| { e.fields().get("kind").and_then(|v| v.as_str()) == Some("approval") }));
}

#[test]
fn a_retry_outside_the_approved_scope_is_held_and_sends_nothing() {
    let (mut l, mut ob, keys, _store) = plain_world();
    let key = keys[0].clone();
    let mut c = MockConnector::new().then(Behavior::NotDelivered("busy".into()));
    let _ = sweep_once(&mut ob, &mut l, DUE, &mut c);
    assert_eq!(status(&ob, &key), ItemStatus::Failed, "t-01 was refused");
    let before = c.calls().len();
    // The owner never approved a scope in this empty book: the retry is held.
    let mut empty = ScopeBook::new();
    let mut later = MockConnector::new();
    let r = dispatch_due_in_scope(
        &mut ob,
        &mut l,
        &scanner(),
        Some(DUE + 30),
        SUITE,
        &mut later,
        &mut empty,
    )
    .expect("sweep runs");
    assert!(
        later.calls().is_empty(),
        "0 calls without an approved scope"
    );
    assert!(r
        .held
        .iter()
        .all(|(_, why)| matches!(why, Held::OutsideWorkflow(_))));
    assert_eq!(c.calls().len(), before);
}

#[test]
fn a_retry_is_held_while_automations_are_paused() {
    let (mut l, mut ob, keys, _store) = plain_world();
    let key = keys[0].clone();
    let mut c = MockConnector::new().then(Behavior::NotDelivered("busy".into()));
    let _ = sweep_once(&mut ob, &mut l, DUE, &mut c);
    global_pause::pause(&mut l, &scanner(), Some(DUE + 10), Role::Owner).expect("paused");
    let mut later = MockConnector::new();
    let r = sweep_once(&mut ob, &mut l, DUE + 30, &mut later);
    assert!(later.calls().is_empty());
    assert!(r
        .held
        .iter()
        .any(|(k, why)| *k == key && matches!(why, Held::Paused)));
    // After the restart (owner approval by passkey) the retry goes out once.
    global_pause::resume(
        &mut l,
        &scanner(),
        Some(DUE + 40),
        Role::Owner,
        Some(FAKE_PASSKEY),
    )
    .expect("resumed");
    let _ = sweep_once(&mut ob, &mut l, DUE + 60, &mut later);
    assert_eq!(later.calls_for(key.as_str()), 1);
}

#[test]
fn a_crash_during_the_retry_holds_the_message_and_never_tries_a_third_time() {
    let store = CrashStore::new();
    let (mut l, mut ob, keys) = world(&store);
    let key = keys[0].clone();
    let _ = common::covering_book(&ob, &mut l, &scanner(), Some(DUE), "mock");
    let kept: Vec<OutboxItem> = ob.items().to_vec();
    let handed_map = Rc::new(RefCell::new(BTreeMap::new()));
    // First sweep: t-01 refused, t-02 accepted.
    let mut first = Probe::new(
        &handed_map,
        MockConnector::new().then(Behavior::NotDelivered("busy".into())),
    );
    let _ = sweep_once(&mut ob, &mut l, DUE, &mut first);
    assert_eq!(status(&ob, &key), ItemStatus::Failed);
    // Retry: the program stops after the hand over, the answer is lost.
    let mut second =
        Probe::new(&handed_map, MockConnector::new()).stopping(1, ConnectorStop::AfterHandOver);
    let result = catch_unwind(AssertUnwindSafe(|| {
        let _ = sweep_once(&mut ob, &mut l, DUE + 30, &mut second);
    }));
    assert!(result.is_err());
    drop((ob, l));
    let mut l = Ledger::open(store.clone()).expect("opens");
    let rec = recover(kept, &mut l, &scanner(), Some(DUE + 90)).expect("recovers");
    assert_eq!(rec.cards.len(), 1, "one card for the retry with no answer");
    let mut ob = rec.outbox;
    assert_eq!(status(&ob, &key), ItemStatus::Unknown);
    let mut after = Probe::new(&handed_map, MockConnector::new());
    for i in 0..4 {
        let r = sweep_once(&mut ob, &mut l, DUE + 120 + i * 600, &mut after);
        assert!(r.dispatched.iter().all(|d| d.key != key));
    }
    // 1 refused try + 1 retry. No third.
    assert_eq!(handed(&handed_map, &key), 2);
    assert!(handed(&handed_map, &key) <= MAX_ATTEMPTS);
}

#[test]
fn an_unknown_answer_is_never_retried_and_stays_held_for_review() {
    let (mut l, mut ob, keys, _store) = plain_world();
    let key = keys[0].clone();
    let mut c = MockConnector::new().then(Behavior::Unknown);
    let first = sweep_once(&mut ob, &mut l, DUE, &mut c);
    assert_eq!(first.cards.len(), 1);
    for i in 1..=6 {
        let r = sweep_once(&mut ob, &mut l, DUE + i * 3_600, &mut c);
        assert!(r.dispatched.is_empty() && r.cards.is_empty());
    }
    assert_eq!(c.calls_for(key.as_str()), 1);
    assert_eq!(status(&ob, &key), ItemStatus::Unknown);
}

// ---- planted defects: the suite must catch a wrong dispatcher ----

/// A deliberately wrong sender: it hands the message over first and writes the receipt after,
/// and on restart it sends again because it has no start receipt. The audit above must flag it.
#[test]
fn the_audit_catches_a_sender_that_writes_its_receipt_after_the_send() {
    let store = CrashStore::new();
    let (_l, ob, keys) = world(&store);
    let key = keys[0].clone();
    let handed_map = Rc::new(RefCell::new(BTreeMap::new()));
    // Planted defect: hand over, "crash", then hand over again after the restart (no receipt).
    for _ in 0..2 {
        *handed_map
            .borrow_mut()
            .entry(key.as_str().to_string())
            .or_default() += 1;
    }
    let outcome = Outcome {
        handed: handed_map,
        outbox: ob,
        ledger: Ledger::open(CrashStore::new()).expect("opens"),
        cards: 0,
    };
    assert!(audit(&store, &outcome, &keys).is_err());
}

#[test]
fn the_audit_catches_a_missing_card_for_an_unsure_send() {
    let store = CrashStore::new();
    let (outcome, keys, crashed) = crash_and_restart(&store, Some((1, Phase::After)), None);
    assert!(crashed);
    audit(&store, &outcome, &keys).expect("the real dispatcher keeps the rules");
    // Planted defect: pretend no card was raised.
    let hidden = Outcome {
        cards: 0,
        ..outcome
    };
    assert!(audit(&store, &hidden, &keys).is_err());
}
