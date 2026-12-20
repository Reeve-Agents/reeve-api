//! T-VF-806 and T-VF-805: did the tests notice every planted mistake?
//!
//! [`score`] takes the recipe and the version's checks, plants every known defect
//! ([`crate::plant::plant`]) and runs the checks on each broken copy. A copy is **caught** when at
//! least one check fails on it and **missed** when every check still passes. Nothing here calls a
//! model and nothing reads a clock, so the same recipe and the same checks always give the same
//! counts, in the same order. A [`Score`] cannot be edited after it is made: no caller can turn a
//! missed copy into a caught one.
//!
//! [`judge`] is the gate (T-VF-805). The bar is [`MIN_MUTATION_SCORE`], which is 1: one surviving
//! planted copy fails the whole audit, however good the rest looks. A suite that fails on the
//! original, correct recipe also fails, because such a suite would "catch" everything for the wrong
//! reason. Nothing planted is a fail too: zero of zero is not a pass.
//!
//! The checks are behind the [`Checks`] trait. [`CheckSet`] is a small reference suite (a fixture and
//! the outcome it must give) over the stand-in recipe in [`crate::plant`]. The real version tests live
//! in the frozen bundle (T-AG-809); they plug in by implementing [`Checks`], and nothing else here
//! changes. The same code fits a rent reminder, an invoice, a bill, a subscription notice or a post.

use crate::plant::{plant, run, Class, Fixture, Outcome, Recipe, Tracker, Verdict};
use crate::verdict_copy::{AuditSummary, Risk};

/// The share of planted copies the tests must catch. 1 means all of them.
pub const MIN_MUTATION_SCORE: f64 = 1.0;

/// The checks of one version. Given a recipe, say which checks fail on it. An empty list means every
/// check passes. A closure `Fn(&Recipe) -> Vec<String>` is a suite too.
pub trait Checks {
    /// Names of the checks that fail on this recipe, in a stable order.
    fn failing(&self, recipe: &Recipe) -> Vec<String>;
}

impl<F: Fn(&Recipe) -> Vec<String>> Checks for F {
    fn failing(&self, recipe: &Recipe) -> Vec<String> {
        self(recipe)
    }
}

/// One check: run the recipe on a fixture and compare with the outcome it must give.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub fixture: Fixture,
    pub expected: Outcome,
}

/// A small reference suite of [`Check`]s.
#[derive(Debug, Clone, Default)]
pub struct CheckSet {
    checks: Vec<Check>,
}

impl CheckSet {
    pub fn new(checks: Vec<Check>) -> CheckSet {
        CheckSet { checks }
    }

    /// Build the suite from the recipe the owner approved: each fixture must give what the approved
    /// recipe gives now. Used for the reference suite in tests; a real suite is written by the Builder.
    pub fn recorded(approved: &Recipe, fixtures: Vec<(String, Fixture)>) -> CheckSet {
        CheckSet {
            checks: fixtures
                .into_iter()
                .map(|(name, fixture)| {
                    let expected = run(approved, &fixture);
                    Check {
                        name,
                        fixture,
                        expected,
                    }
                })
                .collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.checks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.checks.is_empty()
    }
}

impl Checks for CheckSet {
    fn failing(&self, recipe: &Recipe) -> Vec<String> {
        self.checks
            .iter()
            .filter(|c| run(recipe, &c.fixture) != c.expected)
            .map(|c| c.name.clone())
            .collect()
    }
}

/// What happened to one planted copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyResult {
    /// The defect id, unique in one plan.
    pub id: String,
    pub class: Class,
    pub verdict: Verdict,
    /// The checks that failed on this copy. Empty exactly when the copy was missed.
    pub failed: Vec<String>,
}

/// The result of one scoring pass. Only [`score`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Score {
    results: Vec<CopyResult>,
    baseline_failures: Vec<String>,
}

impl Score {
    /// One result per planted copy, in the order the defects are planted.
    pub fn results(&self) -> &[CopyResult] {
        &self.results
    }

    pub fn planted(&self) -> u32 {
        self.results.len() as u32
    }

    pub fn caught(&self) -> u32 {
        self.count(Verdict::Caught)
    }

    pub fn missed(&self) -> u32 {
        self.count(Verdict::Missed)
    }

    fn count(&self, verdict: Verdict) -> u32 {
        self.results.iter().filter(|r| r.verdict == verdict).count() as u32
    }

    /// The copies the tests did not notice.
    pub fn survivors(&self) -> Vec<&CopyResult> {
        self.results
            .iter()
            .filter(|r| r.verdict == Verdict::Missed)
            .collect()
    }

    /// Checks that failed on the original recipe. A good suite has none.
    pub fn baseline_failures(&self) -> &[String] {
        &self.baseline_failures
    }

    /// Caught divided by planted. Zero when nothing was planted.
    pub fn ratio(&self) -> f64 {
        if self.results.is_empty() {
            0.0
        } else {
            f64::from(self.caught()) / f64::from(self.planted())
        }
    }

    /// The counts as a plain line, for example "26 of 26 caught".
    pub fn counts_line(&self) -> String {
        format!("{} of {} caught", self.caught(), self.planted())
    }

    /// The input of the owner's verdict text ([`crate::owner_lines`]). Each missed copy adds the
    /// business risk of its class. A suite that fails on the correct recipe adds one risk Reeve
    /// cannot explain yet, so the summary never passes when [`judge`] fails.
    pub fn summary(&self) -> AuditSummary {
        let mut problems: Vec<Risk> = self
            .survivors()
            .iter()
            .map(|r| Risk::from_class(r.class.name()).unwrap_or(Risk::Unexplained))
            .collect();
        if !self.baseline_failures.is_empty() {
            problems.push(Risk::Unexplained);
        }
        AuditSummary {
            planted: self.planted(),
            caught: self.caught(),
            problems,
        }
    }
}

/// Plant every known defect in `original` and run the checks on every copy. Deterministic: no model,
/// no clock, no random choice.
pub fn score(original: &Recipe, checks: &dyn Checks) -> Score {
    let baseline_failures = checks.failing(original);
    let mut tracker = Tracker::new(plant(original));
    let mut results = Vec::new();
    let planted: Vec<_> = tracker.planted().to_vec();
    for copy in planted {
        let failed = checks.failing(&copy.recipe);
        let verdict = if failed.is_empty() {
            Verdict::Missed
        } else {
            Verdict::Caught
        };
        tracker.record(&copy.id, verdict);
        results.push(CopyResult {
            id: copy.id,
            class: copy.class,
            verdict,
            failed,
        });
    }
    debug_assert!(tracker.complete(), "every planted copy gets a verdict");
    Score {
        results,
        baseline_failures,
    }
}

/// Why the gate said no.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailReason {
    /// Nothing was planted, so nothing was checked.
    NothingPlanted,
    /// These planted copies passed every check.
    Survivors(Vec<String>),
    /// These checks fail on the correct recipe, so their results mean nothing.
    FailsOnOriginal(Vec<String>),
}

/// The gate's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Judgement {
    Pass,
    Fail(Vec<FailReason>),
}

impl Judgement {
    pub fn passed(&self) -> bool {
        matches!(self, Judgement::Pass)
    }
}

/// The T-VF-805 gate. Pass needs the ratio to reach [`MIN_MUTATION_SCORE`], at least one planted
/// copy, and a suite that is quiet on the original recipe. Every reason is listed, not only the first.
pub fn judge(score: &Score) -> Judgement {
    let mut reasons = Vec::new();
    if score.planted() == 0 {
        reasons.push(FailReason::NothingPlanted);
    } else if score.ratio() < MIN_MUTATION_SCORE {
        reasons.push(FailReason::Survivors(
            score.survivors().iter().map(|r| r.id.clone()).collect(),
        ));
    }
    if !score.baseline_failures().is_empty() {
        reasons.push(FailReason::FailsOnOriginal(
            score.baseline_failures().to_vec(),
        ));
    }
    if reasons.is_empty() {
        Judgement::Pass
    } else {
        Judgement::Fail(reasons)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_planted_is_a_fail_not_a_pass() {
        let empty = Score {
            results: Vec::new(),
            baseline_failures: Vec::new(),
        };
        assert_eq!(empty.ratio(), 0.0);
        assert_eq!(
            judge(&empty),
            Judgement::Fail(vec![FailReason::NothingPlanted])
        );
        assert!(!empty.summary().passed());
    }
}
