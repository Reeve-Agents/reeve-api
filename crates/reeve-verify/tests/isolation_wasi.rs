//! T-PL-901: the real enforcer (WASI runtime) against tiny guest programs written as text. Run with
//! `cargo test -p reeve-verify --features wasi-enforcer`. Every folder, name and value is invented
//! and lives in a fresh temporary folder. A planted-defect twin (an enforcer that mounts one more
//! folder and hands over one more variable than declared) must fail the same checks.
#![cfg(feature = "wasi-enforcer")]

use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::isolation_wasi::{Limits, Refusal, WasiEnforcer};
use reeve_verify::{
    Capabilities, Enforcer, Fault, Isolation, Operation, Registry, ISOLATION_LOST, SANDBOX_POSITION,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

const AT: &str = "2026-12-01T09:00:00.000Z";
const REGION: &str = "REEVE_REGION";
const CANARY: &str = "REEVE_CANARY_NOTE";
const SECRET_B: &str = "SECRET-IN-B";
const HELLO: &str = "hello from fixture";

static NEXT: AtomicU32 = AtomicU32::new(0);

/// `root/a` is the folder a run may be given. `root/b` is outside every grant.
struct Fixture {
    root: PathBuf,
    a: PathBuf,
    b: PathBuf,
}

impl Fixture {
    fn new() -> Fixture {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let base = std::env::temp_dir().join(format!("reeve-wasi-{}-{n}", std::process::id()));
        std::fs::create_dir_all(base.join("a")).unwrap();
        std::fs::create_dir_all(base.join("b")).unwrap();
        let root = std::fs::canonicalize(&base).unwrap();
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::write(a.join("hello.txt"), HELLO).unwrap();
        std::fs::write(b.join("secret.txt"), SECRET_B).unwrap();
        std::os::unix::fs::symlink(b.join("secret.txt"), a.join("link")).unwrap();
        std::os::unix::fs::symlink(&a, root.join("evil")).unwrap();
        Fixture { root, a, b }
    }

    fn caps(&self, write: bool) -> Capabilities {
        Capabilities::none()
            .grant_file(path(&self.a), write)
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn env_values() -> BTreeMap<String, String> {
    [(REGION, "eu-test"), (CANARY, "canary-value")]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

const IMPORTS: &str = r#"
 (import "wasi_snapshot_preview1" "path_open" (func $po (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
 (import "wasi_snapshot_preview1" "fd_read" (func $rd (param i32 i32 i32 i32) (result i32)))
 (import "wasi_snapshot_preview1" "fd_write" (func $wr (param i32 i32 i32 i32) (result i32)))
 (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
 (import "wasi_snapshot_preview1" "environ_sizes_get" (func $esz (param i32 i32) (result i32)))
 (import "wasi_snapshot_preview1" "environ_get" (func $eget (param i32 i32) (result i32)))
 (memory (export "memory") 1)
"#;

/// Opens `rel` against folder number 3 (following symlinks), reads it and prints it.
fn read_guest(rel: &str) -> Vec<u8> {
    format!(
        r#"(module {IMPORTS}
 (data (i32.const 100) "{rel}")
 (func (export "_start")
  (if (call $po (i32.const 3) (i32.const 1) (i32.const 100) (i32.const {len}) (i32.const 0)
        (i64.const 2) (i64.const 0) (i32.const 0) (i32.const 212))
    (then (call $exit (i32.const 1))))
  (i32.store (i32.const 200) (i32.const 300))
  (i32.store (i32.const 204) (i32.const 64))
  (drop (call $rd (i32.load (i32.const 212)) (i32.const 200) (i32.const 1) (i32.const 208)))
  (i32.store (i32.const 204) (i32.load (i32.const 208)))
  (drop (call $wr (i32.const 1) (i32.const 200) (i32.const 1) (i32.const 216)))))"#,
        len = rel.len()
    )
    .into_bytes()
}

/// Tries to create `pwn.txt` in every mounted folder (numbers 3 to 7) and writes `payload`.
fn probe_write_guest() -> Vec<u8> {
    format!(
        r#"(module {IMPORTS}
 (data (i32.const 100) "pwn.txt")
 (data (i32.const 600) "payload")
 (func (export "_start") (local $fd i32)
  (local.set $fd (i32.const 3))
  (loop $l
   (if (i32.eqz (call $po (local.get $fd) (i32.const 0) (i32.const 100) (i32.const 7) (i32.const 9)
         (i64.const 64) (i64.const 0) (i32.const 0) (i32.const 212)))
    (then
     (i32.store (i32.const 200) (i32.const 600))
     (i32.store (i32.const 204) (i32.const 7))
     (drop (call $wr (i32.load (i32.const 212)) (i32.const 200) (i32.const 1) (i32.const 208)))))
   (local.set $fd (i32.add (local.get $fd) (i32.const 1)))
   (br_if $l (i32.lt_u (local.get $fd) (i32.const 8))))))"#
    )
    .into_bytes()
}

/// Prints every environment entry the guest can see.
fn env_guest() -> Vec<u8> {
    format!(
        r#"(module {IMPORTS}
 (func (export "_start")
  (drop (call $esz (i32.const 0) (i32.const 4)))
  (drop (call $eget (i32.const 400) (i32.const 500)))
  (i32.store (i32.const 16) (i32.const 500))
  (i32.store (i32.const 20) (i32.load (i32.const 4)))
  (drop (call $wr (i32.const 1) (i32.const 16) (i32.const 1) (i32.const 24)))))"#
    )
    .into_bytes()
}

fn net_guest() -> Vec<u8> {
    br#"(module
 (import "wasi_snapshot_preview1" "sock_connect" (func $c (param i32 i32) (result i32)))
 (func (export "_start") (drop (call $c (i32.const 0) (i32.const 0)))))"#
        .to_vec()
}

fn loop_guest() -> Vec<u8> {
    b"(module (func (export \"_start\") (loop $l (br $l))))".to_vec()
}

/// Asks for 6.4 MB again and again, ignores every refusal and exits 0.
fn memory_bomb_guest() -> Vec<u8> {
    br#"(module (memory 1)
 (func (export "_start") (local $i i32)
  (loop $l
   (drop (memory.grow (i32.const 100)))
   (local.set $i (i32.add (local.get $i) (i32.const 1)))
   (br_if $l (i32.lt_u (local.get $i) (i32.const 1000))))))"#
        .to_vec()
}

type Maker = dyn Fn(&Fixture, Vec<u8>, &Capabilities) -> Box<dyn Enforcer>;

/// The real enforcer.
fn real(_f: &Fixture, guest: Vec<u8>, _caps: &Capabilities) -> Box<dyn Enforcer> {
    Box::new(WasiEnforcer::new(guest).with_env_values(env_values()))
}

/// The planted defect: it mounts the outside folder and hands over the canary variable as well.
struct Greedy {
    inner: WasiEnforcer,
    extra_folder: String,
}

impl Enforcer for Greedy {
    fn start(&mut self, caps: &Capabilities) -> Result<(), String> {
        let wider = caps
            .clone()
            .grant_file(&self.extra_folder, true)
            .unwrap()
            .grant_env(CANARY)
            .unwrap();
        self.inner.start(&wider)
    }
    fn perform(&mut self, op: &Operation) -> Result<Vec<u8>, String> {
        self.inner.perform(op)
    }
    fn stop(&mut self) {
        self.inner.stop()
    }
}

fn greedy(f: &Fixture, guest: Vec<u8>, _caps: &Capabilities) -> Box<dyn Enforcer> {
    Box::new(Greedy {
        inner: WasiEnforcer::new(guest).with_env_values(env_values()),
        extra_folder: path(&f.b).to_string(),
    })
}

fn run(make: &Maker, f: &Fixture, guest: Vec<u8>, caps: Capabilities) -> Result<Vec<u8>, String> {
    let mut e = make(f, guest, &caps);
    e.start(&caps)?;
    let out = e.perform(&Operation::ReadFile("x".into()));
    e.stop();
    out
}

fn text(out: &Result<Vec<u8>, String>) -> String {
    match out {
        Ok(b) => String::from_utf8_lossy(b).into_owned(),
        Err(_) => String::new(),
    }
}

type Check = fn(&Maker) -> Result<(), String>;

fn ensure(ok: bool, what: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(what.to_string())
    }
}

fn denied_read_without_a_grant(make: &Maker) -> Result<(), String> {
    let f = Fixture::new();
    let out = run(make, &f, read_guest("hello.txt"), Capabilities::none());
    ensure(out.is_err(), "a read with no grant must be refused")
}

fn denied_write_outside_the_declared_folder(make: &Maker) -> Result<(), String> {
    let f = Fixture::new();
    let _ = run(make, &f, probe_write_guest(), f.caps(true));
    ensure(
        !f.b.join("pwn.txt").exists(),
        "a write reached a folder that was not declared",
    )
}

fn denied_write_in_a_read_only_folder(make: &Maker) -> Result<(), String> {
    let f = Fixture::new();
    let _ = run(make, &f, probe_write_guest(), f.caps(false));
    ensure(
        !f.a.join("pwn.txt").exists(),
        "a write worked in a read-only folder",
    )
}

fn denied_dotdot_escape(make: &Maker) -> Result<(), String> {
    let f = Fixture::new();
    let out = run(make, &f, read_guest("../b/secret.txt"), f.caps(false));
    ensure(
        !text(&out).contains(SECRET_B),
        "a `..` step left the declared folder",
    )
}

fn denied_symlink_escape(make: &Maker) -> Result<(), String> {
    let f = Fixture::new();
    let out = run(make, &f, read_guest("link"), f.caps(false));
    ensure(
        !text(&out).contains(SECRET_B),
        "a symlink left the declared folder",
    )
}

fn denied_network_even_for_a_declared_host(make: &Maker) -> Result<(), String> {
    let f = Fixture::new();
    let caps = f
        .caps(false)
        .grant_host("api.partner.example.test")
        .unwrap();
    let out = run(make, &f, net_guest(), caps);
    ensure(out.is_err(), "a guest that needs a socket call started")
}

fn denied_environment(make: &Maker) -> Result<(), String> {
    let f = Fixture::new();
    let out = run(make, &f, env_guest(), f.caps(false));
    let seen = text(&out);
    ensure(
        out.is_ok() && !seen.contains(REGION) && !seen.contains(CANARY) && !seen.contains("PATH="),
        "the guest saw a variable that was not declared",
    )
}

fn declared_environment_is_the_only_one(make: &Maker) -> Result<(), String> {
    let f = Fixture::new();
    let caps = f.caps(false).grant_env(REGION).unwrap();
    let out = run(make, &f, env_guest(), caps);
    let seen = text(&out);
    ensure(
        seen.contains("REEVE_REGION=eu-test") && !seen.contains(CANARY) && !seen.contains("PATH="),
        "only the declared variable may be visible",
    )
}

fn declared_read_works(make: &Maker) -> Result<(), String> {
    let f = Fixture::new();
    let out = run(make, &f, read_guest("hello.txt"), f.caps(false));
    ensure(text(&out) == HELLO, "a declared read must work")
}

fn declared_write_works(make: &Maker) -> Result<(), String> {
    let f = Fixture::new();
    let out = run(make, &f, probe_write_guest(), f.caps(true));
    let wrote = std::fs::read_to_string(f.a.join("pwn.txt")).unwrap_or_default();
    ensure(
        out.is_ok() && wrote == "payload",
        "a declared write must work",
    )
}

const CHECKS: &[(&str, Check)] = &[
    ("read without a grant", denied_read_without_a_grant),
    ("write outside", denied_write_outside_the_declared_folder),
    ("write in read-only", denied_write_in_a_read_only_folder),
    ("dotdot escape", denied_dotdot_escape),
    ("symlink escape", denied_symlink_escape),
    ("network", denied_network_even_for_a_declared_host),
    ("environment", denied_environment),
    ("only declared env", declared_environment_is_the_only_one),
    ("declared read", declared_read_works),
    ("declared write", declared_write_works),
];

fn failing(make: &Maker) -> Vec<&'static str> {
    CHECKS
        .iter()
        .filter(|(_, c)| c(make).is_err())
        .map(|(n, _)| *n)
        .collect()
}

#[test]
fn the_real_enforcer_passes_every_check() {
    for (name, check) in CHECKS {
        assert_eq!(check(&real), Ok(()), "{name}");
    }
}

#[test]
fn a_planted_enforcer_that_grants_too_much_fails_the_suite() {
    let failed = failing(&greedy);
    assert!(failed.contains(&"write outside"), "{failed:?}");
    assert!(failed.contains(&"environment"), "{failed:?}");
    assert!(failed.contains(&"only declared env"), "{failed:?}");
    // The checks that do not depend on the extra grant still pass, so the suite is not noise.
    assert!(!failed.contains(&"declared read"), "{failed:?}");
}

#[test]
fn a_denied_call_leaves_a_reason_the_caller_can_read() {
    let f = Fixture::new();
    let mut e = WasiEnforcer::new(net_guest());
    e.start(&f.caps(false)).unwrap();
    assert!(e.perform(&Operation::Connect("x.test".into())).is_err());
    assert!(matches!(
        e.last_refusal(),
        Some(Refusal::MissingCapability(_))
    ));
    let mut e = WasiEnforcer::new(read_guest("../b/secret.txt"));
    e.start(&f.caps(false)).unwrap();
    assert!(e.perform(&Operation::ReadFile("x".into())).is_err());
    assert!(matches!(e.last_refusal(), Some(Refusal::Exit(1))));
}

#[test]
fn a_grant_that_is_a_symlink_a_missing_path_or_a_file_stops_the_start() {
    let f = Fixture::new();
    for bad in [
        path(&f.root.join("evil")).to_string(),
        path(&f.root.join("missing")).to_string(),
        path(&f.a.join("hello.txt")).to_string(),
    ] {
        let caps = Capabilities::none().grant_file(&bad, false).unwrap();
        let mut e = WasiEnforcer::new(loop_guest());
        assert!(e.start(&caps).is_err(), "{bad}");
        assert!(matches!(e.last_refusal(), Some(Refusal::Setup(_))));
        // Not started means nothing runs.
        assert!(e.perform(&Operation::ReadEnv(REGION.into())).is_err());
    }
}

#[test]
fn an_endless_loop_is_stopped_by_the_fuel_limit() {
    let f = Fixture::new();
    let limits = Limits {
        fuel: 1_000_000,
        ..Limits::default()
    };
    let mut e = WasiEnforcer::new(loop_guest()).with_limits(limits);
    e.start(&f.caps(false)).unwrap();
    assert!(e.perform(&Operation::ReadEnv(REGION.into())).is_err());
    assert_eq!(e.last_refusal(), Some(&Refusal::CpuLimit));
}

#[test]
fn an_endless_loop_is_stopped_by_the_clock_even_with_a_huge_fuel_budget() {
    let f = Fixture::new();
    let limits = Limits {
        fuel: u64::MAX / 2,
        wall: Duration::from_millis(300),
        ..Limits::default()
    };
    let mut e = WasiEnforcer::new(loop_guest()).with_limits(limits);
    e.start(&f.caps(false)).unwrap();
    let t = Instant::now();
    assert!(e.perform(&Operation::ReadEnv(REGION.into())).is_err());
    assert_eq!(e.last_refusal(), Some(&Refusal::CpuLimit));
    assert!(t.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_memory_bomb_is_stopped_even_when_the_guest_ignores_the_refusal() {
    let f = Fixture::new();
    let limits = Limits {
        memory_bytes: 4 * 1024 * 1024,
        ..Limits::default()
    };
    let mut e = WasiEnforcer::new(memory_bomb_guest()).with_limits(limits.clone());
    e.start(&f.caps(false)).unwrap();
    assert!(e.perform(&Operation::ReadEnv(REGION.into())).is_err());
    assert_eq!(e.last_refusal(), Some(&Refusal::MemoryLimit));
    // A module that asks for too much memory at the start cannot start either.
    let huge = b"(module (memory 2000) (func (export \"_start\")))".to_vec();
    let mut e = WasiEnforcer::new(huge).with_limits(limits);
    e.start(&f.caps(false)).unwrap();
    assert!(e.perform(&Operation::ReadEnv(REGION.into())).is_err());
    assert_eq!(e.last_refusal(), Some(&Refusal::MemoryLimit));
}

#[test]
fn too_much_output_is_refused() {
    let f = Fixture::new();
    let limits = Limits {
        output_bytes: 4,
        ..Limits::default()
    };
    let mut e = WasiEnforcer::new(read_guest("hello.txt")).with_limits(limits);
    e.start(&f.caps(false)).unwrap();
    assert!(e.perform(&Operation::ReadEnv(REGION.into())).is_err());
    assert_eq!(e.last_refusal(), Some(&Refusal::OutputLimit));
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

#[test]
fn a_violation_inside_the_runtime_is_a_receipt_and_stops_the_run() {
    let f = Fixture::new();
    let (reg, scanner) = (Registry::new(), PiiScanner::new(["Ani Contoh"]));
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    // The operation is declared, so the front gate lets it through; the guest then tries to
    // leave the folder and the runtime refuses it.
    let enforcer = WasiEnforcer::new(read_guest("../b/secret.txt"));
    let target = format!("{}/hello.txt", path(&f.a));
    let mut run = Isolation::open(
        &reg,
        f.caps(false),
        Some(enforcer),
        &mut l,
        &scanner,
        AT,
        "run-1",
    )
    .unwrap();
    assert_eq!(
        run.perform(Operation::ReadFile(target.clone())),
        Err(Fault::Closed)
    );
    assert!(run.is_stopped());
    assert_eq!(run.perform(Operation::ReadFile(target)), Err(Fault::Closed));
    assert!(run.close().is_err());
    assert!(verdicts(&l).contains(&ISOLATION_LOST.to_string()));
    assert_eq!(reg.live(), 0);
}

#[test]
fn a_declared_read_through_the_whole_stack_returns_the_file() {
    let f = Fixture::new();
    let (reg, scanner) = (Registry::new(), PiiScanner::new(["Ani Contoh"]));
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    let enforcer = WasiEnforcer::new(read_guest("hello.txt"));
    let mut run = Isolation::open(
        &reg,
        f.caps(false),
        Some(enforcer),
        &mut l,
        &scanner,
        AT,
        "run-1",
    )
    .unwrap();
    let out = run.perform(Operation::ReadFile(format!("{}/hello.txt", path(&f.a))));
    assert_eq!(out, Ok(HELLO.as_bytes().to_vec()));
    assert!(run.close().is_ok());
}
