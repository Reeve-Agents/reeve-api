//! A linear reminder recipe description. This is not an execution or approval system.
use crate::limits::ActionClass;
use crate::p2_defs::{template_for, unbound, Binding, P2Template};
use reeve_workflow::copy::{Step, ORDER};

#[derive(Debug, Clone)]
pub struct RecipeSteps {
    pub steps: Vec<Step>,
    pub ask: Option<P2Template>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum InvalidRecipe {
    WrongOrder,
    MissingOrInvalidAsk,
}

impl RecipeSteps {
    pub fn reminder(subject: &str) -> Self {
        Self {
            steps: ORDER.to_vec(),
            ask: Some(template_for(ActionClass::OutboundMessage, subject)),
        }
    }

    /// Only the known six-step linear path is accepted. Branches and outbox-only
    /// recipes are not supported. A template is not proof of owner approval.
    pub fn validate(&self) -> Result<(), InvalidRecipe> {
        if self.steps.as_slice() != ORDER {
            return Err(InvalidRecipe::WrongOrder);
        }
        let bindings = [Binding {
            step: "ask_before_sending".into(),
            template: self.ask.clone(),
        }];
        if !unbound(&bindings).is_empty()
            || self
                .ask
                .as_ref()
                .is_none_or(|t| t.name != "outbound_message")
        {
            return Err(InvalidRecipe::MissingOrInvalidAsk);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reeve_workflow::copy::Locale;
    #[test]
    fn ordered_recipe_has_bilingual_labels_and_ask() {
        let recipe = RecipeSteps::reminder("invoice reminders");
        assert_eq!(recipe.validate(), Ok(()));
        for step in recipe.steps {
            assert!(!step.label(Locale::En).is_empty());
            assert!(!step.label(Locale::Id).is_empty());
        }
    }
    #[test]
    fn rejects_unguarded_or_reordered_write() {
        let mut recipe = RecipeSteps::reminder("bill reminders");
        recipe.steps.retain(|step| *step != Step::AskBeforeSending);
        assert_eq!(recipe.validate(), Err(InvalidRecipe::WrongOrder));
        let mut recipe = RecipeSteps::reminder("bill reminders");
        recipe.steps.swap(3, 4);
        assert_eq!(recipe.validate(), Err(InvalidRecipe::WrongOrder));
        let mut recipe = RecipeSteps::reminder("bill reminders");
        recipe.ask = None;
        assert_eq!(recipe.validate(), Err(InvalidRecipe::MissingOrInvalidAsk));
        let mut recipe = RecipeSteps::reminder("bill reminders");
        recipe.ask = Some(template_for(ActionClass::Other, "bills"));
        assert_eq!(recipe.validate(), Err(InvalidRecipe::MissingOrInvalidAsk));
    }
}
