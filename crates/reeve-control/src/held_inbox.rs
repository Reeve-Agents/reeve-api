//! The held message card (T-CT-807, BP-12.3.2.2, F-CT-07, F-DC-03, SEQ-CT-07).
//!
//! A message that failed its checks twice is never sent (BR-012). It waits in the owner's held inbox
//! as one P2 decision message: "This message needs your look." The card shows the exact message and,
//! in plain words, what is wrong with it. The owner can edit it, skip it, send nothing, or ask for an
//! explanation first. If nobody answers, the safe default is to skip it, 24 hours after it was held.
//!
//! This module is data and copy only, so any screen can draw it later (decision D-07 is still
//! open). It does not know the retry flow: the caller passes the message and the violations as plain
//! text, which keeps this crate free of other crates. Nothing here calls a clock, a network or a
//! model.

use crate::p2_defs::{check, Choice, OnSilence, P2Template, Undo, JARGON};

/// The name steps use to find this card.
pub const CARD_NAME: &str = "held_message";
/// The headline the owner reads.
pub const CARD_TITLE: &str = "This message needs your look";
/// Said when a violation has no plain words of its own.
pub const GENERIC_VIOLATION: &str = "A check set in your rulebook was not met.";
/// How long the card waits before the safe default applies.
pub const DEFAULT_AFTER: &str = "24 hours after it was held";

/// The four answers the owner can give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldAnswer {
    /// Change the words, then the message is checked again from the start.
    Edit,
    /// Skip this one message. Everything else in the run goes on.
    Skip,
    /// Send nothing in this run at all.
    SendNothing,
    /// Show a plain explanation first, then ask again.
    ExplainFirst,
}

impl HeldAnswer {
    /// The button label.
    pub fn label(self) -> &'static str {
        match self {
            HeldAnswer::Edit => "Edit it",
            HeldAnswer::Skip => "Skip this message",
            HeldAnswer::SendNothing => "Send nothing",
            HeldAnswer::ExplainFirst => "Explain first",
        }
    }
}

/// What the owner sees for one held message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldMessageCard {
    pub template: P2Template,
    /// The exact message, as it failed. Shown as is, never rewritten.
    pub message: String,
    /// What is wrong with it, one plain sentence each, never empty.
    pub violations: Vec<String>,
}

impl HeldMessageCard {
    /// What happens when the owner says nothing for [`DEFAULT_AFTER`].
    pub fn answer_on_silence(&self) -> HeldAnswer {
        match self.template.on_silence {
            OnSilence::Skip => HeldAnswer::Skip,
            // A card that waits forever would leave the message in limbo: treat it as the safe skip.
            OnSilence::Wait => HeldAnswer::Skip,
            // A held message that fails its checks never goes ahead by itself.
            OnSilence::Proceed => HeldAnswer::Skip,
        }
    }
}

fn choice(answer: HeldAnswer, recommended: bool) -> Choice {
    Choice {
        label: answer.label().to_string(),
        recommended,
    }
}

/// One sentence per violation. A blank one, or one that is only a rule code, becomes
/// [`GENERIC_VIOLATION`], so the owner never reads a bare code.
fn plain(v: &str) -> String {
    let t = v.trim();
    let is_code = t.len() <= 4
        && t.starts_with(['R', 'r'])
        && t.len() > 1
        && t[1..].chars().all(|c| c.is_ascii_digit());
    if t.is_empty() || is_code {
        GENERIC_VIOLATION.to_string()
    } else {
        t.to_string()
    }
}

/// Build the card for one held message. `violations` are the plain-word problems, in order.
pub fn held_message_card(message: &str, violations: &[String]) -> HeldMessageCard {
    let mut violations: Vec<String> = violations.iter().map(|v| plain(v)).collect();
    if violations.is_empty() {
        violations.push(GENERIC_VIOLATION.to_string());
    }
    HeldMessageCard {
        template: P2Template {
            name: CARD_NAME.to_string(),
            question: format!("{CARD_TITLE}. Edit it, skip it, or send nothing?"),
            choices: vec![
                choice(HeldAnswer::Edit, false),
                choice(HeldAnswer::Skip, true),
                choice(HeldAnswer::SendNothing, false),
                choice(HeldAnswer::ExplainFirst, false),
            ],
            reason: "Skipping is safe: nobody receives a message that broke your rules, and the rest of the run goes on.".to_string(),
            impact: "This message is not sent. Skipping leaves everything else in the run as it is.".to_string(),
            risk: "The person may not hear from you this time.".to_string(),
            cost: "free".to_string(),
            explain_first: "Reeve wrote this message twice and your rules stopped it both times, so it was never sent. The reasons are listed below it.".to_string(),
            on_silence: OnSilence::Skip,
            silence_after: DEFAULT_AFTER.to_string(),
            undo: Undo::No,
        },
        message: message.to_string(),
        violations,
    }
}

/// Problems with a card, in plain words. Empty means it is valid. The Auditor expects this to be
/// empty for every held message.
pub fn check_card(card: &HeldMessageCard) -> Vec<String> {
    let mut bad = check(&card.template);
    if card.message.trim().is_empty() {
        bad.push("the exact message must be shown".to_string());
    }
    if card.violations.is_empty() || card.violations.iter().any(|v| v.trim().is_empty()) {
        bad.push("every violation needs plain words".to_string());
    }
    for v in &card.violations {
        let low = v.to_lowercase();
        if let Some(w) = JARGON
            .iter()
            .find(|w| low.split(|c: char| !c.is_alphanumeric()).any(|x| x == **w))
        {
            bad.push(format!("technical word in a violation: {w}"));
        }
    }
    if card.template.on_silence != OnSilence::Skip {
        bad.push("the default for silence must be skip".to_string());
    }
    let labels: Vec<&str> = card
        .template
        .choices
        .iter()
        .map(|c| c.label.as_str())
        .collect();
    let want = [
        HeldAnswer::Edit,
        HeldAnswer::Skip,
        HeldAnswer::SendNothing,
        HeldAnswer::ExplainFirst,
    ]
    .map(HeldAnswer::label);
    if labels != want {
        bad.push("the options must be edit, skip, send nothing, explain first".to_string());
    }
    let recommended_is_skip = card
        .template
        .choices
        .iter()
        .any(|c| c.recommended && c.label == HeldAnswer::Skip.label());
    if !recommended_is_skip {
        bad.push("skip must be the recommended option".to_string());
    }
    bad
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> HeldMessageCard {
        held_message_card(
            "Halo K01, ada potongan sewa bulan ini.",
            &["Diskon tanpa harga asli tersimpan.".to_string()],
        )
    }

    #[test]
    fn the_card_is_a_valid_p2_message_with_four_options() {
        let c = card();
        assert_eq!(check_card(&c), Vec::<String>::new());
        assert!(c.template.question.starts_with(CARD_TITLE));
        assert_eq!(c.template.choices.len(), 4);
    }

    #[test]
    fn silence_means_skip_after_24_hours() {
        let c = card();
        assert_eq!(c.template.on_silence, OnSilence::Skip);
        assert_eq!(c.answer_on_silence(), HeldAnswer::Skip);
        assert!(c.template.silence_after.starts_with("24 hours"));
    }

    #[test]
    fn exact_message_and_violation_are_shown_unchanged() {
        let c = card();
        assert_eq!(c.message, "Halo K01, ada potongan sewa bulan ini.");
        assert_eq!(c.violations, ["Diskon tanpa harga asli tersimpan."]);
    }

    #[test]
    fn a_bare_code_or_blank_becomes_a_plain_sentence() {
        let c = held_message_card("x", &["R40".into(), "  ".into()]);
        assert_eq!(c.violations, [GENERIC_VIOLATION, GENERIC_VIOLATION]);
        let c = held_message_card("x", &[]);
        assert_eq!(c.violations, [GENERIC_VIOLATION]);
        assert!(check_card(&c).is_empty());
    }

    #[test]
    fn the_checker_finds_each_broken_part() {
        let mut c = card();
        c.template.on_silence = OnSilence::Wait;
        assert!(check_card(&c).iter().any(|p| p.contains("skip")));
        let mut c = card();
        c.message = " ".into();
        assert!(!check_card(&c).is_empty());
        let mut c = card();
        c.violations = vec!["The payload was wrong.".into()];
        assert!(check_card(&c).iter().any(|p| p.contains("technical")));
        let mut c = card();
        c.template.choices[0].recommended = true;
        assert!(!check_card(&c).is_empty());
    }
}
