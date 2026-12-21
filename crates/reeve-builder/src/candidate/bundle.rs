//! The candidate as one bundle (T-AG-851): the same frozen bundle and hash path reminders use.
//!
//! The recipe part lists every rule with whole numbers and text only, the code part is the stable
//! outline, and the tests are the generated cases. One changed digit in a fee changes the hash.

use super::cases::Case;
use super::fee::{rounding_name, FeeAmount, FeeRule};
use super::{rule_outline, Candidate};
use reeve_connectors::pinning::Manifest;
use reeve_verify::Bundle;
use serde_json::{json, Value};

fn fee_value(f: &FeeRule) -> Value {
    let amount = match f.amount {
        FeeAmount::Fixed { minor } => json!({"fixed_minor": minor}),
        FeeAmount::Percent {
            basis_points,
            rounding,
        } => {
            json!({"basis_points": basis_points, "rounding": rounding_name(rounding)})
        }
    };
    json!({"id": f.card_id, "amount": amount, "grace_days": f.grace_days, "cap_minor": f.cap_minor})
}

impl Candidate {
    /// The confirmed recipe as JSON with whole numbers only (it has to hash).
    pub fn recipe_value(&self) -> Value {
        json!({
            "reminders": self.rules.iter().map(rule_outline).collect::<Vec<_>>(),
            "fees": self.fees.iter().map(fee_value).collect::<Vec<_>>(),
            "notices": self.notices.iter().map(|n| json!({
                "rule": rule_outline(&n.rule),
                "en": n.en.source(),
                "id": n.id.source(),
            })).collect::<Vec<_>>(),
        })
    }

    /// The four parts of one version: recipe, code outline, test cases and pinned tools.
    pub fn to_bundle(&self, tests: &[Case], tools: Manifest) -> Bundle {
        Bundle {
            recipe: self.recipe_value(),
            code: self.outline().join("\n"),
            tests: tests.iter().map(Case::to_entry).collect(),
            tools,
        }
    }
}
