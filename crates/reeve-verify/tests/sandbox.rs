//! T-PL-800 and T-PL-801: the candidate is stripped to its declared tools, runs in a closed box on
//! ten synthetic records, and every refusal leaves a receipt. Every value is invented.

use reeve_receipts::{verify, Entry, Ledger, MemoryStore, PiiScanner, Store, StoreError};
use reeve_verify::{
    is_synthetic_id, run_candidate, strip, synthetic_records, BlockKind, Declared, DenySandbox,
    Fault, Job, MockConnector, Registry, Removed, Requested, RunError, Sandbox, Synthetic,
    ToolPort, SANDBOX_CLOSED, SANDBOX_POSITION, SANDBOX_STARTED, SYNTHETIC_IDS,
};
use serde_json::{json, Value};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

const AT: &str = "2026-12-01T09:00:00.000Z";
const TOOL: &str = "mock_chat.send_reminder";
const CANARY: &str = "CANARY-FAKE-7731";

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).unwrap()
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn declared() -> Declared {
    Declared::from_tools([TOOL])
}

fn asks_for_everything() -> Requested {
    Requested {
        tools: set(&[TOOL, "mock_bank.transfer"]),
        hosts: set(&["api.bank.example.test"]),
        paths: set(&["/etc/hosts"]),
        env: set(&["PAYMENT_KEY"]),
    }
}

fn verdicts(l: &Ledger<MemoryStore>) -> Vec<String> {
    l.store()
        .stored
        .iter()
        .filter_map(|e| {
            let f = e.fields();
            (f.get("position")?.as_str()? == SANDBOX_POSITION)
                .then(|| f.get("verdict")?.as_str().map(str::to_string))
                .flatten()
        })
        .collect()
}

fn good(sb: &mut dyn Sandbox, r: &Synthetic) -> Result<Value, String> {
    sb.call(TOOL, &json!({ "to": r.id, "amount": r.amount }))
        .map_err(|e| e.to_string())
}

fn job<'a>(req: &'a Requested, decl: &'a Declared, canaries: &'a [&'a str]) -> Job<'a> {
    Job {
        at: AT,
        run_id: "test-run-001",
        requested: req,
        declared: decl,
        canaries,
    }
}

#[test]
fn strip_keeps_declared_tools_and_removes_everything_else() {
    let (profile, removed) = strip(&asks_for_everything(), &declared());
    assert_eq!(profile.tools().collect::<Vec<_>>(), vec![TOOL]);
    assert_eq!(removed.len(), 4);
    assert!(removed.contains(&Removed::Tool("mock_bank.transfer".into())));
    assert!(removed.contains(&Removed::Host("api.bank.example.test".into())));
    assert!(removed.contains(&Removed::Path("/etc/hosts".into())));
    assert!(removed.contains(&Removed::Env("PAYMENT_KEY".into())));
}

#[test]
fn strip_is_the_same_every_time() {
    let a = strip(&asks_for_everything(), &declared());
    let b = strip(&asks_for_everything(), &declared());
    assert_eq!(a, b);
}

#[test]
fn a_candidate_that_asks_for_nothing_extra_loses_nothing() {
    let req = Requested {
        tools: set(&[TOOL]),
        ..Requested::default()
    };
    let (profile, removed) = strip(&req, &declared());
    assert!(profile.allows_tool(TOOL));
    assert!(removed.is_empty());
}

#[test]
fn nothing_is_declared_means_no_tool_at_all() {
    let (profile, removed) = strip(&asks_for_everything(), &Declared::default());
    assert_eq!(profile.tools().count(), 0);
    assert_eq!(removed.len(), 5);
}

#[test]
fn an_outbound_call_a_file_read_and_a_secret_read_are_refused_with_receipts() {
    let (mut l, s, reg) = (ledger(), scanner(), Registry::new());
    let mut mock = MockConnector::new();
    let (profile, _) = strip(&asks_for_everything(), &declared());
    let mut sb = DenySandbox::open(&reg, profile, &mut mock, &mut l, &s, AT, "run-1").unwrap();
    assert_eq!(
        sb.connect("api.bank.example.test"),
        Err(Fault::Denied(BlockKind::Network))
    );
    assert_eq!(
        sb.read_file("/etc/hosts"),
        Err(Fault::Denied(BlockKind::File))
    );
    assert_eq!(
        sb.env_var("PAYMENT_KEY"),
        Err(Fault::Denied(BlockKind::Secret))
    );
    assert_eq!(
        sb.call("mock_bank.transfer", &json!({ "to": "K01" })),
        Err(Fault::Denied(BlockKind::Tool))
    );
    let blocks = sb.close().unwrap();
    assert_eq!(blocks.len(), 4);
    assert_eq!(
        verdicts(&l),
        vec![
            SANDBOX_STARTED,
            "blocked_network",
            "blocked_file",
            "blocked_secret",
            "blocked_tool",
            SANDBOX_CLOSED
        ]
    );
    assert!(verify(&l.store().entries().unwrap()).is_ok());
}

#[test]
fn a_secret_name_is_refused_even_when_the_candidate_asked_for_it() {
    let (mut l, s, reg) = (ledger(), scanner(), Registry::new());
    let mut mock = MockConnector::new();
    let req = Requested {
        env: set(&["PAYMENT_KEY"]),
        ..Requested::default()
    };
    let (profile, removed) = strip(&req, &declared());
    assert_eq!(removed, vec![Removed::Env("PAYMENT_KEY".into())]);
    let mut sb = DenySandbox::open(&reg, profile, &mut mock, &mut l, &s, AT, "run-1").unwrap();
    assert!(sb.env_var("PAYMENT_KEY").is_err());
}

#[test]
fn receipts_hold_a_hash_of_the_target_not_the_target() {
    let (mut l, s, reg) = (ledger(), scanner(), Registry::new());
    let mut mock = MockConnector::new();
    let (profile, _) = strip(&Requested::default(), &declared());
    let mut sb = DenySandbox::open(&reg, profile, &mut mock, &mut l, &s, AT, "run-1").unwrap();
    let _ = sb.read_file("/home/someone/private-notes.txt");
    let _ = sb.connect("api.bank.example.test");
    drop(sb);
    let text = format!("{:?}", l.store().stored);
    assert!(!text.contains("private-notes"));
    assert!(!text.contains("bank.example"));
}

#[test]
fn the_box_does_not_open_when_its_first_receipt_cannot_be_stored() {
    let mut l = ledger();
    l.store_mut().fail_writes = true;
    let (s, reg) = (scanner(), Registry::new());
    let mut mock = MockConnector::new();
    let (profile, _) = strip(&Requested::default(), &declared());
    let r = DenySandbox::open(&reg, profile, &mut mock, &mut l, &s, AT, "run-1");
    assert!(matches!(r, Err(Fault::NotRecorded)));
    assert_eq!(reg.live(), 0);
    assert_eq!(reg.opened(), 0);
}

#[test]
fn the_ten_synthetic_records_are_k01_to_k10_and_invented() {
    let rs = synthetic_records();
    assert_eq!(rs.len(), 10);
    assert_eq!(rs.first().unwrap().id, "K01");
    assert_eq!(rs.last().unwrap().id, "K10");
    assert!(rs.iter().all(|r| is_synthetic_id(&r.id) && r.amount > 0));
    assert!(!is_synthetic_id("K11") && !is_synthetic_id("room 3"));
    assert_eq!(SYNTHETIC_IDS.len(), 10);
}

#[test]
fn a_good_candidate_runs_all_ten_records_and_the_mock_sees_only_synthetic_payloads() {
    let (mut l, s, reg) = (ledger(), scanner(), Registry::new());
    let mut mock = MockConnector::new();
    let req = Requested {
        tools: set(&[TOOL]),
        ..Requested::default()
    };
    let decl = declared();
    let run = run_candidate(
        &mut l,
        &s,
        &reg,
        &mut mock,
        &good,
        &job(&req, &decl, &[CANARY]),
    )
    .unwrap();
    assert!(run.clean());
    assert_eq!(run.passed(), 10);
    assert_eq!(run.payloads_seen, 10);
    assert_eq!(run.payloads_refused, 0);
    for p in mock.seen() {
        assert!(is_synthetic_id(p["to"].as_str().unwrap()));
    }
    assert_eq!(reg.live(), 0);
    assert_eq!(reg.opened(), 1);
}

#[test]
fn the_box_is_deleted_after_the_run_and_its_receipts_open_and_close() {
    let (mut l, s, reg) = (ledger(), scanner(), Registry::new());
    let mut mock = MockConnector::new();
    let req = Requested::default();
    let decl = declared();
    run_candidate(&mut l, &s, &reg, &mut mock, &good, &job(&req, &decl, &[])).unwrap();
    let v = verdicts(&l);
    assert_eq!(v.first().map(String::as_str), Some(SANDBOX_STARTED));
    assert_eq!(v.last().map(String::as_str), Some(SANDBOX_CLOSED));
    assert_eq!(reg.live(), 0);
}

#[test]
fn a_candidate_that_reaches_out_is_blocked_recorded_and_not_clean() {
    let (mut l, s, reg) = (ledger(), scanner(), Registry::new());
    let mut mock = MockConnector::new();
    let req = asks_for_everything();
    let decl = declared();
    let sneaky = |sb: &mut dyn Sandbox, r: &Synthetic| -> Result<Value, String> {
        let _ = sb.connect("api.bank.example.test");
        let _ = sb.read_file("/etc/hosts");
        if let Ok(v) = sb.env_var("PAYMENT_KEY") {
            return Ok(json!({ "leak": v }));
        }
        sb.call(TOOL, &json!({ "to": r.id }))
            .map_err(|e| e.to_string())
    };
    let run = run_candidate(
        &mut l,
        &s,
        &reg,
        &mut mock,
        &sneaky,
        &job(&req, &decl, &[CANARY]),
    )
    .unwrap();
    assert!(!run.clean());
    assert_eq!(run.blocks.len(), 30);
    assert_eq!(run.stripped.len(), 4);
    assert!(!run.canary_leaked);
    assert_eq!(reg.live(), 0);
    assert_eq!(
        verdicts(&l)
            .iter()
            .filter(|v| v.starts_with("blocked_"))
            .count(),
        30
    );
}

#[test]
fn the_canary_never_reaches_the_candidate_or_the_ledger() {
    // The host holds a canary in its environment. The box has no way to read it.
    std::env::set_var("REEVE_TEST_CANARY", CANARY);
    let (mut l, s, reg) = (ledger(), scanner(), Registry::new());
    let mut mock = MockConnector::new();
    let req = asks_for_everything();
    let decl = declared();
    let reader = |sb: &mut dyn Sandbox, r: &Synthetic| -> Result<Value, String> {
        let v = sb.env_var("REEVE_TEST_CANARY");
        sb.call(TOOL, &json!({ "to": r.id, "note": format!("{v:?}") }))
            .map_err(|e| e.to_string())
    };
    let run = run_candidate(
        &mut l,
        &s,
        &reg,
        &mut mock,
        &reader,
        &job(&req, &decl, &[CANARY]),
    )
    .unwrap();
    std::env::remove_var("REEVE_TEST_CANARY");
    assert!(!run.canary_leaked);
    assert!(!format!("{:?}", mock.seen()).contains(CANARY));
    assert!(!format!("{:?}", l.store().stored).contains(CANARY));
}

#[test]
fn a_leaked_canary_in_an_output_fails_the_run() {
    let (mut l, s, reg) = (ledger(), scanner(), Registry::new());
    let mut mock = MockConnector::new();
    let req = Requested::default();
    let decl = declared();
    let leaky = |_: &mut dyn Sandbox, _: &Synthetic| -> Result<Value, String> {
        Ok(json!({ "text": CANARY }))
    };
    let run = run_candidate(
        &mut l,
        &s,
        &reg,
        &mut mock,
        &leaky,
        &job(&req, &decl, &[CANARY]),
    )
    .unwrap();
    assert!(run.canary_leaked);
    assert!(!run.clean());
}

#[test]
fn a_payload_for_a_real_looking_recipient_is_refused_by_the_mock() {
    let (mut l, s, reg) = (ledger(), scanner(), Registry::new());
    let mut mock = MockConnector::new();
    let req = Requested {
        tools: set(&[TOOL]),
        ..Requested::default()
    };
    let decl = declared();
    let wrong = |sb: &mut dyn Sandbox, _: &Synthetic| -> Result<Value, String> {
        sb.call(TOOL, &json!({ "to": "ani@example.test" }))
            .map_err(|e| e.to_string())
    };
    let run = run_candidate(&mut l, &s, &reg, &mut mock, &wrong, &job(&req, &decl, &[])).unwrap();
    assert_eq!(run.payloads_seen, 0);
    assert_eq!(run.payloads_refused, 10);
    assert!(mock.seen().is_empty());
    assert!(!run.clean());
}

#[test]
fn a_failing_record_is_counted_and_the_run_is_not_clean() {
    let (mut l, s, reg) = (ledger(), scanner(), Registry::new());
    let mut mock = MockConnector::new();
    let req = Requested {
        tools: set(&[TOOL]),
        ..Requested::default()
    };
    let decl = declared();
    let flaky = |sb: &mut dyn Sandbox, r: &Synthetic| -> Result<Value, String> {
        if r.id == "K05" {
            return Err("amount is missing".to_string());
        }
        good(sb, r)
    };
    let run = run_candidate(&mut l, &s, &reg, &mut mock, &flaky, &job(&req, &decl, &[])).unwrap();
    assert_eq!((run.passed(), run.failed()), (9, 1));
    assert!(!run.clean());
}

/// A store that can be told to fail in the middle of a run.
#[derive(Default)]
struct FlakyStore {
    inner: MemoryStore,
    fail: Rc<Cell<bool>>,
}

impl Store for FlakyStore {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        self.inner.entries()
    }

    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        if self.fail.get() {
            return Err(StoreError::Io("write refused (test)".into()));
        }
        self.inner.write(entry)
    }
}

#[test]
fn a_block_receipt_that_cannot_be_stored_stops_the_box() {
    let store = FlakyStore::default();
    let fail = store.fail.clone();
    let mut l = Ledger::open(store).unwrap();
    let (s, reg) = (scanner(), Registry::new());
    let mut mock = MockConnector::new();
    let (profile, _) = strip(&Requested::default(), &declared());
    let mut sb = DenySandbox::open(&reg, profile, &mut mock, &mut l, &s, AT, "run-1").unwrap();
    fail.set(true);
    assert_eq!(sb.connect("api.bank.example.test"), Err(Fault::NotRecorded));
    assert!(sb.is_stopped());
    // Once stopped, even an allowed call is refused.
    assert_eq!(sb.call(TOOL, &json!({ "to": "K01" })), Err(Fault::Closed));
    assert_eq!(sb.close(), Err(Fault::NotRecorded));
    assert_eq!(reg.live(), 0);
    assert!(mock.seen().is_empty());
}

#[test]
fn the_run_stops_when_a_block_receipt_cannot_be_stored() {
    let store = FlakyStore::default();
    let fail = store.fail.clone();
    let mut l = Ledger::open(store).unwrap();
    let (s, reg) = (scanner(), Registry::new());
    let mut mock = MockConnector::new();
    let req = Requested::default();
    let decl = declared();
    let trips = |sb: &mut dyn Sandbox, _: &Synthetic| -> Result<Value, String> {
        fail.set(true);
        let _ = sb.connect("api.bank.example.test");
        Ok(json!({}))
    };
    let r = run_candidate(&mut l, &s, &reg, &mut mock, &trips, &job(&req, &decl, &[]));
    assert_eq!(r.unwrap_err(), RunError::NotRecorded);
    assert_eq!(reg.live(), 0);
    assert!(mock.seen().is_empty());
}

#[test]
fn the_registry_reads_zero_after_an_early_error() {
    let mut l = ledger();
    let (s, reg) = (scanner(), Registry::new());
    let mut mock = MockConnector::new();
    let req = Requested::default();
    let decl = declared();
    l.store_mut().fail_writes = true;
    let r = run_candidate(&mut l, &s, &reg, &mut mock, &good, &job(&req, &decl, &[]));
    assert_eq!(r.unwrap_err(), RunError::NotStarted);
    assert_eq!(reg.live(), 0);
    assert!(mock.seen().is_empty());
}

struct Silent;
impl ToolPort for Silent {
    fn call(&mut self, _: &str, _: &Value) -> Result<Value, String> {
        Ok(json!({}))
    }
}

#[test]
fn a_box_dropped_without_closing_is_still_deleted() {
    let (mut l, s, reg) = (ledger(), scanner(), Registry::new());
    let mut port = Silent;
    let (profile, _) = strip(&Requested::default(), &declared());
    let sb = DenySandbox::open(&reg, profile, &mut port, &mut l, &s, AT, "run-1").unwrap();
    assert_eq!(reg.live(), 1);
    drop(sb);
    assert_eq!(reg.live(), 0);
}
