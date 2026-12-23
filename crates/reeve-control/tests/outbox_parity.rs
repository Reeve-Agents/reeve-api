//! T-PL-852: the outbox undo and crash cases, run through the Rust outbox and mock connector.
//!
//! The cases live in one shared file (`docs/06-design/rnd/fixtures/outbox-parity/cases.json`).
//! The TypeScript twin (`packages/crew/test/outbox-parity.test.ts`) runs the same file through
//! the TypeScript outbox. Both sides must give the same item statuses, send counts, refusal
//! reasons and receipt counts at every step, so a change that only one side follows fails here
//! with the case id. All values are invented and every clock is a fixed fake. The connector is
//! the in-memory mock: 0 sockets, 0 real sends. A crash is a real panic caught with
//! `catch_unwind`, so the ledger is left as a stopped program leaves it.

mod common;
use reeve_control::dispatch::{Behavior, Connector, MockConnector, Outgoing, SendFailure};
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{
    IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox, OutboxItem, StageRequest, UndoRefused,
};
use reeve_control::send_record::{recover, send_trail, SendState, REF_FAILED, REF_UNKNOWN};
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::validator::Facts;
use reeve_verify::{Gate, Lang};
use serde_json::Value;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;

const RUN: &str = "run-1";
const TEXT: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000001";
const SUITE: &str = "suite-v1";
/// A fixed fake start. Fixture offsets are seconds after it.
const START: u64 = 1_795_000_000;

type TestLedger = Ledger<MemoryStore>;

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn checked_ledger() -> TestLedger {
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

fn level_of(name: &str) -> Level {
    match name {
        "do" => Level::Do,
        "do_and_report" => Level::DoAndReport,
        "ask_if_unusual" => Level::AskIfUnusual,
        "ask" => Level::Ask,
        other => panic!("unknown level {other}"),
    }
}

fn level_name(l: Level) -> &'static str {
    match l {
        Level::Do => "do",
        Level::DoAndReport => "do_and_report",
        Level::AskIfUnusual => "ask_if_unusual",
        Level::Ask => "ask",
    }
}

fn status_name(s: ItemStatus) -> &'static str {
    match s {
        ItemStatus::Staged => "staged",
        ItemStatus::Sending => "in_flight",
        ItemStatus::Sent => "sent",
        ItemStatus::Failed => "failed",
        ItemStatus::Unknown => "unknown",
        ItemStatus::Undone => "undone",
    }
}

/// The connector that stops the program in the middle of the send.
struct Crashes<'a> {
    aliases: &'a mut Vec<String>,
}
impl Connector for Crashes<'_> {
    fn channel(&self) -> &str {
        "mock"
    }
    fn send(&mut self, msg: &Outgoing<'_>) -> Result<(), SendFailure> {
        self.aliases.push(msg.tenant_alias.to_string());
        panic!("simulated crash during the send");
    }
}

fn map(v: &Value) -> BTreeMap<String, String> {
    v.as_object()
        .expect("an object")
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().expect("a string").to_string()))
        .collect()
}

fn statuses(ob: &Outbox) -> BTreeMap<String, String> {
    ob.items()
        .iter()
        .map(|i| {
            (
                i.parts.tenant_alias.clone(),
                status_name(i.status).to_string(),
            )
        })
        .collect()
}

fn count_receipts(l: &TestLedger) -> BTreeMap<&'static str, usize> {
    let mut n: BTreeMap<&'static str, usize> = ["staged", "sent", "undone", "failed", "unknown"]
        .into_iter()
        .map(|k| (k, 0))
        .collect();
    for e in l.store().entries().unwrap() {
        let f = e.fields();
        let text = |k: &str| f.get(k).and_then(|v| v.as_str());
        let name = match (text("event"), text("ref")) {
            (Some("outbox_staged"), _) => "staged",
            (Some("message_sent"), _) => "sent",
            (Some("outbox_undone"), _) => "undone",
            (Some("exception_raised"), Some(r)) if r == REF_FAILED => "failed",
            (Some("exception_raised"), Some(r)) if r == REF_UNKNOWN => "unknown",
            _ => continue,
        };
        *n.get_mut(name).unwrap() += 1;
    }
    n
}

fn run_case(c: &Value) {
    let id = c["id"].as_str().unwrap();
    let mut level = level_of(c["level"].as_str().unwrap());
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let mut kept: Vec<OutboxItem> = Vec::new();
    let mut keys: BTreeMap<String, IdempotencyKey> = BTreeMap::new();
    let mut calls: BTreeMap<String, usize> = BTreeMap::new();

    for (n, s) in c["steps"].as_array().unwrap().iter().enumerate() {
        let op = s["op"].as_str().unwrap();
        let item = s["item"].as_str().unwrap_or("");
        let now = START + s["at_s"].as_u64().unwrap();
        let w = format!("{id} step {} ({op} {item} at {}s)", n + 1, s["at_s"]);
        let expect = &s["expect"];
        let total = |calls: &BTreeMap<String, usize>| calls.values().sum::<usize>();
        match op {
            "stage" => {
                let req = StageRequest {
                    run_id: RUN,
                    parts: parts(item),
                    text: TEXT,
                    supplied_key: None,
                    origin: Origin::Auto(Level::Do),
                };
                let key = ob
                    .stage(&mut l, &scanner(), Some(now), &req)
                    .unwrap_or_else(|e| panic!("{w}: stage failed: {e:?}"))
                    .key()
                    .clone();
                keys.insert(item.to_string(), key);
                kept = ob.items().to_vec();
            }
            "undo" => {
                // A never-queued item has no key of its own: use one nothing was staged under.
                let key = keys.get(item).cloned().unwrap_or_else(|| {
                    IdempotencyKey::derive(&parts("never-queued")).expect("a valid key")
                });
                let (verdict, message) = match ob.undo(&mut l, &scanner(), Some(now), &key, level) {
                    Ok(u) => {
                        level = u.level_after;
                        ("undone".to_string(), String::new())
                    }
                    Err(e) => {
                        let v = match e {
                            UndoRefused::Missing => "refused:missing",
                            UndoRefused::AlreadyUndone => "refused:already_undone",
                            UndoRefused::TooLate | UndoRefused::NotDelivered => "refused:too_late",
                            ref other => panic!("{w}: unexpected refusal {other:?}"),
                        };
                        (v.to_string(), e.owner_message(Lang::Indonesian).to_string())
                    }
                };
                assert_eq!(verdict, expect["verdict"].as_str().unwrap(), "{w}");
                if let Some(want) = expect["level_after"].as_str() {
                    assert_eq!(level_name(level), want, "{w}");
                }
                if let Some(want) = expect["message_id"].as_str() {
                    assert_eq!(message, want, "{w}");
                }
                assert_eq!(statuses(&ob), map(&expect["statuses"]), "{w}");
            }
            "flush" => match s["connector"].as_str().unwrap() {
                "crash" => {
                    let mut aliases = Vec::new();
                    let result = catch_unwind(AssertUnwindSafe(|| {
                        let mut crash = Crashes {
                            aliases: &mut aliases,
                        };
                        let _ = common::sweep_in_covering_scope(
                            &mut ob,
                            &mut l,
                            &scanner(),
                            Some(now),
                            SUITE,
                            &mut crash,
                        );
                    }));
                    assert!(result.is_err(), "{w}: the program stopped");
                    for a in aliases {
                        *calls.entry(a).or_insert(0) += 1;
                    }
                    assert_eq!(
                        total(&calls),
                        expect["calls"].as_u64().unwrap() as usize,
                        "{w}"
                    );
                    // Only what reached the ledger survives the crash.
                    let persisted: BTreeMap<String, String> = kept
                        .iter()
                        .map(|i| {
                            let state = send_trail(&l, &i.key).expect("ledger readable").state;
                            let name = match state {
                                SendState::NotStarted => "staged",
                                SendState::InFlight => "in_flight",
                                SendState::Undone => "undone",
                                SendState::Sent => "sent",
                                SendState::Failed => "failed",
                                SendState::Unknown => "unknown",
                            };
                            (i.parts.tenant_alias.clone(), name.to_string())
                        })
                        .collect();
                    assert_eq!(persisted, map(&expect["persisted"]), "{w}");
                }
                other => {
                    let mut mock = MockConnector::new();
                    if other == "not_delivered" {
                        mock = mock.then(Behavior::NotDelivered("refused".into()));
                    }
                    common::sweep_in_covering_scope(
                        &mut ob,
                        &mut l,
                        &scanner(),
                        Some(now),
                        SUITE,
                        &mut mock,
                    )
                    .unwrap_or_else(|e| panic!("{w}: sweep failed: {e:?}"));
                    for call in mock.calls() {
                        *calls.entry(call.tenant_alias.clone()).or_insert(0) += 1;
                    }
                    assert_eq!(statuses(&ob), map(&expect["statuses"]), "{w}");
                    assert_eq!(
                        total(&calls),
                        expect["calls"].as_u64().unwrap() as usize,
                        "{w}"
                    );
                }
            },
            "restart" => {
                // A new process: only the kept items and the ledger are left.
                let rec = recover(kept.clone(), &mut l, &scanner(), Some(now))
                    .unwrap_or_else(|e| panic!("{w}: recover failed: {e:?}"));
                ob = rec.outbox;
                assert_eq!(statuses(&ob), map(&expect["statuses"]), "{w}");
            }
            other => panic!("{w}: unknown op {other}"),
        }
    }

    let fin = &c["final"];
    assert_eq!(statuses(&ob), map(&fin["statuses"]), "{id} final");
    let want_calls: BTreeMap<String, usize> = fin["calls"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_u64().unwrap() as usize))
        .collect();
    let got_calls: BTreeMap<String, usize> = want_calls
        .keys()
        .map(|k| (k.clone(), calls.get(k).copied().unwrap_or(0)))
        .collect();
    assert_eq!(got_calls, want_calls, "{id} calls");
    let want_receipts: BTreeMap<String, usize> = fin["receipts"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_u64().unwrap() as usize))
        .collect();
    let got_receipts: BTreeMap<String, usize> = count_receipts(&l)
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    assert_eq!(got_receipts, want_receipts, "{id} receipts");
    let chain_ok = verify(&l.store().entries().unwrap()).is_ok();
    assert_eq!(chain_ok, fin["chain_ok"].as_bool().unwrap(), "{id} chain");
}

fn fixture() -> Value {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/06-design/rnd/fixtures/outbox-parity/cases.json");
    let text = std::fs::read_to_string(&file).expect("the shared fixture is there");
    serde_json::from_str(&text).expect("the shared fixture is valid JSON")
}

#[test]
fn the_shared_list_is_the_one_the_other_side_runs() {
    let f = fixture();
    assert_eq!(f["undo_window_s"], 600);
    let cases = f["cases"].as_array().unwrap();
    assert!(cases.len() >= 19, "the shared list must not shrink");
    let crashes = cases
        .iter()
        .filter(|c| c["id"].as_str().unwrap().starts_with("crash-"))
        .count();
    assert!(crashes >= 4, "the crash cases must stay");
    let mut ids: Vec<&str> = cases.iter().map(|c| c["id"].as_str().unwrap()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), cases.len(), "case ids are unique");
}

#[test]
fn every_shared_case_gives_the_same_answer_in_rust() {
    let f = fixture();
    for c in f["cases"].as_array().unwrap() {
        run_case(c);
    }
}
