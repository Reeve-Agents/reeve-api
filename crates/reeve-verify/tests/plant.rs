//! T-VF-804: the Auditor plants known defects into isolated copies of the recipe, and the set matches
//! the TypeScript reference suite. Every value is invented.

use reeve_verify::plant::{
    defects, equivalent_defects, plant, run, sample_fixture, sample_recipe, Class, Tracker, Verdict,
};
use regex::Regex;
use std::collections::BTreeSet;
use std::path::PathBuf;

fn repo(path: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

#[test]
fn the_original_recipe_is_never_touched() {
    let original = sample_recipe();
    let before = original.clone();
    let planted = plant(&original);
    assert_eq!(original, before, "planting only reads the original");
    assert!(planted.iter().all(|p| p.recipe != original));
    // Each copy is its own value: two copies never share a change.
    for (i, a) in planted.iter().enumerate() {
        for b in &planted[i + 1..] {
            assert_ne!(
                a.recipe, b.recipe,
                "{} and {} are the same copy",
                a.id, b.id
            );
        }
    }
}

#[test]
fn the_control_run_sends_to_exactly_the_right_items() {
    let out = run(&sample_recipe(), &sample_fixture());
    let first_day: Vec<&str> = out
        .actions
        .iter()
        .filter(|a| a.day == 1)
        .map(|a| a.item.as_str())
        .collect();
    // Three days late or more, unpaid, not opted out, not reminded, in the group, has an amount,
    // and at most three in one run.
    assert_eq!(first_day, ["A2", "A3", "A9"]);
    assert!(out
        .actions
        .iter()
        .all(|a| a.recipient.starts_with("person-")));
    assert!(out
        .actions
        .iter()
        .all(|a| !a.text.contains("INTERNAL-NOTE")));
    assert!(out
        .actions
        .iter()
        .any(|a| a.needs_approval && a.item == "A3"));
}

#[test]
fn the_set_covers_wrong_amounts_missed_conditions_wrong_recipients_doubled_sends_and_leaks() {
    let recipe = sample_recipe();
    let fixture = sample_fixture();
    let base = run(&recipe, &fixture);
    let planted = plant(&recipe);
    let by = |id: &str| {
        run(
            &planted.iter().find(|p| p.id == id).unwrap().recipe,
            &fixture,
        )
    };

    let amounts = |o: &reeve_verify::plant::Outcome| {
        o.actions.iter().map(|a| a.amount_rp).collect::<Vec<_>>()
    };
    assert_ne!(amounts(&by("wrong_amount")), amounts(&base));

    let paid_reminded = by("missed_condition")
        .actions
        .iter()
        .any(|a| a.item == "A4");
    assert!(paid_reminded, "a paid item gets a reminder");

    let people = |o: &reeve_verify::plant::Outcome| {
        o.actions
            .iter()
            .map(|a| a.recipient.clone())
            .collect::<Vec<_>>()
    };
    assert_ne!(people(&by("wrong_recipient")), people(&base));

    let doubled = by("doubled_send");
    assert_eq!(doubled.actions.len(), base.actions.len() * 2);

    assert!(by("leaked_secret")
        .actions
        .iter()
        .any(|a| a.text.contains("INTERNAL-NOTE-FAKE")));
}

#[test]
fn no_planted_copy_behaves_like_the_original() {
    assert_eq!(
        equivalent_defects(&sample_recipe(), &sample_fixture()),
        Vec::<String>::new(),
        "a defect that changes nothing cannot be caught and would only inflate a score"
    );
}

#[test]
fn every_class_has_at_least_one_defect() {
    let have: BTreeSet<Class> = defects().iter().map(|d| d.class).collect();
    for c in Class::ALL {
        assert!(have.contains(&c), "no defect of class {}", c.name());
    }
}

/// The 21 operators of `docs/06-design/rnd/fixtures/detection/run.ts`, read from the file itself.
fn reference_ops() -> Vec<(String, String)> {
    let text = repo("docs/06-design/rnd/fixtures/detection/run.ts");
    let re = Regex::new(r#"\{ op: "(\w+)", cls: "(\w+)""#).unwrap();
    re.captures_iter(&text)
        .map(|c| (c[1].to_string(), c[2].to_string()))
        .collect()
}

#[test]
fn every_reference_defect_is_planted_with_the_same_class() {
    let reference = reference_ops();
    assert_eq!(
        reference.len(),
        21,
        "the TypeScript reference set changed size"
    );
    let ours = defects();
    for (op, cls) in &reference {
        let d = ours
            .iter()
            .find(|d| d.op == op)
            .unwrap_or_else(|| panic!("reference defect {op} is not planted"));
        assert_eq!(d.class.name(), cls, "{op} has another class");
        assert!(d.reference, "{op} should be marked as a reference defect");
    }
    let names: BTreeSet<&str> = reference.iter().map(|(o, _)| o.as_str()).collect();
    for d in ours.iter().filter(|d| d.reference) {
        assert!(
            names.contains(d.op),
            "{} is marked reference but is not in run.ts",
            d.op
        );
    }
}

#[test]
fn every_reference_mutant_kind_has_a_rust_class() {
    let text = repo("packages/auditor/src/mutate.ts");
    let line = text
        .lines()
        .find(|l| l.contains("export const MUTANT_KINDS"))
        .expect("MUTANT_KINDS is in mutate.ts");
    let re = Regex::new(r#""(\w+)""#).unwrap();
    let kinds: Vec<String> = re
        .captures_iter(line.split('=').nth(1).unwrap())
        .map(|c| c[1].to_string())
        .collect();
    assert_eq!(kinds.len(), 6, "the TypeScript kinds changed");
    let have: BTreeSet<&str> = defects().iter().map(|d| d.class.name()).collect();
    for k in &kinds {
        assert!(have.contains(k.as_str()), "no planted defect of kind {k}");
    }
}

#[test]
fn the_tracker_follows_every_planted_copy() {
    let planted = plant(&sample_recipe());
    let total = planted.len();
    assert_eq!(total, 26);
    let mut t = Tracker::new(planted);
    assert!(!t.complete());
    assert_eq!(t.unjudged().len(), total);
    assert!(t.record("wrong_amount", Verdict::Caught));
    assert!(
        !t.record("wrong_amount", Verdict::Missed),
        "one verdict per copy"
    );
    assert!(!t.record("never_planted", Verdict::Caught));
    let ids: Vec<String> = t.planted().iter().map(|p| p.id.clone()).collect();
    for id in &ids {
        t.record(id, Verdict::Missed);
    }
    assert!(t.complete());
    assert_eq!(
        (t.count(Verdict::Caught), t.count(Verdict::Missed)),
        (1, total - 1)
    );
}
