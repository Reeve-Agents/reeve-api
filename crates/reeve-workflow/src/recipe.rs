//! Typed schedule and business conditions. Evaluation makes no model calls.
use crate::predicates::{evaluate, Facts, Predicate};
use crate::triggers::{validate, Refusal, Trigger};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TriggerBlock {
    pub trigger: Trigger,
    pub all: Vec<Predicate>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RecipeError {
    InvalidTrigger(Refusal),
    NoConditions,
}

impl TriggerBlock {
    pub fn validate(&self) -> Result<(), RecipeError> {
        validate(&self.trigger).map_err(RecipeError::InvalidTrigger)?;
        if self.all.is_empty() {
            return Err(RecipeError::NoConditions);
        }
        Ok(())
    }

    pub fn matches(&self, facts: &Facts) -> Result<bool, RecipeError> {
        self.validate()?;
        Ok(self.all.iter().all(|p| evaluate(*p, facts)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typed_schedule_and_unpaid_three_days_before() {
        let block = TriggerBlock {
            trigger: Trigger::Schedule {
                interval_minutes: 1440,
                minute_wib: 480,
            },
            all: vec![Predicate::Unpaid, Predicate::ThreeDaysBefore],
        };
        let json = serde_json::to_string(&block).unwrap();
        let decoded: TriggerBlock = serde_json::from_str(&json).unwrap();
        assert!(decoded
            .matches(&Facts {
                days_from_due: -3,
                paid: false,
                balance_minor: 1
            })
            .unwrap());
        assert!(!decoded
            .matches(&Facts {
                days_from_due: -3,
                paid: true,
                balance_minor: 0
            })
            .unwrap());
        assert!(!decoded
            .matches(&Facts {
                days_from_due: -2,
                paid: false,
                balance_minor: 1
            })
            .unwrap());
        assert!(serde_json::from_str::<TriggerBlock>(r#"{"trigger":{"Schedule":{"interval_minutes":1440,"minute_wib":480}},"all":["make anything happen"]}"#).is_err());
        assert_eq!(
            TriggerBlock {
                trigger: Trigger::Webhook,
                all: vec![Predicate::Paid]
            }
            .validate(),
            Err(RecipeError::InvalidTrigger(Refusal::ScheduleOnly))
        );
        assert_eq!(
            TriggerBlock {
                trigger: Trigger::Schedule {
                    interval_minutes: 1440,
                    minute_wib: 480
                },
                all: vec![]
            }
            .validate(),
            Err(RecipeError::NoConditions)
        );
    }
}
