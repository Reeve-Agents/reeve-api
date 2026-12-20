//! Confirmed recipe into one executable candidate version (T-AG-807, BP-11.3.1, F-AG-01, F-WF-02,
//! SEQ-AG-01, BR-004, BR-005).
//!
//! The candidate is plain data plus one pure function. It holds no model, no clock, no network and
//! no file access, so the same facts always give the same decision and the Auditor can run it on its
//! own. Each confirmed recipe becomes exactly one [`Rule`], and each condition of the recipe becomes
//! exactly one [`Check`], in the same order (1 to 1). A recipe is a set of conditions that must all
//! hold; the candidate sends a reminder when any of its rules holds. A rule that needs two different
//! days (a first and a second reminder) is therefore two confirmed recipes, one per day.
//!
//! The rent reminder is one labelled example. Invoices, bills and subscriptions use the same shape
//! with their own conditions.

use crate::codegen::cards::{self, condition_name, CardError, Recipe};
use crate::codegen::{days_until_due, may_send_at, Date};
use reeve_workflow::predicates::{compile, Predicate};

/// One yes/no test on a bill. Mirrors the supported conditions of `reeve-workflow` one by one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// Today is exactly this many days from the due date (negative is before, positive is late).
    DayFromDue(i32),
    Unpaid,
    Paid,
    BalancePositive,
    BalanceZero,
}

/// What the candidate knows about one bill on one day. Pseudonyms stay outside; no names here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bill {
    pub due: Date,
    pub paid: bool,
    /// Amount still open, in the smallest currency unit.
    pub balance_minor: u64,
}

/// One compiled recipe: its card id and its checks, in the order the owner confirmed them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub card_id: String,
    pub checks: Vec<Check>,
}

/// The answer for one bill on one day. `rule` is the index of the first rule that held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Remind { rule: usize },
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CandidateError {
    /// Nothing was confirmed, so there is nothing to compile.
    NoRecipes,
    /// A recipe was refused by the card step (empty name, empty audience, unknown condition...).
    Recipe(CardError),
}

/// The compiled version. Build it with [`compile_recipes`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub rules: Vec<Rule>,
}

fn check_of(p: Predicate) -> Check {
    // No catch-all arm: a new upstream condition stops the build here until it is handled.
    match p {
        Predicate::ThreeDaysBefore => Check::DayFromDue(-3),
        Predicate::DueTomorrow => Check::DayFromDue(-1),
        Predicate::DueToday => Check::DayFromDue(0),
        Predicate::OneDayLate => Check::DayFromDue(1),
        Predicate::ThreeDaysLate => Check::DayFromDue(3),
        Predicate::TenDaysLate => Check::DayFromDue(10),
        Predicate::Unpaid => Check::Unpaid,
        Predicate::Paid => Check::Paid,
        Predicate::PositiveBalance => Check::BalancePositive,
        Predicate::ZeroBalance => Check::BalanceZero,
    }
}

/// Compiles the confirmed recipes. Each one is first checked by the card step (T-AG-808), so a
/// recipe the card refuses is refused here with the same question for the owner.
pub fn compile_recipes(recipes: &[Recipe]) -> Result<Candidate, CandidateError> {
    if recipes.is_empty() {
        return Err(CandidateError::NoRecipes);
    }
    let mut rules = Vec::with_capacity(recipes.len());
    for recipe in recipes {
        let generated = cards::generate(recipe).map_err(CandidateError::Recipe)?;
        let checks = recipe
            .conditions
            .iter()
            .map(|phrase| {
                compile(phrase)
                    .map(check_of)
                    .expect("the card step already accepted every condition")
            })
            .collect();
        rules.push(Rule {
            card_id: generated.card.id,
            checks,
        });
    }
    Ok(Candidate { rules })
}

impl Check {
    fn holds(self, days_from_due: i64, bill: &Bill) -> bool {
        match self {
            Check::DayFromDue(n) => days_from_due == i64::from(n),
            Check::Unpaid => !bill.paid,
            Check::Paid => bill.paid,
            Check::BalancePositive => bill.balance_minor > 0,
            Check::BalanceZero => bill.balance_minor == 0,
        }
    }
}

impl Candidate {
    /// Decides for one bill on `today`. Pure: no clock is read, nothing is sent.
    pub fn decide(&self, bill: &Bill, today: Date) -> Decision {
        // days_until_due is positive before the due date; the rule days count late as positive.
        let days_from_due = -days_until_due(today, bill.due);
        self.rules
            .iter()
            .position(|r| r.checks.iter().all(|c| c.holds(days_from_due, bill)))
            .map_or(Decision::Skip, |rule| Decision::Remind { rule })
    }

    /// Nothing goes out before 08:00 WIB (BR-005). `decide` says who; this says when.
    pub fn may_send_at(&self, minute_of_day_wib: u32) -> bool {
        may_send_at(minute_of_day_wib)
    }

    /// Stable one-line summary per rule, for the version record and for tests.
    pub fn outline(&self) -> Vec<String> {
        self.rules
            .iter()
            .map(|r| {
                let names: Vec<String> = r.checks.iter().map(|c| check_name(*c)).collect();
                format!("{}: {}", r.card_id, names.join(" + "))
            })
            .collect()
    }
}

fn check_name(c: Check) -> String {
    match c {
        Check::DayFromDue(n) => format!("day_from_due:{n}"),
        Check::Unpaid => "unpaid".into(),
        Check::Paid => "paid".into(),
        Check::BalancePositive => "balance_positive".into(),
        Check::BalanceZero => "balance_zero".into(),
    }
}

/// Names of the conditions a recipe uses, as the card step names them. The candidate must say the
/// same thing as the card, so a test compares the two.
pub fn card_condition_names(recipe: &Recipe) -> Result<Vec<String>, CandidateError> {
    recipe
        .conditions
        .iter()
        .map(|phrase| {
            compile(phrase)
                .map(|p| condition_name(p).to_string())
                .map_err(|q| {
                    CandidateError::Recipe(CardError::UnknownCondition {
                        phrase: phrase.clone(),
                        question: q.to_string(),
                    })
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use reeve_workflow::predicates::{evaluate, Facts};

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    fn recipe(name: &str, conditions: &[&str]) -> Recipe {
        Recipe {
            name: name.into(),
            audience: "customers".into(),
            conditions: conditions.iter().map(|c| c.to_string()).collect(),
        }
    }

    fn open_bill(due: &str) -> Bill {
        Bill {
            due: d(due),
            paid: false,
            balance_minor: 100,
        }
    }

    #[test]
    fn every_condition_becomes_one_check_in_the_same_order() {
        let r = recipe("First reminder", &["3 days late", "still unpaid"]);
        let c = compile_recipes(std::slice::from_ref(&r)).unwrap();
        assert_eq!(c.rules.len(), 1);
        assert_eq!(c.rules[0].checks, [Check::DayFromDue(3), Check::Unpaid]);
        assert_eq!(c.rules[0].card_id, "RC-first-reminder");
        assert_eq!(
            card_condition_names(&r).unwrap(),
            ["three_days_late", "unpaid"]
        );
        assert_eq!(c.outline(), ["RC-first-reminder: day_from_due:3 + unpaid"]);
    }

    #[test]
    fn a_check_agrees_with_its_workflow_condition_on_every_input() {
        let phrases = [
            "3 days before due date",
            "1 day before due date",
            "due today",
            "1 day late",
            "3 days late",
            "10 days late",
            "still unpaid",
            "already paid",
            "balance is positive",
            "balance is zero",
        ];
        for phrase in phrases {
            let predicate = compile(phrase).unwrap();
            let check = check_of(predicate);
            for days in -15..=15 {
                for paid in [false, true] {
                    for balance in [0u64, 1, 500] {
                        let facts = Facts {
                            days_from_due: days,
                            paid,
                            balance_minor: balance,
                        };
                        let bill = Bill {
                            due: d("2027-01-01"),
                            paid,
                            balance_minor: balance,
                        };
                        assert_eq!(
                            check.holds(i64::from(days), &bill),
                            evaluate(predicate, &facts),
                            "{phrase} at {days}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn two_confirmed_recipes_give_a_first_and_a_second_reminder() {
        let c = compile_recipes(&[
            recipe("First reminder", &["3 days late", "still unpaid"]),
            recipe("Second reminder", &["10 days late", "still unpaid"]),
        ])
        .unwrap();
        let bill = open_bill("2027-01-01");
        assert_eq!(
            c.decide(&bill, d("2027-01-04")),
            Decision::Remind { rule: 0 }
        );
        assert_eq!(
            c.decide(&bill, d("2027-01-11")),
            Decision::Remind { rule: 1 }
        );
        assert_eq!(c.decide(&bill, d("2027-01-05")), Decision::Skip);
        assert_eq!(c.decide(&bill, d("2026-12-29")), Decision::Skip);
    }

    #[test]
    fn a_paid_bill_never_gets_a_reminder() {
        let c = compile_recipes(&[recipe(
            "Before due",
            &["3 days before due date", "still unpaid"],
        )])
        .unwrap();
        let mut bill = open_bill("2027-01-01");
        assert_eq!(
            c.decide(&bill, d("2026-12-29")),
            Decision::Remind { rule: 0 }
        );
        bill.paid = true;
        assert_eq!(c.decide(&bill, d("2026-12-29")), Decision::Skip);
    }

    #[test]
    fn the_decision_is_the_same_on_every_run_and_across_month_ends() {
        let c = compile_recipes(&[recipe("Late", &["1 day late", "still unpaid"])]).unwrap();
        let bill = open_bill("2028-02-29"); // leap day
        let first = c.decide(&bill, d("2028-03-01"));
        assert_eq!(first, Decision::Remind { rule: 0 });
        assert_eq!(first, c.decide(&bill, d("2028-03-01")));
    }

    #[test]
    fn nothing_is_confirmed_or_a_recipe_is_refused_with_the_card_error() {
        assert_eq!(compile_recipes(&[]), Err(CandidateError::NoRecipes));
        let err = compile_recipes(&[recipe("Odd", &["when the moon is full"])]).unwrap_err();
        assert!(matches!(
            err,
            CandidateError::Recipe(CardError::UnknownCondition { .. })
        ));
        let err = compile_recipes(&[recipe("", &["still unpaid"])]).unwrap_err();
        assert_eq!(err, CandidateError::Recipe(CardError::EmptyName));
    }

    #[test]
    fn sending_waits_for_eight_in_the_morning_wib() {
        let c = compile_recipes(&[recipe("Late", &["1 day late"])]).unwrap();
        assert!(!c.may_send_at(7 * 60 + 59));
        assert!(c.may_send_at(8 * 60));
    }
}
