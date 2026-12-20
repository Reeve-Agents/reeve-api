//! Rule tests made with the rule card (T-VF-801, BP-11.3.2.1, F-VF-06, SEQ-VF-06).
//!
//! For every rule in a recipe this module writes at least one case that must fire (positive)
//! and at least one that must not (negative), runs them against the real code, and refuses
//! packaging when a rule has only one side or any case disagrees. A rule with only positive
//! cases could pass while firing for everyone, so both sides are required. Plain Rust, no
//! model, no clock, no network.

use crate::codegen::cards::{condition_name, RuleCard};
use crate::codegen::{may_send_at, reminders_due_today, Bill, Date, Rupiah};
use reeve_workflow::predicates::{evaluate, Facts, Predicate};

const ALL_PREDICATES: [Predicate; 10] = [
    Predicate::ThreeDaysBefore,
    Predicate::DueTomorrow,
    Predicate::DueToday,
    Predicate::OneDayLate,
    Predicate::ThreeDaysLate,
    Predicate::TenDaysLate,
    Predicate::Unpaid,
    Predicate::Paid,
    Predicate::PositiveBalance,
    Predicate::ZeroBalance,
];

/// One thing the recipe promises.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// A condition on the rule card, such as "still unpaid".
    Condition(Predicate),
    /// Rent falls due on this day of the month.
    DueDay(u32),
    /// A reminder goes out this many days before the due date (H-3).
    ReminderDay(u32),
    /// A bill already paid never gets a reminder.
    PaidSkip,
    /// Nothing is sent before 08:00 WIB (BR-005).
    SendWindow,
}

impl Rule {
    /// Stable name, for example `condition:unpaid` or `reminder_day:3`.
    pub fn id(self) -> String {
        match self {
            Rule::Condition(p) => format!("condition:{}", condition_name(p)),
            Rule::DueDay(d) => format!("due_day:{d}"),
            Rule::ReminderDay(n) => format!("reminder_day:{n}"),
            Rule::PaidSkip => "paid_skip".to_string(),
            Rule::SendWindow => "send_window".to_string(),
        }
    }
}

/// The facts a case feeds to a rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    Facts {
        days_from_due: i32,
        paid: bool,
        balance: u64,
    },
    /// A calendar day, for the due-day rule.
    Day(Date),
    /// One bill and today's date.
    Bill { due: Date, today: Date, paid: bool },
    /// Minute of the day in WIB, 0 to 1439.
    Minute(u32),
}

/// Whether the rule must fire for this scenario.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Positive,
    Negative,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Case {
    pub rule: Rule,
    pub kind: Kind,
    pub note: &'static str,
    pub scenario: Scenario,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GenError {
    /// The card names a condition this module does not know.
    UnknownCondition(String),
}

fn facts(days_from_due: i32, paid: bool, balance: u64) -> Scenario {
    Scenario::Facts {
        days_from_due,
        paid,
        balance,
    }
}

fn d(year: i32, month: u32, day: u32) -> Date {
    Date::new(year, month, day).expect("fixed test dates are valid")
}

fn case(rule: Rule, kind: Kind, note: &'static str, scenario: Scenario) -> Case {
    Case {
        rule,
        kind,
        note,
        scenario,
    }
}

fn condition_cases(p: Predicate) -> Vec<Case> {
    use Kind::{Negative, Positive};
    let r = Rule::Condition(p);
    let day = |n: i32| match p {
        Predicate::ThreeDaysBefore => -3 + n,
        Predicate::DueTomorrow => -1 + n,
        Predicate::DueToday => n,
        Predicate::OneDayLate => 1 + n,
        Predicate::ThreeDaysLate => 3 + n,
        _ => 10 + n,
    };
    match p {
        Predicate::Unpaid => vec![
            case(r, Positive, "unpaid bill matches", facts(0, false, 1)),
            case(r, Negative, "paid bill does not match", facts(0, true, 0)),
        ],
        Predicate::Paid => vec![
            case(r, Positive, "paid bill matches", facts(0, true, 0)),
            case(
                r,
                Negative,
                "unpaid bill does not match",
                facts(0, false, 1),
            ),
        ],
        Predicate::PositiveBalance => vec![
            case(r, Positive, "money still owed matches", facts(0, false, 1)),
            case(
                r,
                Negative,
                "nothing owed does not match",
                facts(0, false, 0),
            ),
        ],
        Predicate::ZeroBalance => vec![
            case(r, Positive, "nothing owed matches", facts(0, false, 0)),
            case(
                r,
                Negative,
                "money still owed does not match",
                facts(0, false, 1),
            ),
        ],
        _ => vec![
            case(
                r,
                Positive,
                "the exact day matches",
                facts(day(0), false, 1),
            ),
            case(
                r,
                Negative,
                "one day earlier does not match",
                facts(day(-1), false, 1),
            ),
            case(
                r,
                Negative,
                "one day later does not match",
                facts(day(1), false, 1),
            ),
        ],
    }
}

fn due_day_cases(due_day: u32) -> Vec<Case> {
    let r = Rule::DueDay(due_day);
    let other = if due_day == 15 { 16 } else { 15 };
    vec![
        case(
            r,
            Kind::Positive,
            "the due day matches",
            Scenario::Day(d(2027, 3, due_day)),
        ),
        case(
            r,
            Kind::Negative,
            "another day does not match",
            Scenario::Day(d(2027, 3, other)),
        ),
    ]
}

fn reminder_day_cases(days_before: u32) -> Vec<Case> {
    let r = Rule::ReminderDay(days_before);
    let due = d(2027, 3, 20);
    let on_day = due.minus_days(i64::from(days_before));
    vec![
        case(
            r,
            Kind::Positive,
            "unpaid bill gets a reminder on the reminder day",
            Scenario::Bill {
                due,
                today: on_day,
                paid: false,
            },
        ),
        case(
            r,
            Kind::Negative,
            "no reminder one day before the reminder day",
            Scenario::Bill {
                due,
                today: on_day.minus_days(1),
                paid: false,
            },
        ),
        case(
            r,
            Kind::Negative,
            "no reminder one day after the reminder day",
            Scenario::Bill {
                due,
                today: on_day.minus_days(-1),
                paid: false,
            },
        ),
    ]
}

fn paid_skip_cases(days_before: u32) -> Vec<Case> {
    let due = d(2027, 3, 20);
    let today = due.minus_days(i64::from(days_before));
    vec![
        case(
            Rule::PaidSkip,
            Kind::Positive,
            "an unpaid bill is reminded",
            Scenario::Bill {
                due,
                today,
                paid: false,
            },
        ),
        case(
            Rule::PaidSkip,
            Kind::Negative,
            "a paid bill is skipped",
            Scenario::Bill {
                due,
                today,
                paid: true,
            },
        ),
    ]
}

fn send_window_cases() -> Vec<Case> {
    let r = Rule::SendWindow;
    vec![
        case(
            r,
            Kind::Positive,
            "08:00 is allowed",
            Scenario::Minute(8 * 60),
        ),
        case(
            r,
            Kind::Negative,
            "07:59 is blocked",
            Scenario::Minute(8 * 60 - 1),
        ),
        case(
            r,
            Kind::Negative,
            "midnight is blocked",
            Scenario::Minute(0),
        ),
    ]
}

/// Writes the cases for a rule card. `due_day` is the day of the month rent falls due and
/// `reminder_days` the H-N reminder (3 for the boarding-house recipe).
pub fn generate_cases(
    card: &RuleCard,
    due_day: u32,
    reminder_days: u32,
) -> Result<Vec<Case>, GenError> {
    let mut cases = Vec::new();
    for name in &card.conditions {
        let p = ALL_PREDICATES
            .iter()
            .copied()
            .find(|p| condition_name(*p) == name)
            .ok_or_else(|| GenError::UnknownCondition(name.clone()))?;
        cases.extend(condition_cases(p));
    }
    cases.extend(due_day_cases(due_day));
    cases.extend(reminder_day_cases(reminder_days));
    cases.extend(paid_skip_cases(reminder_days));
    cases.extend(send_window_cases());
    Ok(cases)
}

/// Does the rule fire for this scenario? This is the real code under test. A mismatch of rule
/// and scenario type never fires.
pub fn fires(rule: Rule, scenario: &Scenario, reminder_days: u32) -> bool {
    match (rule, scenario) {
        (
            Rule::Condition(p),
            Scenario::Facts {
                days_from_due,
                paid,
                balance,
            },
        ) => evaluate(
            p,
            &Facts {
                days_from_due: *days_from_due,
                paid: *paid,
                balance_minor: *balance,
            },
        ),
        (Rule::DueDay(day), Scenario::Day(date)) => date.day == day,
        (Rule::ReminderDay(_) | Rule::PaidSkip, Scenario::Bill { due, today, paid }) => {
            let bill = Bill {
                id: "B1".into(),
                pseudonym: "K01".into(),
                due: *due,
                amount: Rupiah(1_500_000),
                paid: *paid,
            };
            let n = match rule {
                Rule::ReminderDay(n) => n,
                _ => reminder_days,
            };
            !reminders_due_today(&[bill], *today, n).is_empty()
        }
        (Rule::SendWindow, Scenario::Minute(m)) => may_send_at(*m),
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseResult {
    pub rule: String,
    pub kind: Kind,
    pub note: &'static str,
    pub passed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub results: Vec<CaseResult>,
    /// Rules that lack a positive or a negative case, in plain words.
    pub incomplete: Vec<String>,
}

impl Report {
    pub fn failures(&self) -> Vec<&CaseResult> {
        self.results.iter().filter(|r| !r.passed).collect()
    }

    /// True only when every case agrees and every rule has both sides.
    pub fn is_ok(&self) -> bool {
        self.incomplete.is_empty() && self.results.iter().all(|r| r.passed)
    }

    /// Plain reasons the recipe cannot be packaged. Empty when `is_ok`.
    pub fn blockers(&self) -> Vec<String> {
        let mut out = self.incomplete.clone();
        for f in self.failures() {
            out.push(format!("{}: {} did not behave as expected", f.rule, f.note));
        }
        out
    }
}

/// Runs the cases with `evaluate_rule` and checks that each rule has both sides.
pub fn run(cases: &[Case], evaluate_rule: &dyn Fn(Rule, &Scenario) -> bool) -> Report {
    let results: Vec<CaseResult> = cases
        .iter()
        .map(|c| {
            let fired = evaluate_rule(c.rule, &c.scenario);
            CaseResult {
                rule: c.rule.id(),
                kind: c.kind,
                note: c.note,
                passed: fired == (c.kind == Kind::Positive),
            }
        })
        .collect();
    let mut rules: Vec<String> = Vec::new();
    for c in cases {
        if !rules.contains(&c.rule.id()) {
            rules.push(c.rule.id());
        }
    }
    let mut incomplete = Vec::new();
    for id in rules {
        let has = |k: Kind| cases.iter().any(|c| c.rule.id() == id && c.kind == k);
        if !has(Kind::Positive) {
            incomplete.push(format!("{id}: no case where it must fire"));
        }
        if !has(Kind::Negative) {
            incomplete.push(format!("{id}: no case where it must not fire"));
        }
    }
    Report {
        results,
        incomplete,
    }
}

/// Generates and runs everything against the real code. Packaging needs `is_ok()`.
pub fn check_card(card: &RuleCard, due_day: u32, reminder_days: u32) -> Result<Report, GenError> {
    let cases = generate_cases(card, due_day, reminder_days)?;
    Ok(run(&cases, &|r, s| fires(r, s, reminder_days)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen::cards::{generate, Recipe};

    fn boarding_house_card() -> RuleCard {
        generate(&Recipe {
            name: "Rent reminder".into(),
            audience: "tenants".into(),
            conditions: vec!["3 days before due date".into(), "still unpaid".into()],
        })
        .unwrap()
        .card
    }

    #[test]
    fn every_boarding_house_rule_has_a_positive_and_a_negative_case_and_all_pass() {
        let report = check_card(&boarding_house_card(), 1, 3).unwrap();
        assert!(report.is_ok(), "{:?}", report.blockers());
        for id in [
            "condition:three_days_before_due",
            "condition:unpaid",
            "due_day:1",
            "reminder_day:3",
            "paid_skip",
            "send_window",
        ] {
            for kind in [Kind::Positive, Kind::Negative] {
                assert!(
                    report
                        .results
                        .iter()
                        .any(|r| r.rule == id && r.kind == kind),
                    "{id} {kind:?}"
                );
            }
        }
    }

    #[test]
    fn a_rule_that_fires_for_everyone_fails_the_negative_cases() {
        let cases = generate_cases(&boarding_house_card(), 1, 3).unwrap();
        let report = run(&cases, &|_, _| true);
        assert!(!report.is_ok());
        assert!(report.failures().iter().all(|f| f.kind == Kind::Negative));
        assert!(report.failures().len() >= 6);
    }

    #[test]
    fn a_rule_that_never_fires_fails_the_positive_cases() {
        let cases = generate_cases(&boarding_house_card(), 1, 3).unwrap();
        let report = run(&cases, &|_, _| false);
        assert!(!report.is_ok());
        assert!(report.failures().iter().all(|f| f.kind == Kind::Positive));
    }

    #[test]
    fn a_rule_missing_one_side_blocks_packaging() {
        let mut cases = generate_cases(&boarding_house_card(), 1, 3).unwrap();
        cases.retain(|c| !(c.rule == Rule::PaidSkip && c.kind == Kind::Negative));
        let report = run(&cases, &|r, s| fires(r, s, 3));
        assert!(report.results.iter().all(|r| r.passed));
        assert!(!report.is_ok());
        assert_eq!(
            report.blockers(),
            ["paid_skip: no case where it must not fire"]
        );
    }

    #[test]
    fn a_wrong_due_day_in_the_code_is_caught() {
        // The recipe says rent is due on the 1st; code that checks the 2nd must fail.
        let cases = generate_cases(&boarding_house_card(), 1, 3).unwrap();
        let wrong = |r: Rule, s: &Scenario| match (r, s) {
            (Rule::DueDay(_), Scenario::Day(date)) => date.day == 2,
            _ => fires(r, s, 3),
        };
        let report = run(&cases, &wrong);
        assert_eq!(
            report
                .failures()
                .iter()
                .map(|f| f.rule.as_str())
                .collect::<Vec<_>>(),
            ["due_day:1"]
        );
    }

    #[test]
    fn every_known_condition_gets_both_sides() {
        for p in ALL_PREDICATES {
            let cases = condition_cases(p);
            let report = run(&cases, &|r, s| fires(r, s, 3));
            assert!(report.is_ok(), "{p:?}: {:?}", report.blockers());
        }
    }

    #[test]
    fn an_unknown_condition_name_is_refused() {
        let mut card = boarding_house_card();
        card.conditions.push("when_the_moon_is_full".into());
        assert_eq!(
            generate_cases(&card, 1, 3),
            Err(GenError::UnknownCondition("when_the_moon_is_full".into()))
        );
    }

    #[test]
    fn two_runs_give_the_same_cases() {
        let a = generate_cases(&boarding_house_card(), 1, 3).unwrap();
        let b = generate_cases(&boarding_house_card(), 1, 3).unwrap();
        assert_eq!(a, b);
    }
}
