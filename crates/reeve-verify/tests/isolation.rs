//! T-PL-901: candidate work runs only with the capabilities it declared. Undeclared file, network
//! and environment access is refused with a receipt, and with no working enforcer nothing runs.
//! Every value is invented and the enforcer is a fake that touches nothing real.

use reeve_receipts::{Entry, Ledger, MemoryStore, PiiScanner, Store, StoreError};
use reeve_verify::{
    BlockKind, Capabilities, Enforcer, Fault, GrantError, Isolation, Operation, Registry,
    StartError, ISOLATION_LOST, ISOLATION_UNAVAILABLE, SANDBOX_CLOSED, SANDBOX_POSITION,
    SANDBOX_STARTED,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const AT: &str = "2026-12-01T09:00:00.000Z";
const DATA_DIR: &str = "/work/run-1/data";
const HOST: &str = "api.partner.example.test";
const ENV_OK: &str = "REEVE_REGION";

/// What the fake saw, shared so a test can read it after the run.
#[derive(Default)]
struct Seen {
    performed: RefCell<Vec<Operation>>,
    started: Cell<usize>,
    stopped: Cell<usize>,
}

struct Fake {
    seen: Rc<Seen>,
    fail_start: bool,
    fail_perform: bool,
}

impl Fake {
    fn new(seen: &Rc<Seen>) -> Fake {
        Fake {
            seen: seen.clone(),
            fail_start: false,
            fail_perform: false,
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
        if self.fail_perform {
            return Err("runtime stopped".into());
        }
        self.seen.performed.borrow_mut().push(op.clone());
        Ok(b"ok".to_vec())
    }

    fn stop(&mut self) {
        self.seen.stopped.set(self.seen.stopped.get() + 1);
    }
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).unwrap()
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn caps() -> Capabilities {
    Capabilities::none()
        .grant_file(DATA_DIR, false)
        .unwrap()
        .grant_file("/work/run-1/out", true)
        .unwrap()
        .grant_host(HOST)
        .unwrap()
        .grant_env(ENV_OK)
        .unwrap()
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
fn declared_file_network_and_environment_access_reaches_the_enforcer() {
    let (mut l, s, reg, seen) = (
        ledger(),
        scanner(),
        Registry::new(),
        Rc::new(Seen::default()),
    );
    let mut run = Isolation::open(
        &reg,
        caps(),
        Some(Fake::new(&seen)),
        &mut l,
        &s,
        AT,
        "run-1",
    )
    .unwrap();
    assert!(run
        .perform(Operation::ReadFile(format!("{DATA_DIR}/k01.json")))
        .is_ok());
    assert!(run
        .perform(Operation::WriteFile(
            "/work/run-1/out/r.txt".into(),
            vec![1]
        ))
        .is_ok());
    assert!(run
        .perform(Operation::Connect("API.Partner.example.test.".into()))
        .is_ok());
    assert!(run.perform(Operation::ReadEnv(ENV_OK.into())).is_ok());
    assert_eq!(seen.performed.borrow().len(), 4);
    assert_eq!(run.close(), Ok(vec![]));
    assert_eq!(verdicts(&l), vec![SANDBOX_STARTED, SANDBOX_CLOSED]);
}

#[test]
fn an_undeclared_file_is_refused_and_recorded_before_the_refusal_is_reported() {
    let (mut l, s, reg, seen) = (
        ledger(),
        scanner(),
        Registry::new(),
        Rc::new(Seen::default()),
    );
    let mut run = Isolation::open(
        &reg,
        caps(),
        Some(Fake::new(&seen)),
        &mut l,
        &s,
        AT,
        "run-1",
    )
    .unwrap();
    for path in [
        "/etc/hosts",
        "/work/run-1/data-other/x",
        "/work/run-1/data/../../secret.txt",
    ] {
        let r = run.perform(Operation::ReadFile(path.into()));
        assert_eq!(r, Err(Fault::Denied(BlockKind::File)), "{path}");
    }
    // A folder that was granted read-only cannot be written.
    let w = run.perform(Operation::WriteFile(
        format!("{DATA_DIR}/k01.json"),
        vec![0],
    ));
    assert_eq!(w, Err(Fault::Denied(BlockKind::File)));
    assert_eq!(run.blocks().len(), 4);
    assert!(seen.performed.borrow().is_empty());
    drop(run);
    assert_eq!(
        verdicts(&l).iter().filter(|v| *v == "blocked_file").count(),
        4
    );
}

#[test]
fn an_undeclared_network_host_is_refused_and_recorded() {
    let (mut l, s, reg, seen) = (
        ledger(),
        scanner(),
        Registry::new(),
        Rc::new(Seen::default()),
    );
    let mut run = Isolation::open(
        &reg,
        caps(),
        Some(Fake::new(&seen)),
        &mut l,
        &s,
        AT,
        "run-1",
    )
    .unwrap();
    for host in [
        "bank.example.test",
        "api.partner.example.test.evil.test",
        "x.api.partner.example.test",
    ] {
        let r = run.perform(Operation::Connect(host.into()));
        assert_eq!(r, Err(Fault::Denied(BlockKind::Network)), "{host}");
    }
    assert!(seen.performed.borrow().is_empty());
    drop(run);
    assert_eq!(
        verdicts(&l)
            .iter()
            .filter(|v| *v == "blocked_network")
            .count(),
        3
    );
}

#[test]
fn an_undeclared_environment_key_is_refused_and_recorded() {
    let (mut l, s, reg, seen) = (
        ledger(),
        scanner(),
        Registry::new(),
        Rc::new(Seen::default()),
    );
    let mut run = Isolation::open(
        &reg,
        caps(),
        Some(Fake::new(&seen)),
        &mut l,
        &s,
        AT,
        "run-1",
    )
    .unwrap();
    for name in ["FAKE_CANARY_KEY_01", "REEVE_REGION_2", "reeve_region"] {
        let r = run.perform(Operation::ReadEnv(name.into()));
        assert_eq!(r, Err(Fault::Denied(BlockKind::Secret)), "{name}");
    }
    assert!(seen.performed.borrow().is_empty());
    drop(run);
    assert_eq!(
        verdicts(&l)
            .iter()
            .filter(|v| *v == "blocked_secret")
            .count(),
        3
    );
}

#[test]
fn nothing_declared_means_everything_is_denied() {
    let (mut l, s, reg, seen) = (
        ledger(),
        scanner(),
        Registry::new(),
        Rc::new(Seen::default()),
    );
    let mut run = Isolation::open(
        &reg,
        Capabilities::none(),
        Some(Fake::new(&seen)),
        &mut l,
        &s,
        AT,
        "run-1",
    )
    .unwrap();
    assert!(run
        .perform(Operation::ReadFile(format!("{DATA_DIR}/a")))
        .is_err());
    assert!(run.perform(Operation::Connect(HOST.into())).is_err());
    assert!(run.perform(Operation::ReadEnv(ENV_OK.into())).is_err());
    assert!(seen.performed.borrow().is_empty());
}

#[test]
fn receipts_hold_a_hash_of_the_target_not_the_target() {
    let (mut l, s, reg, seen) = (
        ledger(),
        scanner(),
        Registry::new(),
        Rc::new(Seen::default()),
    );
    let mut run = Isolation::open(
        &reg,
        caps(),
        Some(Fake::new(&seen)),
        &mut l,
        &s,
        AT,
        "run-1",
    )
    .unwrap();
    let _ = run.perform(Operation::ReadFile(
        "/home/ani-contoh/private-notes.txt".into(),
    ));
    let _ = run.perform(Operation::Connect("bank.example.test".into()));
    let _ = run.perform(Operation::ReadEnv("FAKE_CANARY_KEY_01".into()));
    drop(run);
    let text = format!("{:?}", l.store().stored);
    for leak in ["private-notes", "ani-contoh", "bank.example", "CANARY"] {
        assert!(!text.contains(leak), "{leak}");
    }
}

#[test]
fn no_enforcer_means_nothing_runs() {
    let (mut l, s, reg) = (ledger(), scanner(), Registry::new());
    let r = Isolation::<Fake, _>::open(&reg, caps(), None, &mut l, &s, AT, "run-1");
    assert!(matches!(r, Err(StartError::Missing)));
    drop(r);
    assert_eq!((reg.live(), reg.opened()), (0, 0));
    assert_eq!(verdicts(&l), vec![ISOLATION_UNAVAILABLE]);
}

#[test]
fn an_enforcer_that_cannot_start_means_nothing_runs() {
    let (mut l, s, reg, seen) = (
        ledger(),
        scanner(),
        Registry::new(),
        Rc::new(Seen::default()),
    );
    let mut fake = Fake::new(&seen);
    fake.fail_start = true;
    let r = Isolation::open(&reg, caps(), Some(fake), &mut l, &s, AT, "run-1");
    assert!(matches!(r, Err(StartError::CouldNotStart(_))));
    drop(r);
    assert_eq!((reg.live(), reg.opened()), (0, 0));
    assert_eq!(seen.stopped.get(), 1);
    assert!(seen.performed.borrow().is_empty());
    assert_eq!(verdicts(&l), vec![ISOLATION_UNAVAILABLE]);
}

#[test]
fn the_run_does_not_start_when_its_first_receipt_cannot_be_stored() {
    let mut l = ledger();
    l.store_mut().fail_writes = true;
    let (s, reg, seen) = (scanner(), Registry::new(), Rc::new(Seen::default()));
    let r = Isolation::open(
        &reg,
        caps(),
        Some(Fake::new(&seen)),
        &mut l,
        &s,
        AT,
        "run-1",
    );
    assert!(matches!(r, Err(StartError::NotRecorded)));
    assert_eq!(seen.stopped.get(), 1);
    assert_eq!(reg.opened(), 0);
}

#[test]
fn an_enforcer_that_stops_mid_run_stops_the_run() {
    let (mut l, s, reg, seen) = (
        ledger(),
        scanner(),
        Registry::new(),
        Rc::new(Seen::default()),
    );
    let mut fake = Fake::new(&seen);
    let mut run = Isolation::open(
        &reg,
        caps(),
        Some(Fake::new(&seen)),
        &mut l,
        &s,
        AT,
        "run-1",
    )
    .unwrap();
    assert!(run.perform(Operation::ReadEnv(ENV_OK.into())).is_ok());
    drop(run);
    fake.fail_perform = true;
    let mut run = Isolation::open(&reg, caps(), Some(fake), &mut l, &s, AT, "run-2").unwrap();
    assert_eq!(
        run.perform(Operation::ReadEnv(ENV_OK.into())),
        Err(Fault::Closed)
    );
    assert!(run.is_stopped());
    assert_eq!(
        run.perform(Operation::Connect(HOST.into())),
        Err(Fault::Closed)
    );
    assert!(run.close().is_err());
    assert!(verdicts(&l).contains(&ISOLATION_LOST.to_string()));
    assert_eq!(reg.live(), 0);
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
fn a_refusal_receipt_that_cannot_be_stored_stops_the_run() {
    let store = FlakyStore::default();
    let fail = store.fail.clone();
    let mut l = Ledger::open(store).unwrap();
    let (s, reg, seen) = (scanner(), Registry::new(), Rc::new(Seen::default()));
    let mut run = Isolation::open(
        &reg,
        caps(),
        Some(Fake::new(&seen)),
        &mut l,
        &s,
        AT,
        "run-1",
    )
    .unwrap();
    fail.set(true);
    assert_eq!(
        run.perform(Operation::Connect("bank.example.test".into())),
        Err(Fault::NotRecorded)
    );
    assert!(run.is_stopped());
    // Even a declared operation is refused once the run is stopped.
    assert_eq!(
        run.perform(Operation::ReadEnv(ENV_OK.into())),
        Err(Fault::Closed)
    );
    assert!(seen.performed.borrow().is_empty());
    assert_eq!(seen.stopped.get(), 1);
}

#[test]
fn the_enforcer_is_stopped_on_close_and_on_drop() {
    let (mut l, s, reg, seen) = (
        ledger(),
        scanner(),
        Registry::new(),
        Rc::new(Seen::default()),
    );
    let run = Isolation::open(
        &reg,
        caps(),
        Some(Fake::new(&seen)),
        &mut l,
        &s,
        AT,
        "run-1",
    )
    .unwrap();
    assert_eq!(reg.live(), 1);
    assert!(run.close().is_ok());
    assert_eq!((reg.live(), seen.stopped.get()), (0, 1));
    let run = Isolation::open(
        &reg,
        caps(),
        Some(Fake::new(&seen)),
        &mut l,
        &s,
        AT,
        "run-2",
    )
    .unwrap();
    drop(run);
    assert_eq!((reg.live(), seen.stopped.get()), (0, 2));
}

#[test]
fn bad_grants_are_refused_when_the_list_is_built() {
    let c = Capabilities::none();
    assert_eq!(
        c.clone().grant_file("", false).unwrap_err(),
        GrantError::Empty
    );
    assert_eq!(
        c.clone().grant_file("data/x", false).unwrap_err(),
        GrantError::NotAbsolute
    );
    assert_eq!(
        c.clone().grant_file("/data/../etc", false).unwrap_err(),
        GrantError::Traversal
    );
    assert_eq!(
        c.clone().grant_host("*.example.test").unwrap_err(),
        GrantError::BadHost
    );
    assert_eq!(
        c.clone().grant_host("a.example.test/path").unwrap_err(),
        GrantError::BadHost
    );
    assert_eq!(
        c.clone().grant_env("FAKE_CANARY_KEY_01").unwrap_err(),
        GrantError::SecretName
    );
    assert_eq!(
        c.grant_env("DB_PASSWORD").unwrap_err(),
        GrantError::SecretName
    );
}
