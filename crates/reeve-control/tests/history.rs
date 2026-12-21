//! T-WF-853: one plain-words history line for every started, skipped, paused or failed run.
//!
//! Every value is invented. Times are Unix seconds built by the test (fake clock).

mod common;

use common::CoveredTick;
use reeve_connectors::{approved_tools, pin_tools};
use reeve_control::history::{
    describe, lines, Counts, HistoryLine, Noun, Nouns, RunKind, RunRecord,
};
use reeve_control::run_start::{WorkflowRecord, WorkflowState};
use reeve_control::schedule::{MemoryLease, Registry, Scheduler};
use reeve_receipts::{
    append_checked, Body, Ledger, LifecycleBody, LifecycleEvent, MemoryStore, PiiScanner,
};
use reeve_verify::plant::{sample_fixture, sample_recipe};
use reeve_verify::{
    audit_version, Attachments, Bundle, CheckSet, Draft, Frozen, SimulationSummary, TestEntry,
    TestSummary,
};
use reeve_workflow::copy::{contains_jargon, Locale};
use reeve_workflow::triggers::Trigger;
use serde_json::json;
use std::collections::BTreeMap;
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

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).unwrap()
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn nouns() -> Nouns {
    Nouns {
        en: Noun::new("tenant", "tenants"),
        id: Noun::new("penyewa", "penyewa"),
    }
}

fn add(l: &mut Ledger<MemoryStore>, at: &str, run: &str, event: LifecycleEvent, why: Option<&str>) {
    append_checked(
        l,
        &scanner(),
        &Body::Lifecycle(LifecycleBody {
            at: at.into(),
            run_id: run.into(),
            event,
            operation_id: None,
            reason: why.map(str::to_string),
            receipt_hash: None,
        }),
    )
    .unwrap();
}

/// Ten recorded runs: 3 sent, 3 skipped, 3 paused, 1 failed. Also returns the results of the sent runs.
fn ten_runs() -> (Ledger<MemoryStore>, BTreeMap<String, Counts>) {
    use LifecycleEvent::{ScheduleSkipped as Skipped, ScheduleStarted as Sent, ValidatorFailed};
    let mut l = ledger();
    let rows: [(&str, &str, LifecycleEvent, Option<&str>); 10] = [
        ("2026-12-21T08:00:00+07:00", "r1", Sent, None),
        ("2026-12-22T08:00:00+07:00", "r2", Sent, None),
        ("2026-12-23T08:00:00+07:00", "r3", Sent, None),
        ("2026-12-24T08:00:00+07:00", "r4", Skipped, Some("draft")),
        (
            "2026-12-25T08:00:00+07:00",
            "r5",
            Skipped,
            Some("duplicate_ignored"),
        ),
        (
            "2026-12-26T08:00:00+07:00",
            "r6",
            Skipped,
            Some("missed_window"),
        ),
        ("2026-12-27T08:00:00+07:00", "r7", Skipped, Some("paused")),
        (
            "2026-12-28T08:00:00+07:00",
            "r8",
            Skipped,
            Some("version_changed"),
        ),
        (
            "2026-12-29T08:00:00+07:00",
            "r9",
            Skipped,
            Some("stopped_after_failures"),
        ),
        (
            "2026-12-30T08:00:00+07:00",
            "r10",
            ValidatorFailed,
            Some("rule_failed"),
        ),
    ];
    for (at, run, ev, why) in rows {
        add(&mut l, at, run, ev, why);
    }
    let mut counts = BTreeMap::new();
    counts.insert(
        "r1".to_string(),
        Counts {
            reminded: 3,
            skipped: 1,
            problems: 0,
        },
    );
    counts.insert(
        "r2".to_string(),
        Counts {
            reminded: 1,
            skipped: 0,
            problems: 1,
        },
    );
    counts.insert(
        "r3".to_string(),
        Counts {
            reminded: 0,
            skipped: 2,
            problems: 2,
        },
    );
    (l, counts)
}

const BANNED: [&str; 9] = [
    "node",
    "webhook",
    "json",
    "token",
    "api",
    "deploy",
    "stack",
    "panic",
    "traceback",
];

/// The wording rules for one line. Returns the rules it breaks.
fn lint(line: &HistoryLine, hash: &str) -> Vec<String> {
    let mut bad = Vec::new();
    let low = line.text.to_lowercase();
    for w in BANNED {
        // Letters-only words. "api" must match exactly so "rapid" or "apiece" never trips it;
        // the other words also match their endings ("panicked", "tokens").
        if low.split(|c: char| !c.is_alphabetic()).any(|t| {
            if w == "api" {
                t == w
            } else {
                t.starts_with(w)
            }
        }) {
            bad.push(format!("banned word {w}"));
        }
    }
    if contains_jargon(&line.text).is_some() {
        bad.push("jargon".into());
    }
    if line.text.contains('_') {
        bad.push("raw code in the sentence".into());
    }
    if line.receipt_link != format!("/receipts/{hash}") {
        bad.push("receipt link is not the receipt's own".into());
    }
    if line.text.contains("/receipts") {
        bad.push("link inside the sentence".into());
    }
    bad
}

#[test]
fn ten_runs_each_give_one_plain_line_in_both_languages_with_their_receipt_link() {
    let (l, counts) = ten_runs();
    let hashes: Vec<String> = l
        .store()
        .stored
        .iter()
        .map(|e| e.entry_hash().unwrap().to_string())
        .collect();
    for locale in [Locale::En, Locale::Id] {
        let out = lines(&l.store().stored, &counts, &nouns(), locale);
        assert_eq!(out.len(), 10);
        for (line, hash) in out.iter().zip(&hashes) {
            let bad = lint(line, hash);
            assert!(bad.is_empty(), "{} {bad:?}", line.text);
        }
    }
}

#[test]
fn the_sentences_read_the_way_the_owner_talks() {
    let (l, counts) = ten_runs();
    let en: Vec<String> = lines(&l.store().stored, &counts, &nouns(), Locale::En)
        .into_iter()
        .map(|x| x.text)
        .collect();
    assert_eq!(
        en[0],
        "Monday 08:00: reminded 3 tenants, 1 skipped, 0 problems"
    );
    assert_eq!(
        en[1],
        "Tuesday 08:00: reminded 1 tenant, 0 skipped, 1 problem"
    );
    assert_eq!(
        en[2],
        "Wednesday 08:00: reminded 0 tenants, 2 skipped, 2 problems"
    );
    assert_eq!(
        en[3],
        "Thursday 08:00: skipped, it is not approved yet. Nothing was sent"
    );
    assert_eq!(
        en[4],
        "Friday 08:00: skipped, it had already run for this day. Nothing was sent"
    );
    assert_eq!(
        en[5],
        "Saturday 08:00: skipped, Reeve was offline on that day. Nothing was sent"
    );
    assert_eq!(
        en[6],
        "Sunday 08:00: paused, automations are paused. Nothing was sent"
    );
    assert_eq!(
        en[8],
        "Tuesday 08:00: paused, it stopped after 3 failed checks in a row. Nothing was sent"
    );
    assert_eq!(
        en[9],
        "Wednesday 08:00: did not finish, a check did not pass. Nothing more was sent"
    );
    let id: Vec<String> = lines(&l.store().stored, &counts, &nouns(), Locale::Id)
        .into_iter()
        .map(|x| x.text)
        .collect();
    assert_eq!(
        id[0],
        "Senin 08:00: mengingatkan 3 penyewa, 1 dilewati, 0 masalah"
    );
    assert_eq!(
        id[3],
        "Kamis 08:00: dilewati, belum disetujui. Tidak ada yang dikirim"
    );
    assert_eq!(
        id[6],
        "Minggu 08:00: dijeda, otomasi sedang dijeda. Tidak ada yang dikirim"
    );
}

#[test]
fn kinds_follow_the_receipt() {
    let (l, _) = ten_runs();
    let kinds: Vec<RunKind> = l
        .store()
        .stored
        .iter()
        .map(|e| RunRecord::from_entry(e).unwrap().kind)
        .collect();
    use RunKind::{Failed, Paused, Sent, Skipped};
    assert_eq!(
        kinds,
        [Sent, Sent, Sent, Skipped, Skipped, Skipped, Paused, Paused, Paused, Failed]
    );
}

#[test]
fn a_started_run_without_results_says_so_instead_of_inventing_numbers() {
    let (l, _) = ten_runs();
    let out = lines(
        &l.store().stored[..1],
        &BTreeMap::new(),
        &nouns(),
        Locale::En,
    );
    assert_eq!(
        out[0].text,
        "Monday 08:00: started, the results are not in yet"
    );
}

#[test]
fn an_unknown_reason_code_gets_a_general_sentence_never_the_raw_code() {
    let mut l = ledger();
    add(
        &mut l,
        "2026-12-21T08:00:00+07:00",
        "x",
        LifecycleEvent::ScheduleSkipped,
        Some("weird_new_code"),
    );
    let e = &l.store().stored[0];
    let hash = e.entry_hash().unwrap().to_string();
    for (locale, want) in [
        (
            Locale::En,
            "Monday 08:00: skipped, Reeve could not run it. Nothing was sent",
        ),
        (
            Locale::Id,
            "Senin 08:00: dilewati, Reeve tidak dapat menjalankannya. Tidak ada yang dikirim",
        ),
    ] {
        let out = lines(&l.store().stored, &BTreeMap::new(), &nouns(), locale);
        assert_eq!(out[0].text, want);
        assert!(lint(&out[0], &hash).is_empty());
    }
}

#[test]
fn entries_that_are_not_scheduled_runs_make_no_line() {
    let mut l = ledger();
    add(
        &mut l,
        "2026-12-21T08:00:00+07:00",
        "a",
        LifecycleEvent::ValidatorPassed,
        None,
    );
    add(
        &mut l,
        "2026-12-21T08:00:01+07:00",
        "a",
        LifecycleEvent::OutboxStaged,
        None,
    );
    add(
        &mut l,
        "2026-12-21T08:00:02+07:00",
        "a",
        LifecycleEvent::OutboxUndone,
        None,
    );
    assert!(lines(&l.store().stored, &BTreeMap::new(), &nouns(), Locale::En).is_empty());
}

#[test]
fn a_time_that_cannot_be_read_gives_a_plain_phrase() {
    let run = RunRecord {
        run_id: "r".into(),
        at: "not a time".into(),
        kind: RunKind::Skipped,
        reason: Some("draft".into()),
        counts: None,
        receipt_hash: "abc".into(),
    };
    assert_eq!(
        describe(&run, &nouns(), Locale::En).text,
        "Unknown time: skipped, it is not approved yet. Nothing was sent"
    );
}

#[test]
fn the_default_nouns_work_for_any_kind_of_reminder() {
    let run = RunRecord {
        run_id: "r".into(),
        at: "2026-12-21T08:00:00+07:00".into(),
        kind: RunKind::Sent,
        reason: None,
        counts: Some(Counts {
            reminded: 2,
            skipped: 0,
            problems: 0,
        }),
        receipt_hash: "abc".into(),
    };
    assert_eq!(
        describe(&run, &Nouns::default(), Locale::En).text,
        "Monday 08:00: reminded 2 people, 0 skipped, 0 problems"
    );
    assert_eq!(
        describe(&run, &Nouns::default(), Locale::Id).text,
        "Senin 08:00: mengingatkan 2 orang, 0 dilewati, 0 masalah"
    );
}

#[test]
fn runs_made_by_the_real_scheduler_all_show_up() {
    let frozen = frozen_version();
    let (text, hash) = (frozen.to_json(), frozen.hash().to_string());
    let (mut l, s) = (ledger(), scanner());
    let suite = CheckSet::recorded(
        &sample_recipe(),
        vec![("the reminder run".into(), sample_fixture())],
    );
    audit_version(
        &mut l,
        &s,
        &frozen,
        &suite,
        SUITE,
        "2027-01-01T00:01:00.000Z",
        "r1",
    )
    .unwrap();
    let mut reg = Registry::new();
    reg.register(
        &l,
        "bill-reminders",
        &hash,
        &text,
        SUITE,
        28,
        None,
        "bill reminders",
    )
    .unwrap();
    let recs = vec![WorkflowRecord {
        id: "bill-reminders".into(),
        state: WorkflowState::Active,
        trigger: Trigger::Schedule {
            interval_minutes: 1440,
            minute_wib: 480,
        },
        approved_hash: hash.clone(),
        stored_version: text.clone(),
    }];
    let mut sch = Scheduler::new(Arc::new(MemoryLease::new()));
    sch.registry = reg;
    // The owner's approval of the reminder comes first; the history below starts after it.
    let _ = common::reminder_book(&mut l, &s, Some(wib(2027, 1, 25, 9, 0)), &recs);
    let base = l.store().stored.len();
    // Jan 25 starts. Pause, then Feb 25 is refused.
    sch.tick_covered(&mut l, &s, &recs, Some(wib(2027, 1, 25, 9, 0)), SUITE)
        .unwrap();
    sch.starter.pause.pause();
    sch.tick_covered(&mut l, &s, &recs, Some(wib(2027, 2, 25, 9, 0)), SUITE)
        .unwrap();
    let scheduled_entries = &l.store().stored[base..];
    let out = lines(
        scheduled_entries,
        &BTreeMap::new(),
        &Nouns::default(),
        Locale::En,
    );
    assert_eq!(out.len(), 2);
    assert!(
        out[0].text.starts_with("Monday 09:00: started"),
        "{}",
        out[0].text
    );
    assert!(
        out[1].text.starts_with("Thursday 09:00: paused"),
        "{}",
        out[1].text
    );
    for (line, e) in out.iter().zip(scheduled_entries) {
        assert!(lint(line, e.entry_hash().unwrap()).is_empty());
    }
    assert!(
        reeve_control::history::reason_words(Some("unaudited"), Locale::En).contains("not passed")
    );
    assert!(
        reeve_control::history::reason_words(Some("unaudited"), Locale::Id).contains("belum lolos")
    );
}

#[test]
fn planted_wording_defects_are_caught() {
    let (l, counts) = ten_runs();
    let out = lines(&l.store().stored, &counts, &nouns(), Locale::En);
    let hash = l.store().stored[0].entry_hash().unwrap().to_string();
    let good = &out[0];
    assert!(lint(good, &hash).is_empty());
    let leak = |t: &str| HistoryLine {
        text: t.into(),
        receipt_link: good.receipt_link.clone(),
    };
    for bad in [
        "Monday 08:00: skipped, missed_window",
        "Monday 08:00: the node failed",
        "Monday 08:00: webhook error",
        "Monday 08:00: bad JSON",
        "Monday 08:00: token expired",
        "Monday 08:00: API call failed",
        "Monday 08:00: deploy rolled back",
        "Monday 08:00: stack overflow",
        "Monday 08:00: thread panicked",
    ] {
        assert!(!lint(&leak(bad), &hash).is_empty(), "{bad}");
    }
    // Wrong or missing link.
    let wrong = HistoryLine {
        text: good.text.clone(),
        receipt_link: "/receipts/other".into(),
    };
    assert!(!lint(&wrong, &hash).is_empty());
    let none = HistoryLine {
        text: good.text.clone(),
        receipt_link: String::new(),
    };
    assert!(!lint(&none, &hash).is_empty());
    let inside = HistoryLine {
        text: format!("{} /receipts/{hash}", good.text),
        receipt_link: good.receipt_link.clone(),
    };
    assert!(!lint(&inside, &hash).is_empty());
}
