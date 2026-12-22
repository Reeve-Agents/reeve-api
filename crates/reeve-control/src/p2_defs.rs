//! Named P2 decision messages for ask-first steps (T-CT-801, BP-11.2.2.2, F-CT-02, F-DC-01).
//!
//! Every step that starts at "ask" (BR-001) needs a decision message the owner can answer in one
//! tap. The shape is the P2 format in `docs/06-design/principles.md`: one plain question, 2 to 4
//! options, exactly one recommended, impact, risk, cost, an "Explain first" choice, a safe default
//! when nobody answers, and an undo note. This module defines that shape, the named template for
//! each kind of step, and an audit that finds any step without a valid template or safe default.
//! Pure data and checks: no clock, no network, no model.

use crate::limits::ActionClass;
use serde::{Deserialize, Serialize};

/// What happens when the owner does not answer. Both choices change nothing outside the business.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnSilence {
    /// Keep the step on hold and ask again at the next check.
    Wait,
    /// Skip the step for this run.
    Skip,
    /// The step goes ahead when the time is up. Only valid while the owner can still undo it
    /// (`Undo::Minutes`), for example a message waiting out its 10-minute window (BR-003).
    Proceed,
}

/// Whether the owner can take the choice back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Undo {
    /// Can be undone for this many minutes.
    Minutes(u32),
    /// Cannot be undone, and the message says so.
    No,
}

/// One button.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub label: String,
    pub recommended: bool,
}

/// A P2 decision message definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct P2Template {
    /// Stable name used by steps, for example `outbound_message`.
    pub name: String,
    pub question: String,
    pub choices: Vec<Choice>,
    pub reason: String,
    pub impact: String,
    pub risk: String,
    pub cost: String,
    /// The plain explanation behind the always-present "Explain first" button.
    pub explain_first: String,
    pub on_silence: OnSilence,
    /// When the default applies, in plain words ("18:00 today").
    pub silence_after: String,
    pub undo: Undo,
}

/// A step of a recipe tied to its decision message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub step: String,
    pub template: Option<P2Template>,
}

pub(crate) const JARGON: [&str; 8] = [
    "api",
    "json",
    "webhook",
    "token",
    "idempotency",
    "payload",
    "endpoint",
    "schema",
];

fn choice(label: &str, recommended: bool) -> Choice {
    Choice {
        label: label.to_string(),
        recommended,
    }
}

/// The named template for a class of step. `subject` is the owner's own noun, for example
/// "rent reminders", "invoice reminders" or "stock alerts".
pub fn template_for(class: ActionClass, subject: &str) -> P2Template {
    let (name, question, ok, impact, risk, undo) = match class {
        ActionClass::OutboundMessage => (
            "outbound_message",
            format!("Send {subject}?"),
            "Send now",
            format!("People outside your business will read the {subject} you approve."),
            "Someone may already have settled it; Reeve skips anyone you marked as done."
                .to_string(),
            Undo::Minutes(10),
        ),
        ActionClass::MoneyChange => (
            "money_change",
            format!("Apply the money change for {subject}?"),
            "Apply it",
            format!("The amounts for {subject} change in your records."),
            "A wrong amount is hard to take back, so Reeve shows the exact figure first."
                .to_string(),
            Undo::No,
        ),
        ActionClass::AlwaysAsk => (
            "always_ask",
            format!("Approve this decision for {subject}?"),
            "Approve it",
            format!("A refund, fee or acceptance for {subject} takes effect once you approve."),
            "Reeve never does these on its own, so your answer is always needed.".to_string(),
            Undo::No,
        ),
        ActionClass::Deletion => (
            "deletion",
            format!("Remove the records for {subject}?"),
            "Remove them",
            format!("The records for {subject} leave your active list."),
            "Removed records cannot be restored from this screen.".to_string(),
            Undo::No,
        ),
        ActionClass::Other => (
            "other_step",
            format!("Run the step for {subject}?"),
            "Run it",
            format!("Reeve prepares {subject} and nothing leaves your business."),
            "Low: the result is a draft you can check.".to_string(),
            Undo::Minutes(60),
        ),
    };
    P2Template {
        name: name.to_string(),
        question,
        choices: vec![
            choice(ok, true),
            choice("Wait", false),
            choice("Let me edit", false),
        ],
        reason: "It follows your own rules and starts safely.".to_string(),
        impact,
        risk,
        cost: "free".to_string(),
        explain_first: format!("Reeve asks first because this step touches {subject}."),
        on_silence: OnSilence::Wait,
        silence_after: "18:00 today".to_string(),
        undo,
    }
}

/// Attach a template to every step. Each step is its id and what it does.
pub fn bind_all(steps: &[(&str, ActionClass)], subject: &str) -> Vec<Binding> {
    steps
        .iter()
        .map(|(step, class)| Binding {
            step: (*step).to_string(),
            template: Some(template_for(*class, subject)),
        })
        .collect()
}

/// Problems with one template, in plain words. Empty means it is valid.
pub fn check(t: &P2Template) -> Vec<String> {
    let mut bad = Vec::new();
    let words = t.question.split_whitespace().count();
    if t.question.trim().is_empty() || !t.question.trim_end().ends_with('?') || words >= 20 {
        bad.push("question must be one plain question under 20 words".to_string());
    }
    if !(2..=4).contains(&t.choices.len()) || t.choices.iter().any(|c| c.label.trim().is_empty()) {
        bad.push("2 to 4 options with labels".to_string());
    }
    if t.choices.iter().filter(|c| c.recommended).count() != 1 || t.reason.trim().is_empty() {
        bad.push("exactly one recommended option with a reason".to_string());
    }
    let parts = [
        ("impact", &t.impact),
        ("risk", &t.risk),
        ("cost", &t.cost),
        ("explain first", &t.explain_first),
        ("default time", &t.silence_after),
    ];
    for (what, text) in parts {
        if text.trim().is_empty() {
            bad.push(format!("{what} is empty"));
        }
    }
    if t.on_silence == OnSilence::Proceed && !matches!(t.undo, Undo::Minutes(m) if m > 0) {
        bad.push("going ahead on silence needs an undo window".to_string());
    }
    let mut lines = vec![
        &t.question,
        &t.reason,
        &t.impact,
        &t.risk,
        &t.cost,
        &t.explain_first,
        &t.silence_after,
    ];
    lines.extend(t.choices.iter().map(|c| &c.label));
    let all = lines
        .iter()
        .map(|l| l.to_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    if let Some(w) = JARGON
        .iter()
        .find(|w| all.split(|c: char| !c.is_alphanumeric()).any(|x| x == **w))
    {
        bad.push(format!("technical word: {w}"));
    }
    bad
}

/// Steps with no template or an invalid one. The Auditor expects this to be empty.
pub fn unbound(bindings: &[Binding]) -> Vec<String> {
    bindings
        .iter()
        .filter(|b| b.template.as_ref().is_none_or(|t| !check(t).is_empty()))
        .map(|b| b.step.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLASSES: [ActionClass; 5] = [
        ActionClass::OutboundMessage,
        ActionClass::MoneyChange,
        ActionClass::AlwaysAsk,
        ActionClass::Deletion,
        ActionClass::Other,
    ];

    #[test]
    fn reminder_step_uses_the_named_question() {
        let t = template_for(ActionClass::OutboundMessage, "rent reminders");
        assert_eq!(t.question, "Send rent reminders?");
        assert_eq!(t.name, "outbound_message");
        assert!(check(&t).is_empty());
        assert_eq!(t.cost, "free");
    }

    #[test]
    fn every_class_and_business_gives_a_valid_template() {
        for subject in [
            "rent reminders",
            "invoice reminders",
            "stock alerts",
            "subscription renewals",
        ] {
            for class in CLASSES {
                assert_eq!(check(&template_for(class, subject)), Vec::<String>::new());
            }
        }
    }

    #[test]
    fn no_ask_first_step_lacks_a_template() {
        let steps = [
            ("S4", ActionClass::OutboundMessage),
            ("S5", ActionClass::MoneyChange),
            ("S6", ActionClass::Deletion),
        ];
        let bound = bind_all(&steps, "bills");
        assert!(unbound(&bound).is_empty());
        assert_eq!(bound.len(), steps.len());
    }

    #[test]
    fn missing_or_broken_templates_are_found() {
        let mut bound = bind_all(
            &[("S1", ActionClass::Other), ("S2", ActionClass::Other)],
            "posts",
        );
        bound[0].template = None;
        bound[1].template.as_mut().unwrap().choices[1].recommended = true;
        assert_eq!(unbound(&bound), vec!["S1".to_string(), "S2".to_string()]);
    }

    #[test]
    fn each_rule_of_the_format_is_enforced() {
        let ok = template_for(ActionClass::OutboundMessage, "rent reminders");
        let mut t = ok.clone();
        t.choices.truncate(1);
        assert!(!check(&t).is_empty());
        let mut t = ok.clone();
        t.question = "Send the reminders now to every tenant whose rent is late and who has not answered the last two messages from us?".into();
        assert!(!check(&t).is_empty());
        let mut t = ok.clone();
        t.risk = String::new();
        assert!(!check(&t).is_empty());
        let mut t = ok;
        t.impact = "A webhook fires.".into();
        assert!(check(&t).iter().any(|p| p.contains("technical")));
    }

    #[test]
    fn a_technical_word_is_found_in_every_line_the_owner_reads() {
        type Put = fn(&mut P2Template);
        let lines: [(&str, Put); 4] = [
            ("reason", |t| t.reason = "The webhook is safe.".into()),
            ("cost", |t| t.cost = "One token".into()),
            ("time", |t| t.silence_after = "When the API stops".into()),
            ("button", |t| {
                t.choices[1].label = "Retry the endpoint".into()
            }),
        ];
        for (line, put) in lines {
            let mut t = template_for(ActionClass::OutboundMessage, "rent reminders");
            put(&mut t);
            assert!(!check(&t).is_empty(), "{line}");
        }
    }

    #[test]
    fn silence_never_sends_or_changes_anything() {
        for class in CLASSES {
            let t = template_for(class, "bills");
            assert!(matches!(t.on_silence, OnSilence::Wait | OnSilence::Skip));
        }
    }

    #[test]
    fn money_and_deletion_say_they_cannot_be_undone() {
        assert_eq!(
            template_for(ActionClass::MoneyChange, "bills").undo,
            Undo::No
        );
        assert_eq!(template_for(ActionClass::Deletion, "bills").undo, Undo::No);
    }
}
