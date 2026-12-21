//! T-WF-807: a 30-day synthetic clock across due dates, early payers and reminders three days
//! before the due date.
//!
//! Every value is invented (tenants are pseudonyms "K01" to "K12"). The expected dates are written
//! out by hand, and a second check builds them from a calendar written separately from the library.

use reeve_connectors::{approved_tools, pin_tools};
use reeve_control::clock_sim::{Fired, Simulation, Tenant};
use reeve_control::schedule::Date;
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::plant::{sample_fixture, sample_recipe};
use reeve_verify::{
    audit_version, Attachments, Bundle, CheckSet, Draft, Frozen, SimulationSummary, TestEntry,
    TestSummary,
};
use serde_json::json;
use std::collections::BTreeSet;

const SUITE: &str = "suite-v1";

fn d(year: i64, month: u32, day: u32) -> Date {
    Date { year, month, day }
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
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    let f = frozen_version();
    let suite = CheckSet::recorded(
        &sample_recipe(),
        vec![("the reminder run".into(), sample_fixture())],
    );
    audit_version(
        &mut l,
        &PiiScanner::new(["Ani Contoh"]),
        &f,
        &suite,
        SUITE,
        "2027-01-01T00:01:00.000Z",
        "r1",
    )
    .unwrap();
    l
}

fn tenants() -> Vec<Tenant> {
    vec![
        Tenant::new("K01", 1),
        Tenant::new("K02", 5),
        Tenant::new("K03", 31),
        Tenant::new("K04", 15),
        // Early payer: the money arrives five days before the reminder day.
        Tenant::new("K05", 1).paid_on(d(2027, 1, 25)),
        // Pays at 00:00 on the reminder day itself, still before 08:00.
        Tenant::new("K06", 5).paid_on(d(2027, 2, 2)),
        // Pays the day after the reminder, so the reminder was right to go out.
        Tenant::new("K07", 5).paid_on(d(2027, 2, 3)),
        Tenant::new("K08", 20),
        // Reminder five days ahead, not the default three.
        Tenant::new("K09", 3).days_before(5),
        // Reminder on the due day itself.
        Tenant::new("K10", 1).days_before(0),
        // Last day of the month under test.
        Tenant::new("K11", 21),
        // First day of the month under test.
        Tenant::new("K12", 23),
    ]
}

fn month() -> Simulation {
    // 2027-01-20 to 2027-02-18 is 30 days.
    Simulation::new(d(2027, 1, 20), 30, tenants())
}

/// (tenant, date) of every reminder the month must produce, in time order.
fn expected() -> Vec<(&'static str, Date)> {
    vec![
        ("K12", d(2027, 1, 20)),
        ("K03", d(2027, 1, 28)),
        ("K01", d(2027, 1, 29)),
        ("K09", d(2027, 1, 29)),
        ("K10", d(2027, 2, 1)),
        ("K02", d(2027, 2, 2)),
        ("K07", d(2027, 2, 2)),
        ("K04", d(2027, 2, 12)),
        ("K08", d(2027, 2, 17)),
        ("K11", d(2027, 2, 18)),
    ]
}

fn got(fired: &[Fired]) -> Vec<(String, Date)> {
    fired.iter().map(|f| (f.tenant.clone(), f.date)).collect()
}

#[test]
fn the_month_fires_exactly_the_expected_reminders_at_or_after_eight() {
    let (text, hash) = frozen_text();
    let mut l = audited_ledger();
    let report = month().run(&mut l, &text, &hash, SUITE).unwrap();
    let want: Vec<(String, Date)> = expected()
        .into_iter()
        .map(|(t, date)| (t.to_string(), date))
        .collect();
    assert_eq!(got(&report.fired), want);
    assert_eq!(report.fired.len(), 10);
    // The first tick of the day that is allowed to start anything is 08:00 sharp.
    for f in &report.fired {
        assert_eq!(f.secs_of_day, 8 * 3600, "{f:?}");
    }
    assert_eq!(report.skipped, 0);
}

#[test]
fn paid_tenants_get_no_reminder() {
    let (text, hash) = frozen_text();
    let mut l = audited_ledger();
    let report = month().run(&mut l, &text, &hash, SUITE).unwrap();
    assert_eq!(
        report.payments_applied,
        vec![
            ("K05".to_string(), d(2027, 1, 25)),
            ("K06".to_string(), d(2027, 2, 2)),
            ("K07".to_string(), d(2027, 2, 3)),
        ]
    );
    let names: BTreeSet<&str> = report.fired.iter().map(|f| f.tenant.as_str()).collect();
    assert!(!names.contains("K05"));
    assert!(!names.contains("K06"));
    // Paid one day after the reminder: the reminder had already gone out.
    assert!(names.contains("K07"));
}

#[test]
fn a_clock_before_eight_starts_nothing() {
    let (text, hash) = frozen_text();
    let mut l = audited_ledger();
    let report = month().run(&mut l, &text, &hash, SUITE).unwrap();
    // 30 days, 2 of 6 daily tick times before 08:00, 2 schedulers.
    assert_eq!(report.early_ticks, 30 * 2 * 2);
    assert_eq!(report.early_ticks_with_effect, 0);
    assert_eq!(report.ticks, 30 * 6 * 2);
}

#[test]
fn nothing_starts_twice_and_every_repeat_is_ignored() {
    let (text, hash) = frozen_text();
    let mut l = audited_ledger();
    let report = month().run(&mut l, &text, &hash, SUITE).unwrap();
    let keys: BTreeSet<&str> = report.fired.iter().map(|f| f.key.as_str()).collect();
    let runs: BTreeSet<&str> = report.fired.iter().map(|f| f.run_id.as_str()).collect();
    assert_eq!(keys.len(), report.fired.len());
    assert_eq!(runs.len(), report.fired.len());
    // After the 08:00 start of a slot: one repeat from the second scheduler at 08:00, then both
    // schedulers at 08:01, 12:00 and 23:59.
    assert_eq!(report.duplicates_ignored, 10 * (1 + 3 * 2));
}

#[test]
fn idempotency_keys_are_exact() {
    let (text, hash) = frozen_text();
    let mut l = audited_ledger();
    let report = month().run(&mut l, &text, &hash, SUITE).unwrap();
    let want: Vec<String> = expected()
        .into_iter()
        .map(|(t, date)| format!("rent-{}|{hash}|{date}", t.to_lowercase()))
        .collect();
    let have: Vec<String> = report.fired.iter().map(|f| f.key.clone()).collect();
    assert_eq!(have, want);
    assert_eq!(have[0], format!("rent-k12|{hash}|2027-01-20"));
    for f in &report.fired {
        assert_eq!(
            f.run_id,
            format!("tick-rent-{}-{}", f.tenant.to_lowercase(), tick_secs(f))
        );
    }
}

/// Unix seconds of a fired reminder, rebuilt without the library.
fn tick_secs(f: &Fired) -> u64 {
    let (y, m, day) = (f.date.year, f.date.month as i64, f.date.day as i64);
    (civil_days(y, m, day) * 86_400 + f.secs_of_day as i64 - 7 * 3600) as u64
}

/// Days since 1970-01-01, written again for the test.
fn civil_days(y: i64, m: i64, d: i64) -> i64 {
    let (yy, mm) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * mm + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn month_len(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        _ => 28,
    }
}

/// Which due days (all 31, three days before) must fire on which day numbers, from first
/// principles: for each simulated day, look at the due dates of this month and the next.
fn oracle(first: Date, days: u32, days_before: i64) -> BTreeSet<(i64, i64)> {
    let start = civil_days(first.year, first.month as i64, first.day as i64);
    let mut out = BTreeSet::new();
    for i in 0..days as i64 {
        let today = start + i;
        for due_day in 1..=31i64 {
            for k in -1..=1i64 {
                // The month of the due date, relative to the first simulated month.
                let (mut y, mut m) = (first.year, first.month as i64 + k + (i / 28));
                while m > 12 {
                    m -= 12;
                    y += 1;
                }
                while m < 1 {
                    m += 12;
                    y -= 1;
                }
                let due = civil_days(y, m, due_day.min(month_len(y, m)));
                if due - days_before == today {
                    out.insert((today, due_day));
                }
            }
        }
    }
    out
}

fn all_due_days() -> Vec<Tenant> {
    (1..=31u8)
        .map(|n| Tenant::new(&format!("K{n:02}"), n))
        .collect()
}

#[test]
fn every_due_day_matches_an_independent_calendar_across_a_leap_february() {
    let (text, hash) = frozen_text();
    for first in [d(2028, 1, 25), d(2027, 12, 20), d(2027, 2, 1)] {
        let sim = Simulation::new(first, 45, all_due_days());
        let mut l = audited_ledger();
        let report = sim.run(&mut l, &text, &hash, SUITE).unwrap();
        let have: BTreeSet<(i64, i64)> = report
            .fired
            .iter()
            .map(|f| {
                let day = civil_days(f.date.year, f.date.month as i64, f.date.day as i64);
                let due_day: i64 = f.tenant[1..].parse().unwrap();
                (day, due_day)
            })
            .collect();
        let want = oracle(first, 45, 3);
        assert_eq!(have, want, "window starting {first}");
        assert_eq!(report.fired.len(), have.len(), "no repeat in {first}");
    }
}

#[test]
fn a_changed_stored_version_is_not_scheduled() {
    let (text, hash) = frozen_text();
    let tampered = text.replacen("synthetic", "synthetiC", 1);
    assert_ne!(tampered, text);
    let mut l = audited_ledger();
    let err = month().run(&mut l, &tampered, &hash, SUITE).unwrap_err();
    assert!(err.contains("not the one you approved"), "{err}");
}

#[test]
fn a_planted_early_start_is_caught() {
    // The same month, but with the 08:00 tick moved to 06:00: the first start moves with it, and
    // the assertion on the exact time of day sees it.
    let (text, hash) = frozen_text();
    let mut sim = month();
    sim.tick_times = vec![6 * 3600, 12 * 3600];
    let mut l = audited_ledger();
    let report = sim.run(&mut l, &text, &hash, SUITE).unwrap();
    assert!(report.fired.iter().all(|f| f.secs_of_day != 6 * 3600));
    assert!(report.fired.iter().all(|f| f.secs_of_day == 12 * 3600));
    assert_eq!(report.fired.len(), 10);
}
