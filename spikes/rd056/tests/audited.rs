//! Host-side WASI interception tests. Synthetic guests only; the ledger is the only evidence.
use rd056_wasm_isolation::audited::{run_wasi_audited, AuditedRun};
use reeve_receipts::{verify, Entry, FileStore, Ledger, MemoryStore, Store, StoreError};

/// A store that accepts a fixed number of writes, then refuses the rest.
struct Limited {
    inner: MemoryStore,
    left: usize,
}
impl Store for Limited {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        self.inner.entries()
    }
    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        if self.left == 0 {
            return Err(StoreError::Io("write refused (test)".into()));
        }
        self.left -= 1;
        self.inner.write(entry)
    }
}

fn limited(left: usize) -> Ledger<Limited> {
    Ledger::open(Limited {
        inner: MemoryStore::default(),
        left,
    })
    .unwrap()
}

fn reasons<S: Store>(run: &AuditedRun<S>) -> Vec<String> {
    run.ledger
        .store()
        .entries()
        .unwrap()
        .iter()
        .filter_map(|e| {
            e.fields()
                .get("reason")
                .and_then(|v| v.as_str())
                .map(String::from)
        })
        .collect()
}

/// A denied path_open whose error code the guest throws away.
const DISCARDS_DENIAL: &str = r#"(module
  (import "wasi_snapshot_preview1" "path_open" (func $open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "../outside")
  (func (export "run") (result i32)
    i32.const 3 i32.const 0 i32.const 0 i32.const 10 i32.const 0 i64.const 2 i64.const 0 i32.const 0 i32.const 100
    call $open
    drop
    i32.const 0))"#;

/// Same denial, then one declared host call.
const DENIAL_THEN_DECLARED: &str = r#"(module
  (import "wasi_snapshot_preview1" "path_open" (func $open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
  (import "reeve" "example_handle" (func $handle (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "../outside")
  (func (export "run") (result i32)
    i32.const 3 i32.const 0 i32.const 0 i32.const 10 i32.const 0 i64.const 2 i64.const 0 i32.const 0 i32.const 100
    call $open
    drop
    call $handle
    drop
    i32.const 0))"#;

const ONLY_DECLARED: &str = r#"(module
  (import "reeve" "example_handle" (func $handle (result i32)))
  (func (export "run") (result i32) call $handle i32.const 42 i32.ne))"#;

const ALLOWED_OPEN: &str = r#"(module
  (import "wasi_snapshot_preview1" "path_open" (func $open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "inside")
  (func (export "run") (result i32)
    i32.const 3 i32.const 0 i32.const 0 i32.const 6 i32.const 1 i64.const 64 i64.const 0 i32.const 0 i32.const 100
    call $open))"#;

#[test]
fn a_guest_that_discards_a_denied_error_still_leaves_a_refusal_receipt() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger");
    let ledger = Ledger::open(FileStore::new(&path)).unwrap();
    let run = run_wasi_audited(ledger, DISCARDS_DENIAL, &[]);
    // The guest says everything is fine. The host saw the denial anyway.
    assert_eq!(run.result, Ok(0));
    assert_eq!(run.refusals, 1);
    drop(run);
    // The receipt is durable: it survives closing and reopening the file.
    let entries = Ledger::open(FileStore::new(&path))
        .unwrap()
        .store()
        .entries()
        .unwrap();
    verify(&entries).unwrap();
    let reasons: Vec<_> = entries
        .iter()
        .filter_map(|e| {
            e.fields()
                .get("reason")
                .and_then(|v| v.as_str().map(String::from))
        })
        .collect();
    assert_eq!(reasons.len(), 2);
    assert_eq!(reasons[0], "sandbox_start");
    assert!(
        reasons[1].starts_with("wasi_refused:path_open:code_"),
        "{reasons:?}"
    );
}

#[test]
fn a_receipt_write_failure_stops_the_guest_before_its_next_effect() {
    // 1 write for the start receipt, then the refusal receipt is refused.
    let run = run_wasi_audited(limited(1), DENIAL_THEN_DECLARED, &["example_handle"]);
    assert_eq!(run.result, Err("receipt unavailable".into()));
    assert_eq!(
        run.declared_calls, 0,
        "the guest never reached its next call"
    );
    assert_eq!(reasons(&run), vec!["sandbox_start"]);
}

#[test]
fn when_the_receipt_works_the_same_guest_goes_on_and_both_receipts_are_ordered() {
    let run = run_wasi_audited(limited(10), DENIAL_THEN_DECLARED, &["example_handle"]);
    assert_eq!(run.result, Ok(0));
    assert_eq!(run.declared_calls, 1);
    let r = reasons(&run);
    assert_eq!(r.len(), 3);
    assert!(r[1].starts_with("wasi_refused:path_open"));
    assert_eq!(r[2], "capability_use:example_handle");
    verify(&run.ledger.store().entries().unwrap()).unwrap();
}

#[test]
fn a_declared_host_function_writes_its_receipt_before_it_runs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger");
    let ledger = Ledger::open(FileStore::new(&path)).unwrap();
    let run = run_wasi_audited(ledger, ONLY_DECLARED, &["example_handle"]);
    assert_eq!(run.result, Ok(0));
    assert_eq!(run.declared_calls, 1);
    assert_eq!(
        reasons(&run),
        vec!["sandbox_start", "capability_use:example_handle"]
    );
    drop(run);
    let entries = Ledger::open(FileStore::new(path))
        .unwrap()
        .store()
        .entries()
        .unwrap();
    verify(&entries).unwrap();
    assert_eq!(entries.len(), 2);
}

#[test]
fn no_receipt_means_the_declared_function_does_not_run() {
    // The start receipt is stored, the write-ahead receipt is refused.
    let run = run_wasi_audited(limited(1), ONLY_DECLARED, &["example_handle"]);
    assert_eq!(run.result, Err("receipt unavailable".into()));
    assert_eq!(run.declared_calls, 0);
    assert_eq!(reasons(&run), vec!["sandbox_start"]);
}

#[test]
fn a_failed_start_receipt_means_the_guest_never_starts() {
    let run = run_wasi_audited(limited(0), ONLY_DECLARED, &["example_handle"]);
    assert_eq!(run.result, Err("receipt unavailable".into()));
    assert_eq!(run.declared_calls, 0);
    assert!(reasons(&run).is_empty());
}

#[test]
fn an_unknown_capability_is_refused_before_anything_starts() {
    let run = run_wasi_audited(limited(5), ONLY_DECLARED, &["something_else"]);
    assert_eq!(run.result, Err("unknown capability".into()));
    assert_eq!(reasons(&run), vec!["unknown_capability"]);
    let none_stored = run_wasi_audited(limited(0), ONLY_DECLARED, &["something_else"]);
    assert_eq!(none_stored.result, Err("receipt unavailable".into()));
}

#[test]
fn an_allowed_call_inside_the_directory_leaves_no_refusal() {
    let run = run_wasi_audited(limited(5), ALLOWED_OPEN, &[]);
    assert_eq!(run.result, Ok(0));
    assert_eq!(run.refusals, 0);
    assert_eq!(reasons(&run), vec!["sandbox_start"]);
}

#[test]
fn every_denied_call_gets_its_own_receipt() {
    // Two denials in a row, both thrown away by the guest.
    let guest = r#"(module
      (import "wasi_snapshot_preview1" "path_open" (func $open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
      (memory (export "memory") 1)
      (data (i32.const 0) "../outside")
      (func $try
        i32.const 3 i32.const 0 i32.const 0 i32.const 10 i32.const 0 i64.const 2 i64.const 0 i32.const 0 i32.const 100
        call $open drop)
      (func (export "run") (result i32) call $try call $try i32.const 0))"#;
    let run = run_wasi_audited(limited(10), guest, &[]);
    assert_eq!(run.refusals, 2);
    assert_eq!(reasons(&run).len(), 3);
}

#[test]
fn running_out_of_fuel_is_recorded_and_a_failed_record_is_reported() {
    let spin = "(module (func (export \"run\") (result i32) (loop br 0) i32.const 0))";
    let run = run_wasi_audited(limited(10), spin, &[]);
    assert_eq!(run.result, Err("sandbox blocked".into()));
    assert_eq!(reasons(&run), vec!["sandbox_start", "sandbox_blocked"]);
    let unrecorded = run_wasi_audited(limited(1), spin, &[]);
    assert_eq!(unrecorded.result, Err("receipt unavailable".into()));
}
