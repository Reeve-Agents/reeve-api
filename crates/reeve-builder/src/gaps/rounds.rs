//! Clarification rounds that stop as soon as the minimum is known (T-AG-804, BP-11.1.2.3,
//! F-AG-03, F-AG-07).
//!
//! The Builder needs two things before it can draft a recipe: when it happens and who it is
//! for. Everything else (amount, done rule, tone) has a safe default or is decided by code
//! (BR-004), so it is never asked. A whole conversation asks at most three questions.

use super::{rank_gaps, Field, Gap};

/// What the Builder must know before it moves on.
pub const MINIMUM: [Field; 2] = [Field::When, Field::Who];

/// Most questions the owner is ever asked for one request (F-AG-03).
pub const MAX_QUESTIONS: usize = 3;

/// What the Builder does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Ask these questions now, highest impact first.
    Ask(Vec<Gap>),
    /// The minimum is known: move on with no further questions.
    Ready,
    /// The question budget is spent and these fields are still missing. Stop asking and
    /// hand the open fields to the owner as a decision instead of another round.
    CapReached(Vec<Field>),
}

/// One clarification conversation. Feed it the owner's text each time; it remembers how many
/// questions were already spent.
#[derive(Debug, Default)]
pub struct Clarification {
    asked: usize,
}

impl Clarification {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn questions_asked(&self) -> usize {
        self.asked
    }

    /// `text` is the original request plus every answer so far, joined with spaces.
    pub fn next(&mut self, text: &str) -> Step {
        let missing: Vec<Gap> = rank_gaps(text)
            .into_iter()
            .filter(|g| MINIMUM.contains(&g.field))
            .collect();
        if missing.is_empty() {
            return Step::Ready;
        }
        let room = MAX_QUESTIONS - self.asked;
        if room == 0 {
            return Step::CapReached(missing.iter().map(|g| g.field).collect());
        }
        let ask: Vec<Gap> = missing.into_iter().take(room).collect();
        self.asked += ask.len();
        Step::Ask(ask)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(step: &Step) -> Vec<Field> {
        match step {
            Step::Ask(gaps) => gaps.iter().map(|g| g.field).collect(),
            _ => vec![],
        }
    }

    #[test]
    fn stops_the_moment_timing_and_group_are_answered() {
        let mut c = Clarification::new();
        let first = c.next("Remind about unpaid rent");
        assert_eq!(fields(&first), [Field::When, Field::Who]);
        // Owner answers both. Amount, done rule and tone are still open, yet nothing more is asked.
        let text = "Remind about unpaid rent. 3 days before the due date. Tenants.";
        assert_eq!(c.next(text), Step::Ready);
        assert_eq!(c.questions_asked(), 2);
    }

    #[test]
    fn never_asks_optional_or_defaultable_fields() {
        for request in [
            "Warn subscribers 3 days before renewal",
            "Tell the team every morning",
            "Handle it",
        ] {
            let mut c = Clarification::new();
            if let Step::Ask(gaps) = c.next(request) {
                assert!(gaps
                    .iter()
                    .all(|g| MINIMUM.contains(&g.field) && !g.optional));
            }
        }
    }

    #[test]
    fn partial_answer_asks_only_what_is_still_missing() {
        let mut c = Clarification::new();
        assert_eq!(fields(&c.next("Handle it")), [Field::When, Field::Who]);
        let step = c.next("Handle it. Customers.");
        assert_eq!(fields(&step), [Field::When]);
        assert_eq!(c.questions_asked(), 3);
        assert_eq!(c.next("Handle it. Customers. Every Monday."), Step::Ready);
    }

    #[test]
    fn question_budget_is_three_even_if_the_owner_never_answers() {
        let mut c = Clarification::new();
        assert_eq!(fields(&c.next("Handle it")).len(), 2);
        assert_eq!(fields(&c.next("Handle it")).len(), 1); // budget left: 1
        assert_eq!(c.questions_asked(), MAX_QUESTIONS);
        assert_eq!(
            c.next("Handle it"),
            Step::CapReached(vec![Field::When, Field::Who])
        );
        assert_eq!(c.questions_asked(), MAX_QUESTIONS);
    }

    #[test]
    fn a_complete_request_asks_nothing() {
        let mut c = Clarification::new();
        assert_eq!(c.next("Every week, message members to renew"), Step::Ready);
        assert_eq!(c.questions_asked(), 0);
    }
}
