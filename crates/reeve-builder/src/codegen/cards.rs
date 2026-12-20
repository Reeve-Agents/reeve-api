//! Rule card and step definitions from a confirmed recipe (T-AG-808, BP-11.3.1.1, F-AG-01,
//! F-PL-01, BR-001, BR-004, BR-005).
//!
//! Plain Rust, no model. The same recipe always gives the same bytes, so the Auditor can
//! compare two runs. Conditions go through `reeve-workflow` (T-WF-803): a phrase it does not
//! know stops the build with a question for the owner instead of a guess.

use reeve_workflow::predicates::{compile, Predicate};
use serde::Serialize;

/// What the owner confirmed. Group names are never personal names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub name: String,
    /// Who it is for, for example "tenants", "subscribers", "customers".
    pub audience: String,
    /// Business wording such as "3 days before due date" or "still unpaid".
    pub conditions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardError {
    EmptyName,
    EmptyAudience,
    NoConditions,
    /// Not in the supported list. Carries the question to show the owner.
    UnknownCondition {
        phrase: String,
        question: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuleCard {
    pub id: String,
    pub title: String,
    pub audience: String,
    pub conditions: Vec<String>,
    /// Never before 08:00 WIB (BR-005).
    pub earliest_send_wib: String,
    /// Every new card starts at "ask" (BR-001).
    pub start_level: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StepDef {
    pub id: String,
    pub kind: String,
    pub detail: String,
    /// True only for wording. Everything else is code.
    pub may_use_model: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Generated {
    pub card: RuleCard,
    pub steps: Vec<StepDef>,
}

/// Stable name for a checked condition. Adding a variant upstream breaks the build here
/// on purpose, so no condition can be missed.
pub fn condition_name(p: Predicate) -> &'static str {
    match p {
        Predicate::ThreeDaysBefore => "three_days_before_due",
        Predicate::DueTomorrow => "due_tomorrow",
        Predicate::DueToday => "due_today",
        Predicate::OneDayLate => "one_day_late",
        Predicate::ThreeDaysLate => "three_days_late",
        Predicate::TenDaysLate => "ten_days_late",
        Predicate::Unpaid => "unpaid",
        Predicate::Paid => "paid",
        Predicate::PositiveBalance => "balance_positive",
        Predicate::ZeroBalance => "balance_zero",
    }
}

pub(crate) fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

fn step(n: usize, kind: &str, detail: &str, may_use_model: bool) -> StepDef {
    StepDef {
        id: format!("S{n}"),
        kind: kind.into(),
        detail: detail.into(),
        may_use_model,
    }
}

/// Builds the card and its steps. Order is fixed: pick people, check each condition, draft
/// the wording, ask the owner, send.
pub fn generate(recipe: &Recipe) -> Result<Generated, CardError> {
    let id_slug = slug(&recipe.name);
    if id_slug.is_empty() {
        return Err(CardError::EmptyName);
    }
    if recipe.audience.trim().is_empty() {
        return Err(CardError::EmptyAudience);
    }
    if recipe.conditions.is_empty() {
        return Err(CardError::NoConditions);
    }
    let mut names = Vec::new();
    for phrase in &recipe.conditions {
        let p = compile(phrase).map_err(|q| CardError::UnknownCondition {
            phrase: phrase.clone(),
            question: q.to_string(),
        })?;
        names.push(condition_name(p).to_string());
    }
    let mut steps = vec![step(1, "select_people", recipe.audience.trim(), false)];
    for name in &names {
        steps.push(step(steps.len() + 1, "check_condition", name, false));
    }
    let n = steps.len();
    steps.push(step(
        n + 1,
        "draft_message",
        "template or capped stub",
        true,
    ));
    steps.push(step(n + 2, "ask_owner", "approve before sending", false));
    steps.push(step(n + 3, "send_message", "not before 08:00 WIB", false));
    Ok(Generated {
        card: RuleCard {
            id: format!("RC-{id_slug}"),
            title: recipe.name.trim().to_string(),
            audience: recipe.audience.trim().to_string(),
            conditions: names,
            earliest_send_wib: "08:00".into(),
            start_level: "ask".into(),
        },
        steps,
    })
}

/// Fixed-order JSON text of the result, for comparing two runs byte for byte.
pub fn to_json(generated: &Generated) -> String {
    serde_json::to_string_pretty(generated).expect("plain data always serializes")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rent() -> Recipe {
        Recipe {
            name: "Rent reminder".into(),
            audience: "tenants".into(),
            conditions: vec!["3 days before due date".into(), "still unpaid".into()],
        }
    }

    const GOLDEN: &str = r#"{
  "card": {
    "id": "RC-rent-reminder",
    "title": "Rent reminder",
    "audience": "tenants",
    "conditions": [
      "three_days_before_due",
      "unpaid"
    ],
    "earliest_send_wib": "08:00",
    "start_level": "ask"
  },
  "steps": [
    {
      "id": "S1",
      "kind": "select_people",
      "detail": "tenants",
      "may_use_model": false
    },
    {
      "id": "S2",
      "kind": "check_condition",
      "detail": "three_days_before_due",
      "may_use_model": false
    },
    {
      "id": "S3",
      "kind": "check_condition",
      "detail": "unpaid",
      "may_use_model": false
    },
    {
      "id": "S4",
      "kind": "draft_message",
      "detail": "template or capped stub",
      "may_use_model": true
    },
    {
      "id": "S5",
      "kind": "ask_owner",
      "detail": "approve before sending",
      "may_use_model": false
    },
    {
      "id": "S6",
      "kind": "send_message",
      "detail": "not before 08:00 WIB",
      "may_use_model": false
    }
  ]
}"#;

    #[test]
    fn two_runs_give_the_same_bytes_and_match_the_golden_text() {
        let a = to_json(&generate(&rent()).unwrap());
        let b = to_json(&generate(&rent()).unwrap());
        assert_eq!(a, b);
        assert_eq!(a, GOLDEN);
    }

    #[test]
    fn other_businesses_get_the_same_shape() {
        let r = Recipe {
            name: "Invoice chase".into(),
            audience: "customers".into(),
            conditions: vec!["3 days late".into(), "balance is positive".into()],
        };
        let g = generate(&r).unwrap();
        assert_eq!(g.card.id, "RC-invoice-chase");
        assert_eq!(g.steps.len(), 6);
        assert_eq!(g.card.start_level, "ask");
    }

    #[test]
    fn only_wording_may_use_a_model() {
        let g = generate(&rent()).unwrap();
        let model: Vec<&str> = g
            .steps
            .iter()
            .filter(|s| s.may_use_model)
            .map(|s| s.kind.as_str())
            .collect();
        assert_eq!(model, ["draft_message"]);
    }

    #[test]
    fn unknown_condition_stops_with_a_question() {
        let mut r = rent();
        r.conditions.push("when the moon is full".into());
        match generate(&r) {
            Err(CardError::UnknownCondition { phrase, question }) => {
                assert_eq!(phrase, "when the moon is full");
                assert!(question.contains("condition"));
            }
            other => panic!("expected refusal, got {other:?}"),
        }
    }

    #[test]
    fn incomplete_recipes_are_refused() {
        let mut r = rent();
        r.name = "  ".into();
        assert_eq!(generate(&r), Err(CardError::EmptyName));
        let mut r = rent();
        r.audience.clear();
        assert_eq!(generate(&r), Err(CardError::EmptyAudience));
        let mut r = rent();
        r.conditions.clear();
        assert_eq!(generate(&r), Err(CardError::NoConditions));
    }
}
