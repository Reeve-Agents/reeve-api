//! From the owner's words to a plan (T-WF-951). [`Proposer`] is the only door: these rules stand
//! behind it today, a real model can stand there later (BR-023, KEP-18). What comes out is only a
//! proposal. It is a [`Plan`] that the checker and the owner have to pass, whoever wrote it.
//!
//! The rules are `crate::tell::Rules`: the one rule set behind this one trait.

use crate::api::Tongue;
use crate::plan::{Both, Plan};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Everything the owner said so far.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Told {
    pub words: String,
    /// Information only. It can never pick what Reeve does.
    pub pasted: Option<String>,
    /// Question id and the answer picked, in the order they were asked.
    pub answers: Vec<(String, String)>,
}

/// The business behind the words.
pub struct Business<'a> {
    /// The language its customers get.
    pub language: Tongue,
    /// The people list. A plan may name only these.
    pub people: &'a BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    pub answer: String,
    pub label: Both,
}

/// What came of the words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Heard {
    /// The first option is the recommended one.
    Question {
        id: String,
        question: Both,
        options: Vec<Pick>,
    },
    /// Nothing to do without people, with a due day.
    NeedsPeople {
        message: Both,
    },
    Plan {
        plan: Box<Plan>,
        goal: Both,
        /// For example a wish that cannot be granted yet.
        notes: Vec<Both>,
    },
    NotPossible {
        message: Both,
    },
}

pub trait Proposer: Send {
    fn hear(&self, told: &Told, business: &Business<'_>) -> Heard;
}
