//! A missing or unlinked connector asks the owner; it never silently falls back (T-CN-802, BP-11.2.3.3).
//!
//! When a recipe needs an app the owner has not linked, [`check_linked`] returns a decision card
//! (principle P2): one short question, the options, one recommendation, and a safe default. The safe
//! default is to pause. The mock chat is used only when the owner picks it. A late or missing answer
//! means pause, and "Explain first" shows a short explanation and asks again.

use reeve_workflow::copy::Locale;
use serde::Serialize;

/// How long the card waits for an answer before the default applies, in minutes.
/// Decided by the owner on 2026-12-21: 60 minutes, then the default (pause) applies.
pub const WAIT_MINUTES: u32 = 60;

/// What the owner can pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    UseMock,
    Pause,
    ExplainFirst,
}

/// One button.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Button {
    pub choice: Choice,
    pub label: &'static str,
}

/// The decision card the owner sees, in plain business words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Card {
    pub question: &'static str,
    pub options: Vec<Button>,
    /// Exactly one option, never "Explain first".
    pub recommended: Choice,
    pub reason: &'static str,
    pub impact: &'static str,
    pub risk: &'static str,
    pub cost: &'static str,
    /// What happens when nobody answers within `wait_minutes`.
    pub default: Choice,
    pub wait_minutes: u32,
    pub undo: &'static str,
}

/// The result of checking one connector the recipe needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Availability {
    Linked,
    /// Not linked: the owner must choose. Nothing runs until they do.
    NeedsOwner(Card),
}

/// What happens next after the owner's answer, or after no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The owner chose the mock chat. The test runs with pretend messages only.
    UseMock,
    /// The automation waits. Nothing is sent.
    Pause,
    /// Show the explanation, then ask the same question again.
    Explain(&'static str),
}

/// Check one needed app against the apps the owner linked. Exact match only: no wildcard, no
/// case folding, so a near-miss counts as not linked.
pub fn check_linked(needed: &str, linked: &[&str], locale: Locale) -> Availability {
    if linked.contains(&needed) {
        Availability::Linked
    } else {
        Availability::NeedsOwner(card(locale))
    }
}

/// The owner's answer, or `None` when the time ran out. Only an explicit "use mock" starts the mock.
pub fn decide(answer: Option<Choice>, locale: Locale) -> Outcome {
    match answer {
        Some(Choice::UseMock) => Outcome::UseMock,
        Some(Choice::ExplainFirst) => Outcome::Explain(explanation(locale)),
        Some(Choice::Pause) | None => Outcome::Pause,
    }
}

fn explanation(locale: Locale) -> &'static str {
    match locale {
        Locale::En => "Your chat app is not linked yet. Mock chat is a pretend chat: you can see how the reminders would look, but no real message goes out. Pausing keeps everything as it is until you link your chat app.",
        Locale::Id => "Aplikasi chat Anda belum terhubung. Chat tiruan adalah chat pura-pura: Anda bisa melihat tampilan pengingat, tetapi tidak ada pesan asli yang terkirim. Jeda menjaga semuanya tetap sama sampai Anda menghubungkan aplikasi chat.",
    }
}

fn card(locale: Locale) -> Card {
    let buttons = |a, b, c| {
        vec![
            Button {
                choice: Choice::UseMock,
                label: a,
            },
            Button {
                choice: Choice::Pause,
                label: b,
            },
            Button {
                choice: Choice::ExplainFirst,
                label: c,
            },
        ]
    };
    match locale {
        Locale::En => Card {
            question: "Use mock chat for this test, or pause?",
            options: buttons("Use mock chat", "Pause", "Explain first"),
            recommended: Choice::Pause,
            reason: "Pausing sends nothing and loses nothing.",
            impact: "With mock chat the test runs, but nobody receives a real message.",
            risk: "You might think reminders went out when they did not.",
            cost: "Free.",
            default: Choice::Pause,
            wait_minutes: WAIT_MINUTES,
            undo: "You can link your chat app and run again at any time.",
        },
        Locale::Id => Card {
            question: "Pakai chat tiruan untuk uji coba ini, atau jeda?",
            options: buttons("Pakai chat tiruan", "Jeda", "Jelaskan dulu"),
            recommended: Choice::Pause,
            reason: "Jeda tidak mengirim apa pun dan tidak ada yang hilang.",
            impact:
                "Dengan chat tiruan, uji coba berjalan, tetapi tidak ada yang menerima pesan asli.",
            risk: "Anda bisa mengira pengingat sudah terkirim padahal belum.",
            cost: "Gratis.",
            default: Choice::Pause,
            wait_minutes: WAIT_MINUTES,
            undo: "Anda bisa menghubungkan aplikasi chat dan menjalankan ulang kapan saja.",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reeve_workflow::copy::{contains_jargon, LOCALES};

    fn needs_owner(a: Availability) -> Card {
        match a {
            Availability::NeedsOwner(c) => c,
            Availability::Linked => panic!("expected a card"),
        }
    }

    #[test]
    fn a_linked_app_raises_no_card() {
        assert_eq!(
            check_linked("chat", &["chat", "sheet"], Locale::En),
            Availability::Linked
        );
    }

    #[test]
    fn an_unlinked_app_raises_the_card_with_pause_as_the_safe_default() {
        let c = needs_owner(check_linked("chat", &[], Locale::En));
        assert_eq!(c.question, "Use mock chat for this test, or pause?");
        assert_eq!((c.recommended, c.default), (Choice::Pause, Choice::Pause));
    }

    #[test]
    fn a_near_miss_counts_as_not_linked() {
        for linked in [&["Chat"][..], &["chat "], &["chat*"], &["*"], &[""]] {
            assert!(matches!(
                check_linked("chat", linked, Locale::En),
                Availability::NeedsOwner(_)
            ));
        }
    }

    #[test]
    fn it_never_falls_back_to_mock_without_the_owner_saying_so() {
        assert_eq!(decide(None, Locale::En), Outcome::Pause);
        assert_eq!(decide(Some(Choice::Pause), Locale::En), Outcome::Pause);
        assert!(matches!(
            decide(Some(Choice::ExplainFirst), Locale::En),
            Outcome::Explain(_)
        ));
        assert_eq!(decide(Some(Choice::UseMock), Locale::En), Outcome::UseMock);
    }

    #[test]
    fn the_card_follows_the_decision_message_format() {
        for l in LOCALES {
            let c = needs_owner(check_linked("chat", &[], l));
            assert!(c.question.split_whitespace().count() < 20);
            assert!((2..=4).contains(&c.options.len()));
            assert!(c.options.iter().any(|b| b.choice == Choice::ExplainFirst));
            assert_ne!(c.recommended, Choice::ExplainFirst);
            assert!(c.options.iter().any(|b| b.choice == c.recommended));
            for text in [
                c.question,
                c.reason,
                c.impact,
                c.risk,
                c.cost,
                c.undo,
                explanation(l),
            ] {
                assert_eq!(contains_jargon(text), None, "{text}");
            }
        }
    }
}
