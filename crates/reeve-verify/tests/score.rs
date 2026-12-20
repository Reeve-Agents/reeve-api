//! T-VF-806 and T-VF-805: every planted copy gets a caught or missed verdict from plain code, and one
//! survivor fails the audit. Every value is invented. No model is called.

use reeve_verify::plant::{defects, plant, run, sample_fixture, sample_recipe, Fixture, Recipe};
use reeve_verify::{
    judge, owner_lines, score, CheckSet, Checks, FailReason, Judgement, Lang, Risk, Verdict,
    MIN_MUTATION_SCORE,
};

fn full_suite() -> CheckSet {
    CheckSet::recorded(
        &sample_recipe(),
        vec![("the reminder run".to_string(), sample_fixture())],
    )
}

/// A fixture with nothing to remind about: it cannot see most mistakes.
fn quiet_fixture() -> Fixture {
    let mut f = sample_fixture();
    f.items.clear();
    f
}

#[test]
fn a_full_suite_catches_every_planted_copy() {
    let s = score(&sample_recipe(), &full_suite());
    let total = defects().len() as u32;
    assert!(total > 0);
    assert_eq!(s.planted(), total);
    assert_eq!(s.caught(), total, "missed: {:?}", s.survivors());
    assert_eq!(s.missed(), 0);
    assert_eq!(s.counts_line(), format!("{total} of {total} caught"));
    assert_eq!(s.ratio(), 1.0);
    assert!(s.baseline_failures().is_empty());
    assert_eq!(judge(&s), Judgement::Pass);
}

#[test]
fn the_same_input_gives_the_same_score_every_time() {
    let a = score(&sample_recipe(), &full_suite());
    let b = score(&sample_recipe(), &full_suite());
    assert_eq!(a, b);
    let weak = CheckSet::recorded(&sample_recipe(), vec![("quiet".into(), quiet_fixture())]);
    assert_eq!(
        score(&sample_recipe(), &weak),
        score(&sample_recipe(), &weak)
    );
}

#[test]
fn results_follow_the_planting_order_and_name_the_failing_check() {
    let s = score(&sample_recipe(), &full_suite());
    let ids: Vec<&str> = s.results().iter().map(|r| r.id.as_str()).collect();
    let planted: Vec<String> = plant(&sample_recipe()).into_iter().map(|p| p.id).collect();
    assert_eq!(ids, planted);
    for r in s.results() {
        assert_eq!(r.verdict, Verdict::Caught);
        assert_eq!(r.failed, vec!["the reminder run".to_string()], "{}", r.id);
    }
}

#[test]
fn a_verdict_follows_only_the_checks_never_a_claim() {
    // Recompute each verdict from plain `run` and compare: the score is nothing more than this.
    let suite = full_suite();
    let s = score(&sample_recipe(), &suite);
    let base = run(&sample_recipe(), &sample_fixture());
    for (r, p) in s.results().iter().zip(plant(&sample_recipe())) {
        let differs = run(&p.recipe, &sample_fixture()) != base;
        assert_eq!(r.verdict == Verdict::Caught, differs, "{}", r.id);
        assert_eq!(r.failed.is_empty(), r.verdict == Verdict::Missed);
    }
}

#[test]
fn a_weak_suite_misses_planted_copies_and_fails_the_gate() {
    let weak = CheckSet::recorded(&sample_recipe(), vec![("quiet".into(), quiet_fixture())]);
    let s = score(&sample_recipe(), &weak);
    assert!(s.missed() > 0, "a suite with nothing to look at must miss");
    assert!(s.caught() < s.planted());
    assert!(s.ratio() < MIN_MUTATION_SCORE);
    let Judgement::Fail(reasons) = judge(&s) else {
        panic!("a weak suite must fail");
    };
    let survivors: Vec<String> = s.survivors().iter().map(|r| r.id.clone()).collect();
    assert_eq!(reasons, vec![FailReason::Survivors(survivors)]);
}

#[test]
fn one_surviving_copy_forces_the_overall_fail() {
    let full = full_suite();
    let target = plant(&sample_recipe())
        .into_iter()
        .find(|p| p.id == "threshold_up")
        .expect("the reference set has threshold_up")
        .recipe;
    // Same strong suite, except that it goes blind on exactly one planted copy.
    let one_blind = move |r: &Recipe| -> Vec<String> {
        if *r == target {
            Vec::new()
        } else {
            full.failing(r)
        }
    };
    let s = score(&sample_recipe(), &one_blind);
    assert_eq!(s.missed(), 1);
    assert_eq!(s.caught(), s.planted() - 1);
    assert_eq!(
        judge(&s),
        Judgement::Fail(vec![FailReason::Survivors(vec!["threshold_up".into()])])
    );
}

#[test]
fn no_checks_at_all_catches_nothing() {
    let s = score(&sample_recipe(), &CheckSet::default());
    assert_eq!(s.caught(), 0);
    assert_eq!(s.missed(), s.planted());
    assert!(!judge(&s).passed());
}

#[test]
fn a_suite_that_fails_on_the_correct_recipe_does_not_pass() {
    // It "catches" all 26 copies, but only because it complains about everything.
    let always_fails = |_: &Recipe| vec!["always red".to_string()];
    let s = score(&sample_recipe(), &always_fails);
    assert_eq!(s.caught(), s.planted());
    assert_eq!(s.baseline_failures(), ["always red".to_string()]);
    assert_eq!(
        judge(&s),
        Judgement::Fail(vec![FailReason::FailsOnOriginal(vec!["always red".into()])])
    );
    assert!(!s.summary().passed());
}

#[test]
fn every_reason_is_listed_when_there_is_more_than_one() {
    let nothing_fails_on_copies = |r: &Recipe| {
        if *r == sample_recipe() {
            vec!["red on the original".to_string()]
        } else {
            Vec::new()
        }
    };
    let s = score(&sample_recipe(), &nothing_fails_on_copies);
    let Judgement::Fail(reasons) = judge(&s) else {
        panic!("must fail");
    };
    assert_eq!(reasons.len(), 2);
    assert!(matches!(reasons[0], FailReason::Survivors(_)));
    assert!(matches!(reasons[1], FailReason::FailsOnOriginal(_)));
}

#[test]
fn the_summary_agrees_with_the_gate_in_every_case() {
    let weak = CheckSet::recorded(&sample_recipe(), vec![("quiet".into(), quiet_fixture())]);
    let always_fails = |_: &Recipe| vec!["red".to_string()];
    let suites: Vec<Box<dyn Checks>> = vec![
        Box::new(full_suite()),
        Box::new(weak),
        Box::new(CheckSet::default()),
        Box::new(always_fails),
    ];
    for suite in &suites {
        let s = score(&sample_recipe(), suite.as_ref());
        assert_eq!(s.summary().passed(), judge(&s).passed());
        assert_eq!(s.summary().planted, s.planted());
        assert_eq!(s.summary().caught, s.caught());
    }
}

#[test]
fn the_owner_text_uses_the_real_counts_and_a_risk_per_survivor() {
    let s = score(&sample_recipe(), &full_suite());
    let total = s.planted();
    assert_eq!(
        owner_lines(&s.summary(), Lang::English),
        vec![format!(
            "Checked by a separate checker: {total} of {total} test mistakes caught"
        )]
    );

    let weak = CheckSet::recorded(&sample_recipe(), vec![("quiet".into(), quiet_fixture())]);
    let s = score(&sample_recipe(), &weak);
    let summary = s.summary();
    assert_eq!(summary.problems.len() as u32, s.missed());
    assert!(!summary.problems.contains(&Risk::Unexplained));
    let lines = owner_lines(&summary, Lang::English);
    assert!(lines[0].contains(&format!("{} of {}", s.caught(), s.planted())));
    assert!(lines.len() > 1, "a fail names at least one business risk");
}
