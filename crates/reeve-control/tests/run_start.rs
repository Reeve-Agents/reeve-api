//! T-WF-850, T-WF-851: which ticks start a run, and the checks before every run.
//!
//! Every value is invented. Times are Unix seconds passed in by the test (fake clock).

mod common;

use common::CoveredStart;
use reeve_connectors::{approved_tools, pin_tools};
use reeve_control::approval_hold::ApprovalHolds;
use reeve_control::approval_settlement::Settlements;
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::limits::Level;
use reeve_control::p2_defs::check;
use reeve_control::role::Role;
use reeve_control::run_start::{
    verify_audited_version, Outcome, PauseFlag, RunStarter, Skip, StartError, Tick, WorkflowRecord,
    WorkflowState,
};
use reeve_control::workflow_scope::{ApprovedScope, RunPlan, ScopeBook, ScopeLimits, Violation};
use reeve_receipts::{Body, Ledger, LifecycleEvent, MemoryStore, PiiScanner};
use reeve_verify::plant::{sample_fixture, sample_recipe};
use reeve_verify::{
    audit_version, Attachments, Bundle, CheckSet, Draft, Frozen, SimulationSummary, TestEntry,
    TestSummary,
};
use reeve_workflow::copy::contains_jargon;
use reeve_workflow::triggers::Trigger;
use serde_json::json;

const T: u64 = 1_800_000_000;
const SUITE: &str = "suite-v1";

fn frozen_version(code: &str) -> Frozen {
    let bundle = Bundle {
        recipe: serde_json::to_value(sample_recipe()).unwrap(),
        code: code.into(),
        tests: vec![TestEntry {
            id: "t-a".into(),
            rule: "Remind from 3 days late".into(),
            input: json!({"days_late": 4, "paid": false}),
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

fn frozen_text(code: &str) -> (String, String) {
    let f = frozen_version(code);
    (f.to_json(), f.hash().to_string())
}

fn audit(l: &mut Ledger<MemoryStore>, frozen: &Frozen, suite_version: &str) {
    let suite = CheckSet::recorded(
        &sample_recipe(),
        vec![("the reminder run".into(), sample_fixture())],
    );
    audit_version(
        l,
        &scanner(),
        frozen,
        &suite,
        suite_version,
        "2027-01-01T00:01:00.000Z",
        "r1",
    )
    .unwrap();
}

fn schedule() -> Trigger {
    Trigger::Schedule {
        interval_minutes: 1440,
        minute_wib: 480,
    }
}

fn record(id: &str, state: WorkflowState, trigger: Trigger) -> WorkflowRecord {
    let (stored_version, approved_hash) = frozen_text("fn remind(items) { /* synthetic */ }");
    WorkflowRecord {
        id: id.into(),
        state,
        trigger,
        approved_hash,
        stored_version,
    }
}

fn fixtures() -> Vec<WorkflowRecord> {
    vec![
        record("rent-reminders", WorkflowState::Active, schedule()),
        record("rent-reminders-old", WorkflowState::Retired, schedule()),
        record("invoice-reminders", WorkflowState::Draft, schedule()),
        record("reply-to-message", WorkflowState::Active, Trigger::Message),
    ]
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).unwrap()
}

fn audited_ledger() -> Ledger<MemoryStore> {
    let mut l = ledger();
    let f = frozen_version("fn remind(items) { /* synthetic */ }");
    audit(&mut l, &f, SUITE);
    l
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn tick(id: &str, n: u64) -> Tick {
    Tick {
        workflow_id: id.into(),
        at: Some(T + n),
    }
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

/// The 5 fixtures of T-WF-850. Returns what is wrong, empty when the matcher is right.
fn suite(run: impl Fn(&WorkflowRecord, &str) -> bool) -> Vec<&'static str> {
    // Each case: the record, the id on the tick, and whether a run should start.
    let recs = fixtures();
    let cases: [(&WorkflowRecord, &str, bool, &'static str); 5] = [
        (&recs[0], "rent-reminders", true, "active must start"),
        (
            &recs[1],
            "rent-reminders-old",
            false,
            "retired must not start",
        ),
        (&recs[2], "invoice-reminders", false, "draft must not start"),
        (
            &recs[3],
            "reply-to-message",
            false,
            "non-schedule must not start",
        ),
        (&recs[0], "no-such-id", false, "unknown id must not start"),
    ];
    cases
        .iter()
        .filter(|(rec, id, want, _)| run(rec, id) != *want)
        .map(|(_, _, _, why)| *why)
        .collect()
}

fn real(rec: &WorkflowRecord, id: &str) -> bool {
    let mut starter = RunStarter::new();
    let (mut l, s) = (audited_ledger(), scanner());
    // An unknown id is a tick for an automation the scheduler has never heard of.
    let list: Vec<WorkflowRecord> = fixtures().into_iter().filter(|r| r.id == rec.id).collect();
    let list = if id == "no-such-id" { Vec::new() } else { list };
    let r = starter
        .tick_covered(&mut l, &s, &list, &tick(id, 0), "rent reminders", SUITE)
        .unwrap();
    matches!(r.outcome, Outcome::Started { .. })
}

#[test]
fn five_fixtures_only_the_active_recipe_starts() {
    assert_eq!(suite(real), Vec::<&str>::new());
}

#[test]
fn the_four_others_write_one_parked_or_ignored_receipt_each() {
    let recs = fixtures();
    let mut starter = RunStarter::new();
    let (mut l, s) = (audited_ledger(), scanner());
    // Approve the scopes first, so the count below only sees lifecycle receipts.
    common::reminder_book(&mut l, &s, Some(T), &recs);
    let base = l.store().stored.len();
    let mut outcomes = Vec::new();
    for (n, id) in [
        "rent-reminders",
        "rent-reminders-old",
        "invoice-reminders",
        "reply-to-message",
        "no-such-id",
    ]
    .iter()
    .enumerate()
    {
        let r = starter
            .tick_covered(
                &mut l,
                &s,
                &recs,
                &tick(id, n as u64),
                "rent reminders",
                SUITE,
            )
            .unwrap();
        assert!(r.card.is_none());
        outcomes.push(r.outcome);
    }
    assert!(matches!(outcomes[0], Outcome::Started { .. }));
    assert_eq!(outcomes[1], Outcome::Skipped(Skip::Retired));
    assert_eq!(outcomes[2], Outcome::Skipped(Skip::Draft));
    assert_eq!(outcomes[3], Outcome::Skipped(Skip::NotSchedule));
    assert_eq!(outcomes[4], Outcome::Skipped(Skip::Unknown));
    assert!(Skip::Retired.is_parked() && Skip::Draft.is_parked());
    assert!(!Skip::NotSchedule.is_parked() && !Skip::Unknown.is_parked());
    let ev = events(&l);
    assert_eq!(ev.len(), 5);
    assert_eq!(l.store().stored.len(), base + 5);
    assert_eq!(ev[0].0, LifecycleEvent::ScheduleStarted);
    for (e, reason) in &ev[1..] {
        assert_eq!(*e, LifecycleEvent::ScheduleSkipped);
        assert!(reason.is_some());
    }
}

#[test]
fn planted_draft_and_retired_matchers_are_caught() {
    // A matcher that treats a draft as live, and one that treats a retired version as live.
    let draft_bug = |rec: &WorkflowRecord, id: &str| {
        real(rec, id) || (id == "invoice-reminders" && rec.state == WorkflowState::Draft)
    };
    let retired_bug = |rec: &WorkflowRecord, id: &str| {
        real(rec, id) || (id == "rent-reminders-old" && rec.state == WorkflowState::Retired)
    };
    assert_eq!(suite(draft_bug), vec!["draft must not start"]);
    assert_eq!(suite(retired_bug), vec!["retired must not start"]);
}

#[test]
fn an_unknown_id_is_never_written_into_the_receipt() {
    let mut starter = RunStarter::new();
    let (mut l, s) = (ledger(), scanner());
    let line = l.store().stored.len();
    assert_eq!(line, 0);
    starter
        .tick_covered(
            &mut l,
            &s,
            &fixtures(),
            &tick("Ani Contoh", 0),
            "bills",
            SUITE,
        )
        .unwrap();
    let text: String = l.store().stored[0].line().unwrap();
    assert!(!text.contains("Ani"));
}

#[test]
fn one_changed_byte_starts_nothing_and_raises_one_message() {
    let mut recs = fixtures();
    let mut text = recs[0].stored_version.clone().into_bytes();
    let i = text.iter().position(|b| *b == b'/').unwrap_or(40);
    text[i] = if text[i] == b'x' { b'y' } else { b'x' };
    recs[0].stored_version = String::from_utf8(text).unwrap();

    let mut starter = RunStarter::new();
    let (mut l, s) = (audited_ledger(), scanner());
    assert!(
        verify_audited_version(&l, &recs[0].stored_version, &recs[0].approved_hash, SUITE).is_err()
    );
    let r = starter
        .tick_covered(
            &mut l,
            &s,
            &recs,
            &tick("rent-reminders", 0),
            "rent reminders",
            SUITE,
        )
        .unwrap();
    assert_eq!(r.outcome, Outcome::Skipped(Skip::VersionChanged));
    let card = r.card.expect("one decision message");
    assert!(check(&card).is_empty());
    assert_eq!(card.question, "Resume paused automations?");
    assert!(card.question.split_whitespace().count() < 20);
    assert!((2..=4).contains(&card.choices.len()));
    assert_eq!(card.choices.iter().filter(|c| c.recommended).count(), 1);
    assert!(!card.explain_first.is_empty() && !card.impact.is_empty());
    assert!(!card.risk.is_empty() && !card.cost.is_empty());
    let ev = events(&l);
    assert_eq!(
        ev,
        vec![(
            LifecycleEvent::ScheduleSkipped,
            Some("version_changed".into())
        )]
    );
    // The same problem on the next tick: one receipt more, but no second message.
    let again = starter
        .tick_covered(
            &mut l,
            &s,
            &recs,
            &tick("rent-reminders", 60),
            "rent reminders",
            SUITE,
        )
        .unwrap();
    assert!(again.card.is_none());
    assert_eq!(events(&l).len(), 2);
}

#[test]
fn a_swapped_approved_hash_is_refused() {
    let (text, hash) = frozen_text("fn remind(items) { /* synthetic */ }");
    let (_, other) = frozen_text("fn remind(items) { /* another */ }");
    let l = audited_ledger();
    assert!(verify_audited_version(&l, &text, &hash, SUITE).is_ok());
    assert!(verify_audited_version(&l, &text, &other, SUITE).is_err());
    assert!(verify_audited_version(&l, "not a version", &hash, SUITE).is_err());
}

#[test]
fn the_pause_flag_starts_nothing_and_raises_one_message() {
    let recs = fixtures();
    let mut starter = RunStarter::new();
    starter.pause.pause();
    assert!(starter.pause.is_paused());
    let (mut l, s) = (audited_ledger(), scanner());
    let r = starter
        .tick_covered(
            &mut l,
            &s,
            &recs,
            &tick("rent-reminders", 0),
            "rent reminders",
            SUITE,
        )
        .unwrap();
    assert_eq!(r.outcome, Outcome::Skipped(Skip::Paused));
    let card = r.card.expect("one message");
    assert!(check(&card).is_empty());
    assert!(contains_jargon(&card.question).is_none());
    // More ticks while it stays paused: still no run, still one open message.
    for n in 1..5 {
        let r = starter
            .tick_covered(
                &mut l,
                &s,
                &recs,
                &tick("rent-reminders", n * 60),
                "rent reminders",
                SUITE,
            )
            .unwrap();
        assert!(r.card.is_none());
    }
    assert_eq!(starter.open_cards(), vec!["paused"]);
    assert_eq!(events(&l).len(), 5);
    assert!(events(&l)
        .iter()
        .all(|(e, _)| *e == LifecycleEvent::ScheduleSkipped));
    // The owner resumes: the next tick runs, because the version is audited and matches.
    starter.pause.resume();
    starter.close_card("paused");
    let r = starter
        .tick_covered(
            &mut l,
            &s,
            &recs,
            &tick("rent-reminders", 400),
            "rent reminders",
            SUITE,
        )
        .unwrap();
    assert!(matches!(r.outcome, Outcome::Started { .. }));
}

#[test]
fn a_paused_ledger_stops_runs_too() {
    let recs = fixtures();
    let mut starter = RunStarter::new();
    let (mut l, s) = (audited_ledger(), scanner());
    l.store_mut().fail_writes = true;
    assert!(starter
        .tick_covered(
            &mut l,
            &s,
            &recs,
            &tick("rent-reminders", 0),
            "bills",
            SUITE
        )
        .is_err());
    assert!(l.is_paused());
    l.store_mut().fail_writes = false;
    // While the ledger is paused nothing can be recorded, so nothing starts.
    assert!(starter
        .tick_covered(
            &mut l,
            &s,
            &recs,
            &tick("rent-reminders", 1),
            "bills",
            SUITE
        )
        .is_err());
    assert!(events(&l).is_empty());
}

#[test]
fn no_clock_decides_nothing_and_writes_nothing() {
    let recs = fixtures();
    let mut starter = RunStarter::new();
    let (mut l, s) = (audited_ledger(), scanner());
    let base = l.store().stored.len();
    let t = Tick {
        workflow_id: "rent-reminders".into(),
        at: None,
    };
    assert!(starter
        .tick_covered(&mut l, &s, &recs, &t, "bills", SUITE)
        .is_err());
    assert_eq!(l.store().stored.len(), base);
}

#[test]
fn planted_hash_bypass_and_missing_message_field_are_caught() {
    // The check: an altered version must be refused, and the message must have every field.
    fn gate(verify: impl Fn(&str, &str) -> bool, card_ok: bool) -> Vec<&'static str> {
        let (text, hash) = frozen_text("fn remind(items) { /* synthetic */ }");
        let altered = text.replacen("synthetic", "synthetiX", 1);
        let mut bad = Vec::new();
        if !verify(&text, &hash) {
            bad.push("the real version was refused");
        }
        if verify(&altered, &hash) {
            bad.push("an altered version was accepted");
        }
        if !card_ok {
            bad.push("the message is missing a field");
        }
        bad
    }
    let l = audited_ledger();
    let real_verify = |t: &str, h: &str| verify_audited_version(&l, t, h, SUITE).is_ok();
    let card = reeve_control::run_start::resume_template("rent reminders", Skip::Paused);
    assert!(gate(real_verify, check(&card).is_empty()).is_empty());
    // Planted: a version check that always says yes.
    assert_eq!(
        gate(|_, _| true, true),
        vec!["an altered version was accepted"]
    );
    // Planted: a message with its risk line removed.
    let mut broken = card.clone();
    broken.risk = String::new();
    assert_eq!(
        gate(real_verify, check(&broken).is_empty()),
        vec!["the message is missing a field"]
    );
    let _ = PauseFlag::default();
}

#[test]
fn the_same_steps_work_for_other_kinds_of_reminder() {
    for subject in [
        "invoice reminders",
        "subscription renewals",
        "post schedule",
    ] {
        let recs = vec![record("any-due-date", WorkflowState::Active, schedule())];
        let mut starter = RunStarter::new();
        starter.pause.pause();
        let (mut l, s) = (audited_ledger(), scanner());
        let r = starter
            .tick_covered(&mut l, &s, &recs, &tick("any-due-date", 0), subject, SUITE)
            .unwrap();
        let card = r.card.unwrap();
        assert!(check(&card).is_empty());
        assert!(card.impact.contains(subject));
    }
}

#[test]
fn run_starter_tick_refuses_unaudited_and_suite_bump_until_reaudited() {
    let frozen = frozen_version("fn remind(items) { /* synthetic */ }");
    let recs = vec![WorkflowRecord {
        id: "rent-reminders".into(),
        state: WorkflowState::Active,
        trigger: schedule(),
        approved_hash: frozen.hash().to_string(),
        stored_version: frozen.to_json(),
    }];
    let (mut l, s) = (ledger(), scanner());
    let mut starter = RunStarter::new();

    // Unaudited version is refused.
    let r = starter
        .tick_covered(
            &mut l,
            &s,
            &recs,
            &tick("rent-reminders", 0),
            "rent reminders",
            SUITE,
        )
        .unwrap();
    assert_eq!(r.outcome, Outcome::Skipped(Skip::Unaudited));

    // Audited for suite-v1 runs.
    audit(&mut l, &frozen, SUITE);
    let r = starter
        .tick_covered(
            &mut l,
            &s,
            &recs,
            &tick("rent-reminders", 60),
            "rent reminders",
            SUITE,
        )
        .unwrap();
    assert!(matches!(r.outcome, Outcome::Started { .. }));

    // Suite version bump refuses until re-audited for suite-v2.
    let r = starter
        .tick_covered(
            &mut l,
            &s,
            &recs,
            &tick("rent-reminders", 120),
            "rent reminders",
            "suite-v2",
        )
        .unwrap();
    assert_eq!(r.outcome, Outcome::Skipped(Skip::Unaudited));
    audit(&mut l, &frozen, "suite-v2");
    let r = starter
        .tick_covered(
            &mut l,
            &s,
            &recs,
            &tick("rent-reminders", 180),
            "rent reminders",
            "suite-v2",
        )
        .unwrap();
    assert!(matches!(r.outcome, Outcome::Started { .. }));

    // Broken ledger fails closed with StartError::Ledger.
    let mut broken = l.store().stored.clone();
    broken[0]
        .fields_mut()
        .insert("suite_version".into(), json!("tampered"));
    l.store_mut().stored = broken;
    assert!(matches!(
        starter.tick_covered(
            &mut l,
            &s,
            &recs,
            &tick("rent-reminders", 240),
            "rent reminders",
            "suite-v2",
        ),
        Err(StartError::Ledger)
    ));
}

#[test]
fn verify_audited_version_rejects_unaudited_or_tampered_version() {
    use reeve_control::run_start::verify_audited_version;
    use reeve_verify::plant::sample_fixture;
    use reeve_verify::{audit_version, CheckSet};

    let bundle = Bundle {
        recipe: serde_json::to_value(sample_recipe()).unwrap(),
        code: "fn remind(items) { /* synthetic */ }".into(),
        tests: vec![TestEntry {
            id: "t-a".into(),
            rule: "Remind from 3 days late".into(),
            input: json!({"days_late": 4, "paid": false}),
            expect: json!({"sent": 1}),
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
        "2027-01-01T00:00:00.000Z",
    ));
    let frozen = Frozen::freeze(&draft).unwrap();
    let stored = frozen.to_json();

    let (mut l, s) = (ledger(), scanner());
    assert!(verify_audited_version(&l, &stored, frozen.hash(), "suite-v1").is_err());

    let suite = CheckSet::recorded(
        &sample_recipe(),
        vec![("the reminder run".into(), sample_fixture())],
    );
    audit_version(
        &mut l,
        &s,
        &frozen,
        &suite,
        "suite-v1",
        "2027-01-01T00:01:00.000Z",
        "r1",
    )
    .unwrap();
    assert!(verify_audited_version(&l, &stored, frozen.hash(), "suite-v1").is_ok());
    assert!(verify_audited_version(&l, &stored, frozen.hash(), "suite-v2").is_err());
    let tampered = stored.replacen("synthetic", "synthetid", 1);
    assert!(verify_audited_version(&l, &tampered, frozen.hash(), "suite-v1").is_err());
}

fn plan_for(rec: &WorkflowRecord, messages: u32) -> RunPlan {
    RunPlan {
        workflow_id: rec.id.clone(),
        version_hash: rec.approved_hash.clone(),
        steps: vec!["outbound_message".into()],
        channels: vec!["mock".into()],
        recipients: vec!["t-01".into()],
        messages,
        amount: 0,
        level: Level::Do,
    }
}

fn approved(l: &mut Ledger<MemoryStore>, rec: &WorkflowRecord) -> ScopeBook {
    let mut book = ScopeBook::new();
    let scope = ApprovedScope::new(
        &rec.id,
        "rent reminders",
        &rec.approved_hash,
        &["outbound_message"],
        &["mock"],
        &["t-01", "t-02"],
        ScopeLimits {
            max_messages: 2,
            max_amount: 0,
            max_level: Level::Do,
        },
    );
    book.approve(
        l,
        &scanner(),
        Some(T),
        Role::Owner,
        Some(PasskeyRecord {
            credential_id: "cred-fake-1",
        }),
        scope,
    )
    .expect("the owner approves");
    book
}

#[test]
fn br_031_a_run_inside_the_approval_starts() {
    let mut l = audited_ledger();
    let s = scanner();
    let recs = fixtures();
    let mut book = approved(&mut l, &recs[0]);
    let plan = plan_for(&recs[0], 2);
    let out = RunStarter::new()
        .tick_in_scope(
            &mut l,
            &s,
            &recs,
            &tick("rent-reminders", 1),
            "rent reminders",
            SUITE,
            (&mut book, &plan),
        )
        .expect("tick runs");
    assert!(matches!(out.result.outcome, Outcome::Started { .. }));
    assert!(out.refusal.is_none());
}

#[test]
fn br_031_a_run_over_the_message_limit_does_not_start() {
    let mut l = audited_ledger();
    let s = scanner();
    let recs = fixtures();
    let mut book = approved(&mut l, &recs[0]);
    let plan = plan_for(&recs[0], 3);
    let out = RunStarter::new()
        .tick_in_scope(
            &mut l,
            &s,
            &recs,
            &tick("rent-reminders", 1),
            "rent reminders",
            SUITE,
            (&mut book, &plan),
        )
        .expect("tick runs");
    assert_eq!(out.result.outcome, Outcome::Skipped(Skip::OutsideScope));
    let refusal = out.refusal.expect("the owner gets a refusal and a card");
    assert!(refusal.card.is_some());
    assert!(refusal
        .violations
        .iter()
        .any(|v| matches!(v, Violation::RaisedLimit(_))));
    let seen = events(&l);
    assert!(!seen
        .iter()
        .any(|(e, _)| *e == LifecycleEvent::ScheduleStarted));
    assert!(seen.contains(&(
        LifecycleEvent::ScheduleSkipped,
        Some("outside_workflow".to_string())
    )));
}

#[test]
fn br_031_a_run_with_no_approved_scope_does_not_start() {
    let mut l = audited_ledger();
    let s = scanner();
    let recs = fixtures();
    let mut book = ScopeBook::new();
    let plan = plan_for(&recs[0], 1);
    let out = RunStarter::new()
        .tick_in_scope(
            &mut l,
            &s,
            &recs,
            &tick("rent-reminders", 1),
            "rent reminders",
            SUITE,
            (&mut book, &plan),
        )
        .expect("tick runs");
    assert_eq!(out.result.outcome, Outcome::Skipped(Skip::OutsideScope));
    assert!(out
        .refusal
        .expect("refused")
        .violations
        .contains(&Violation::NotApproved));
    assert!(!events(&l)
        .iter()
        .any(|(e, _)| *e == LifecycleEvent::ScheduleStarted));
}

#[test]
fn br_031_a_plan_for_another_workflow_is_judged_as_this_workflow() {
    // The plan names a workflow that is approved. The tick is for another one, which is not.
    let mut l = audited_ledger();
    let s = scanner();
    let mut recs = fixtures();
    recs.push(record("invoice-nudges", WorkflowState::Active, schedule()));
    let mut book = approved(&mut l, &recs[0]);
    let plan = plan_for(&recs[0], 1);
    let out = RunStarter::new()
        .tick_in_scope(
            &mut l,
            &s,
            &recs,
            &tick("invoice-nudges", 1),
            "invoice nudges",
            SUITE,
            (&mut book, &plan),
        )
        .expect("tick runs");
    assert_eq!(out.result.outcome, Outcome::Skipped(Skip::OutsideScope));
}

#[test]
fn br_031_the_pause_still_comes_before_the_scope_check() {
    let mut l = audited_ledger();
    let s = scanner();
    let recs = fixtures();
    let mut book = approved(&mut l, &recs[0]);
    let plan = plan_for(&recs[0], 1);
    let mut starter = RunStarter::new();
    starter.pause.pause();
    let out = starter
        .tick_in_scope(
            &mut l,
            &s,
            &recs,
            &tick("rent-reminders", 1),
            "rent reminders",
            SUITE,
            (&mut book, &plan),
        )
        .expect("tick runs");
    assert_eq!(out.result.outcome, Outcome::Skipped(Skip::Paused));
    assert!(out.refusal.is_none());
}

/// Hold the version for the owner's answer at `T`, then let the 24 hours run out.
/// Returns the ledger with the deadline decision in it.
fn expired_hold(l: Ledger<MemoryStore>, version: &str) -> Ledger<MemoryStore> {
    let svc = Settlements::open(ApprovalHolds::in_memory(), l).expect("ledger opens");
    svc.hold("reminders", version, T).expect("held");
    let expired = svc
        .expire(&scanner(), Some(T + 86_400))
        .expect("sweep runs");
    assert_eq!(expired, vec![version.to_string()]);
    svc.into_parts().expect("parts").1
}

#[test]
fn br_031_a_version_whose_24_hours_ran_out_does_not_start() {
    let l = audited_ledger();
    let s = scanner();
    let recs = fixtures();
    let mut l = {
        // The owner approves the scope first, then the version's own answer is never given.
        let mut l = l;
        let mut book = approved(&mut l, &recs[0]);
        let plan = plan_for(&recs[0], 1);
        let before = RunStarter::new()
            .tick_in_scope(
                &mut l,
                &s,
                &recs,
                &tick("rent-reminders", 1),
                "rent reminders",
                SUITE,
                (&mut book, &plan),
            )
            .expect("tick runs");
        assert!(matches!(before.result.outcome, Outcome::Started { .. }));
        l
    };
    l = expired_hold(l, &recs[0].approved_hash);
    let mut book = approved(&mut l, &recs[0]);
    let plan = plan_for(&recs[0], 1);
    let out = RunStarter::new()
        .tick_in_scope(
            &mut l,
            &s,
            &recs,
            &tick("rent-reminders", 2),
            "rent reminders",
            SUITE,
            (&mut book, &plan),
        )
        .expect("tick runs");
    assert_eq!(out.result.outcome, Outcome::Skipped(Skip::OutsideScope));
    let refusal = out.refusal.expect("the owner gets a refusal and a card");
    assert_eq!(refusal.violations, vec![Violation::Revoked]);
    assert!(refusal.card.is_some());
}
