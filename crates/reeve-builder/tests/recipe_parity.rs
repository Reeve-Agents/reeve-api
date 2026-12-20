//! T-AG-807: the compiled Rust candidate makes the same reminder decisions as the TypeScript rent
//! reminder rule on the boarding-house fixture. The expected answers are in
//! `recipe-parity/cases.json`, written by `packages/crew/test/recipe-parity.test.ts` from the
//! TypeScript rule itself. Only the clock is faked: every date is fixed text.

use reeve_builder::candidate::{compile_recipes, Bill, Candidate, Decision};
use reeve_builder::codegen::cards::Recipe;
use reeve_builder::codegen::Date;
use serde_json::Value;
use std::path::PathBuf;

fn repo(path: &str) -> Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn recipes_of(set: &Value) -> Vec<Recipe> {
    set["recipes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| Recipe {
            name: r["name"].as_str().unwrap().into(),
            audience: "tenants".into(),
            conditions: r["conditions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c.as_str().unwrap().into())
                .collect(),
        })
        .collect()
}

fn remind(c: &Candidate, due: Date, paid: bool, offset: i64) -> bool {
    let bill = Bill {
        due,
        paid,
        balance_minor: if paid { 0 } else { 1_500_000 },
    };
    matches!(
        c.decide(&bill, Date::from_days(due.to_days() + offset)),
        Decision::Remind { .. }
    )
}

#[test]
fn same_reminder_decisions_as_typescript_on_every_bill_and_day() {
    let fixture = repo("docs/06-design/rnd/fixtures/recipe-parity/cases.json");
    let sets = fixture["sets"].as_array().unwrap();
    assert!(sets.len() >= 2, "fixture shrank");
    let mut checked = 0;
    for set in sets {
        let candidate = compile_recipes(&recipes_of(set)).unwrap();
        // One rule per confirmed recipe (1 to 1).
        assert_eq!(
            candidate.rules.len(),
            set["recipes"].as_array().unwrap().len()
        );
        for case in set["cases"].as_array().unwrap() {
            let due = Date::parse(case["due"].as_str().unwrap()).unwrap();
            let paid = case["paid"].as_bool().unwrap();
            let (from, to) = (case["from"].as_i64().unwrap(), case["to"].as_i64().unwrap());
            let expected: Vec<i64> = case["remind_on"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_i64().unwrap())
                .collect();
            for offset in from..=to {
                assert_eq!(
                    remind(&candidate, due, paid, offset),
                    expected.contains(&offset),
                    "{} due {due} paid {paid} day {offset}",
                    set["name"]
                );
                checked += 1;
            }
        }
    }
    assert!(checked >= 400, "only {checked} decisions compared");
}

#[test]
fn the_candidate_built_from_the_rulebook_card_matches_the_fixture_recipes() {
    // Build the recipes from the approved rulebook card itself, not from the fixture file.
    let rulebook = repo("fixtures/kos-melati/rulebook.json");
    let card = rulebook["cards"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "R2")
        .unwrap();
    let days: Vec<i64> = card["days_after_due"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d.as_i64().unwrap())
        .collect();
    let recipes: Vec<Recipe> = days
        .iter()
        .map(|n| Recipe {
            name: format!("Reminder day {n}"),
            audience: "tenants".into(),
            conditions: vec![
                match n {
                    3 => "3 days late",
                    10 => "10 days late",
                    other => panic!("no phrase for day {other}"),
                }
                .into(),
                "still unpaid".into(),
            ],
        })
        .collect();
    let from_rulebook = compile_recipes(&recipes).unwrap();
    let fixture = repo("docs/06-design/rnd/fixtures/recipe-parity/cases.json");
    let from_fixture = compile_recipes(&recipes_of(&fixture["sets"][0])).unwrap();
    assert_eq!(from_rulebook, from_fixture);
    assert_eq!(
        from_rulebook.outline(),
        [
            "RC-reminder-day-3: day_from_due:3 + unpaid",
            "RC-reminder-day-10: day_from_due:10 + unpaid"
        ]
    );
}
