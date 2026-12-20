//! Gap coordinator: turns missing business facts into P2 decision cards (T-AG-802, BP-11.1.2,
//! F-AG-03, F-DC-01, SEQ-AG-03).
//!
//! It wraps the clarification rounds (`rounds.rs`): when the request already says when and who,
//! nothing is asked. When a fact is missing, the owner gets one P2 card for that fact only, with
//! a recommended answer taken from the business rules (BR-005 reminders at 3 and 10 days late,
//! never before 08:00 WIB). Tone, amount and done rule are never asked. No model, no network.

use super::rounds::{Clarification, Step, MAX_QUESTIONS};
use super::Field;
use reeve_control::p2_defs::{check, Choice, OnSilence, P2Template, Undo};

/// The owner's own words for the business, so cards never use technical terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wording {
    /// What is sent, for example "rent reminders".
    pub subject: String,
    /// Who receives it, for example "tenants".
    pub people: String,
}

impl Wording {
    pub fn boarding_house() -> Self {
        Self {
            subject: "rent reminders".into(),
            people: "tenants".into(),
        }
    }
}

/// What to show the owner next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Everything needed is known. Zero questions.
    Ready,
    /// One P2 card per missing fact, highest impact first.
    Ask(Vec<Card>),
    /// Three questions are spent and these facts are still open. The owner decides whether to
    /// continue with safe defaults or answer later.
    Hold(Vec<Field>),
}

/// A P2 card plus the fact it asks about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub field: Field,
    pub template: P2Template,
}

fn choice(label: &str, recommended: bool) -> Choice {
    Choice {
        label: label.to_string(),
        recommended,
    }
}

/// The card for one missing fact. Only `When` and `Who` have cards because only those block a
/// build (see `rounds::MINIMUM`). Other fields return `None`.
pub fn card_for(field: Field, wording: &Wording) -> Option<Card> {
    let (name, question, choices, reason) = match field {
        Field::When => (
            "clarify_when",
            format!("When should the {} go out?", wording.subject),
            vec![
                choice("3 days after the due date", true),
                choice("10 days after the due date", false),
                choice("3 days before the due date", false),
                choice("Let me type it", false),
            ],
            "Most owners remind after the due date, and Reeve never sends before 08:00.",
        ),
        Field::Who => (
            "clarify_who",
            format!("Who should get the {}?", wording.subject),
            vec![
                choice(&format!("Only {} who have not paid", wording.people), true),
                choice(&format!("All {}", wording.people), false),
                choice("Let me type it", false),
            ],
            "Reminding only people who still owe keeps the message fair.",
        ),
        _ => return None,
    };
    let template = P2Template {
        name: name.to_string(),
        question,
        choices,
        reason: reason.to_string(),
        impact: format!(
            "This decides when and to whom the {} are prepared.",
            wording.subject
        ),
        risk: "Low: nothing is sent until you approve each message.".to_string(),
        cost: "free".to_string(),
        explain_first: format!(
            "Reeve needs this fact to prepare the {}. It will not guess.",
            wording.subject
        ),
        on_silence: OnSilence::Wait,
        silence_after: "18:00 today".to_string(),
        undo: Undo::Minutes(60),
    };
    debug_assert!(check(&template).is_empty());
    Some(Card { field, template })
}

/// One clarification conversation that speaks in P2 cards.
#[derive(Debug)]
pub struct Coordinator {
    wording: Wording,
    rounds: Clarification,
}

impl Coordinator {
    pub fn new(wording: Wording) -> Self {
        Self {
            wording,
            rounds: Clarification::new(),
        }
    }

    pub fn questions_asked(&self) -> usize {
        self.rounds.questions_asked()
    }

    /// `text` is the request plus every answer so far, joined with spaces.
    pub fn next(&mut self, text: &str) -> Outcome {
        match self.rounds.next(text) {
            Step::Ready => Outcome::Ready,
            Step::CapReached(fields) => Outcome::Hold(fields),
            Step::Ask(gaps) => Outcome::Ask(
                gaps.iter()
                    .filter_map(|g| card_for(g.field, &self.wording))
                    .collect(),
            ),
        }
    }
}

/// The question budget, repeated here so callers need not reach into `rounds`.
pub const BUDGET: usize = MAX_QUESTIONS;

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(prompt: &str) -> Vec<Field> {
        match Coordinator::new(Wording::boarding_house()).next(prompt) {
            Outcome::Ask(cards) => cards.iter().map(|c| c.field).collect(),
            Outcome::Ready => vec![],
            Outcome::Hold(_) => panic!("hold on first round"),
        }
    }

    /// Five ambiguous boarding-house prompts and exactly which facts are missing.
    const AMBIGUOUS: [(&str, &[Field]); 5] = [
        ("Remind tenants about rent", &[Field::When]),
        (
            "Send a reminder about unpaid rent",
            &[Field::When, Field::Who],
        ),
        ("Handle the rent", &[Field::When, Field::Who]),
        ("Every month on the 1st, remind about rent", &[Field::Who]),
        ("Please chase the late payers", &[Field::When, Field::Who]),
    ];

    /// Three complete prompts: zero questions.
    const COMPLETE: [&str; 3] = [
        "Remind tenants 3 days before the due date about rent",
        "On the 1st of every month, message tenants with unpaid rent",
        "Every 3 days after the due date, remind tenants who have not paid",
    ];

    #[test]
    fn ambiguous_prompts_ask_exactly_the_missing_facts() {
        for (prompt, expected) in AMBIGUOUS {
            assert_eq!(asked(prompt), expected, "prompt: {prompt}");
        }
    }

    #[test]
    fn complete_prompts_ask_nothing() {
        for prompt in COMPLETE {
            let mut c = Coordinator::new(Wording::boarding_house());
            assert_eq!(c.next(prompt), Outcome::Ready, "prompt: {prompt}");
            assert_eq!(c.questions_asked(), 0);
        }
    }

    #[test]
    fn every_card_is_a_valid_p2_message_with_one_recommended_answer() {
        for field in [Field::When, Field::Who] {
            let card = card_for(field, &Wording::boarding_house()).unwrap();
            assert!(
                check(&card.template).is_empty(),
                "{:?}",
                check(&card.template)
            );
            assert_eq!(
                card.template
                    .choices
                    .iter()
                    .filter(|c| c.recommended)
                    .count(),
                1
            );
        }
    }

    #[test]
    fn only_blocking_facts_have_cards() {
        for field in [Field::AmountRule, Field::DoneCriteria, Field::Tone] {
            assert!(card_for(field, &Wording::boarding_house()).is_none());
        }
    }

    #[test]
    fn the_recommended_timing_respects_the_rent_rules() {
        let card = card_for(Field::When, &Wording::boarding_house()).unwrap();
        let rec = card
            .template
            .choices
            .iter()
            .find(|c| c.recommended)
            .unwrap();
        assert_eq!(rec.label, "3 days after the due date");
        assert!(card.template.reason.contains("08:00"));
    }

    #[test]
    fn answering_the_card_closes_the_gap_and_cards_use_the_owners_words() {
        let mut c = Coordinator::new(Wording::boarding_house());
        let Outcome::Ask(cards) = c.next("Remind tenants about rent") else {
            panic!("expected a question");
        };
        assert_eq!(cards.len(), 1);
        assert!(cards[0].template.question.contains("rent reminders"));
        let reply = "Remind tenants about rent. 3 days after the due date.";
        assert_eq!(c.next(reply), Outcome::Ready);
        assert_eq!(c.questions_asked(), 1);
    }

    #[test]
    fn the_budget_of_three_questions_holds() {
        let mut c = Coordinator::new(Wording::boarding_house());
        assert!(matches!(c.next("Handle the rent"), Outcome::Ask(v) if v.len() == 2));
        assert!(matches!(c.next("Handle the rent"), Outcome::Ask(v) if v.len() == 1));
        assert_eq!(c.questions_asked(), BUDGET);
        assert!(matches!(c.next("Handle the rent"), Outcome::Hold(_)));
    }
}
