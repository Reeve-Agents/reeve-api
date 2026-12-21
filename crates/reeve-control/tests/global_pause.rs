//! T-CT-900: one switch that stops every new outbound or chargeable call.
//!
//! Every value is invented and every clock is a fixed fake. The reminders are rent reminders and
//! invoice nudges, two examples of automations; the same switch serves a bill, a subscription
//! notice or a post. The connector is the in-memory mock: 0 sockets, 0 real sends. No model call.

mod common;
use reeve_control::dispatch::{
    audit_calls, Behavior, Connector, DispatchReport, Held, MockConnector, Outcome, Outgoing,
    SendFailure,
};
use reeve_control::global_pause::{
    check_call_start, pause, pause_state, resume, start_call, status_line, PasskeyRecord,
    PauseBlock, PauseError, PauseState,
};
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{
    IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox, OutboxItem, StageRequest,
    UNDO_WINDOW_SECS,
};
use reeve_control::role::Role;
use reeve_control::send_record::{recover, send_trail, SendState};
use reeve_receipts::{verify, Entry, Ledger, PiiScanner, Store, StoreError};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::validator::Facts;
use reeve_verify::{Gate, Lang};
use std::cell::Cell;
use std::rc::Rc;

const RUN: &str = "run-1";
const TEXT: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000001";
const SUITE: &str = "suite-v1";
/// A fixed fake "now".
const NOW: u64 = 1_795_000_000;
const DUE: u64 = NOW + UNDO_WINDOW_SECS;
const PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-fake-1",
};

/// An in-memory store whose reads and writes can be switched off from outside.
#[derive(Default)]
struct FlagStore {
    stored: Vec<Entry>,
    fail_write: Rc<Cell<bool>>,
    fail_read: Rc<Cell<bool>>,
    /// When set, `entries` leaves out the entry at that index (a tampered store).
    hide: Rc<Cell<Option<usize>>>,
}

impl Store for FlagStore {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        if self.fail_read.get() {
            return Err(StoreError::Io("read refused (test)".into()));
        }
        let mut all = self.stored.clone();
        if let Some(i) = self.hide.get() {
            all.remove(i);
        }
        Ok(all)
    }
    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        if self.fail_write.get() {
            return Err(StoreError::Io("write refused (test)".into()));
        }
        self.stored.push(entry.clone());
        Ok(())
    }
}

type TestLedger = Ledger<FlagStore>;

struct Flags {
    read: Rc<Cell<bool>>,
    write: Rc<Cell<bool>>,
    hide: Rc<Cell<Option<usize>>>,
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn checked_ledger() -> (TestLedger, Flags) {
    let store = FlagStore::default();
    let flags = Flags {
        read: store.fail_read.clone(),
        write: store.fail_write.clone(),
        hide: store.hide.clone(),
    };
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
    (l, flags)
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

fn stage(ob: &mut Outbox, l: &mut TestLedger, workflow: &str, alias: &str) -> IdempotencyKey {
    let req = StageRequest {
        run_id: RUN,
        parts: parts(workflow, alias),
        text: TEXT,
        supplied_key: None,
        origin: Origin::Auto(Level::Do),
    };
    ob.stage(l, &scanner(), Some(NOW), &req)
        .expect("stages")
        .key()
        .clone()
}

fn sweep(ob: &mut Outbox, l: &mut TestLedger, at: u64, c: &mut impl Connector) -> DispatchReport {
    common::sweep_in_covering_scope(ob, l, &scanner(), Some(at), SUITE, c).expect("sweep runs")
}

fn do_pause(l: &mut TestLedger, role: Role) -> Result<(), PauseError> {
    pause(l, &scanner(), Some(NOW + 100), role)
}

fn do_resume(l: &mut TestLedger, role: Role) -> Result<(), PauseError> {
    resume(l, &scanner(), Some(NOW + 200), role, Some(PASSKEY))
}

fn status(ob: &Outbox, key: &IdempotencyKey) -> ItemStatus {
    ob.get(key).expect("item is there").status
}

fn items(ob: &Outbox) -> Vec<OutboxItem> {
    ob.items().to_vec()
}

fn entry_count(l: &TestLedger) -> usize {
    l.store().stored.len()
}

fn is_paused(l: &TestLedger) -> bool {
    matches!(pause_state(l), PauseState::Paused { .. })
}

// ---- pause stops new calls, across workflows ----

#[test]
fn a_running_ledger_lets_calls_start() {
    let (l, _) = checked_ledger();
    assert_eq!(pause_state(&l), PauseState::Running);
    assert_eq!(check_call_start(&l), Ok(()));
    assert_eq!(start_call(&l, || 7), Ok(7));
}

#[test]
fn pause_stops_new_calls_in_every_workflow() {
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let rent = stage(&mut ob, &mut l, "rent-reminders", "t-01");
    let invoice = stage(&mut ob, &mut l, "invoice-nudges", "t-02");
    let expected = items(&ob);

    do_pause(&mut l, Role::Owner).expect("owner pauses");
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, DUE, &mut c);
    assert!(r.dispatched.is_empty());
    for key in [&rent, &invoice] {
        assert!(r
            .held
            .iter()
            .any(|(k, why)| k == key && matches!(why, Held::Paused)));
    }
    assert!(c.calls().is_empty(), "0 calls while paused");
    assert_eq!(status(&ob, &rent), ItemStatus::Staged);
    assert_eq!(status(&ob, &invoice), ItemStatus::Staged);

    // Any other call that costs money or reaches a person goes through the same gate.
    let mut ran = 0;
    let blocked = start_call(&l, || ran += 1);
    assert_eq!(blocked, Err(PauseBlock::Paused));
    assert_eq!(ran, 0, "the call was never started");

    let held: Vec<_> = r.held.iter().map(|(k, _)| k.clone()).collect();
    assert!(audit_calls(&expected, &held, c.calls()).is_empty());
}

#[test]
fn the_pause_is_still_there_after_a_restart_of_the_program() {
    let (mut l, _) = checked_ledger();
    do_pause(&mut l, Role::Manager).expect("manager pauses");
    // The old process is gone; a new one opens the same stored entries.
    let kept = l.store().stored.clone();
    let store = FlagStore {
        stored: kept,
        ..FlagStore::default()
    };
    let l2 = Ledger::open(store).expect("reopens");
    assert!(matches!(pause_state(&l2), PauseState::Paused { .. }));
    assert_eq!(check_call_start(&l2), Err(PauseBlock::Paused));
}

// ---- roles ----

#[test]
fn staff_and_viewers_cannot_pause_and_get_a_plain_refusal() {
    for role in [Role::Staff, Role::Viewer] {
        let (mut l, _) = checked_ledger();
        let before = entry_count(&l);
        let err = do_pause(&mut l, role).expect_err("refused");
        assert!(matches!(err, PauseError::WrongRole));
        assert!(err
            .owner_message(Lang::English)
            .contains("owner or a manager"));
        assert!(err
            .owner_message(Lang::Indonesian)
            .contains("pemilik atau manajer"));
        assert_eq!(entry_count(&l), before, "nothing was written");
        assert_eq!(pause_state(&l), PauseState::Running);
    }
}

#[test]
fn staff_and_viewers_cannot_restart() {
    for role in [Role::Staff, Role::Viewer] {
        let (mut l, _) = checked_ledger();
        do_pause(&mut l, Role::Owner).unwrap();
        let before = entry_count(&l);
        let err = do_resume(&mut l, role).expect_err("refused");
        assert!(matches!(err, PauseError::WrongRole));
        assert_eq!(entry_count(&l), before);
        assert!(is_paused(&l), "still paused");
    }
}

#[test]
fn owner_and_manager_can_pause_and_restart() {
    for role in [Role::Owner, Role::Manager] {
        let (mut l, _) = checked_ledger();
        do_pause(&mut l, role).expect("pauses");
        assert!(is_paused(&l));
        do_resume(&mut l, role).expect("restarts");
        assert_eq!(pause_state(&l), PauseState::Running);
    }
    // The person who pauses and the person who restarts may differ.
    let (mut l, _) = checked_ledger();
    do_pause(&mut l, Role::Manager).unwrap();
    do_resume(&mut l, Role::Owner).unwrap();
    assert_eq!(pause_state(&l), PauseState::Running);
}

// ---- restart needs a passkey-approved record ----

#[test]
fn restart_without_a_good_passkey_record_stays_paused() {
    let (mut l, _) = checked_ledger();
    do_pause(&mut l, Role::Owner).unwrap();
    let before = entry_count(&l);
    let bad = [
        None,
        Some(PasskeyRecord { credential_id: "" }),
        Some(PasskeyRecord {
            credential_id: "has space",
        }),
        Some(PasskeyRecord {
            credential_id: "ani@example.test",
        }),
    ];
    for p in bad {
        let err = resume(&mut l, &scanner(), Some(NOW + 200), Role::Owner, p).expect_err("refused");
        assert!(matches!(err, PauseError::NoPasskey));
        assert!(err.owner_message(Lang::English).contains("passkey"));
        assert!(err.owner_message(Lang::Indonesian).contains("passkey"));
    }
    let long = "a".repeat(129);
    let p = Some(PasskeyRecord {
        credential_id: &long,
    });
    assert!(matches!(
        resume(&mut l, &scanner(), Some(NOW + 200), Role::Owner, p),
        Err(PauseError::NoPasskey)
    ));
    assert_eq!(entry_count(&l), before, "nothing was written");
    assert!(is_paused(&l));
}

#[test]
fn an_old_approval_cannot_lift_a_newer_pause() {
    let (mut l, _) = checked_ledger();
    do_pause(&mut l, Role::Owner).unwrap();
    do_resume(&mut l, Role::Owner).unwrap();
    do_pause(&mut l, Role::Manager).unwrap();
    assert!(is_paused(&l), "the second pause needs its own approval");
    do_resume(&mut l, Role::Manager).unwrap();
    assert_eq!(pause_state(&l), PauseState::Running);
}

#[test]
fn pausing_twice_and_restarting_when_running_are_refused_and_write_nothing() {
    let (mut l, _) = checked_ledger();
    assert!(matches!(
        do_resume(&mut l, Role::Owner),
        Err(PauseError::NotPaused)
    ));
    do_pause(&mut l, Role::Owner).unwrap();
    let before = entry_count(&l);
    assert!(matches!(
        do_pause(&mut l, Role::Owner),
        Err(PauseError::AlreadyPaused)
    ));
    assert_eq!(entry_count(&l), before);
}

#[test]
fn no_clock_means_nothing_changes() {
    let (mut l, _) = checked_ledger();
    let before = entry_count(&l);
    assert!(matches!(
        pause(&mut l, &scanner(), None, Role::Owner),
        Err(PauseError::ClockUnavailable)
    ));
    assert_eq!(entry_count(&l), before);
}

// ---- fail closed ----

#[test]
fn an_unreadable_state_blocks_every_call() {
    let (mut l, flags) = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "rent-reminders", "t-01");
    flags.read.set(true);
    assert_eq!(pause_state(&l), PauseState::Unreadable);
    assert_eq!(check_call_start(&l), Err(PauseBlock::Unreadable));
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, DUE, &mut c);
    assert_eq!(r.held.len(), 1);
    assert_eq!(r.held[0].0, key);
    assert!(matches!(r.held[0].1, Held::PauseUnreadable));
    assert!(c.calls().is_empty());
    assert_eq!(status(&ob, &key), ItemStatus::Staged);
    // Pause and restart refuse too, with a plain message, and write nothing.
    flags.write.set(false);
    let err = do_pause(&mut l, Role::Owner).expect_err("refused");
    assert!(matches!(err, PauseError::StateUnreadable));
    assert!(err
        .owner_message(Lang::Indonesian)
        .contains("tetap berhenti"));
    assert!(matches!(
        do_resume(&mut l, Role::Owner),
        Err(PauseError::StateUnreadable)
    ));
    // Once the store reads again, the call goes out once.
    flags.read.set(false);
    let r = sweep(&mut ob, &mut l, DUE + 60, &mut c);
    assert_eq!(r.dispatched.len(), 1);
    assert_eq!(c.calls_for(key.as_str()), 1);
}

#[test]
fn a_broken_chain_reads_as_unreadable() {
    let (mut l, flags) = checked_ledger();
    do_pause(&mut l, Role::Owner).unwrap();
    assert!(is_paused(&l));
    // Someone removes an entry from the middle of the stored chain (here: the one before the
    // pause). The chain no longer verifies, so the gate says no, and so does the restart.
    let middle = l.store().stored.len() - 2;
    flags.hide.set(Some(middle));
    assert!(verify(&l.store().entries().unwrap()).is_err());
    assert_eq!(pause_state(&l), PauseState::Unreadable);
    assert_eq!(check_call_start(&l), Err(PauseBlock::Unreadable));
    assert!(matches!(
        do_resume(&mut l, Role::Owner),
        Err(PauseError::StateUnreadable)
    ));
}

#[test]
fn a_ledger_that_cannot_be_written_cannot_pause_and_cannot_send() {
    let (mut l, flags) = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "rent-reminders", "t-01");
    // The owner approves the workflow while the store still works.
    let _ = common::covering_book(&ob, &mut l, &scanner(), Some(DUE), "mock");
    flags.write.set(true);
    let err = do_pause(&mut l, Role::Owner).expect_err("not written");
    assert!(matches!(err, PauseError::Receipt(_)));
    assert!(err
        .owner_message(Lang::English)
        .contains("Nothing goes out"));
    // The pause did not land, but the send cannot be recorded first either, so it does not go.
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, DUE, &mut c);
    assert!(r.dispatched.is_empty());
    assert!(c.calls().is_empty(), "write-ahead failed, 0 calls");
    assert_eq!(status(&ob, &key), ItemStatus::Staged);
}

/// A connector that makes the store unreadable right after its first send, like a disk that
/// fails in the middle of a sweep.
struct FailsReadAfterFirst {
    flag: Rc<Cell<bool>>,
    keys: Vec<String>,
}
impl Connector for FailsReadAfterFirst {
    fn channel(&self) -> &str {
        "mock"
    }
    fn send(&mut self, msg: &Outgoing<'_>) -> Result<(), SendFailure> {
        self.keys.push(msg.idempotency_key.to_string());
        self.flag.set(true);
        Ok(())
    }
}

#[test]
fn a_state_that_becomes_unreadable_mid_sweep_stops_the_items_after_it() {
    let (mut l, flags) = checked_ledger();
    let mut ob = Outbox::new();
    stage(&mut ob, &mut l, "rent-reminders", "t-01");
    stage(&mut ob, &mut l, "invoice-nudges", "t-02");
    stage(&mut ob, &mut l, "invoice-nudges", "t-03");
    let mut c = FailsReadAfterFirst {
        flag: flags.read.clone(),
        keys: Vec::new(),
    };
    let r = common::sweep_in_covering_scope(&mut ob, &mut l, &scanner(), Some(DUE), SUITE, &mut c)
        .expect("sweep runs");
    assert_eq!(c.keys.len(), 1, "only the first call started");
    assert_eq!(
        r.held
            .iter()
            .filter(|(_, why)| matches!(why, Held::PauseUnreadable))
            .count(),
        2
    );
}

// ---- resume restores, and nothing goes twice ----

#[test]
fn restart_restores_sending_and_each_held_item_goes_out_exactly_once() {
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let rent = stage(&mut ob, &mut l, "rent-reminders", "t-01");
    let invoice = stage(&mut ob, &mut l, "invoice-nudges", "t-02");
    let expected = items(&ob);
    let mut c = MockConnector::new();

    do_pause(&mut l, Role::Owner).unwrap();
    for i in 0..3 {
        let r = sweep(&mut ob, &mut l, DUE + i * 600, &mut c);
        assert!(r.dispatched.is_empty());
    }
    assert!(c.calls().is_empty());

    do_resume(&mut l, Role::Manager).unwrap();
    assert_eq!(check_call_start(&l), Ok(()));
    let r = sweep(&mut ob, &mut l, DUE + 3_000, &mut c);
    assert_eq!(r.dispatched.len(), 2);
    // Later sweeps send nothing more.
    for i in 0..3 {
        let again = sweep(&mut ob, &mut l, DUE + 4_000 + i * 600, &mut c);
        assert!(again.dispatched.is_empty());
    }
    assert_eq!(c.calls_for(rent.as_str()), 1);
    assert_eq!(c.calls_for(invoice.as_str()), 1);
    assert!(audit_calls(&expected, &[], c.calls()).is_empty());
    assert_eq!(status(&ob, &rent), ItemStatus::Sent);
}

#[test]
fn a_send_that_was_already_unsure_is_not_sent_again_across_the_pause() {
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let unsure = stage(&mut ob, &mut l, "rent-reminders", "t-01");
    let waiting = stage(&mut ob, &mut l, "invoice-nudges", "t-02");
    // The first call started and got no answer; the second item waits behind it.
    let mut c = MockConnector::new().then(Behavior::Unknown);
    let first =
        common::sweep_in_covering_scope(&mut ob, &mut l, &scanner(), Some(DUE), SUITE, &mut c)
            .unwrap();
    assert_eq!(first.dispatched[0].outcome, Outcome::Unknown);
    let calls_before = c.calls().len();

    do_pause(&mut l, Role::Owner).unwrap();
    let r = sweep(&mut ob, &mut l, DUE + 60, &mut c);
    assert!(r.dispatched.is_empty());
    do_resume(&mut l, Role::Owner).unwrap();
    for i in 0..3 {
        sweep(&mut ob, &mut l, DUE + 120 + i * 600, &mut c);
    }
    assert_eq!(
        c.calls_for(unsure.as_str()),
        1,
        "the unsure send is never repeated"
    );
    assert_eq!(c.calls_for(waiting.as_str()), 1);
    assert!(c.calls().len() >= calls_before);
    assert_eq!(status(&ob, &unsure), ItemStatus::Unknown);
}

#[test]
fn in_flight_sends_settle_during_a_pause_without_any_new_call() {
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "rent-reminders", "t-01");
    // The send started and got no answer (the crash case itself is covered in send_record).
    let mut c = MockConnector::new().then(Behavior::Unknown);
    sweep(&mut ob, &mut l, DUE, &mut c);
    assert_eq!(send_trail(&l, &key).unwrap().state, SendState::Unknown);

    do_pause(&mut l, Role::Owner).unwrap();
    let rec = recover(items(&ob), &mut l, &scanner(), Some(DUE + 60)).expect("recovers");
    assert!(rec.already_unknown.contains(&key));
    let mut ob = rec.outbox;
    let mut c2 = MockConnector::new();
    let r = sweep(&mut ob, &mut l, DUE + 120, &mut c2);
    assert!(r.dispatched.is_empty());
    assert!(c2.calls().is_empty(), "0 new calls while paused");
    assert!(is_paused(&l));
}

// ---- status words ----

#[test]
fn status_lines_are_plain_in_both_languages() {
    let (mut l, _) = checked_ledger();
    let running = pause_state(&l);
    assert_eq!(status_line(&running, Lang::English), "Reeve is running.");
    assert_eq!(
        status_line(&running, Lang::Indonesian),
        "Reeve sedang berjalan."
    );
    do_pause(&mut l, Role::Owner).unwrap();
    let paused = pause_state(&l);
    assert!(status_line(&paused, Lang::English).contains("paused"));
    assert!(status_line(&paused, Lang::Indonesian).contains("dijeda"));
    for state in [&running, &paused, &PauseState::Unreadable] {
        for lang in [Lang::English, Lang::Indonesian] {
            let line = status_line(state, lang);
            assert!(!line.contains("hash") && !line.contains('—'));
        }
    }
}
