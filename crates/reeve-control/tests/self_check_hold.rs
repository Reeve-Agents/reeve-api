//! T-DP-922 Auditor suite: scheduled mock self-checks, and a failed check holds further calls.
//!
//! The planted defect is a self-check that misses one of the mistakes planted in it. The suite
//! asserts that the miss is written as a fact, that the automation is held before any further
//! call, that the connector is never handed a message while the hold is on, and that only a
//! later passing check lifts it. Clean twins run the same steps with a passing check and must go
//! out, so the hold is not a blanket refusal.
//!
//! Every value is invented and every clock is a fixed fake. 0 sockets, 0 real sends.

mod common;
use reeve_control::dispatch::{DispatchReport, Held, MockConnector};
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{
    IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox, StageRequest, UNDO_WINDOW_SECS,
};
use reeve_control::p2_defs::{OnSilence, Undo};
use reeve_control::self_check::{
    check_failed_check_card, check_workflow_call, failed_check_card, run_id_for, slot_of, tick,
    CheckRun, SelfCheckBlock, SlotReport, Target, DEFAULT_INTERVAL_DAYS,
};
use reeve_receipts::{verify, Entry, Ledger, MemoryStore, PiiScanner, Store, StoreError};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::validator::Facts;
use reeve_verify::{Gate, Lang};
use std::cell::Cell;
use std::rc::Rc;

const RUN: &str = "run-self-check";
const TEXT: &str =
    "Halo, tagihan 2027-01 sebesar Rp750.000 jatuh tempo 2027-01-10. Dibuat dengan bantuan AI.";
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000002";
/// The release audit suite the sweep checks. The self-check has its own suite name, so a failed
/// self-check holds one automation without failing the release audit of a shared version.
const SUITE: &str = "suite-release-v1";
const SELF_SUITE: &str = "suite-self-v1";
const WORKFLOW: &str = "bill-reminders";
const OTHER: &str = "invoice-notices";
const NOW: u64 = 1_795_000_000;
const DUE: u64 = NOW + UNDO_WINDOW_SECS;
const WEEK: u64 = 7 * 86_400;

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn target(workflow: &str) -> Target {
    Target {
        workflow_id: workflow.into(),
        version_hash: VERSION.into(),
        suite_version: SELF_SUITE.into(),
    }
}

fn parts(workflow: &str, alias: &str) -> KeyParts {
    KeyParts {
        workflow_id: workflow.into(),
        version_hash: VERSION.into(),
        tenant_alias: alias.into(),
        action_class: ActionClass::OutboundMessage,
        due_slot: "2027-01".into(),
    }
}

/// A checked, audited ledger with one staged message per `(workflow, alias)` pair.
fn world(pairs: &[(&str, &str)]) -> (Ledger<MemoryStore>, Outbox, Vec<IdempotencyKey>) {
    let mut l = Ledger::open(MemoryStore::default()).expect("empty ledger opens");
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
    for (workflow, alias) in pairs {
        let req = StageRequest {
            run_id: RUN,
            parts: parts(workflow, alias),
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

fn sweep(ob: &mut Outbox, l: &mut Ledger<MemoryStore>, c: &mut MockConnector) -> DispatchReport {
    common::sweep_in_covering_scope(ob, l, &scanner(), Some(DUE), SUITE, c).expect("sweep runs")
}

fn clean() -> CheckRun {
    CheckRun {
        planted: 4,
        caught: 4,
    }
}

/// The planted defect: the check missed one of four planted mistakes.
fn missed_one() -> CheckRun {
    CheckRun {
        planted: 4,
        caught: 3,
    }
}

fn run_tick(l: &mut Ledger<MemoryStore>, at: u64, run: CheckRun) -> Vec<(String, SlotReport)> {
    tick(
        l,
        &scanner(),
        Some(at),
        DEFAULT_INTERVAL_DAYS,
        &[target(WORKFLOW)],
        |_| run,
    )
    .expect("tick runs")
}

fn only(mut r: Vec<(String, SlotReport)>) -> SlotReport {
    assert_eq!(r.len(), 1);
    r.remove(0).1
}

#[test]
fn a_failed_self_check_holds_the_sweep_before_any_call() {
    let (mut l, mut ob, keys) = world(&[(WORKFLOW, "t-01"), (WORKFLOW, "t-02")]);
    let report = only(run_tick(&mut l, NOW, missed_one()));
    assert!(matches!(report, SlotReport::Failed { .. }));
    assert_eq!(check_workflow_call(&l, WORKFLOW), Err(SelfCheckBlock::Held));
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut c);
    assert_eq!(
        c.calls().len(),
        0,
        "the connector is never handed a message"
    );
    assert!(r.dispatched.is_empty());
    assert_eq!(r.held.len(), 2);
    assert!(r
        .held
        .iter()
        .all(|(_, why)| matches!(why, Held::SelfCheckFailed)));
    for k in &keys {
        assert_eq!(ob.get(k).unwrap().status, ItemStatus::Staged);
    }
    assert!(verify(&l.store().entries().unwrap()).is_ok());
}

#[test]
fn the_clean_twin_goes_out_once() {
    let (mut l, mut ob, keys) = world(&[(WORKFLOW, "t-01"), (WORKFLOW, "t-02")]);
    let report = only(run_tick(&mut l, NOW, clean()));
    assert!(matches!(report, SlotReport::Passed { .. }));
    assert_eq!(check_workflow_call(&l, WORKFLOW), Ok(()));
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut c);
    assert_eq!(r.dispatched.len(), 2);
    assert!(r.held.is_empty());
    for k in &keys {
        assert_eq!(c.calls_for(k.as_str()), 1);
    }
}

#[test]
fn the_failure_is_written_as_a_fact_and_then_a_hold() {
    let (mut l, _ob, _keys) = world(&[(WORKFLOW, "t-01")]);
    let before = l.store().entries().unwrap().len();
    run_tick(&mut l, NOW, missed_one());
    let entries = l.store().entries().unwrap();
    assert_eq!(entries.len(), before + 2, "one audit fact and one hold");
    let fact = entries[before].fields();
    assert_eq!(fact["kind"], "receipt");
    assert_eq!(fact["verdict"], "fail");
    assert_eq!(fact["planted"], 4);
    assert_eq!(fact["caught"], 3);
    assert_eq!(
        fact["run_id"].as_str(),
        Some(run_id_for(WORKFLOW, slot_of(NOW, 7)).as_str())
    );
    let hold = entries[before + 1].fields();
    assert_eq!(hold["kind"], "operation");
    assert_eq!(hold["event"], "blocked");
    assert_eq!(hold["ref"], "self_check_hold");
    assert_eq!(hold["operation_id"], WORKFLOW);
}

#[test]
fn one_fact_per_slot_and_the_check_is_not_run_twice() {
    let (mut l, _ob, _keys) = world(&[(WORKFLOW, "t-01")]);
    let calls = Cell::new(0);
    let go = |l: &mut Ledger<MemoryStore>, at: u64| {
        tick(
            l,
            &scanner(),
            Some(at),
            DEFAULT_INTERVAL_DAYS,
            &[target(WORKFLOW)],
            |_| {
                calls.set(calls.get() + 1);
                clean()
            },
        )
        .expect("tick runs")
    };
    assert!(matches!(only(go(&mut l, NOW)), SlotReport::Passed { .. }));
    let later = NOW + 60;
    assert_eq!(
        slot_of(NOW, 7),
        slot_of(later, 7),
        "same slot for this test"
    );
    let len = l.store().entries().unwrap().len();
    assert!(matches!(
        only(go(&mut l, later)),
        SlotReport::AlreadyDone { .. }
    ));
    assert_eq!(calls.get(), 1);
    assert_eq!(
        l.store().entries().unwrap().len(),
        len,
        "nothing new written"
    );
    // A restart finds the same fact: the ledger is the memory, not the process.
    let reopened = Ledger::open(MemoryStore {
        stored: l.store().entries().unwrap(),
        fail_writes: false,
    })
    .expect("reopens");
    let mut reopened = reopened;
    assert!(matches!(
        only(go(&mut reopened, later)),
        SlotReport::AlreadyDone { .. }
    ));
    assert_eq!(calls.get(), 1);
    // The next week is a new slot.
    assert!(matches!(
        only(go(&mut l, NOW + WEEK)),
        SlotReport::Passed { .. }
    ));
    assert_eq!(calls.get(), 2);
}

#[test]
fn only_a_later_passing_check_lifts_the_hold() {
    let (mut l, mut ob, keys) = world(&[(WORKFLOW, "t-01")]);
    run_tick(&mut l, NOW, missed_one());
    // Another failing check keeps it held.
    run_tick(&mut l, NOW + WEEK, missed_one());
    assert_eq!(check_workflow_call(&l, WORKFLOW), Err(SelfCheckBlock::Held));
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut c);
    assert_eq!(c.calls().len(), 0);
    assert!(matches!(r.held[0].1, Held::SelfCheckFailed));
    // A passing check lifts it, and the message waiting goes out once.
    let pass = only(run_tick(&mut l, NOW + 2 * WEEK, clean()));
    assert!(matches!(pass, SlotReport::Passed { .. }));
    assert_eq!(check_workflow_call(&l, WORKFLOW), Ok(()));
    let r = sweep(&mut ob, &mut l, &mut c);
    assert_eq!(r.dispatched.len(), 1);
    assert_eq!(c.calls_for(keys[0].as_str()), 1);
    let again = sweep(&mut ob, &mut l, &mut c);
    assert!(again.dispatched.is_empty());
    assert_eq!(c.calls().len(), 1, "never sent twice");
}

#[test]
fn a_check_that_planted_nothing_or_caught_nothing_fails() {
    for run in [
        CheckRun {
            planted: 0,
            caught: 0,
        },
        CheckRun {
            planted: 3,
            caught: 0,
        },
    ] {
        let (mut l, _ob, _keys) = world(&[(WORKFLOW, "t-01")]);
        assert!(matches!(
            only(run_tick(&mut l, NOW, run)),
            SlotReport::Failed { .. }
        ));
        assert_eq!(check_workflow_call(&l, WORKFLOW), Err(SelfCheckBlock::Held));
    }
}

#[test]
fn a_hold_stops_only_its_own_automation() {
    let (mut l, mut ob, keys) = world(&[(WORKFLOW, "t-01"), (OTHER, "t-02")]);
    run_tick(&mut l, NOW, missed_one());
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut c);
    assert_eq!(r.dispatched.len(), 1);
    assert_eq!(
        c.calls_for(keys[1].as_str()),
        1,
        "the other automation goes out"
    );
    assert_eq!(c.calls_for(keys[0].as_str()), 0, "the held one does not");
    assert_eq!(ob.get(&keys[0]).unwrap().status, ItemStatus::Staged);
}

#[test]
fn a_failed_fact_without_its_hold_still_holds() {
    let (mut l, mut ob, _keys) = world(&[(WORKFLOW, "t-01")]);
    let run_id = run_id_for(WORKFLOW, slot_of(NOW, 7));
    append_audit(
        &mut l,
        &scanner(),
        &AuditResult {
            at: "2026-12-02T09:00:00.000Z",
            run_id: &run_id,
            version_hash: VERSION,
            passed: false,
            score: 75,
            counts: Some((4, 3)),
            suite_version: Some(SELF_SUITE),
        },
    )
    .expect("fact");
    assert_eq!(check_workflow_call(&l, WORKFLOW), Err(SelfCheckBlock::Held));
    let mut c = MockConnector::new();
    sweep(&mut ob, &mut l, &mut c);
    assert_eq!(c.calls().len(), 0);
}

#[test]
fn a_pass_for_another_run_does_not_lift_the_hold() {
    let (mut l, _ob, _keys) = world(&[(WORKFLOW, "t-01")]);
    run_tick(&mut l, NOW, missed_one());
    // The release audit of the same version passed once more. It is not a self-check of this
    // automation, so it does not lift the hold.
    append_audit(
        &mut l,
        &scanner(),
        &AuditResult {
            at: "2026-12-03T09:00:00.000Z",
            run_id: "release-audit-2",
            version_hash: VERSION,
            passed: true,
            score: 100,
            counts: Some((1, 1)),
            suite_version: Some(SELF_SUITE),
        },
    )
    .expect("audit");
    assert_eq!(check_workflow_call(&l, WORKFLOW), Err(SelfCheckBlock::Held));
    // Another automation's passing self-check does not lift it either.
    let other = tick(
        &mut l,
        &scanner(),
        Some(NOW + WEEK),
        DEFAULT_INTERVAL_DAYS,
        &[target(OTHER)],
        |_| clean(),
    )
    .expect("tick");
    assert!(matches!(other[0].1, SlotReport::Passed { .. }));
    assert_eq!(check_workflow_call(&l, WORKFLOW), Err(SelfCheckBlock::Held));
    assert_eq!(check_workflow_call(&l, OTHER), Ok(()));
}

#[test]
fn an_automation_name_that_contains_another_is_not_confused_with_it() {
    let (mut l, _ob, _keys) = world(&[]);
    let long = "bill:weekly";
    tick(
        &mut l,
        &scanner(),
        Some(NOW),
        DEFAULT_INTERVAL_DAYS,
        &[Target {
            workflow_id: long.into(),
            version_hash: VERSION.into(),
            suite_version: SELF_SUITE.into(),
        }],
        |_| missed_one(),
    )
    .expect("tick");
    assert_eq!(check_workflow_call(&l, long), Err(SelfCheckBlock::Held));
    assert_eq!(check_workflow_call(&l, "bill"), Ok(()));
}

/// A store that reads fine at first and can be broken afterwards, from outside.
struct Flaky {
    stored: Vec<Entry>,
    broken: Rc<Cell<bool>>,
}

impl Store for Flaky {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        if self.broken.get() {
            return Err(StoreError::Io("cannot read (test)".into()));
        }
        Ok(self.stored.clone())
    }
    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        if self.broken.get() {
            return Err(StoreError::Io("cannot write (test)".into()));
        }
        self.stored.push(entry.clone());
        Ok(())
    }
}

#[test]
fn an_unreadable_ledger_fails_closed_and_no_check_runs() {
    let broken = Rc::new(Cell::new(false));
    let mut l = Ledger::open(Flaky {
        stored: Vec::new(),
        broken: broken.clone(),
    })
    .expect("opens while readable");
    broken.set(true);
    let calls = Cell::new(0);
    let r = tick(
        &mut l,
        &scanner(),
        Some(NOW),
        DEFAULT_INTERVAL_DAYS,
        &[target(WORKFLOW)],
        |_| {
            calls.set(calls.get() + 1);
            clean()
        },
    )
    .expect("tick runs");
    assert!(matches!(r[0].1, SlotReport::LedgerUnreadable));
    assert_eq!(calls.get(), 0);
    assert_eq!(
        check_workflow_call(&l, WORKFLOW),
        Err(SelfCheckBlock::Unreadable)
    );
}

#[test]
fn a_hold_that_cannot_be_stored_is_reported_and_the_failure_still_holds() {
    let (mut l, mut ob, _keys) = world(&[(WORKFLOW, "t-01")]);
    let report = {
        let store = l.store_mut();
        store.fail_writes = true;
        only(run_tick(&mut l, NOW, missed_one()))
    };
    assert!(matches!(report, SlotReport::Unrecorded { .. }));
    // Nothing was stored, so nothing is held, but the caller was told. A store that fails
    // writes also fails the send receipt, so the sweep cannot send either.
    l.store_mut().fail_writes = true;
    let mut c = MockConnector::new();
    let r = common::sweep_in_covering_scope(&mut ob, &mut l, &scanner(), Some(DUE), SUITE, &mut c);
    assert!(r.is_err() || c.calls().is_empty());
}

#[test]
fn no_clock_means_no_check() {
    let (mut l, _ob, _keys) = world(&[(WORKFLOW, "t-01")]);
    let calls = Cell::new(0);
    let r = tick(
        &mut l,
        &scanner(),
        None,
        DEFAULT_INTERVAL_DAYS,
        &[target(WORKFLOW)],
        |_| {
            calls.set(calls.get() + 1);
            clean()
        },
    );
    assert!(r.is_err());
    assert_eq!(calls.get(), 0);
    let r = tick(
        &mut l,
        &scanner(),
        Some(NOW),
        0,
        &[target(WORKFLOW)],
        |_| clean(),
    );
    assert!(r.is_err());
}

#[test]
fn the_owner_messages_are_plain_in_both_languages() {
    for lang in [Lang::English, Lang::Indonesian] {
        for block in [SelfCheckBlock::Held, SelfCheckBlock::Unreadable] {
            let m = block.owner_message(lang);
            assert!(!m.is_empty());
            assert!(!m.contains("hash") && !m.contains("ledger") && !m.contains("receipt"));
        }
    }
    assert_ne!(
        Held::SelfCheckFailed.owner_message(Lang::English),
        Held::SelfCheckFailed.owner_message(Lang::Indonesian)
    );
}

#[test]
fn the_owner_card_is_valid_in_both_languages_and_bad_twins_are_flagged() {
    for lang in [Lang::English, Lang::Indonesian] {
        let card = failed_check_card(lang);
        assert_eq!(check_failed_check_card(&card, lang), Vec::<String>::new());
        assert_eq!(card.on_silence, OnSilence::Wait);
        assert!(card.cost.starts_with("Rp0"));
        assert!(card.question.split_whitespace().count() < 20);
        let _ = Undo::No;

        // Bad twin 1: the recommendation moves to Explain first.
        let mut bad = card.clone();
        for c in &mut bad.choices {
            c.recommended = c.label.starts_with("Explain") || c.label.starts_with("Jelaskan");
        }
        assert!(!check_failed_check_card(&bad, lang).is_empty());

        // Bad twin 2: silence lets the automation run on.
        let mut bad = card.clone();
        bad.on_silence = OnSilence::Skip;
        assert!(!check_failed_check_card(&bad, lang).is_empty());

        // Bad twin 3: the recommendation is not to stay paused.
        let mut bad = card.clone();
        for c in &mut bad.choices {
            c.recommended = false;
        }
        bad.choices[1].recommended = true;
        assert!(!check_failed_check_card(&bad, lang).is_empty());
    }
}
