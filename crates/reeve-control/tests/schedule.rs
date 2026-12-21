//! T-PL-850, T-PL-851: Jakarta due-date schedules and one run per day.
//!
//! Every value is invented. Times are Unix seconds built by the test (fake clock). The calendar
//! helper here is written separately from the library, and the library's own WIB text is used as
//! a second check.

mod common;

use common::CoveredTick;
use reeve_api::requests::wib_timestamp;
use reeve_connectors::{approved_tools, pin_tools};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::limits::Level;
use reeve_control::role::Role;
use reeve_control::run_start::{Skip, WorkflowRecord, WorkflowState};
use reeve_control::schedule::{
    due_date, reminder_date, wib_day, Lease, MemoryLease, RegisterError, Registry, Scheduler,
    ScopeGate, SlotOutcome, DEFAULT_DAYS_BEFORE_DUE, DUPLICATE_REASON,
};
use reeve_control::workflow_scope::{ApprovedScope, ScopeBook, ScopeLimits, Violation};
use reeve_receipts::{Body, Ledger, LifecycleEvent, MemoryStore, PiiScanner};
use reeve_verify::plant::{sample_fixture, sample_recipe};
use reeve_verify::{
    audit_version, Attachments, Bundle, CheckSet, Draft, Frozen, SimulationSummary, TestEntry,
    TestSummary,
};
use reeve_workflow::triggers::Trigger;
use serde_json::json;
use std::sync::{Arc, Mutex};

const SUITE: &str = "suite-v1";

/// Unix seconds for a Jakarta wall-clock time.
fn wib(y: i64, m: i64, d: i64, h: i64, mi: i64) -> u64 {
    // Days from 1970-01-01, standard civil algorithm written out again for the test.
    let (yy, mm) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * mm + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    (days * 86_400 + h * 3600 + mi * 60 - 7 * 3600) as u64
}

fn frozen_version() -> Frozen {
    let bundle = Bundle {
        recipe: serde_json::to_value(sample_recipe()).unwrap(),
        code: "fn remind(items) { /* synthetic */ }".into(),
        tests: vec![TestEntry {
            id: "t-a".into(),
            rule: "Remind 3 days before the due day".into(),
            input: json!({"days_to_due": 3}),
            expect: json!({"sent": 1}),
        }],
        tools: pin_tools(&approved_tools()).unwrap(),
    };
    let mut draft = Draft::new(bundle);
    let hash = draft.bundle_hash().unwrap();
    draft.attach(Attachments::new(
        &hash,
        TestSummary {
            total: 1,
            passed: 1,
            failed: 0,
        },
        SimulationSummary {
            runs: 5,
            passed: 5,
            failed: 0,
            note: "5 invented records, 0 messages sent".into(),
        },
        "2027-01-01T00:00:00.000Z",
    ));
    Frozen::freeze(&draft).unwrap()
}

fn frozen_text() -> (String, String) {
    let f = frozen_version();
    (f.to_json(), f.hash().to_string())
}

fn record(id: &str) -> WorkflowRecord {
    let (stored_version, approved_hash) = frozen_text();
    WorkflowRecord {
        id: id.into(),
        state: WorkflowState::Active,
        trigger: Trigger::Schedule {
            interval_minutes: 1440,
            minute_wib: 480,
        },
        approved_hash,
        stored_version,
    }
}

fn audited_ledger() -> Ledger<MemoryStore> {
    let mut l = ledger();
    let f = frozen_version();
    let suite = CheckSet::recorded(
        &sample_recipe(),
        vec![("the reminder run".into(), sample_fixture())],
    );
    audit_version(
        &mut l,
        &scanner(),
        &f,
        &suite,
        SUITE,
        "2027-01-01T00:01:00.000Z",
        "r1",
    )
    .unwrap();
    l
}

fn registry_for(due_day: u8, days_before: Option<u8>) -> Registry {
    let (text, hash) = frozen_text();
    let l = audited_ledger();
    let mut r = Registry::new();
    r.register(
        &l,
        "bill-reminders",
        &hash,
        &text,
        SUITE,
        due_day,
        days_before,
        "bills",
    )
    .unwrap();
    r
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).unwrap()
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn lifecycle(l: &Ledger<MemoryStore>) -> Vec<(LifecycleEvent, Option<String>)> {
    l.store()
        .stored
        .iter()
        .filter_map(|e| {
            serde_json::from_value::<Body>(serde_json::Value::Object(e.fields().clone())).ok()
        })
        .filter_map(|b| match b {
            Body::Lifecycle(l) => Some((l.event, l.reason)),
            _ => None,
        })
        .collect()
}

/// (due day, days before, year, month, day, hour, minute, should fire)
type Case = (u8, u8, i64, i64, i64, i64, i64, bool);

fn cases() -> Vec<Case> {
    vec![
        // Due on Jan 31: reminder on Jan 28, not before 08:00, not the days around it.
        (31, 3, 2027, 1, 28, 8, 0, true),
        (31, 3, 2027, 1, 28, 23, 59, true),
        (31, 3, 2027, 1, 28, 7, 59, false),
        (31, 3, 2027, 1, 28, 0, 30, false),
        (31, 3, 2027, 1, 27, 12, 0, false),
        (31, 3, 2027, 1, 29, 12, 0, false),
        // Due day 31 in February moves to the last day: Feb 28 in 2027, Feb 29 in 2028.
        (31, 3, 2027, 2, 25, 8, 0, true),
        (31, 3, 2027, 2, 26, 12, 0, false),
        (31, 3, 2028, 2, 26, 8, 0, true),
        (31, 3, 2028, 2, 25, 12, 0, false),
        // Due on the 1st: the reminder reaches back into the month before.
        (1, 3, 2027, 2, 26, 9, 0, true),
        (1, 3, 2028, 2, 27, 9, 0, true),
        (1, 3, 2028, 2, 26, 9, 0, false),
        // Due on Apr 30, and a due day of 31 in a 30-day month.
        (30, 3, 2027, 4, 27, 8, 0, true),
        (31, 3, 2027, 4, 27, 8, 0, true),
        // Due on Dec 1, and Jan 1 (the reminder crosses the new year).
        (1, 3, 2027, 11, 28, 8, 0, true),
        (1, 3, 2027, 12, 29, 8, 0, true),
        // The owner's own number of days.
        (15, 5, 2027, 6, 10, 8, 0, true),
        (15, 5, 2027, 6, 12, 8, 0, false),
        (15, 0, 2027, 6, 15, 8, 0, true),
    ]
}

/// Which cases the rule gets wrong. `fires(due_day, days_before, now)` is the rule under test.
fn suite(fires: impl Fn(u8, u8, u64) -> bool) -> Vec<String> {
    cases()
        .into_iter()
        .filter(|&(dd, n, y, m, d, h, mi, want)| fires(dd, n, wib(y, m, d, h, mi)) != want)
        .map(|(dd, n, y, m, d, h, mi, _)| {
            format!("due {dd} H-{n} at {y}-{m:02}-{d:02} {h:02}:{mi:02}")
        })
        .collect()
}

fn real(due_day: u8, n: u8, now: u64) -> bool {
    let r = registry_for(due_day, Some(n));
    r.due_at(now).len() == 1
}

#[test]
fn fires_on_the_exact_day_at_or_after_eight_and_never_before() {
    let wrong = suite(real);
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn the_default_is_three_days_and_the_owner_can_change_it() {
    assert_eq!(DEFAULT_DAYS_BEFORE_DUE, 3);
    let r = registry_for(31, None);
    assert_eq!(r.get("bill-reminders").unwrap().days_before_due, 3);
    assert_eq!(r.due_at(wib(2027, 1, 28, 8, 0)).len(), 1);
    let r = registry_for(31, Some(7));
    assert_eq!(r.get("bill-reminders").unwrap().days_before_due, 7);
    assert_eq!(r.due_at(wib(2027, 1, 24, 8, 0)).len(), 1);
    assert!(r.due_at(wib(2027, 1, 28, 8, 0)).is_empty());
}

#[test]
fn the_calendar_helper_agrees_with_the_api_wib_text() {
    for (y, m, d, h, mi) in [
        (2027, 1, 28, 8, 0),
        (2028, 2, 29, 23, 59),
        (2027, 12, 31, 0, 1),
    ] {
        let at = wib(y, m, d, h, mi);
        assert_eq!(
            wib_timestamp(at as i64),
            format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:00+07:00")
        );
        let (date, secs) = wib_day(at);
        assert_eq!(date.to_string(), format!("{y:04}-{m:02}-{d:02}"));
        assert_eq!(secs as i64, h * 3600 + mi * 60);
    }
}

#[test]
fn every_month_end_is_counted_back_on_real_days() {
    // Due on the 31st in all four month lengths, plus the leap day.
    let d = |y, m| due_date(y, m, 31).to_string();
    assert_eq!(d(2027, 1), "2027-01-31");
    assert_eq!(d(2027, 2), "2027-02-28");
    assert_eq!(d(2028, 2), "2028-02-29");
    assert_eq!(d(2027, 4), "2027-04-30");
    assert_eq!(
        reminder_date(due_date(2027, 3, 1), 3).to_string(),
        "2027-02-26"
    );
    assert_eq!(
        reminder_date(due_date(2028, 3, 1), 3).to_string(),
        "2028-02-27"
    );
    assert_eq!(
        reminder_date(due_date(2028, 1, 1), 3).to_string(),
        "2027-12-29"
    );
    // 1900 was not a leap year, 2000 was.
    assert_eq!(due_date(1900, 2, 31).day, 28);
    assert_eq!(due_date(2000, 2, 31).day, 29);
}

#[test]
fn planted_off_by_one_utc_and_early_defects_are_caught() {
    let off_by_one = |dd: u8, n: u8, now: u64| {
        let (today, secs) = wib_day(now);
        let hit = |y, m| reminder_date(due_date(y, m, dd), n + 1) == today;
        let (ny, nm) = if today.month == 12 {
            (today.year + 1, 1)
        } else {
            (today.year, today.month + 1)
        };
        secs >= 8 * 3600 && (hit(today.year, today.month) || hit(ny, nm))
    };
    // The same rule, but the day is read in UTC instead of Jakarta time.
    let utc_day = |dd: u8, n: u8, now: u64| {
        let (today, secs) = wib_day(now - 7 * 3600);
        let hit = |y, m| reminder_date(due_date(y, m, dd), n) == today;
        let (ny, nm) = if today.month == 12 {
            (today.year + 1, 1)
        } else {
            (today.year, today.month + 1)
        };
        secs >= 8 * 3600 && (hit(today.year, today.month) || hit(ny, nm))
    };
    let no_quiet_hours = |dd: u8, n: u8, now: u64| {
        let (today, _) = wib_day(now);
        let hit = |y, m| reminder_date(due_date(y, m, dd), n) == today;
        let (ny, nm) = if today.month == 12 {
            (today.year + 1, 1)
        } else {
            (today.year, today.month + 1)
        };
        hit(today.year, today.month) || hit(ny, nm)
    };
    assert!(!suite(off_by_one).is_empty());
    assert!(!suite(utc_day).is_empty());
    assert!(!suite(no_quiet_hours).is_empty());
}

#[test]
fn a_schedule_is_tied_to_the_approved_and_audited_version() {
    let (text, hash) = frozen_text();
    let empty = ledger();
    let l = audited_ledger();
    let mut r = Registry::new();
    // Unaudited version and bumped suite version: not registered.
    assert_eq!(
        r.register(
            &empty,
            "bill-reminders",
            &hash,
            &text,
            SUITE,
            1,
            None,
            "bills"
        ),
        Err(RegisterError::NotAudited)
    );
    assert_eq!(
        r.register(
            &l,
            "bill-reminders",
            &hash,
            &text,
            "suite-v2",
            1,
            None,
            "bills"
        ),
        Err(RegisterError::NotAudited)
    );
    // One changed byte in the stored version: not registered.
    let tampered = text.replacen("synthetic", "synthetiC", 1);
    assert_ne!(tampered, text);
    assert_eq!(
        r.register(
            &l,
            "bill-reminders",
            &hash,
            &tampered,
            SUITE,
            1,
            None,
            "bills"
        ),
        Err(RegisterError::NotApproved)
    );
    assert_eq!(
        r.register(&l, "bill-reminders", &hash, &text, SUITE, 0, None, "bills"),
        Err(RegisterError::BadDueDay)
    );
    assert_eq!(
        r.register(&l, "bill-reminders", &hash, &text, SUITE, 32, None, "bills"),
        Err(RegisterError::BadDueDay)
    );
    assert_eq!(
        r.register(
            &l,
            "bill-reminders",
            &hash,
            &text,
            SUITE,
            1,
            Some(29),
            "bills"
        ),
        Err(RegisterError::BadDaysBefore)
    );
    assert!(r.get("bill-reminders").is_none());
    r.register(&l, "bill-reminders", &hash, &text, SUITE, 1, None, "bills")
        .unwrap();
    assert_eq!(r.get("bill-reminders").unwrap().version_hash, hash);
    r.remove("bill-reminders");
    assert!(r.get("bill-reminders").is_none());
    for e in [
        RegisterError::NotApproved,
        RegisterError::NotAudited,
        RegisterError::Ledger,
        RegisterError::BadDueDay,
        RegisterError::BadDaysBefore,
    ] {
        assert!(reeve_workflow::copy::contains_jargon(e.owner_message()).is_none());
    }
}

fn scheduler(lease: &MemoryLease) -> Scheduler {
    let mut s = Scheduler::new(Arc::new(lease.clone()));
    s.registry = registry_for(31, None);
    s
}

#[test]
fn one_start_per_day_even_when_the_tick_repeats() {
    let lease = MemoryLease::new();
    let mut sched = scheduler(&lease);
    let recs = vec![record("bill-reminders")];
    let (mut l, sc) = (audited_ledger(), scanner());
    // The owner's approval is written first; the count below starts after it.
    let _ = common::reminder_book(&mut l, &sc, Some(wib(2027, 1, 28, 8, 0)), &recs);
    let base = l.store().stored.len();
    let first = sched
        .tick_covered(&mut l, &sc, &recs, Some(wib(2027, 1, 28, 8, 0)), SUITE)
        .unwrap();
    let again = sched
        .tick_covered(&mut l, &sc, &recs, Some(wib(2027, 1, 28, 8, 1)), SUITE)
        .unwrap();
    assert!(matches!(first[0].outcome, SlotOutcome::Started { .. }));
    assert_eq!(again[0].outcome, SlotOutcome::Duplicate);
    let ev = lifecycle(&l);
    assert_eq!(ev.len(), 2);
    assert_eq!(l.store().stored.len(), base + 2);
    assert_eq!(ev[0], (LifecycleEvent::ScheduleStarted, None));
    assert_eq!(
        ev[1],
        (
            LifecycleEvent::ScheduleSkipped,
            Some(DUPLICATE_REASON.to_string())
        )
    );
    // The next day's slot is a new key.
    let next = sched
        .tick_covered(&mut l, &sc, &recs, Some(wib(2027, 2, 25, 9, 0)), SUITE)
        .unwrap();
    assert!(matches!(next[0].outcome, SlotOutcome::Started { .. }));
}

#[test]
fn nothing_starts_before_eight_or_without_a_clock() {
    let lease = MemoryLease::new();
    let mut sched = scheduler(&lease);
    let recs = vec![record("bill-reminders")];
    let (mut l, sc) = (audited_ledger(), scanner());
    assert!(sched
        .tick_covered(&mut l, &sc, &recs, Some(wib(2027, 1, 28, 7, 59)), SUITE)
        .unwrap()
        .is_empty());
    assert!(sched.tick_covered(&mut l, &sc, &recs, None, SUITE).is_err());
    assert!(lifecycle(&l).is_empty());
    // The early tick did not use up the slot.
    let r = sched
        .tick_covered(&mut l, &sc, &recs, Some(wib(2027, 1, 28, 8, 0)), SUITE)
        .unwrap();
    assert!(matches!(r[0].outcome, SlotOutcome::Started { .. }));
}

/// Runs the same slot on `n` scheduler instances at once. Returns (runs started, duplicate receipts).
fn race(lease: Arc<dyn Lease>, n: usize) -> (usize, usize) {
    let ledger = Arc::new(Mutex::new(audited_ledger()));
    let recs = Arc::new(vec![record("bill-reminders")]);
    let sc = Arc::new(scanner());
    let started = Arc::new(Mutex::new(0usize));
    let handles: Vec<_> = (0..n)
        .map(|_| {
            let (ledger, recs, sc, started, lease) = (
                ledger.clone(),
                recs.clone(),
                sc.clone(),
                started.clone(),
                lease.clone(),
            );
            std::thread::spawn(move || {
                let mut s = Scheduler::new(lease);
                s.registry = registry_for(31, None);
                let out = {
                    let mut l = ledger.lock().unwrap();
                    s.tick_covered(&mut l, &sc, &recs, Some(wib(2027, 1, 28, 8, 0)), SUITE)
                        .unwrap()
                };
                for r in out {
                    if matches!(r.outcome, SlotOutcome::Started { .. }) {
                        *started.lock().unwrap() += 1;
                    }
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let dups = lifecycle(&ledger.lock().unwrap())
        .iter()
        .filter(|(e, r)| {
            *e == LifecycleEvent::ScheduleSkipped && r.as_deref() == Some(DUPLICATE_REASON)
        })
        .count();
    let runs = *started.lock().unwrap();
    (runs, dups)
}

/// The check an auditor runs: what is wrong with a run count and a duplicate-receipt count.
fn verdict(runs: usize, dups: usize, instances: usize) -> Vec<&'static str> {
    let mut bad = Vec::new();
    if runs != 1 {
        bad.push("more or fewer than one run started");
    }
    if dups != instances - 1 {
        bad.push("a duplicate receipt is missing");
    }
    bad
}

struct NoLock;
impl Lease for NoLock {
    fn claim(&self, _: &str) -> bool {
        true
    }
    fn release(&self, _: &str) {}
}

#[test]
fn two_scheduler_instances_start_one_run_and_one_duplicate_receipt() {
    for _ in 0..20 {
        let (runs, dups) = race(Arc::new(MemoryLease::new()), 2);
        assert_eq!((runs, dups), (1, 1));
        assert!(verdict(runs, dups, 2).is_empty());
    }
    let (runs, dups) = race(Arc::new(MemoryLease::new()), 8);
    assert_eq!((runs, dups), (1, 7));
}

#[test]
fn planted_missing_lock_and_missing_receipt_are_caught() {
    let (runs, dups) = race(Arc::new(NoLock), 2);
    assert_eq!(runs, 2);
    assert!(!verdict(runs, dups, 2).is_empty());
    // One run but no receipt for the repeat.
    assert_eq!(verdict(1, 0, 2), vec!["a duplicate receipt is missing"]);
    assert_eq!(verdict(2, 1, 2), vec!["more or fewer than one run started"]);
}

#[test]
fn a_start_that_could_not_be_recorded_can_be_tried_again() {
    let lease = MemoryLease::new();
    let mut sched = scheduler(&lease);
    let recs = vec![record("bill-reminders")];
    let (mut bad, sc) = (audited_ledger(), scanner());
    bad.store_mut().fail_writes = true;
    assert!(sched
        .tick_covered(&mut bad, &sc, &recs, Some(wib(2027, 1, 28, 8, 0)), SUITE)
        .is_err());
    let mut good = audited_ledger();
    let r = sched
        .tick_covered(&mut good, &sc, &recs, Some(wib(2027, 1, 28, 8, 1)), SUITE)
        .unwrap();
    assert!(matches!(r[0].outcome, SlotOutcome::Started { .. }));
}

#[test]
fn a_new_version_does_not_run_on_the_old_schedule() {
    let lease = MemoryLease::new();
    let mut sched = scheduler(&lease);
    let mut rec = record("bill-reminders");
    rec.approved_hash = "0".repeat(64);
    let (mut l, sc) = (audited_ledger(), scanner());
    let r = sched
        .tick_covered(&mut l, &sc, &[rec], Some(wib(2027, 1, 28, 8, 0)), SUITE)
        .unwrap();
    assert_eq!(r[0].outcome, SlotOutcome::Skipped(Skip::VersionChanged));
    assert!(r[0].card.is_some());
    assert_eq!(lifecycle(&l).len(), 1);
}

#[test]
fn the_same_schedule_serves_other_reminders() {
    for (id, day) in [
        ("invoice-reminders", 15u8),
        ("subscription-reminders", 1),
        ("post-reminders", 30),
    ] {
        let (text, hash) = frozen_text();
        let mut l = audited_ledger();
        let mut sched = Scheduler::new(Arc::new(MemoryLease::new()));
        sched
            .registry
            .register(&l, id, &hash, &text, SUITE, day, None, "items")
            .unwrap();
        let recs = vec![record(id)];
        let sc = scanner();
        let now = {
            let due = due_date(2027, 4, day);
            let rem = reminder_date(due, 3);
            wib(rem.year, i64::from(rem.month), i64::from(rem.day), 9, 0)
        };
        let r = sched
            .tick_covered(&mut l, &sc, &recs, Some(now), SUITE)
            .unwrap();
        assert!(matches!(r[0].outcome, SlotOutcome::Started { .. }), "{id}");
    }
}

#[test]
fn scheduler_tick_refuses_suite_bump_until_reaudited() {
    let lease = MemoryLease::new();
    let mut sched = scheduler(&lease);
    let recs = vec![record("bill-reminders")];
    let (mut l, sc) = (audited_ledger(), scanner());
    let r = sched
        .tick_covered(&mut l, &sc, &recs, Some(wib(2027, 1, 28, 8, 0)), "suite-v2")
        .unwrap();
    assert_eq!(r[0].outcome, SlotOutcome::Skipped(Skip::Unaudited));
}

#[test]
fn br_031_a_scheduled_run_outside_its_approved_scope_sends_nothing_and_is_receipted() {
    let lease = MemoryLease::new();
    let mut sched = scheduler(&lease);
    let recs = vec![record("bill-reminders")];
    let (mut l, sc) = (audited_ledger(), scanner());
    let at = wib(2027, 1, 28, 8, 0);
    // The owner approved reminders for another person only. The run would remind tenant-1.
    let mut book = ScopeBook::new();
    let narrow = ApprovedScope::new(
        "bill-reminders",
        "bill reminders",
        &recs[0].approved_hash,
        &["send_reminder"],
        &["whatsapp"],
        &["tenant-9"],
        ScopeLimits {
            max_messages: 1,
            max_amount: 0,
            max_level: Level::DoAndReport,
        },
    );
    book.approve(
        &mut l,
        &sc,
        Some(at),
        Role::Owner,
        Some(PasskeyRecord {
            credential_id: "cred-fake-1",
        }),
        narrow,
    )
    .expect("fake owner approval is stored");
    let plan_for = |id: &str| common::one_reminder_plan(id, "");
    let mut gate = ScopeGate {
        book: &mut book,
        plan_for: &plan_for,
    };
    let first = sched
        .tick(&mut l, &sc, &recs, Some(at), SUITE, &mut gate)
        .unwrap();
    assert_eq!(first[0].outcome, SlotOutcome::Skipped(Skip::OutsideScope));
    let refusal = first[0].refusal.as_ref().expect("the owner is told why");
    assert!(refusal
        .violations
        .contains(&Violation::ExtraRecipient("tenant-1".to_string())));
    assert!(refusal.card.is_some());
    // Nothing started, and one receipt names the reason.
    let ev = lifecycle(&l);
    assert!(ev
        .iter()
        .all(|(e, _)| *e != LifecycleEvent::ScheduleStarted));
    assert_eq!(
        ev.iter()
            .filter(|(e, r)| *e == LifecycleEvent::ScheduleSkipped
                && r.as_deref() == Some("outside_workflow"))
            .count(),
        1
    );
    // The same problem raised again the same day writes no second refusal card.
    let again = sched
        .tick(
            &mut l,
            &sc,
            &recs,
            Some(at + 60),
            SUITE,
            &mut ScopeGate {
                book: &mut book,
                plan_for: &plan_for,
            },
        )
        .unwrap();
    assert!(again[0].refusal.is_none());
    assert!(lifecycle(&l)
        .iter()
        .all(|(e, _)| *e != LifecycleEvent::ScheduleStarted));
}
