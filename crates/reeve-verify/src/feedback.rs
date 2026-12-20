//! T-VF-812: what the Builder is told when an audit fails.
//!
//! The Builder learns **which business check failed**, in plain words: a wrong price, a message to the
//! wrong person, a wrong date. It never learns how the Auditor found the gap. A [`Feedback`] is made
//! only from business risks ([`crate::Risk`]), so the planted-defect names, the mistakes the Auditor
//! planted and the exact test inputs have no way in. If the Builder knew them it could tune its code to
//! the audit instead of fixing the recipe.
//!
//! [`Feedback::release`] adds a second lock: before the payload leaves, it is scanned for every
//! string in a withheld list (planted-defect ids, fixture values, test inputs). A hit blocks the
//! payload.
//!
//! The same feedback fits a rent reminder, an invoice, a bill, a subscription notice or a post.

use crate::verdict_copy::{AuditSummary, Risk};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fmt;

/// One failed business check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The check, as a stable name, for example `WrongAmount`.
    pub check: String,
    /// What can go wrong for the business, in one plain sentence.
    pub what: String,
}

/// What the Builder gets after a failed audit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feedback {
    round: u32,
    problems: Vec<Problem>,
}

/// The payload held back because it contained something that must stay with the Auditor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leak {
    /// The withheld strings that were found.
    pub found: Vec<String>,
}

impl fmt::Display for Leak {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} withheld value(s) in the feedback", self.found.len())
    }
}

impl std::error::Error for Leak {}

impl Feedback {
    /// Feedback for the next build, `round` being the round that will start. Each business risk is
    /// listed once, in the order found. A failure with no known risk is listed as one unexplained
    /// problem, so the Builder is never sent back with nothing to go on.
    pub fn from_summary(summary: &AuditSummary, round: u32) -> Feedback {
        let mut seen = HashSet::new();
        let mut problems: Vec<Problem> = summary
            .problems
            .iter()
            .filter(|r| seen.insert(**r))
            .map(|r| Problem {
                check: format!("{r:?}"),
                what: r.english().to_string(),
            })
            .collect();
        if problems.is_empty() {
            problems.push(Problem {
                check: format!("{:?}", Risk::Unexplained),
                what: Risk::Unexplained.english().to_string(),
            });
        }
        Feedback { round, problems }
    }

    pub fn round(&self) -> u32 {
        self.round
    }

    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// The payload as JSON: `{round, failed: [{check, what}]}`.
    pub fn to_value(&self) -> Value {
        json!({
            "round": self.round,
            "failed": self.problems.iter()
                .map(|p| json!({"check": p.check, "what": p.what}))
                .collect::<Vec<_>>(),
        })
    }

    /// The payload, after a scan for withheld values. A hit returns [`Leak`] and nothing is released.
    pub fn release(&self, withheld: &[String]) -> Result<Value, Leak> {
        let payload = self.to_value();
        let found = leaks(&payload, withheld);
        if found.is_empty() {
            Ok(payload)
        } else {
            Err(Leak { found })
        }
    }
}

/// Every text in the payload: keys and strings. Numbers are skipped: a small number would match by chance.
fn texts(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.to_lowercase()),
        Value::Array(a) => a.iter().for_each(|x| texts(x, out)),
        Value::Object(o) => o.iter().for_each(|(k, x)| {
            out.push(k.to_lowercase());
            texts(x, out);
        }),
        _ => {}
    }
}

/// The withheld values that appear anywhere in the payload, ignoring case. Empty values are skipped.
pub fn leaks(payload: &Value, withheld: &[String]) -> Vec<String> {
    let mut all = Vec::new();
    texts(payload, &mut all);
    withheld
        .iter()
        .filter(|w| !w.trim().is_empty())
        .filter(|w| all.iter().any(|t| t.contains(&w.to_lowercase())))
        .cloned()
        .collect()
}
