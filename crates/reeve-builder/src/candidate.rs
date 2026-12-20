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
//! Late fee rules ([`fee`]) and notice rules ([`notice`]) (T-AG-850) compile into the same candidate.
//! A fee rule only drafts a fee line and a notice rule only drafts a text; both wait for the owner
//! and the Validator, and neither can charge or send. [`Candidate::outline`] writes all rules as one
//! stable, integer-only text, so a reminder-only candidate keeps the same text it always had.
//!
//! The rent reminder is one labelled example. Invoices, bills and subscriptions use the same shape
//! with their own conditions.

pub mod bundle;
pub mod cases;
pub mod fee;
pub mod notice;

use crate::codegen::cards::{self, condition_name, CardError, Recipe};
use crate::codegen::{days_until_due, may_send_at, Date};
use fee::{FeeError, FeeLine, FeeRule, FeeSpec};
use notice::{NoticeDraft, NoticeError, NoticeFacts, NoticeRule};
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

/// Plain words for the owner, in English and Indonesian. Technical detail stays elsewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason {
    pub en: String,
    pub id: String,
}

/// Where a drafted fee line or notice stands. There is one state: it waits for the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftState {
    AwaitingOwner,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CandidateError {
    /// Nothing was confirmed, so there is nothing to compile.
    NoRecipes,
    /// A recipe was refused by the card step (empty name, empty audience, unknown condition...).
    Recipe(CardError),
    /// A late fee was refused; `name` is the fee's name as the owner wrote it.
    Fee { name: String, why: FeeError },
    /// A notice text was refused (unknown field, open brace...).
    Notice { name: String, why: NoticeError },
    /// Two confirmed rules would get the same card id.
    DuplicateId(String),
}

impl CandidateError {
    /// The refusal in plain words for the owner, when there is one beyond the card question.
    pub fn reason(&self) -> Option<Reason> {
        match self {
            CandidateError::Fee { why, .. } => Some(why.reason()),
            CandidateError::Notice { why, .. } => Some(why.reason()),
            _ => None,
        }
    }
}

/// A notice as the owner confirmed it: when it applies (the same conditions as a reminder) and the
/// text in each language, with named fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeSpec {
    pub recipe: Recipe,
    pub en: String,
    pub id: String,
}

/// The compiled version. Build it with [`compile_recipes`] or [`compile_with`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub rules: Vec<Rule>,
    pub fees: Vec<FeeRule>,
    pub notices: Vec<NoticeRule>,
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
    compile_with(recipes, &[], &[])
}

fn rule_of(recipe: &Recipe) -> Result<Rule, CandidateError> {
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
    Ok(Rule {
        card_id: generated.card.id,
        checks,
    })
}

/// Compiles confirmed reminders, late fees and notices into one candidate. Each part is checked
/// before anything is built, and the first refusal stops the compile with its plain reason.
pub fn compile_with(
    recipes: &[Recipe],
    fees: &[FeeSpec],
    notices: &[NoticeSpec],
) -> Result<Candidate, CandidateError> {
    if recipes.is_empty() && fees.is_empty() && notices.is_empty() {
        return Err(CandidateError::NoRecipes);
    }
    let rules = recipes.iter().map(rule_of).collect::<Result<Vec<_>, _>>()?;
    let mut fee_rules = Vec::with_capacity(fees.len());
    for spec in fees {
        let id = cards::slug(&spec.name);
        let refuse = |why| CandidateError::Fee {
            name: spec.name.clone(),
            why,
        };
        if id.is_empty() {
            return Err(refuse(FeeError::EmptyName));
        }
        fee_rules.push(FeeRule::new(format!("FEE-{id}"), spec).map_err(refuse)?);
    }
    let mut notice_rules = Vec::with_capacity(notices.len());
    for spec in notices {
        let rule = rule_of(&spec.recipe)?;
        let why = |why| CandidateError::Notice {
            name: spec.recipe.name.clone(),
            why,
        };
        notice_rules.push(NoticeRule::new(rule, &spec.en, &spec.id).map_err(why)?);
    }
    let ids = rules
        .iter()
        .map(|r| &r.card_id)
        .chain(fee_rules.iter().map(|f| &f.card_id))
        .chain(notice_rules.iter().map(|n| &n.rule.card_id));
    let mut seen = Vec::new();
    for id in ids {
        if seen.contains(&id) {
            return Err(CandidateError::DuplicateId(id.clone()));
        }
        seen.push(id);
    }
    Ok(Candidate {
        rules,
        fees: fee_rules,
        notices: notice_rules,
    })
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

    /// Drafts the late fee lines due for this bill today. Nothing is charged: each line waits for
    /// the owner (BR-001) and passes the Validator (BR-012) like any other draft.
    pub fn draft_fees(&self, bill: &Bill, today: Date) -> Vec<FeeLine> {
        self.fees
            .iter()
            .enumerate()
            .filter_map(|(i, f)| f.draft(i, bill, today))
            .collect()
    }

    /// Drafts the notices whose conditions hold for this bill today, in both languages.
    /// `recipient` is the pseudonym, never a real name. Nothing is sent.
    pub fn draft_notices(&self, bill: &Bill, today: Date, recipient: &str) -> Vec<NoticeDraft> {
        let days_from_due = -days_until_due(today, bill.due);
        let facts = NoticeFacts {
            recipient,
            amount_minor: bill.balance_minor,
            due: bill.due,
            days_late: days_from_due,
        };
        self.notices
            .iter()
            .enumerate()
            .filter(|(_, n)| n.rule.checks.iter().all(|c| c.holds(days_from_due, bill)))
            .map(|(i, n)| n.draft(i, &facts))
            .collect()
    }

    /// Stable one-line summary per rule, for the version record and for tests: reminders first
    /// (written as they always were), then late fees, then notices. Integers only, so it hashes.
    pub fn outline(&self) -> Vec<String> {
        let mut lines: Vec<String> = self.rules.iter().map(rule_outline).collect();
        lines.extend(self.fees.iter().map(FeeRule::outline));
        lines.extend(self.notices.iter().map(NoticeRule::outline));
        lines
    }
}

fn rule_outline(r: &Rule) -> String {
    let names: Vec<String> = r.checks.iter().map(|c| check_name(*c)).collect();
    format!("{}: {}", r.card_id, names.join(" + "))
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

    fn late_fee(name: &str) -> FeeSpec {
        FeeSpec {
            name: name.into(),
            amount: fee::FeeAmount::Percent {
                basis_points: 250,
                rounding: fee::Rounding::HalfUp,
            },
            grace_days: 3,
            cap_minor: 100_000,
        }
    }

    fn notice(name: &str, conditions: &[&str], en: &str, id: &str) -> NoticeSpec {
        NoticeSpec {
            recipe: recipe(name, conditions),
            en: en.into(),
            id: id.into(),
        }
    }

    #[test]
    fn a_reminder_only_candidate_keeps_its_outline() {
        let r = recipe("First reminder", &["3 days late", "still unpaid"]);
        let plain = compile_recipes(std::slice::from_ref(&r)).unwrap();
        let with = compile_with(std::slice::from_ref(&r), &[], &[]).unwrap();
        assert_eq!(plain, with);
        assert!(plain.fees.is_empty() && plain.notices.is_empty());
        assert_eq!(
            plain.outline(),
            ["RC-first-reminder: day_from_due:3 + unpaid"]
        );
    }

    #[test]
    fn fees_and_notices_follow_the_reminders_in_the_outline() {
        let r = recipe("First reminder", &["3 days late", "still unpaid"]);
        let n = notice(
            "Late notice",
            &["3 days late", "still unpaid"],
            "Hello {recipient}, {amount} is {days_late} days late.",
            "Halo {recipient}, {amount} terlambat {days_late} hari.",
        );
        let c = compile_with(&[r], &[late_fee("Late fee")], &[n]).unwrap();
        let lines = c.outline();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "RC-first-reminder: day_from_due:3 + unpaid");
        assert_eq!(
            lines[1],
            "fee FEE-late-fee: percent_bp:250 round:half_up grace_days:3 cap:100000"
        );
        assert!(lines[2].starts_with("notice RC-late-notice: day_from_due:3 + unpaid | en:"));
    }

    #[test]
    fn a_fee_only_or_notice_only_candidate_compiles() {
        let c = compile_with(&[], &[late_fee("Late fee")], &[]).unwrap();
        assert!(c.rules.is_empty() && c.notices.is_empty());
        assert_eq!(c.fees.len(), 1);
        assert_eq!(compile_with(&[], &[], &[]), Err(CandidateError::NoRecipes));
    }

    #[test]
    fn fee_drafts_once_and_only_a_draft() {
        let c = compile_with(&[], &[late_fee("Late fee")], &[]).unwrap();
        let bill = Bill {
            due: d("2027-01-01"),
            paid: false,
            balance_minor: 1_000_000,
        };
        assert!(c.draft_fees(&bill, d("2027-01-04")).is_empty());
        let lines = c.draft_fees(&bill, d("2027-01-05"));
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].amount_minor, 25_000);
        assert_eq!(lines[0].state, DraftState::AwaitingOwner);
        assert!(c.draft_fees(&bill, d("2027-01-06")).is_empty());
        let paid = Bill { paid: true, ..bill };
        assert!(c.draft_fees(&paid, d("2027-01-05")).is_empty());
    }

    #[test]
    fn a_notice_drafts_in_both_languages_when_its_conditions_hold() {
        let n = notice(
            "Late notice",
            &["3 days late", "still unpaid"],
            "Hello {recipient}, {amount} due {due_date} is {days_late} days late.",
            "Halo {recipient}, {amount} jatuh tempo {due_date}, terlambat {days_late} hari.",
        );
        let c = compile_with(&[], &[], &[n]).unwrap();
        let bill = Bill {
            due: d("2027-01-01"),
            paid: false,
            balance_minor: 3_250_000,
        };
        assert!(c.draft_notices(&bill, d("2027-01-03"), "K01").is_empty());
        let out = c.draft_notices(&bill, d("2027-01-04"), "K01");
        assert_eq!(out.len(), 1);
        assert_eq!(
            out[0].en,
            "Hello K01, Rp3,250,000 due 1 January 2027 is 3 days late."
        );
        assert_eq!(
            out[0].id,
            "Halo K01, Rp3.250.000 jatuh tempo 1 Januari 2027, terlambat 3 hari."
        );
        assert_eq!(out[0].state, DraftState::AwaitingOwner);
        let paid = Bill { paid: true, ..bill };
        assert!(c.draft_notices(&paid, d("2027-01-04"), "K01").is_empty());
    }

    #[test]
    fn an_unknown_notice_field_refuses_the_compile_with_a_plain_reason() {
        let n = notice(
            "Late notice",
            &["3 days late"],
            "Hello {recipient}, pay {iban}.",
            "Halo {recipient}.",
        );
        let err = compile_with(&[], &[], &[n]).unwrap_err();
        assert!(matches!(
            err,
            CandidateError::Notice {
                why: NoticeError::UnknownField { .. },
                ..
            }
        ));
        let reason = err.reason().unwrap();
        assert!(reason.en.contains("iban") && reason.id.contains("iban"));
    }

    #[test]
    fn a_bad_fee_refuses_the_compile_with_a_plain_reason() {
        let mut spec = late_fee("Late fee");
        spec.cap_minor = 0;
        let err = compile_with(&[], &[spec], &[]).unwrap_err();
        assert!(matches!(
            err,
            CandidateError::Fee {
                why: FeeError::ZeroCap,
                ..
            }
        ));
        assert!(err.reason().is_some());
        let err = compile_with(&[], &[late_fee("  !! ")], &[]).unwrap_err();
        assert!(matches!(
            err,
            CandidateError::Fee {
                why: FeeError::EmptyName,
                ..
            }
        ));
    }

    #[test]
    fn two_rules_with_the_same_id_are_refused() {
        let err =
            compile_with(&[], &[late_fee("Late fee"), late_fee("late FEE")], &[]).unwrap_err();
        assert_eq!(err, CandidateError::DuplicateId("FEE-late-fee".into()));
        let r = recipe("Late notice", &["3 days late"]);
        let n = notice(
            "Late notice",
            &["3 days late"],
            "Hi {recipient}",
            "Halo {recipient}",
        );
        let err = compile_with(&[r], &[], &[n]).unwrap_err();
        assert_eq!(err, CandidateError::DuplicateId("RC-late-notice".into()));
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
