//! T-WF-852: missed windows after downtime and a stop after 3 failed checks in a row.
//!
//! Every value is invented. Times are Unix seconds built by the test (fake clock).

mod common;

use common::CoveredTick;
use reeve_connectors::{approved_tools, pin_tools};
use reeve_control::health::{stopped_template, Health, MAX_FAILURES, MISSED_REASON};
use reeve_control::p2_defs::{check, OnSilence, P2Template};
use reeve_control::run_start::{Skip, StartError, WorkflowRecord, WorkflowState};
use reeve_control::schedule::{MemoryLease, Registry, Scheduler, SlotOutcome};
use reeve_receipts::{Body, Ledger, LifecycleEvent, MemoryStore, PiiScanner};
use reeve_verify::plant::{sample_fixture, sample_recipe};
use reeve_verify::{
    audit_version, Attachments, Bundle, CheckSet, Draft, Frozen, SimulationSummary, TestEntry,
    TestSummary,
};
use reeve_workflow::copy::contains_jargon;
use reeve_workflow::triggers::Trigger;
use serde_json::json;
use std::sync::Arc;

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

fn registry(ids: &[(&str, u8, &str)]) -> Registry {
    let (text, hash) = frozen_text();
    let l = audited_ledger();
    let mut r = Registry::new();
    for (id, due_day, subject) in ids {
        r.register(&l, id, &hash, &text, SUITE, *due_day, None, subject)
            .unwrap();
    }
    r
}

fn bills() -> Registry {
    // Due on the 28th, reminder on the 25th.
    registry(&[("bill-reminders", 28, "bill reminders")])
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).unwrap()
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn events(l: &Ledger<MemoryStore>) -> Vec<(LifecycleEvent, Option<String>)> {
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

fn started(l: &Ledger<MemoryStore>) -> usize {
    events(l)
        .iter()
        .filter(|(e, _)| *e == LifecycleEvent::ScheduleStarted)
        .count()
}

fn recommended(t: &P2Template) -> &str {
    &t.choices.iter().find(|c| c.recommended).unwrap().label
}

fn plain(t: &P2Template) -> bool {
    let all = format!(
        "{} {} {} {} {} {}",
        t.question, t.reason, t.impact, t.risk, t.cost, t.explain_first
    );
    contains_jargon(&all).is_none()
}

// ---- missed windows ----

/// What an outage run must satisfy. Returns the rules it breaks.
fn outage_gate(started: usize, cards: &[P2Template], missed_receipts: usize) -> Vec<&'static str> {
    let mut bad = Vec::new();
    if started != 0 {
        bad.push("a backdated run started");
    }
    if cards.len() != 1 {
        bad.push("not exactly one decision message");
    }
    if cards.iter().any(|c| !check(c).is_empty() || !plain(c)) {
        bad.push("message is not valid plain P2");
    }
    if cards.first().is_some_and(|c| recommended(c) != "Skip them") {
        bad.push("stale reminders do not recommend skip");
    }
    if cards
        .first()
        .is_some_and(|c| c.on_silence != OnSilence::Skip)
    {
        bad.push("silence does not skip");
    }
    if missed_receipts == 0 {
        bad.push("the missed day left no receipt");
    }
    bad
}

fn real_outage() -> (usize, Vec<P2Template>, usize) {
    let reg = bills();
    let (mut l, s) = (ledger(), scanner());
    let mut h = Health::new();
    // Last good tick on the 24th. Back on the 28th: the 25th, 26th and 27th were offline.
    let r = h
        .recover(
            &mut l,
            &s,
            &reg,
            Some(wib(2027, 1, 24, 9, 0)),
            Some(wib(2027, 1, 28, 8, 30)),
        )
        .unwrap();
    let missed = events(&l)
        .iter()
        .filter(|(e, why)| {
            *e == LifecycleEvent::ScheduleSkipped && why.as_deref() == Some(MISSED_REASON)
        })
        .count();
    (started(&l), r.cards, missed)
}

#[test]
fn a_three_day_outage_starts_nothing_and_asks_once_recommending_skip() {
    let (started, cards, missed) = real_outage();
    let wrong = outage_gate(started, &cards, missed);
    assert!(wrong.is_empty(), "{wrong:?}");
    assert_eq!(missed, 1);
    assert_eq!(cards[0].question, "Skip the missed bill reminders?");
}

#[test]
fn planted_outage_defects_are_caught() {
    let (_, cards, missed) = real_outage();
    // Backdates a run for the missed day.
    assert!(!outage_gate(1, &cards, missed).is_empty());
    // One message per missed window instead of one.
    let two = vec![cards[0].clone(), cards[0].clone()];
    assert!(!outage_gate(0, &two, missed).is_empty());
    // No message at all.
    assert!(!outage_gate(0, &[], missed).is_empty());
    // Recommends sending a stale reminder.
    let mut send = cards.clone();
    for c in &mut send[0].choices {
        c.recommended = !c.recommended;
    }
    assert!(!outage_gate(0, &send, missed).is_empty());
    // Silence sends or waits instead of skipping.
    let mut wait = cards.clone();
    wait[0].on_silence = OnSilence::Wait;
    assert!(!outage_gate(0, &wait, missed).is_empty());
    // No receipt for the lost day.
    assert!(!outage_gate(0, &cards, 0).is_empty());
}

#[test]
fn a_second_recovery_writes_and_asks_nothing_more() {
    let reg = bills();
    let (mut l, s) = (ledger(), scanner());
    let mut h = Health::new();
    let (last, now) = (wib(2027, 1, 24, 9, 0), wib(2027, 1, 28, 8, 30));
    let first = h.recover(&mut l, &s, &reg, Some(last), Some(now)).unwrap();
    assert_eq!((first.missed.len(), first.cards.len()), (1, 1));
    let again = h
        .recover(&mut l, &s, &reg, Some(last), Some(now + 600))
        .unwrap();
    assert!(again.missed.is_empty() && again.cards.is_empty());
    assert_eq!(events(&l).len(), 1);
    assert_eq!(h.open_cards(), vec!["catchup:bill-reminders"]);
}

#[test]
fn a_long_outage_is_still_one_message_for_all_missed_months() {
    // Due on the 15th, reminder on the 12th. Offline from January 1 to March 5.
    let reg = registry(&[("rent", 15, "rent reminders")]);
    let (mut l, s) = (ledger(), scanner());
    let mut h = Health::new();
    let r = h
        .recover(
            &mut l,
            &s,
            &reg,
            Some(wib(2027, 1, 1, 9, 0)),
            Some(wib(2027, 3, 5, 9, 0)),
        )
        .unwrap();
    let days: Vec<String> = r.missed.iter().map(|w| w.reminder.to_string()).collect();
    assert_eq!(days, vec!["2027-01-12", "2027-02-12"]);
    assert!(r.missed.iter().all(|w| w.stale));
    assert_eq!(r.cards.len(), 1);
    assert_eq!(
        r.cards[0].impact,
        "2 rent reminders were not sent while Reeve was offline."
    );
    assert_eq!(started(&l), 0);
    assert_eq!(events(&l).len(), 2);
}

#[test]
fn a_reminder_whose_due_day_is_still_ahead_recommends_one_send_but_silence_skips() {
    let reg = bills();
    let (mut l, s) = (ledger(), scanner());
    let mut h = Health::new();
    // Offline on the 25th and 26th, back on the 27th: the due day (28th) is tomorrow.
    let r = h
        .recover(
            &mut l,
            &s,
            &reg,
            Some(wib(2027, 1, 24, 9, 0)),
            Some(wib(2027, 1, 27, 9, 0)),
        )
        .unwrap();
    assert!(!r.missed[0].stale);
    let card = &r.cards[0];
    assert_eq!(card.question, "Send the missed bill reminders now?");
    assert_eq!(recommended(card), "Send once now");
    assert_eq!(card.on_silence, OnSilence::Skip);
    assert!(check(card).is_empty() && plain(card));
    assert_eq!(started(&l), 0);
}

#[test]
fn nothing_is_missed_when_the_scheduler_was_running() {
    let reg = bills();
    let cases = [
        // A normal next-day check.
        (wib(2027, 1, 24, 10, 0), wib(2027, 1, 25, 10, 0)),
        // The reminder day itself is left to the normal tick, never backdated.
        (wib(2027, 1, 24, 10, 0), wib(2027, 1, 25, 9, 0)),
        // The last tick ran after 08:00 on the reminder day, so that day was done.
        (wib(2027, 1, 25, 9, 0), wib(2027, 1, 28, 9, 0)),
        // Same day.
        (wib(2027, 1, 25, 9, 0), wib(2027, 1, 25, 9, 30)),
    ];
    for (last, now) in cases {
        let (mut l, s) = (ledger(), scanner());
        let r = Health::new()
            .recover(&mut l, &s, &reg, Some(last), Some(now))
            .unwrap();
        assert!(r.missed.is_empty() && r.cards.is_empty(), "{last} {now}");
        assert!(events(&l).is_empty());
    }
    // A last tick before 08:00 on the reminder day never reached the reminder.
    let (mut l, s) = (ledger(), scanner());
    let r = Health::new()
        .recover(
            &mut l,
            &s,
            &reg,
            Some(wib(2027, 1, 25, 7, 0)),
            Some(wib(2027, 1, 26, 9, 0)),
        )
        .unwrap();
    assert_eq!(r.missed.len(), 1);
}

#[test]
fn recovery_then_the_normal_tick_starts_only_todays_run() {
    // Reminder on the 25th. Offline until the 25th at 09:00: nothing is missed, today runs once.
    let (mut l, s) = (audited_ledger(), scanner());
    let (text, hash) = frozen_text();
    let recs = vec![record_with(&text, &hash)];
    let mut sch = Scheduler::new(Arc::new(MemoryLease::new()));
    sch.registry = bills();
    let now = wib(2027, 1, 25, 9, 0);
    let r = sch
        .health
        .recover(
            &mut l,
            &s,
            &sch.registry,
            Some(wib(2027, 1, 24, 9, 0)),
            Some(now),
        )
        .unwrap();
    assert!(r.missed.is_empty());
    let out = sch
        .tick_covered(&mut l, &s, &recs, Some(now), SUITE)
        .unwrap();
    assert!(matches!(out[0].outcome, SlotOutcome::Started { .. }));
    assert_eq!(started(&l), 1);
}

fn record_with(text: &str, hash: &str) -> WorkflowRecord {
    WorkflowRecord {
        id: "bill-reminders".into(),
        state: WorkflowState::Active,
        trigger: Trigger::Schedule {
            interval_minutes: 1440,
            minute_wib: 480,
        },
        approved_hash: hash.into(),
        stored_version: text.into(),
    }
}

#[test]
fn each_automation_gets_its_own_single_message() {
    let reg = registry(&[
        ("rent", 28, "rent reminders"),
        ("invoices", 28, "invoice reminders"),
    ]);
    let (mut l, s) = (ledger(), scanner());
    let r = Health::new()
        .recover(
            &mut l,
            &s,
            &reg,
            Some(wib(2027, 1, 24, 9, 0)),
            Some(wib(2027, 1, 28, 9, 0)),
        )
        .unwrap();
    assert_eq!(r.cards.len(), 2);
    let mut q: Vec<&str> = r.cards.iter().map(|c| c.question.as_str()).collect();
    q.sort();
    assert_eq!(
        q,
        [
            "Skip the missed invoice reminders?",
            "Skip the missed rent reminders?"
        ]
    );
}

#[test]
fn no_clock_or_no_earlier_tick_writes_nothing() {
    let reg = bills();
    let (mut l, s) = (ledger(), scanner());
    let mut h = Health::new();
    let err = h
        .recover(&mut l, &s, &reg, Some(wib(2027, 1, 24, 9, 0)), None)
        .unwrap_err();
    assert!(matches!(err, StartError::ClockUnavailable));
    let none = h
        .recover(&mut l, &s, &reg, None, Some(wib(2027, 1, 28, 9, 0)))
        .unwrap();
    assert!(none.missed.is_empty() && none.cards.is_empty());
    assert!(events(&l).is_empty());
}

// ---- three failures in a row ----

/// The count rule under test: true when this run of results stops the automation.
fn stops(rule: impl Fn(&[bool]) -> bool) -> Vec<String> {
    // true is a failed check.
    let cases: [(&[bool], bool); 7] = [
        (&[true, true], false),
        (&[true, true, true], true),
        (&[true, true, false, true, true], false),
        (&[true, false, true, false, true, true, true], true),
        (&[false, false, false], false),
        (&[true, true, true, true, true], true),
        (&[], false),
    ];
    cases
        .iter()
        .filter(|(seq, want)| rule(seq) != *want)
        .map(|(seq, _)| format!("{seq:?}"))
        .collect()
}

fn real_rule(seq: &[bool]) -> bool {
    let mut h = Health::new();
    for failed in seq {
        if *failed {
            h.failure("w", "bills");
        } else {
            h.success("w");
        }
    }
    h.is_stopped("w")
}

#[test]
fn three_failures_in_a_row_stop_and_a_success_in_between_does_not() {
    assert_eq!(MAX_FAILURES, 3);
    let wrong = stops(real_rule);
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn planted_counting_defects_are_caught() {
    // Stops after 2.
    let early = |seq: &[bool]| {
        let mut n = 0;
        for f in seq {
            n = if *f { n + 1 } else { 0 };
            if n >= 2 {
                return true;
            }
        }
        false
    };
    // Never starts the count again after a success.
    let no_reset = |seq: &[bool]| seq.iter().filter(|f| **f).count() >= 3;
    // Needs 4.
    let late = |seq: &[bool]| {
        let mut n = 0;
        for f in seq {
            n = if *f { n + 1 } else { 0 };
            if n >= 4 {
                return true;
            }
        }
        false
    };
    assert!(!stops(early).is_empty());
    assert!(!stops(no_reset).is_empty());
    assert!(!stops(late).is_empty());
}

#[test]
fn one_stop_raises_exactly_one_message_however_many_more_failures() {
    let mut h = Health::new();
    for _ in 0..5 {
        h.failure("bill-reminders", "bill reminders");
    }
    let cards = h.take_cards();
    assert_eq!(cards.len(), 1);
    let c = &cards[0];
    assert_eq!(c.question, "Try the bill reminders again?");
    assert_eq!(recommended(c), "Keep stopped");
    assert_eq!(c.on_silence, OnSilence::Wait);
    assert!(check(c).is_empty() && plain(c));
    assert!(h.take_cards().is_empty());
    assert_eq!(h.open_cards(), vec!["stopped:bill-reminders"]);
}

#[test]
fn three_failed_ticks_on_a_real_scheduler_stop_it_and_nothing_starts_after() {
    let (text, hash) = frozen_text();
    let recs = vec![record_with(&text, &hash)];
    let mut sch = Scheduler::new(Arc::new(MemoryLease::new()));
    sch.registry = bills();
    let s = scanner();
    // The receipt store is down: every check fails.
    let mut bad = audited_ledger();
    bad.store_mut().fail_writes = true;
    for hour in [9, 10, 11] {
        let r = sch.tick_covered(&mut bad, &s, &recs, Some(wib(2027, 1, 25, hour, 0)), SUITE);
        assert!(r.is_err());
        assert_eq!(sch.health.is_stopped("bill-reminders"), hour == 11);
    }
    let cards = sch.health.take_cards();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].name, "stopped_after_failures");
    assert_eq!(started(&bad), 0);

    // The store is back: the stopped automation writes one "stopped" receipt, starts nothing,
    // and a repeat tick the same day is a duplicate.
    let mut good = audited_ledger();
    for minute in [0, 5] {
        let out = sch
            .tick_covered(
                &mut good,
                &s,
                &recs,
                Some(wib(2027, 1, 25, 12, minute)),
                SUITE,
            )
            .unwrap();
        if minute == 0 {
            assert!(matches!(
                out[0].outcome,
                SlotOutcome::Skipped(Skip::Stopped)
            ));
            assert!(out[0].card.is_none());
        } else {
            assert!(matches!(out[0].outcome, SlotOutcome::Duplicate));
        }
    }
    assert_eq!(started(&good), 0);
    assert_eq!(
        events(&good)[0],
        (
            LifecycleEvent::ScheduleSkipped,
            Some("stopped_after_failures".to_string())
        )
    );
    assert!(sch.health.take_cards().is_empty());
}

#[test]
fn failures_that_are_not_in_a_row_never_stop_a_real_scheduler() {
    let (text, hash) = frozen_text();
    let recs = vec![record_with(&text, &hash)];
    let mut sch = Scheduler::new(Arc::new(MemoryLease::new()));
    sch.registry = bills();
    let s = scanner();
    let mut bad = audited_ledger();
    bad.store_mut().fail_writes = true;
    for hour in [9, 10] {
        assert!(sch
            .tick_covered(&mut bad, &s, &recs, Some(wib(2027, 1, 25, hour, 0)), SUITE)
            .is_err());
    }
    assert_eq!(sch.health.failures("bill-reminders"), 2);
    // A good check starts the run and clears the count.
    let mut good = audited_ledger();
    let out = sch
        .tick_covered(&mut good, &s, &recs, Some(wib(2027, 1, 25, 11, 0)), SUITE)
        .unwrap();
    assert!(matches!(out[0].outcome, SlotOutcome::Started { .. }));
    assert_eq!(sch.health.failures("bill-reminders"), 0);
    assert!(!sch.health.is_stopped("bill-reminders"));
    assert!(sch.health.take_cards().is_empty());
}

#[test]
fn the_owner_can_try_again_or_keep_it_stopped() {
    let (text, hash) = frozen_text();
    let recs = vec![record_with(&text, &hash)];
    let mut sch = Scheduler::new(Arc::new(MemoryLease::new()));
    sch.registry = bills();
    let s = scanner();
    for _ in 0..3 {
        sch.health.failure("bill-reminders", "bill reminders");
    }
    assert!(sch.health.is_stopped("bill-reminders"));
    // Keep stopped: still stopped, message closed.
    sch.health.answer_stopped("bill-reminders", false);
    assert!(sch.health.is_stopped("bill-reminders"));
    assert!(sch.health.open_cards().is_empty());
    let mut l = audited_ledger();
    let out = sch
        .tick_covered(&mut l, &s, &recs, Some(wib(2027, 1, 25, 9, 0)), SUITE)
        .unwrap();
    assert!(matches!(
        out[0].outcome,
        SlotOutcome::Skipped(Skip::Stopped)
    ));
    // Try again: the next due day runs.
    sch.health.answer_stopped("bill-reminders", true);
    assert!(!sch.health.is_stopped("bill-reminders"));
    let out = sch
        .tick_covered(&mut l, &s, &recs, Some(wib(2027, 2, 25, 9, 0)), SUITE)
        .unwrap();
    assert!(matches!(out[0].outcome, SlotOutcome::Started { .. }));
}

#[test]
fn the_same_rules_work_for_any_due_date_reminder() {
    for (id, subject) in [
        ("rent", "rent reminders"),
        ("invoices", "invoice reminders"),
        ("subscriptions", "subscription renewals"),
        ("posts", "post reminders"),
    ] {
        let reg = registry(&[(id, 28, subject)]);
        let (mut l, s) = (ledger(), scanner());
        let r = Health::new()
            .recover(
                &mut l,
                &s,
                &reg,
                Some(wib(2027, 1, 24, 9, 0)),
                Some(wib(2027, 1, 28, 9, 0)),
            )
            .unwrap();
        assert_eq!(r.cards.len(), 1, "{id}");
        assert!(plain(&r.cards[0]) && check(&r.cards[0]).is_empty(), "{id}");
        assert!(plain(&stopped_template(subject)), "{id}");
    }
}
