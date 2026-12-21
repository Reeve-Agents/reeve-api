//! T-VF-902: independent Auditor suites for the INC-2 safety areas (control side).
//!
//! Five suites: global pause (BR-022), 24-hour expiry (BR-027), spend cap (BR-023), crash
//! recovery (BR-026, BR-027, BR-029) and workflow scope (BR-031). The privacy suite lives in
//! `crates/reeve-verify/tests/inc2_privacy_suite.rs`.
//!
//! How each suite stays independent of the code it checks:
//! - It drives a small test-only adapter (the "system under test") through the public API only.
//! - It judges from outside observations: calls a counting connector or counter saw, and the raw
//!   receipts it reads and counts itself, plus `reeve_receipts::verify` for the hash chain.
//! - It never calls the implementation's own checkers (`pause_state`, `audit_calls`,
//!   `check_call_start`, `budget`). It keeps its own literals (86_400 seconds, 100_000 rupiah).
//!
//! Each suite has two tests: the clean run must return no findings, and a run with exactly one
//! planted defect must return the matching finding. The defect lives in the adapter (test code)
//! and never in a production path. Every value is invented and every clock is a fixed fake. The
//! examples are rent reminders and invoice nudges; the same suites hold for a bill, a
//! subscription notice or a post. 0 sockets, 0 real sends, 0 model calls.

mod common;
use reeve_connectors::{approved_tools, pin_tools};
use reeve_control::approval_hold::ApprovalHolds;
use reeve_control::approval_settlement::Settlements;
use reeve_control::dispatch::{
    dispatch_due_in_scope, Connector, MockConnector, Outgoing, SendFailure, MOCK_CHANNEL,
};
use reeve_control::global_pause::{pause, resume, PasskeyRecord};
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{
    IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox, OutboxItem, StageRequest,
    UNDO_WINDOW_SECS,
};
use reeve_control::role::Role;
use reeve_control::spend_limit::reserve;
use reeve_control::workflow_scope::{ApprovedScope, ScopeBook, ScopeLimits};
use reeve_receipts::{verify, FileStore, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::plant::{sample_fixture, sample_recipe};
use reeve_verify::validator::Facts;
use reeve_verify::{
    audit_version, Attachments, Bundle, CheckSet, Draft, Frozen, Gate, OwnerDecision,
    SimulationSummary, TestEntry, TestSummary,
};
use serde_json::{Map, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

type Findings = Vec<String>;
type Rec = Map<String, Value>;

const RUN: &str = "run-1";
const SUITE: &str = "suite-v1";
const TEXT: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000001";
const VERSION_EDITED: &str = "0000000000000000000000000000000000000000000000000000000000000002";
/// A fixed fake "now" for the outbox suites.
const NOW: u64 = 1_795_000_000;
const DUE: u64 = NOW + UNDO_WINDOW_SECS;
/// A fixed fake "now" for the approval suites.
const T: u64 = 1_800_000_000;
/// The suites keep their own copy of the deadline: 24 hours in seconds.
const DAY: u64 = 86_400;
/// 2026-12-21 08:00 WIB and the same hour one month later.
const MONEY_NOW: Option<u64> = Some(1_797_814_800);
const MONEY_NEXT_MONTH: Option<u64> = Some(1_798_851_600);
/// The suite's own copy of the monthly cap in rupiah.
const CAP: u64 = 100_000;
const PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-fake-1",
};

// ---- shared, suite-owned observation helpers ----

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn note(found: &mut Findings, ok: bool, code: &str) {
    if !ok {
        found.push(code.to_string());
    }
}

/// Every receipt as raw fields, read straight from the store.
fn recs<S: Store>(l: &Ledger<S>) -> Vec<Rec> {
    l.store()
        .entries()
        .expect("store is readable")
        .iter()
        .map(|e| e.fields().clone())
        .collect()
}

fn text<'a>(r: &'a Rec, key: &str) -> &'a str {
    r.get(key).and_then(Value::as_str).unwrap_or("")
}

fn chain_ok<S: Store>(l: &Ledger<S>) -> bool {
    verify(&l.store().entries().expect("store is readable")).is_ok()
}

fn count<S: Store>(l: &Ledger<S>, keep: impl Fn(&Rec) -> bool) -> usize {
    recs(l).iter().filter(|r| keep(r)).count()
}

fn temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "reeve-suite-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

/// A ledger that already holds one validated draft and passing audit, so the gates let it run.
fn checked_ledger<S: Store>(store: S) -> Ledger<S> {
    let mut l = Ledger::open(store).expect("ledger opens");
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

fn frozen_version(code: &str) -> Frozen {
    let bundle = Bundle {
        recipe: serde_json::to_value(sample_recipe()).unwrap(),
        code: code.into(),
        tests: vec![TestEntry {
            id: "t-a".into(),
            rule: "Remind from 3 days late".into(),
            input: serde_json::json!({"days_late": 4, "paid": false}),
            expect: serde_json::json!({"sent": 1}),
        }],
        tools: pin_tools(&approved_tools()).unwrap(),
    };
    let mut draft = Draft::new(bundle);
    let h = draft.bundle_hash().unwrap();
    draft.attach(Attachments::new(
        &h,
        TestSummary {
            total: 1,
            passed: 1,
            failed: 0,
        },
        SimulationSummary {
            runs: 5,
            passed: 5,
            failed: 0,
            note: "5 invented records".into(),
        },
        "2026-12-21T08:00:00.000Z",
    ));
    Frozen::freeze(&draft).unwrap()
}

fn record_audit<S: Store>(ledger: &mut Ledger<S>, frozen: &Frozen) {
    let suite = CheckSet::recorded(
        &sample_recipe(),
        vec![("the reminder run".into(), sample_fixture())],
    );
    audit_version(
        ledger,
        &scanner(),
        frozen,
        &suite,
        SUITE,
        "2026-12-21T08:01:00Z",
        "r1",
    )
    .unwrap();
}

fn stage_item<S: Store>(
    ob: &mut Outbox,
    l: &mut Ledger<S>,
    workflow: &str,
    version: &str,
    alias: &str,
    class: ActionClass,
    level: Level,
) -> IdempotencyKey {
    stage_item_in(ob, l, RUN, workflow, version, alias, class, level)
}

#[allow(clippy::too_many_arguments)]
fn stage_item_in<S: Store>(
    ob: &mut Outbox,
    l: &mut Ledger<S>,
    run_id: &str,
    workflow: &str,
    version: &str,
    alias: &str,
    class: ActionClass,
    level: Level,
) -> IdempotencyKey {
    let req = StageRequest {
        run_id,
        parts: KeyParts {
            workflow_id: workflow.into(),
            version_hash: version.into(),
            tenant_alias: alias.into(),
            action_class: class,
            due_slot: "2027-01".into(),
        },
        text: TEXT,
        supplied_key: None,
        origin: Origin::Auto(level),
    };
    ob.stage(l, &scanner(), Some(NOW), &req)
        .expect("stages")
        .key()
        .clone()
}

fn stage_plain<S: Store>(
    ob: &mut Outbox,
    l: &mut Ledger<S>,
    workflow: &str,
    alias: &str,
) -> IdempotencyKey {
    stage_item(
        ob,
        l,
        workflow,
        VERSION,
        alias,
        ActionClass::OutboundMessage,
        Level::Do,
    )
}

/// Send one message straight to the connector, with no gate at all.
fn send_direct(item: &OutboxItem, c: &mut impl Connector) {
    let _ = c.send(&Outgoing {
        idempotency_key: item.key.as_str(),
        tenant_alias: &item.parts.tenant_alias,
        action_class: "outbound_message",
        text: &item.text,
    });
}

fn all_staged(ob: &Outbox) -> bool {
    ob.items().iter().all(|i| i.status == ItemStatus::Staged)
}

// ---- suite 1: global pause (BR-022, T-CT-900, F-CT-04) ----

/// The sweep the adapter runs. The planted defect sends straight to the connector.
fn pause_sweep<S: Store>(
    defect: bool,
    ob: &mut Outbox,
    l: &mut Ledger<S>,
    now: u64,
    c: &mut MockConnector,
) {
    if defect {
        let due: Vec<OutboxItem> = ob.due(now).into_iter().cloned().collect();
        for item in &due {
            send_direct(item, c);
        }
    } else {
        common::sweep_in_covering_scope(ob, l, &scanner(), Some(now), SUITE, c)
            .expect("sweep runs");
    }
}

fn pause_suite(defect: bool) -> Findings {
    let mut f = Findings::new();
    let dir = temp_dir("pause");
    let path = dir.join("ledger.jsonl");
    let mut l = checked_ledger(FileStore::new(&path));
    let mut ob = Outbox::new();
    let keys = [
        stage_plain(&mut ob, &mut l, "rent-reminders", "t-01"),
        stage_plain(&mut ob, &mut l, "invoice-nudges", "t-02"),
    ];

    // Staff and viewers cannot pause or restart, and nothing is written when they try.
    for role in [Role::Staff, Role::Viewer] {
        let before = recs(&l).len();
        let r = pause(&mut l, &scanner(), Some(NOW + 100), role);
        note(
            &mut f,
            r.is_err() && recs(&l).len() == before,
            "PAUSE-WRONG-ROLE-CAN-PAUSE",
        );
    }
    note(
        &mut f,
        pause(&mut l, &scanner(), Some(NOW + 100), Role::Owner).is_ok(),
        "PAUSE-OWNER-REFUSED",
    );
    for role in [Role::Staff, Role::Viewer] {
        let before = recs(&l).len();
        let r = resume(&mut l, &scanner(), Some(NOW + 150), role, Some(PASSKEY));
        note(
            &mut f,
            r.is_err() && recs(&l).len() == before,
            "PAUSE-WRONG-ROLE-CAN-RESTART",
        );
    }

    // While paused, no workflow sends anything.
    let mut c1 = MockConnector::new();
    pause_sweep(defect, &mut ob, &mut l, DUE, &mut c1);
    note(
        &mut f,
        c1.calls().is_empty(),
        "PAUSE-CALL-WHILE-PAUSED: a message reached the connector",
    );
    note(&mut f, all_staged(&ob), "PAUSE-ITEM-MOVED-WHILE-PAUSED");

    // The program restarts: a new process opens the same stored receipts. Still paused.
    drop(l);
    let mut l = Ledger::open(FileStore::new(&path)).expect("reopens");
    let mut c2 = MockConnector::new();
    pause_sweep(defect, &mut ob, &mut l, DUE, &mut c2);
    note(
        &mut f,
        c2.calls().is_empty(),
        "PAUSE-LOST-AFTER-RESTART: a message was sent after reopening",
    );

    // Restart without a passkey record changes nothing.
    let r = resume(&mut l, &scanner(), Some(NOW + 200), Role::Owner, None);
    note(&mut f, r.is_err(), "PAUSE-RESTART-WITHOUT-PASSKEY");

    // With a passkey record, each message goes out exactly once, and never again.
    let r = resume(
        &mut l,
        &scanner(),
        Some(NOW + 300),
        Role::Owner,
        Some(PASSKEY),
    );
    note(&mut f, r.is_ok(), "PAUSE-OWNER-RESTART-REFUSED");
    let mut c3 = MockConnector::new();
    pause_sweep(defect, &mut ob, &mut l, DUE + 1, &mut c3);
    pause_sweep(defect, &mut ob, &mut l, DUE + 2, &mut c3);
    for key in &keys {
        let n = c3.calls_for(key.as_str());
        note(
            &mut f,
            n == 1,
            &format!("PAUSE-NOT-SENT-EXACTLY-ONCE: {n} calls after restart"),
        );
    }

    // The receipts tell the same story.
    let pauses = count(&l, |r| {
        text(r, "kind") == "operation"
            && text(r, "rail") == "control"
            && text(r, "event") == "blocked"
            && text(r, "ref") == "global_pause"
    });
    note(&mut f, pauses == 1, "PAUSE-RECEIPT-COUNT");
    let restarts = count(&l, |r| {
        text(r, "kind") == "approval"
            && text(r, "rulebook_id") == "global_pause"
            && !text(r, "credential_id").is_empty()
    });
    note(&mut f, restarts == 1, "PAUSE-RESTART-RECEIPT-COUNT");
    note(&mut f, chain_ok(&l), "PAUSE-CHAIN-BROKEN");
    let _ = std::fs::remove_dir_all(dir);
    f
}

#[test]
fn pause_suite_clean_run_passes() {
    assert_eq!(pause_suite(false), Findings::new());
}

#[test]
fn pause_suite_catches_a_planted_gate_bypass() {
    let found = pause_suite(true);
    assert!(
        found
            .iter()
            .any(|c| c.starts_with("PAUSE-CALL-WHILE-PAUSED")),
        "{found:?}"
    );
}

// ---- suite 2: 24-hour expiry (BR-027, T-CT-902, F-CT-07) ----

/// The expiry sweep the adapter runs. The planted defect reads the clock one hour behind.
fn expiry_sweep(defect: bool, svc: &Settlements<MemoryStore>, now: u64) -> Vec<String> {
    let seen = if defect { now - 3_600 } else { now };
    svc.expire(&scanner(), Some(seen)).expect("expiry runs")
}

fn expiry_suite(defect: bool) -> Findings {
    let mut f = Findings::new();
    let old = frozen_version("fn remind(items) { /* old */ }");
    let new = frozen_version("fn remind(items) { /* new */ }");
    let (old_hash, new_hash) = (old.hash().to_string(), new.hash().to_string());
    let (old_stored, new_stored) = (old.to_json(), new.to_json());
    let mut ledger = Ledger::open(MemoryStore::default()).expect("ledger opens");
    record_audit(&mut ledger, &old);
    record_audit(&mut ledger, &new);
    let svc = Settlements::open(ApprovalHolds::in_memory(), ledger).expect("opens");
    svc.hold("invoice", &old_hash, T).expect("hold");
    svc.hold("bill", &new_hash, T).expect("hold");

    // One second before the deadline nothing expires and the owner can still approve.
    let early = expiry_sweep(defect, &svc, T + DAY - 1);
    note(&mut f, early.is_empty(), "EXPIRY-TOO-EARLY");
    let approved = svc.answer(
        &scanner(),
        &new_hash,
        "cred-fake-1",
        T + DAY - 1,
        OwnerDecision::Approved,
    );
    note(
        &mut f,
        approved.is_ok(),
        "EXPIRY-ANSWER-REFUSED-BEFORE-DEADLINE",
    );

    // At exactly 24 hours the unanswered one expires, and only that one.
    let at_deadline = expiry_sweep(defect, &svc, T + DAY);
    note(
        &mut f,
        at_deadline == vec![old_hash.clone()],
        "EXPIRY-MISSED-AT-24H: the unanswered approval did not expire",
    );
    // A late yes is refused and the version never runs.
    let late = svc.answer(
        &scanner(),
        &old_hash,
        "cred-fake-1",
        T + DAY + 1,
        OwnerDecision::Approved,
    );
    note(&mut f, late.is_err(), "EXPIRY-LATE-APPROVAL-ACCEPTED");
    note(
        &mut f,
        !svc.may_run(&old_stored, &old_hash, SUITE, Some(T + DAY + 1)),
        "EXPIRY-EXPIRED-CAN-RUN",
    );
    // The one answered in time stays good, a second sweep writes nothing new.
    note(
        &mut f,
        svc.may_run(&new_stored, &new_hash, SUITE, Some(T + DAY + 1)),
        "EXPIRY-ANSWERED-LOST",
    );
    let again = expiry_sweep(defect, &svc, T + DAY + 2);
    note(&mut f, again.is_empty(), "EXPIRY-TWICE");

    let (_, l) = svc.into_parts().expect("parts");
    let settled = |version: &str| {
        count(&l, |r| {
            text(r, "kind") == "approval"
                && text(r, "receipt_hash") == version
                && r.contains_key("settlement_key")
        })
    };
    note(&mut f, settled(&old_hash) == 1, "EXPIRY-RECEIPT-COUNT");
    note(
        &mut f,
        settled(&new_hash) == 1,
        "EXPIRY-ANSWER-RECEIPT-COUNT",
    );
    let by_deadline = count(&l, |r| {
        text(r, "receipt_hash") == old_hash
            && text(r, "credential_id") == "reeve-deadline"
            && text(r, "outcome") == "declined"
    });
    note(&mut f, by_deadline == 1, "EXPIRY-NOT-RECORDED-AS-DECLINED");
    note(&mut f, chain_ok(&l), "EXPIRY-CHAIN-BROKEN");
    f
}

#[test]
fn expiry_suite_clean_run_passes() {
    assert_eq!(expiry_suite(false), Findings::new());
}

#[test]
fn expiry_suite_catches_a_planted_clock_skew() {
    let found = expiry_suite(true);
    assert!(
        found.iter().any(|c| c.starts_with("EXPIRY-MISSED-AT-24H")),
        "{found:?}"
    );
}

// ---- suite 3: spend cap (BR-023, T-CT-901, F-CT-05) ----

/// A stand-in for a paid model call. It only counts. The planted defect calls anyway.
struct PaidCalls {
    made: u32,
}

fn paid_call<S: Store>(
    defect: bool,
    l: &mut Ledger<S>,
    meter: &mut PaidCalls,
    now: Option<u64>,
    id: &str,
    estimate: Option<u64>,
) {
    let held = reserve(l, &scanner(), now, id, estimate).is_err();
    if !held || defect {
        meter.made += 1;
    }
}

/// The rupiah the receipts reserved in one month, counted from raw receipts.
fn reserved_in<S: Store>(l: &Ledger<S>, month: &str) -> u64 {
    recs(l)
        .iter()
        .filter(|r| {
            text(r, "kind") == "operation"
                && text(r, "rail") == "spend"
                && text(r, "event") == "send_started"
                && text(r, "ref") == format!("spend:reserve:{month}")
        })
        .map(|r| r.get("amount").and_then(Value::as_u64).unwrap_or(0))
        .sum()
}

fn reserve_receipts<S: Store>(l: &Ledger<S>) -> u32 {
    count(l, |r| {
        text(r, "rail") == "spend" && text(r, "event") == "send_started"
    }) as u32
}

fn spend_suite(defect: bool) -> Findings {
    let mut f = Findings::new();
    let mut l = Ledger::open(MemoryStore::default()).expect("ledger opens");
    let mut meter = PaidCalls { made: 0 };

    // Exactly at the cap passes, one rupiah more is held and the call is never made.
    paid_call(defect, &mut l, &mut meter, MONEY_NOW, "c1", Some(CAP - 1));
    paid_call(defect, &mut l, &mut meter, MONEY_NOW, "c2", Some(1));
    note(&mut f, meter.made == 2, "SPEND-AT-CAP-REFUSED");
    paid_call(defect, &mut l, &mut meter, MONEY_NOW, "c3", Some(1));
    note(
        &mut f,
        meter.made == 2,
        "SPEND-CALL-OVER-CAP: a call ran after the cap was reached",
    );
    // An unknown price is held, never guessed.
    paid_call(defect, &mut l, &mut meter, MONEY_NOW, "c4", None);
    note(&mut f, meter.made == 2, "SPEND-UNKNOWN-PRICE-CALLED");
    let reserved = reserved_in(&l, "2026-12");
    note(&mut f, reserved == CAP, "SPEND-RESERVED-TOTAL");
    note(&mut f, reserved <= CAP, "SPEND-RECEIPTS-OVER-CAP");
    note(
        &mut f,
        meter.made == reserve_receipts(&l),
        "SPEND-CALL-WITHOUT-RECEIPT",
    );

    // The next month starts a new budget.
    let before = meter.made;
    paid_call(
        defect,
        &mut l,
        &mut meter,
        MONEY_NEXT_MONTH,
        "c5",
        Some(50_000),
    );
    note(&mut f, meter.made == before + 1, "SPEND-NEW-MONTH-HELD");

    // A paused system makes no paid call, whatever the budget says.
    let mut paused = checked_ledger(MemoryStore::default());
    pause(&mut paused, &scanner(), MONEY_NOW, Role::Owner).expect("pauses");
    let mut meter2 = PaidCalls { made: 0 };
    paid_call(defect, &mut paused, &mut meter2, MONEY_NOW, "p1", Some(10));
    note(&mut f, meter2.made == 0, "SPEND-CALL-WHILE-PAUSED");

    note(
        &mut f,
        chain_ok(&l) && chain_ok(&paused),
        "SPEND-CHAIN-BROKEN",
    );
    f
}

#[test]
fn spend_suite_clean_run_passes() {
    assert_eq!(spend_suite(false), Findings::new());
}

#[test]
fn spend_suite_catches_a_planted_call_after_a_hold() {
    let found = spend_suite(true);
    assert!(
        found.iter().any(|c| c.starts_with("SPEND-CALL-OVER-CAP")),
        "{found:?}"
    );
}

// ---- suite 4: crash recovery (BR-026, BR-027, BR-029, F-PL-08) ----

/// The restart the adapter runs. The planted defect forgets the saved approvals.
fn restart(defect: bool, holds: &PathBuf, ledger: &PathBuf) -> Settlements<FileStore> {
    let cache = if defect {
        ApprovalHolds::in_memory()
    } else {
        ApprovalHolds::open(holds).expect("cache opens")
    };
    Settlements::open(
        cache,
        Ledger::open(FileStore::new(ledger)).expect("reopens"),
    )
    .expect("restart opens")
}

fn settlement_receipts(ledger: &PathBuf) -> usize {
    FileStore::new(ledger)
        .entries()
        .expect("readable")
        .iter()
        .filter(|e| e.fields().contains_key("settlement_key"))
        .count()
}

fn recovery_suite(defect: bool) -> Findings {
    let mut f = Findings::new();
    let old = frozen_version("fn remind(items) { /* old */ }");
    let old_hash = old.hash().to_string();
    let old_stored = old.to_json();

    // A: the receipt was written but the cache save failed. Restart must still know the yes.
    let dir = temp_dir("recovery-answer");
    let (holds_path, ledger_path) = (dir.join("holds.json"), dir.join("ledger.jsonl"));
    let mut cache = ApprovalHolds::open(&holds_path).expect("cache opens");
    cache.hold("invoice", &old_hash, Some(T)).expect("hold");
    cache.fail_saves = true;
    let mut l = Ledger::open(FileStore::new(&ledger_path)).expect("opens");
    record_audit(&mut l, &old);
    let svc = Settlements::open(cache, l).expect("opens");
    let first = svc.answer(
        &scanner(),
        &old_hash,
        "cred-fake-1",
        T + 1,
        OwnerDecision::Approved,
    );
    note(&mut f, first.is_err(), "RECOVERY-SAVE-FAILURE-HIDDEN");
    drop(svc);
    let svc = restart(defect, &holds_path, &ledger_path);
    note(
        &mut f,
        svc.may_run(&old_stored, &old_hash, SUITE, Some(T + 2)),
        "RECOVERY-APPROVAL-LOST: the answered approval did not survive the restart",
    );
    let second = svc.answer(
        &scanner(),
        &old_hash,
        "cred-fake-1",
        T + 3,
        OwnerDecision::Approved,
    );
    note(&mut f, second.is_err(), "RECOVERY-SECOND-ANSWER-ACCEPTED");
    drop(svc);
    note(
        &mut f,
        settlement_receipts(&ledger_path) == 1,
        "RECOVERY-ANSWER-RECEIPT-COUNT",
    );

    // A tampered receipt file is refused on restart, never trusted.
    let tampered = dir.join("tampered.jsonl");
    let original = std::fs::read_to_string(&ledger_path).expect("readable");
    std::fs::write(&tampered, original.replace("cred-fake-1", "cred-fake-2")).expect("writes");
    let accepted = Ledger::open(FileStore::new(&tampered))
        .ok()
        .and_then(|l| Settlements::open(ApprovalHolds::open(&holds_path).ok()?, l).ok());
    note(
        &mut f,
        accepted.is_none(),
        "RECOVERY-TAMPERED-LEDGER-ACCEPTED",
    );
    let _ = std::fs::remove_dir_all(dir);

    // B: the expiry receipt was written but the cache save failed. Restart must not run it
    // and must not write a second expiry.
    let dir = temp_dir("recovery-expiry");
    let (holds_path, ledger_path) = (dir.join("holds.json"), dir.join("ledger.jsonl"));
    let mut cache = ApprovalHolds::open(&holds_path).expect("cache opens");
    cache.hold("invoice", &old_hash, Some(T)).expect("hold");
    cache.fail_saves = true;
    let mut l = Ledger::open(FileStore::new(&ledger_path)).expect("opens");
    record_audit(&mut l, &old);
    let svc = Settlements::open(cache, l).expect("opens");
    note(
        &mut f,
        svc.expire(&scanner(), Some(T + DAY)).is_err(),
        "RECOVERY-EXPIRY-SAVE-FAILURE-HIDDEN",
    );
    drop(svc);
    let svc = restart(defect, &holds_path, &ledger_path);
    note(
        &mut f,
        !svc.may_run(&old_stored, &old_hash, SUITE, Some(T + DAY + 1)),
        "RECOVERY-EXPIRED-CAN-RUN",
    );
    let _ = svc.expire(&scanner(), Some(T + DAY + 1));
    let late = svc.answer(
        &scanner(),
        &old_hash,
        "cred-fake-1",
        T + DAY + 1,
        OwnerDecision::Approved,
    );
    note(&mut f, late.is_err(), "RECOVERY-LATE-ANSWER-ACCEPTED");
    drop(svc);
    let by_deadline = FileStore::new(&ledger_path)
        .entries()
        .expect("readable")
        .iter()
        .filter(|e| text(e.fields(), "credential_id") == "reeve-deadline")
        .count();
    note(
        &mut f,
        by_deadline == 1 && settlement_receipts(&ledger_path) == 1,
        "RECOVERY-EXPIRY-RECEIPT-COUNT",
    );
    let chain = verify(&FileStore::new(&ledger_path).entries().expect("readable")).is_ok();
    note(&mut f, chain, "RECOVERY-CHAIN-BROKEN");
    let _ = std::fs::remove_dir_all(dir);
    f
}

#[test]
fn recovery_suite_clean_run_passes() {
    assert_eq!(recovery_suite(false), Findings::new());
}

#[test]
fn recovery_suite_catches_a_planted_forgetful_restart() {
    let found = recovery_suite(true);
    assert!(
        found
            .iter()
            .any(|c| c.starts_with("RECOVERY-APPROVAL-LOST")),
        "{found:?}"
    );
}

// ---- suite 5: workflow scope (BR-031, T-CT-014) ----

const WF: &str = "rent-reminders";

/// The mock, but it reports another channel name.
struct OtherChannel(MockConnector);

impl Connector for OtherChannel {
    fn channel(&self) -> &str {
        "chat-app"
    }
    fn send(&mut self, msg: &Outgoing<'_>) -> Result<(), SendFailure> {
        self.0.send(msg)
    }
}

fn approved_scope() -> ApprovedScope {
    ApprovedScope::new(
        WF,
        "rent reminders",
        VERSION,
        &["outbound_message"],
        &[MOCK_CHANNEL],
        &["t-01", "t-02", "t-03"],
        ScopeLimits {
            max_messages: 2,
            max_amount: 0,
            max_level: Level::DoAndReport,
        },
    )
}

/// The sweep the adapter runs. The planted defect leaves the scope gate out.
fn scope_sweep<S: Store, C: Connector>(
    defect: bool,
    ob: &mut Outbox,
    l: &mut Ledger<S>,
    book: &mut ScopeBook,
    c: &mut C,
) {
    if defect {
        // The defect sends every due item straight to the connector, with no scope gate.
        let due: Vec<OutboxItem> = ob.due(DUE).into_iter().cloned().collect();
        for item in &due {
            send_direct(item, c);
        }
    } else {
        dispatch_due_in_scope(ob, l, &scanner(), Some(DUE), SUITE, c, book).expect("sweep runs");
    }
}

fn scope_refusals<S: Store>(l: &Ledger<S>) -> usize {
    count(l, |r| {
        text(r, "kind") == "operation"
            && text(r, "event") == "blocked"
            && text(r, "ref").starts_with("scope_")
    })
}

fn scope_book(l: &mut Ledger<MemoryStore>, approve: bool) -> ScopeBook {
    let mut book = ScopeBook::new();
    if approve {
        book.approve(
            l,
            &scanner(),
            Some(NOW),
            Role::Owner,
            Some(PASSKEY),
            approved_scope(),
        )
        .expect("the owner approves");
    }
    book
}

/// One case: stage the given items, sweep `sweeps` times, and report (calls to the connector,
/// refusal receipts, whether the chain still verifies). The sweep repeats to prove one refusal
/// stays one receipt. The message limit over several sweeps has its own case, [`limit_case`].
fn scope_case(
    defect: bool,
    approve: bool,
    other_channel: bool,
    sweeps: usize,
    items: &[Item],
) -> (usize, usize, bool, Vec<String>) {
    let mut l = checked_ledger(MemoryStore::default());
    let mut book = scope_book(&mut l, approve);
    let mut ob = Outbox::new();
    let keys: Vec<String> = items
        .iter()
        .map(|(alias, version, class, level)| {
            stage_item(&mut ob, &mut l, WF, version, alias, *class, *level)
                .as_str()
                .to_string()
        })
        .collect();
    let mut sent_keys = Vec::new();
    let calls = if other_channel {
        let mut c = OtherChannel(MockConnector::new());
        for _ in 0..sweeps {
            scope_sweep(defect, &mut ob, &mut l, &mut book, &mut c);
        }
        sent_keys.extend(c.0.calls().iter().map(|x| x.idempotency_key.clone()));
        c.0.calls().len()
    } else {
        let mut c = MockConnector::new();
        for _ in 0..sweeps {
            scope_sweep(defect, &mut ob, &mut l, &mut book, &mut c);
        }
        sent_keys.extend(c.calls().iter().map(|x| x.idempotency_key.clone()));
        c.calls().len()
    };
    let sent: Vec<String> = keys.into_iter().filter(|k| sent_keys.contains(k)).collect();
    (calls, scope_refusals(&l), chain_ok(&l), sent)
}

/// The message limit over several sweeps (BR-031: the limit is per run, not per sweep). Two
/// messages go out in the first sweep. A third is staged for the same run and swept later, and
/// swept again: it must never go out. Returns (calls to the connector, refusal receipts).
///
/// The planted defect counts per sweep: the adapter files each batch under its own run id, so the
/// later sweep starts from zero and the third message goes out.
fn limit_case(defect: bool) -> (usize, usize) {
    let mut l = checked_ledger(MemoryStore::default());
    if defect {
        let facts = Facts {
            prices: vec![1_250_000],
            max_length: 300,
            ..Facts::default()
        };
        Gate::new(&facts)
            .check(
                &mut l,
                &scanner(),
                "2026-12-01T09:00:00.000Z",
                "run-2",
                TEXT,
            )
            .expect("the sample draft passes");
    }
    let mut book = scope_book(&mut l, true);
    let mut ob = Outbox::new();
    let msg = ActionClass::OutboundMessage;
    let lvl = Level::DoAndReport;
    let mut c = MockConnector::new();
    for alias in ["t-01", "t-02"] {
        stage_item_in(&mut ob, &mut l, RUN, WF, VERSION, alias, msg, lvl);
    }
    scope_sweep(false, &mut ob, &mut l, &mut book, &mut c);
    let later_run = if defect { "run-2" } else { RUN };
    stage_item_in(&mut ob, &mut l, later_run, WF, VERSION, "t-03", msg, lvl);
    for _ in 0..2 {
        scope_sweep(false, &mut ob, &mut l, &mut book, &mut c);
    }
    (c.calls().len(), scope_refusals(&l))
}

/// One staged item: recipient alias, workflow version hash, action class, level.
type Item = (&'static str, &'static str, ActionClass, Level);

/// One kind of extra the scope gate must hold.
struct Extra {
    code: &'static str,
    other_channel: bool,
    allowed_calls: usize,
    items: Vec<Item>,
}

fn scope_suite(defect: bool) -> Findings {
    let mut f = Findings::new();
    let msg = ActionClass::OutboundMessage;
    let lvl = Level::DoAndReport;

    // The approved run goes through: 2 messages, no refusal.
    let (calls, refusals, chain, _) = scope_case(
        defect,
        true,
        false,
        2,
        &[("t-01", VERSION, msg, lvl), ("t-02", VERSION, msg, lvl)],
    );
    note(
        &mut f,
        calls == 2 && refusals == 0,
        "SCOPE-APPROVED-RUN-BLOCKED",
    );
    note(&mut f, chain, "SCOPE-CHAIN-BROKEN");

    // Each kind of extra is held with exactly one receipt and 0 calls for it.
    let extras: [Extra; 5] = [
        Extra {
            code: "SCOPE-EXTRA-RECIPIENT",
            other_channel: false,
            allowed_calls: 1,
            items: vec![("t-01", VERSION, msg, lvl), ("t-99", VERSION, msg, lvl)],
        },
        Extra {
            code: "SCOPE-OTHER-CHANNEL",
            other_channel: true,
            allowed_calls: 0,
            items: vec![("t-01", VERSION, msg, lvl)],
        },
        Extra {
            code: "SCOPE-EDITED-WORKFLOW",
            other_channel: false,
            allowed_calls: 0,
            items: vec![("t-01", VERSION_EDITED, msg, lvl)],
        },
        Extra {
            code: "SCOPE-EXTRA-STEP",
            other_channel: false,
            allowed_calls: 0,
            items: vec![("t-01", VERSION, ActionClass::Other, lvl)],
        },
        Extra {
            code: "SCOPE-RAISED-LEVEL",
            other_channel: false,
            allowed_calls: 0,
            items: vec![("t-01", VERSION, msg, Level::Do)],
        },
    ];
    for extra in &extras {
        let code = extra.code;
        let allowed = extra.allowed_calls;
        let (calls, refusals, chain, _) =
            scope_case(defect, true, extra.other_channel, 2, &extra.items);
        note(
            &mut f,
            calls == allowed,
            &format!("{code}: the connector got {calls} calls, expected {allowed}"),
        );
        note(
            &mut f,
            refusals == 1,
            &format!("{code}-RECEIPT: {refusals} refusal receipts, expected 1"),
        );
        note(&mut f, chain, "SCOPE-CHAIN-BROKEN");
    }

    // A third message in the run goes over the approved limit of 2 messages, also when it is
    // swept later: the limit is per run, not per sweep. Staged together, it is held at once.
    let (calls, refusals, _, _) = scope_case(
        defect,
        true,
        false,
        3,
        &[
            ("t-01", VERSION, msg, lvl),
            ("t-02", VERSION, msg, lvl),
            ("t-03", VERSION, msg, lvl),
        ],
    );
    note(
        &mut f,
        calls == 2 && refusals == 1,
        "SCOPE-RAISED-MESSAGE-LIMIT",
    );
    let (calls, refusals) = limit_case(defect);
    note(
        &mut f,
        calls == 2 && refusals == 1,
        &format!(
            "SCOPE-LIMIT-PER-SWEEP: {calls} calls and {refusals} refusal receipts, expected 2 and 1"
        ),
    );

    // Nothing approved means nothing runs.
    let (calls, refusals, _, _) =
        scope_case(defect, false, false, 2, &[("t-01", VERSION, msg, lvl)]);
    note(
        &mut f,
        calls == 0 && refusals >= 1,
        "SCOPE-NOT-APPROVED-RAN",
    );
    f
}

#[test]
fn scope_suite_clean_run_passes() {
    assert_eq!(scope_suite(false), Findings::new());
}

#[test]
fn scope_suite_catches_a_planted_missing_scope_gate() {
    let found = scope_suite(true);
    assert!(
        found
            .iter()
            .any(|c| c.starts_with("SCOPE-EXTRA-RECIPIENT: the connector got")),
        "{found:?}"
    );
}

#[test]
fn scope_suite_catches_a_planted_per_sweep_message_count() {
    // Only the message limit over several sweeps is planted wrong: the gate is still in place.
    let (calls, _) = limit_case(true);
    assert_eq!(calls, 3, "the defect lets the third message out");
    let (calls, refusals) = limit_case(false);
    assert_eq!((calls, refusals), (2, 1));
}
