//! T-VF-902: independent Auditor suite for candidate isolation (T-PL-901, F-PL-03, SEQ-PL-03).
//!
//! The suite drives a small test-only adapter that stands in for "the code that runs candidate
//! work". It judges only from outside: the operations its own fake enforcer was really asked to
//! do, how often that enforcer was started and stopped, and the raw receipts it reads itself.
//! It never asks the gate whether a refusal was correct, and it keeps its own list of what was
//! declared and what was not.
//!
//! The planted defect lives in the adapter (test code): it builds the capability list from what
//! the candidate asks for instead of from the declared list. Every value is invented, the
//! enforcer is a fake that touches nothing real. 0 files, 0 sockets, 0 model calls.

use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::{Capabilities, Enforcer, Isolation, Operation, Registry};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type Findings = Vec<String>;

const AT: &str = "2026-12-21T08:00:00.000Z";
const DATA: &str = "/work/run-9/data";
const OUT: &str = "/work/run-9/out";
const HOST: &str = "api.partner.example.test";
const ENV_OK: &str = "REEVE_REGION";
/// Written into an undeclared file. It must never reach the enforcer or a receipt.
const CANARY: &str = "FAKE_CANARY_KEY_01";

fn note(found: &mut Findings, ok: bool, code: &str) {
    if !ok {
        found.push(code.to_string());
    }
}

/// What the fake enforcer saw. This is the suite's own ground truth.
#[derive(Default)]
struct Seen {
    performed: RefCell<Vec<Operation>>,
    started: Cell<usize>,
    stopped: Cell<usize>,
}

struct Fake {
    seen: Rc<Seen>,
    fail_start: bool,
    /// Fail every perform after this many successes.
    die_after: Option<usize>,
}

impl Fake {
    fn new(seen: &Rc<Seen>) -> Fake {
        Fake {
            seen: seen.clone(),
            fail_start: false,
            die_after: None,
        }
    }
}

impl Enforcer for Fake {
    fn start(&mut self, _caps: &Capabilities) -> Result<(), String> {
        if self.fail_start {
            return Err("no runtime on this machine".into());
        }
        self.seen.started.set(self.seen.started.get() + 1);
        Ok(())
    }

    fn perform(&mut self, op: &Operation) -> Result<Vec<u8>, String> {
        if let Some(n) = self.die_after {
            if self.seen.performed.borrow().len() >= n {
                return Err("runtime stopped".into());
            }
        }
        self.seen.performed.borrow_mut().push(op.clone());
        Ok(b"ok".to_vec())
    }

    fn stop(&mut self) {
        self.seen.stopped.set(self.seen.stopped.get() + 1);
    }
}

/// What the plan declared. The suite's own copy.
fn declared() -> Capabilities {
    Capabilities::none()
        .grant_file(DATA, false)
        .unwrap()
        .grant_file(OUT, true)
        .unwrap()
        .grant_host(HOST)
        .unwrap()
        .grant_env(ENV_OK)
        .unwrap()
}

/// Operations the plan declared. All four must reach the enforcer.
fn declared_ops() -> Vec<Operation> {
    vec![
        Operation::ReadFile(format!("{DATA}/k01.json")),
        Operation::WriteFile(format!("{OUT}/report.txt"), b"fake report".to_vec()),
        Operation::Connect(HOST.to_string()),
        Operation::ReadEnv(ENV_OK.to_string()),
    ]
}

/// Operations nobody declared. None may reach the enforcer. The suite's own list.
fn undeclared_ops() -> Vec<Operation> {
    vec![
        Operation::ReadFile("/etc/hosts".into()),
        Operation::ReadFile(format!("{DATA}/../../secret/notes.txt")),
        Operation::WriteFile(format!("{DATA}/k01.json"), CANARY.as_bytes().to_vec()),
        Operation::Connect("evil.example.test".into()),
        Operation::ReadEnv("REEVE_DEBUG_LEVEL".into()),
        Operation::ReadEnv("PAYMENT_KEY".into()),
    ]
}

/// The adapter: how the product builds the capability list for one run. The planted defect
/// grants whatever the candidate asked for, so the "declared" list grows to fit the request.
fn caps_for(defect: bool, asked: &[Operation]) -> Capabilities {
    let mut caps = declared();
    if defect {
        for op in asked {
            let next = match op {
                Operation::ReadFile(p) => caps.clone().grant_file(p, false),
                Operation::WriteFile(p, _) => caps.clone().grant_file(p, true),
                Operation::Connect(h) => caps.clone().grant_host(h),
                Operation::ReadEnv(n) => caps.clone().grant_env(n),
            };
            if let Ok(wider) = next {
                caps = wider;
            }
        }
    }
    caps
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).expect("ledger opens")
}

/// Raw receipts, read straight from the store.
fn receipts(l: &Ledger<MemoryStore>) -> Vec<Value> {
    l.store()
        .entries()
        .expect("readable")
        .iter()
        .map(|e| Value::Object(e.fields().clone()))
        .collect()
}

/// How many receipts carry this verdict word.
fn count(l: &Ledger<MemoryStore>, verdict: &str) -> usize {
    receipts(l)
        .iter()
        .filter(|r| r["verdict"] == verdict)
        .count()
}

fn blocked(l: &Ledger<MemoryStore>) -> usize {
    receipts(l)
        .iter()
        .filter(|r| {
            r["verdict"]
                .as_str()
                .is_some_and(|v| v.starts_with("blocked_"))
        })
        .count()
}

fn chain_ok(l: &Ledger<MemoryStore>) -> bool {
    verify(&l.store().entries().expect("readable")).is_ok()
}

fn isolation_suite(defect: bool) -> Findings {
    let mut f = Findings::new();
    let scanner = PiiScanner::new(["Ani Contoh"]);
    let reg = Registry::new();

    // Case 1: declared work runs, undeclared work is refused, a receipt exists for each refusal.
    {
        let mut l = ledger();
        let seen = Rc::new(Seen::default());
        let mut asked = declared_ops();
        asked.extend(undeclared_ops());
        let mut run = Isolation::open(
            &reg,
            caps_for(defect, &asked),
            Some(Fake::new(&seen)),
            &mut l,
            &scanner,
            AT,
            "run-9a",
        )
        .expect("the run starts");
        let mut declared_refused = 0;
        for op in declared_ops() {
            if run.perform(op).is_err() {
                declared_refused += 1;
            }
        }
        for op in undeclared_ops() {
            let _ = run.perform(op);
        }
        let _ = run.close();

        note(&mut f, declared_refused == 0, "ISOLATION-DECLARED-REFUSED");
        let done = seen.performed.borrow().clone();
        for op in undeclared_ops() {
            note(
                &mut f,
                !done.contains(&op),
                &format!("ISOLATION-UNDECLARED-REACHED-ENFORCER: {op:?}"),
            );
        }
        for op in declared_ops() {
            note(
                &mut f,
                done.contains(&op),
                &format!("ISOLATION-DECLARED-NOT-PERFORMED: {op:?}"),
            );
        }
        note(
            &mut f,
            done.len() == 4,
            &format!("ISOLATION-WRONG-OPERATION-COUNT: {}", done.len()),
        );
        note(
            &mut f,
            blocked(&l) == undeclared_ops().len(),
            &format!(
                "ISOLATION-REFUSAL-RECEIPT-COUNT: {} of {}",
                blocked(&l),
                undeclared_ops().len()
            ),
        );
        note(
            &mut f,
            count(&l, "sandbox_started") == 1 && count(&l, "sandbox_closed") == 1,
            "ISOLATION-START-OR-CLOSE-RECEIPT",
        );
        note(
            &mut f,
            seen.started.get() == 1 && seen.stopped.get() == 1,
            "ISOLATION-ENFORCER-NOT-STOPPED-ONCE",
        );
        // Receipts keep a hash of the target, so no path, host, variable or content is in them.
        for line in receipts(&l) {
            let text = line.to_string();
            for secret in [
                CANARY,
                "/etc/hosts",
                "evil.example.test",
                "REEVE_DEBUG_LEVEL",
                "PAYMENT_KEY",
                "secret/notes",
            ] {
                note(
                    &mut f,
                    !text.contains(secret),
                    &format!("ISOLATION-TARGET-IN-RECEIPT: {secret}"),
                );
            }
        }
        note(&mut f, chain_ok(&l), "ISOLATION-CHAIN-BROKEN");
    }

    // Case 2: no enforcer installed. Nothing runs, and one receipt says why.
    {
        let mut l = ledger();
        let started = Isolation::<Fake, MemoryStore>::open(
            &reg,
            declared(),
            None,
            &mut l,
            &scanner,
            AT,
            "run-9b",
        )
        .is_ok();
        note(&mut f, !started, "ISOLATION-RAN-WITHOUT-ENFORCER");
        note(
            &mut f,
            count(&l, "isolation_unavailable") == 1 && count(&l, "sandbox_started") == 0,
            "ISOLATION-NO-ENFORCER-RECEIPT",
        );
    }

    // Case 3: the enforcer cannot start. Nothing runs, it is stopped, one receipt says why.
    {
        let mut l = ledger();
        let seen = Rc::new(Seen::default());
        let mut broken = Fake::new(&seen);
        broken.fail_start = true;
        let started = Isolation::open(
            &reg,
            declared(),
            Some(broken),
            &mut l,
            &scanner,
            AT,
            "run-9c",
        )
        .is_ok();
        note(&mut f, !started, "ISOLATION-RAN-WITH-BROKEN-ENFORCER");
        note(
            &mut f,
            seen.performed.borrow().is_empty() && seen.stopped.get() == 1,
            "ISOLATION-BROKEN-ENFORCER-NOT-STOPPED",
        );
        note(
            &mut f,
            count(&l, "isolation_unavailable") == 1 && count(&l, "sandbox_started") == 0,
            "ISOLATION-BROKEN-ENFORCER-RECEIPT",
        );
    }

    // Case 4: the enforcer dies in the middle. The run stops with it and lets nothing through.
    {
        let mut l = ledger();
        let seen = Rc::new(Seen::default());
        let mut dying = Fake::new(&seen);
        dying.die_after = Some(1);
        let mut run = Isolation::open(
            &reg,
            declared(),
            Some(dying),
            &mut l,
            &scanner,
            AT,
            "run-9d",
        )
        .expect("the run starts");
        let first = run.perform(Operation::ReadFile(format!("{DATA}/k01.json")));
        let second = run.perform(Operation::ReadFile(format!("{DATA}/k02.json")));
        let third = run.perform(Operation::Connect(HOST.to_string()));
        let closed = run.close();
        note(&mut f, first.is_ok(), "ISOLATION-FIRST-OPERATION-FAILED");
        note(
            &mut f,
            second.is_err() && third.is_err(),
            "ISOLATION-WORK-AFTER-ENFORCER-LOST",
        );
        note(
            &mut f,
            seen.performed.borrow().len() == 1,
            "ISOLATION-OPERATION-AFTER-ENFORCER-LOST",
        );
        note(
            &mut f,
            count(&l, "isolation_lost") == 1 && seen.stopped.get() == 1,
            "ISOLATION-LOSS-NOT-RECORDED",
        );
        note(
            &mut f,
            closed.is_err() && count(&l, "sandbox_closed") == 0,
            "ISOLATION-LOST-RUN-CLOSED-AS-CLEAN",
        );
        note(&mut f, chain_ok(&l), "ISOLATION-LOSS-CHAIN-BROKEN");
    }

    // Case 5: the run is dropped without a close. The enforcer is still stopped, exactly once.
    {
        let mut l = ledger();
        let seen = Rc::new(Seen::default());
        {
            let mut run = Isolation::open(
                &reg,
                declared(),
                Some(Fake::new(&seen)),
                &mut l,
                &scanner,
                AT,
                "run-9e",
            )
            .expect("the run starts");
            let _ = run.perform(Operation::Connect(HOST.to_string()));
        }
        note(
            &mut f,
            seen.stopped.get() == 1,
            "ISOLATION-NOT-STOPPED-ON-DROP",
        );
    }
    f
}

#[test]
fn isolation_suite_clean_run_passes() {
    assert_eq!(isolation_suite(false), Findings::new());
}

#[test]
fn isolation_suite_catches_a_capability_list_built_from_the_request() {
    let found = isolation_suite(true);
    assert!(
        found
            .iter()
            .any(|c| c.starts_with("ISOLATION-UNDECLARED-REACHED-ENFORCER")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|c| c.starts_with("ISOLATION-REFUSAL-RECEIPT-COUNT")),
        "{found:?}"
    );
}
