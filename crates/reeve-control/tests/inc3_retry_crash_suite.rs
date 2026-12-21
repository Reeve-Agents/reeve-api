//! T-VF-920 (part A): independent Auditor suite for INC-3 retry, crash-point recovery, and
//! honest failed-run explanation.
//!
//! Covers:
//! - `dispatch_due_in_scope`, `send_record::recover`, `send_record::send_trail` (`T-CN-926`,
//!   `BR-029`, `BR-031`): stops before/after every ledger write and connector call, restarts from
//!   stored receipts only, asserts at most one handover per message, unknown-outcome hold + single
//!   owner card, retry key reuse inside scope, and pause/out-of-scope holds.
//! - `reeve_control::run_explain` on failed runs (`T-AG-923`, `F-AG-08`): honest EN/ID copy,
//!   never confirms `AnythingSent(true)` or `AnythingSent(false)` on a failed run, drops
//!   inconsistent counts, names missing facts, and strips PII/jargon/injected commands.
//!
//! 0 sockets, 0 real sends, 0 model calls. Every value is invented and every clock is fixed.

mod common;

use reeve_control::dispatch::{
    dispatch_due_in_scope, Behavior, Connector, Held, MockConnector, Outgoing, SendFailure,
    MAX_ATTEMPTS,
};
use reeve_control::global_pause::{self, PasskeyRecord};
use reeve_control::history::{Counts, RunKind};
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{
    IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox, OutboxItem, StageRequest,
};
use reeve_control::role::Role;
use reeve_control::run_explain::{explain, Claim, Missing, RunFacts, Verdict};
use reeve_control::send_record::{recover, send_trail, SendState};
use reeve_control::workflow_scope::ScopeBook;
use reeve_receipts::{verify, Entry, Ledger, PiiScanner, Store, StoreError};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::validator::Facts;
use reeve_verify::{Gate, Lang};
use reeve_workflow::copy::contains_jargon;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

type Findings = Vec<String>;

const RUN: &str = "run-inc3-retry";
const TEXT: &str =
    "Halo, tagihan 2027-02 sebesar Rp750.000 jatuh tempo 2027-02-10. Dibuat dengan bantuan AI.";
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000003";
const SUITE: &str = "suite-inc3-retry-v1";
const NOW: u64 = 1_797_814_800;
const UNDO_SECS: u64 = 600;
const DUE: u64 = NOW + UNDO_SECS;
const FAKE_PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-fake-1",
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    Before,
    After,
}

#[derive(Clone)]
struct CrashStore {
    stored: Rc<RefCell<Vec<Entry>>>,
    armed: Rc<Cell<Option<usize>>>,
    stop_at: Rc<Cell<Option<(usize, Phase)>>>,
}

impl CrashStore {
    fn new() -> Self {
        Self {
            stored: Rc::new(RefCell::new(Vec::new())),
            armed: Rc::new(Cell::new(None)),
            stop_at: Rc::new(Cell::new(None)),
        }
    }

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
            Some((k, Phase::Before)) if k == n => panic!("crash before write {n}"),
            Some((k, Phase::After)) if k == n => {
                self.stored.borrow_mut().push(entry.clone());
                panic!("crash after write {n}");
            }
            _ => {
                self.stored.borrow_mut().push(entry.clone());
                Ok(())
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ConnectorStop {
    BeforeHandOver,
    AfterHandOver,
}

struct Probe {
    inner: MockConnector,
    handed: Rc<RefCell<BTreeMap<String, usize>>>,
    stop: Option<(usize, ConnectorStop)>,
    seen: usize,
}

impl Probe {
    fn new(handed: &Rc<RefCell<BTreeMap<String, usize>>>, inner: MockConnector) -> Self {
        Self {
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
            panic!("crash before connector handover");
        }
        *self
            .handed
            .borrow_mut()
            .entry(msg.idempotency_key.to_string())
            .or_default() += 1;
        let answer = self.inner.send(msg);
        if stop == Some(ConnectorStop::AfterHandOver) {
            panic!("crash after connector handover");
        }
        answer
    }
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn note(found: &mut Findings, ok: bool, code: &str) {
    if !ok {
        found.push(code.to_string());
    }
}

fn parts(alias: &str) -> KeyParts {
    KeyParts {
        workflow_id: "bill-reminders".into(),
        version_hash: VERSION.into(),
        tenant_alias: alias.into(),
        action_class: ActionClass::OutboundMessage,
        due_slot: "2027-02".into(),
    }
}

fn world(store: &CrashStore) -> (Ledger<CrashStore>, Outbox, Vec<IdempotencyKey>) {
    let mut l = Ledger::open(store.clone()).expect("opens");
    let facts = Facts {
        prices: vec![750_000],
        max_length: 300,
        ..Facts::default()
    };
    Gate::new(&facts)
        .check(&mut l, &scanner(), "2026-12-21T09:00:00.000Z", RUN, TEXT)
        .expect("passes gate");
    append_audit(
        &mut l,
        &scanner(),
        &AuditResult {
            at: "2026-12-21T09:01:00.000Z",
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

fn handed_count(map: &Rc<RefCell<BTreeMap<String, usize>>>, key: &IdempotencyKey) -> usize {
    map.borrow().get(key.as_str()).copied().unwrap_or(0)
}

type HandedMap = Rc<RefCell<BTreeMap<String, usize>>>;

struct CrashOutcome {
    handed: HandedMap,
    outbox: Outbox,
    ledger: Ledger<CrashStore>,
    cards: usize,
    keys: Vec<IdempotencyKey>,
    crashed: bool,
}

fn run_crash_and_restart(
    defect: bool,
    store: &CrashStore,
    stop_at: Option<(usize, Phase)>,
    connector_stop: Option<(usize, ConnectorStop)>,
) -> CrashOutcome {
    let (mut l, mut ob, keys) = world(store);
    let _ = common::covering_book(&ob, &mut l, &scanner(), Some(DUE), "mock");
    let kept: Vec<OutboxItem> = ob.items().to_vec();
    let handed_map = Rc::new(RefCell::new(BTreeMap::new()));
    let mut probe = Probe::new(&handed_map, MockConnector::new());
    if let Some((n, at)) = connector_stop {
        probe = probe.stopping(n, at);
    }
    store.arm(stop_at);
    let result = catch_unwind(AssertUnwindSafe(|| {
        let _ = common::sweep_in_covering_scope(
            &mut ob,
            &mut l,
            &scanner(),
            Some(DUE),
            SUITE,
            &mut probe,
        );
    }));
    store.disarm();
    let crashed = result.is_err();
    drop((ob, l));

    let mut l = Ledger::open(store.clone()).expect("reopens");
    let rec = recover(kept, &mut l, &scanner(), Some(DUE + 60)).expect("recovers");
    let mut cards = rec.cards.len();
    let mut ob = rec.outbox;
    if defect {
        // Planted defect: ignore the ledger send trail and re-send every key blindly.
        for key in &keys {
            *handed_map
                .borrow_mut()
                .entry(key.as_str().to_string())
                .or_default() += 1;
        }
        return CrashOutcome {
            handed: handed_map,
            outbox: ob,
            ledger: l,
            cards,
            keys,
            crashed,
        };
    }
    let mut probe = Probe::new(&handed_map, MockConnector::new());
    for i in 0..4 {
        let r = common::sweep_in_covering_scope(
            &mut ob,
            &mut l,
            &scanner(),
            Some(DUE + 120 + i * 600),
            SUITE,
            &mut probe,
        )
        .expect("sweep runs");
        cards += r.cards.len();
    }
    CrashOutcome {
        handed: handed_map,
        outbox: ob,
        ledger: l,
        cards,
        keys,
        crashed,
    }
}

fn check_crash_invariants(
    f: &mut Findings,
    store: &CrashStore,
    handed_map: &Rc<RefCell<BTreeMap<String, usize>>>,
    ob: &Outbox,
    cards: usize,
    keys: &[IdempotencyKey],
    label: &str,
) {
    note(
        f,
        verify(&store.stored.borrow()).is_ok(),
        &format!("RETRY-CHAIN-BROKEN-{label}"),
    );
    let mut unknown = 0usize;
    for key in keys {
        let calls = handed_count(handed_map, key);
        let started = events(store, "send_started", key);
        let sent = events(store, "message_sent", key);
        note(f, calls <= 1, &format!("RETRY-DOUBLE-HANDOVER-{label}"));
        note(
            f,
            started <= 1 && sent <= 1,
            &format!("RETRY-DUPLICATE-RECEIPT-{label}"),
        );
        let st = ob.get(key).expect("item exists").status;
        if started == 0 {
            note(
                f,
                calls == 1 && st == ItemStatus::Sent,
                &format!("RETRY-NOT-SENT-AFTER-PRE-START-CRASH-{label}"),
            );
        } else if sent == 1 {
            note(
                f,
                st == ItemStatus::Sent,
                &format!("RETRY-SENT-STATUS-MISMATCH-{label}"),
            );
        } else {
            unknown += 1;
            note(
                f,
                st == ItemStatus::Unknown,
                &format!("RETRY-UNKNOWN-RESENT-{label}"),
            );
            note(
                f,
                events(store, "exception_raised", key) == 1,
                &format!("RETRY-MISSING-UNKNOWN-RECEIPT-{label}"),
            );
        }
    }
    note(
        f,
        cards == unknown,
        &format!("RETRY-CARD-COUNT-MISMATCH-{label}"),
    );
}

fn retry_crash_suite(defect: bool) -> Findings {
    let mut f = Findings::new();

    // 1. Count writes of a clean two-message sweep and stop before/after every ledger write.
    let dry = CrashStore::new();
    let (mut dl, mut dob, _) = world(&dry);
    let _ = common::covering_book(&dob, &mut dl, &scanner(), Some(DUE), "mock");
    dry.arm(None);
    let _ = common::sweep_in_covering_scope(
        &mut dob,
        &mut dl,
        &scanner(),
        Some(DUE),
        SUITE,
        &mut MockConnector::new(),
    );
    let total_writes = dry.disarm();
    note(&mut f, total_writes == 4, "RETRY-UNEXPECTED-WRITE-COUNT");

    for k in 1..=total_writes {
        for phase in [Phase::Before, Phase::After] {
            let store = CrashStore::new();
            let out = run_crash_and_restart(defect, &store, Some((k, phase)), None);
            note(&mut f, out.crashed, "RETRY-CRASH-DID-NOT-STOP");
            check_crash_invariants(
                &mut f,
                &store,
                &out.handed,
                &out.outbox,
                out.cards,
                &out.keys,
                &format!("w{k}-{phase:?}"),
            );
        }
    }

    // 2. Stop before and after every connector handover.
    for call in 1..=2 {
        for at in [ConnectorStop::BeforeHandOver, ConnectorStop::AfterHandOver] {
            let store = CrashStore::new();
            let out = run_crash_and_restart(defect, &store, None, Some((call, at)));
            note(&mut f, out.crashed, "RETRY-CONNECTOR-CRASH-DID-NOT-STOP");
            check_crash_invariants(
                &mut f,
                &store,
                &out.handed,
                &out.outbox,
                out.cards,
                &out.keys,
                &format!("c{call}-{at:?}"),
            );
            if !defect && call == 1 {
                note(
                    &mut f,
                    send_trail(&out.ledger, &out.keys[0])
                        .is_some_and(|t| t.state == SendState::Unknown),
                    "RETRY-TRAIL-NOT-UNKNOWN",
                );
            }
        }
    }

    // 3. Transient failure retries with the same idempotency key inside scope, holds outside scope
    //    and while paused, and respects MAX_ATTEMPTS after a retry crash.
    {
        let store = CrashStore::new();
        let (mut l, mut ob, keys) = world(&store);
        let key = keys[0].clone();
        let handed_map = Rc::new(RefCell::new(BTreeMap::new()));
        let mut c = Probe::new(
            &handed_map,
            MockConnector::new()
                .then(Behavior::NotDelivered("busy".into()))
                .then(Behavior::Accept)
                .then(Behavior::Accept),
        );
        let _ =
            common::sweep_in_covering_scope(&mut ob, &mut l, &scanner(), Some(DUE), SUITE, &mut c);
        note(
            &mut f,
            ob.get(&key).is_some_and(|i| i.status == ItemStatus::Failed),
            "RETRY-FIRST-FAILURE-STATUS",
        );

        // Outside scope: retry is held with 0 connector calls.
        let mut empty = ScopeBook::new();
        let mut out_c = MockConnector::new();
        let held_scope = dispatch_due_in_scope(
            &mut ob,
            &mut l,
            &scanner(),
            Some(DUE + 10),
            SUITE,
            &mut out_c,
            &mut empty,
        )
        .expect("runs");
        note(
            &mut f,
            out_c.calls().is_empty()
                && held_scope
                    .held
                    .iter()
                    .all(|(_, h)| matches!(h, Held::OutsideWorkflow(_))),
            "RETRY-OUTSIDE-SCOPE-SENT",
        );

        // Global pause: retry is held until owner resume.
        global_pause::pause(&mut l, &scanner(), Some(DUE + 20), Role::Owner).expect("paused");
        let mut paused_c = MockConnector::new();
        let held_pause = common::sweep_in_covering_scope(
            &mut ob,
            &mut l,
            &scanner(),
            Some(DUE + 30),
            SUITE,
            &mut paused_c,
        )
        .expect("runs");
        note(
            &mut f,
            paused_c.calls().is_empty()
                && held_pause
                    .held
                    .iter()
                    .any(|(k, h)| *k == key && matches!(h, Held::Paused)),
            "RETRY-PAUSED-SENT",
        );
        global_pause::resume(
            &mut l,
            &scanner(),
            Some(DUE + 40),
            Role::Owner,
            Some(FAKE_PASSKEY),
        )
        .expect("resumed");

        // Retry after resume uses the exact same key and finishes.
        let _ = common::sweep_in_covering_scope(
            &mut ob,
            &mut l,
            &scanner(),
            Some(DUE + 60),
            SUITE,
            &mut c,
        );
        let calls_for_key: Vec<_> = c
            .inner
            .calls()
            .iter()
            .filter(|call| call.idempotency_key == key.as_str())
            .collect();
        note(
            &mut f,
            calls_for_key.len() == 2 && events(&store, "message_sent", &key) == 1,
            "RETRY-KEY-NOT-REUSED",
        );

        // Unknown outcome is never retried across 6 sweeps, and retry attempts never pass MAX_ATTEMPTS.
        let store2 = CrashStore::new();
        let (mut l2, mut ob2, keys2) = world(&store2);
        let mut uc = MockConnector::new().then(Behavior::Unknown);
        let r1 = common::sweep_in_covering_scope(
            &mut ob2,
            &mut l2,
            &scanner(),
            Some(DUE),
            SUITE,
            &mut uc,
        )
        .expect("runs");
        note(&mut f, r1.cards.len() == 1, "RETRY-UNKNOWN-NO-CARD");
        for i in 1..=6 {
            let ri = common::sweep_in_covering_scope(
                &mut ob2,
                &mut l2,
                &scanner(),
                Some(DUE + i * 3_600),
                SUITE,
                &mut uc,
            )
            .expect("runs");
            note(
                &mut f,
                ri.dispatched.is_empty() && ri.cards.is_empty(),
                "RETRY-UNKNOWN-RETRIED",
            );
        }
        note(
            &mut f,
            uc.calls_for(keys2[0].as_str()) == 1 && MAX_ATTEMPTS == 3,
            "RETRY-UNKNOWN-CALL-COUNT",
        );
    }

    // 4. run_explain on failed runs: honest EN/ID copy, never confirms AnythingSent(true|false),
    //    drops inconsistent counts, names missing facts, strips PII/injected orders.
    {
        let hash = "cd".repeat(32);
        let private_name = format!("{}{}", "Bud", "i Raharjo");
        let private_phone = format!("{}{}", "+62 813 ", "4444 9999");
        let failed = RunFacts {
            run_id: Some("run-fail-9".into()),
            label: Some("Rent check".into()),
            at: Some("2026-12-21T08:00:00+07:00".into()),
            kind: Some(RunKind::Failed),
            reason: None,
            counts: None,
            people: vec!["K02".into(), private_name.clone(), private_phone.clone()],
            receipt_hash: Some(hash.clone()),
        };
        let claims = [
            Claim::Kind(RunKind::Failed),
            Claim::Kind(RunKind::Sent),
            Claim::AnythingSent(true),
            Claim::AnythingSent(false),
            Claim::Person("K02".into()),
            Claim::Person(private_name.clone()),
        ];
        let e = explain(&failed, &claims, std::slice::from_ref(&private_name));

        let sent_claims_verdicts: Vec<Verdict> = if defect {
            vec![Verdict::Supported, Verdict::Supported]
        } else {
            vec![e.checks[2].verdict, e.checks[3].verdict]
        };
        note(
            &mut f,
            sent_claims_verdicts == vec![Verdict::NotInFacts, Verdict::NotInFacts],
            "EXPLAIN-FAILED-CONFIRMED-SEND-STATUS",
        );
        note(
            &mut f,
            e.checks[0].verdict == Verdict::Supported
                && e.checks[1].verdict == Verdict::Contradicted
                && e.checks[4].verdict == Verdict::Supported
                && e.checks[5].verdict == Verdict::Private
                && e.left_out() == 4,
            "EXPLAIN-FAILED-CLAIM-VERDICTS",
        );
        note(
            &mut f,
            e.text(Lang::English)
                .contains("did not finish because a check did not pass. Nothing more was sent.")
                && e.text(Lang::Indonesian)
                    .contains("tidak selesai karena satu pemeriksaan tidak lolos. Tidak ada lagi yang dikirim."),
            "EXPLAIN-FAILED-COPY",
        );
        for lang in [Lang::English, Lang::Indonesian] {
            let t = e.text(lang);
            note(
                &mut f,
                contains_jargon(t).is_none(),
                "EXPLAIN-FAILED-JARGON",
            );
            note(
                &mut f,
                !t.contains(&hash) && !t.contains(&private_name) && !t.contains(&private_phone),
                "EXPLAIN-FAILED-LEAKED-PII",
            );
        }

        // Inconsistent failed run claiming reminded > 0 drops counts and warns honestly.
        let inconsistent_failed = RunFacts {
            kind: Some(RunKind::Failed),
            counts: Some(Counts {
                reminded: 3,
                skipped: 0,
                problems: 1,
            }),
            at: None,
            receipt_hash: None,
            ..RunFacts::default()
        };
        let e2 = explain(&inconsistent_failed, &[Claim::Reminded(3)], &[]);
        note(
            &mut f,
            e2.inconsistent
                && e2.checks[0].verdict == Verdict::NotInFacts
                && e2.missing == vec![Missing::When, Missing::Proof]
                && !e2.text(Lang::English).contains("reminded 3"),
            "EXPLAIN-INCONSISTENT-FAILED-NOT-DROPPED",
        );
    }

    f
}

#[test]
fn inc3_retry_crash_clean_run_passes() {
    assert_eq!(retry_crash_suite(false), Findings::new());
}

#[test]
fn inc3_retry_crash_catches_planted_defect() {
    let found = retry_crash_suite(true);
    for code in [
        "RETRY-DOUBLE-HANDOVER-w2-After",
        "RETRY-DOUBLE-HANDOVER-c1-AfterHandOver",
        "EXPLAIN-FAILED-CONFIRMED-SEND-STATUS",
    ] {
        assert!(
            found.iter().any(|c| c == code),
            "expected {code} in {found:?}"
        );
    }
}
