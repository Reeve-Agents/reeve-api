//! One clarifying question at a time (T-DC-800, BP-11.1.2.2, F-DC-01, F-DC-03, SEQ-DC-01).
//!
//! When Reeve needs one more fact before it can draft a rule, it asks the owner with a P2
//! decision card: one plain question (under 20 words), two or three answers plus an "Explain
//! first" button, one recommendation with its reason, the impact, the risk, the cost, what
//! happens on silence and the undo window. Only one card is shown at a time. The next one waits
//! until the owner answers the current one.
//!
//! "Explain first" shows plain context. It does not change the answers, does not move the
//! recommendation, and the card stays open. It is never the recommendation.
//!
//! Data and copy only, in English and Indonesian, so any screen or chat can draw it later (the
//! framework decision D-07 is still open). No clock, no network, no model.

use crate::p2_defs::{check, Choice, OnSilence, P2Template, Undo, JARGON};
use reeve_verify::Lang;
use std::collections::VecDeque;

/// Words an owner should never read on this card, in either language.
const INTERNAL: [&str; 7] = [
    "audit", "builder", "hash", "ledger", "receipt", "sandbox", "agent",
];

/// Fewest and most answers that can be real choices. "Explain first" is added on top, so a card
/// has 3 to 4 buttons in total.
pub const MIN_ANSWERS: usize = 2;
pub const MAX_ANSWERS: usize = 3;

/// A text in both languages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub en: String,
    pub id: String,
}

impl Text {
    pub fn new(en: &str, id: &str) -> Self {
        Text {
            en: en.to_string(),
            id: id.to_string(),
        }
    }

    pub fn get(&self, lang: Lang) -> &str {
        match lang {
            Lang::English => &self.en,
            Lang::Indonesian => &self.id,
        }
    }
}

/// The "Explain first" button label.
pub fn explain_label(lang: Lang) -> &'static str {
    match lang {
        Lang::English => "Explain first",
        Lang::Indonesian => "Jelaskan dulu",
    }
}

/// What a clarifying question says, before it is shown. Every text has both languages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClarifySpec {
    /// The name steps use to find this question.
    pub name: String,
    pub question: Text,
    /// The real answers, in the order the buttons appear.
    pub answers: Vec<Text>,
    /// Which answer is recommended (index into `answers`).
    pub recommended: usize,
    pub reason: Text,
    pub impact: Text,
    pub risk: Text,
    pub cost: Text,
    /// Plain context shown by "Explain first".
    pub explain: Text,
    pub silence_after: Text,
    pub undo: Undo,
}

/// What the owner sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClarifyCard {
    pub lang: Lang,
    pub template: P2Template,
}

impl ClarifyCard {
    /// The plain context behind "Explain first". Reading it changes nothing on the card.
    pub fn explain(&self) -> &str {
        &self.template.explain_first
    }

    /// The answers without "Explain first".
    pub fn answers(&self) -> Vec<&Choice> {
        let explain = explain_label(self.lang);
        self.template
            .choices
            .iter()
            .filter(|c| c.label != explain)
            .collect()
    }

    /// What happens when the owner says nothing: nothing, and the question is asked again.
    pub fn on_silence(&self) -> OnSilence {
        self.template.on_silence
    }
}

/// Build the card in one language.
pub fn build(spec: &ClarifySpec, lang: Lang) -> ClarifyCard {
    let mut choices: Vec<Choice> = spec
        .answers
        .iter()
        .enumerate()
        .map(|(i, a)| Choice {
            label: a.get(lang).to_string(),
            recommended: i == spec.recommended,
        })
        .collect();
    choices.push(Choice {
        label: explain_label(lang).to_string(),
        recommended: false,
    });
    ClarifyCard {
        lang,
        template: P2Template {
            name: spec.name.clone(),
            question: spec.question.get(lang).to_string(),
            choices,
            reason: spec.reason.get(lang).to_string(),
            impact: spec.impact.get(lang).to_string(),
            risk: spec.risk.get(lang).to_string(),
            cost: spec.cost.get(lang).to_string(),
            explain_first: spec.explain.get(lang).to_string(),
            on_silence: OnSilence::Wait,
            silence_after: spec.silence_after.get(lang).to_string(),
            undo: spec.undo,
        },
    }
}

/// Problems with a card, in plain words. Empty means it is valid. The Auditor expects this to be
/// empty for every clarifying card, in both languages.
pub fn check_card(card: &ClarifyCard) -> Vec<String> {
    let t = &card.template;
    let mut bad = check(t);
    let explain = explain_label(card.lang);
    let answers = card.answers();
    if answers.len() < MIN_ANSWERS || answers.len() > MAX_ANSWERS {
        bad.push(format!(
            "a question needs {MIN_ANSWERS} to {MAX_ANSWERS} answers plus Explain first"
        ));
    }
    if t.choices.last().map(|c| c.label.as_str()) != Some(explain) {
        bad.push("Explain first must be the last button".to_string());
    }
    if t.choices.iter().filter(|c| c.label == explain).count() != 1 {
        bad.push("Explain first must be there exactly once".to_string());
    }
    if t.choices
        .iter()
        .any(|c| c.label == explain && c.recommended)
    {
        bad.push("Explain first must never be the recommendation".to_string());
    }
    if t.on_silence != OnSilence::Wait {
        bad.push("silence must do nothing and ask again".to_string());
    }
    let all = [
        &t.question,
        &t.reason,
        &t.impact,
        &t.risk,
        &t.cost,
        &t.explain_first,
        &t.silence_after,
    ]
    .map(|s| s.to_lowercase())
    .join(" ");
    let words: Vec<&str> = all.split(|c: char| !c.is_alphanumeric()).collect();
    for w in INTERNAL.iter().chain(JARGON.iter()) {
        if words.contains(w) {
            bad.push(format!("internal or technical word: {w}"));
        }
    }
    bad
}

/// What the owner did with the current question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    /// One of the real answers (index into the card's answers).
    Answer(usize),
    /// "Explain first": show the context, keep the card open.
    ExplainFirst,
    /// The owner said nothing in time.
    Silence,
}

/// What a reply led to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The question is answered and closed. Carries the chosen answer text in the owner's language.
    Answered { name: String, answer: String },
    /// The context to show. The card stays open and unchanged.
    Explained { context: String },
    /// Nothing changed. The question stays first in line and is asked again.
    AskAgain,
    /// There is no question waiting, or the answer does not exist.
    Rejected,
}

/// Questions waiting for the owner. Only the first one is ever shown.
#[derive(Debug, Default)]
pub struct Queue {
    waiting: VecDeque<ClarifySpec>,
}

impl Queue {
    pub fn new() -> Self {
        Queue::default()
    }

    /// Add a question to the end of the line.
    pub fn ask(&mut self, spec: ClarifySpec) {
        self.waiting.push_back(spec);
    }

    /// How many questions wait, including the one on screen.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// The one question on screen, or `None` when nothing waits.
    pub fn current(&self, lang: Lang) -> Option<ClarifyCard> {
        self.waiting.front().map(|s| build(s, lang))
    }

    /// Apply the owner's reply to the question on screen.
    pub fn reply(&mut self, reply: Reply, lang: Lang) -> Outcome {
        let Some(spec) = self.waiting.front() else {
            return Outcome::Rejected;
        };
        match reply {
            Reply::ExplainFirst => Outcome::Explained {
                context: spec.explain.get(lang).to_string(),
            },
            Reply::Silence => Outcome::AskAgain,
            Reply::Answer(i) => {
                let Some(answer) = spec.answers.get(i) else {
                    return Outcome::Rejected;
                };
                let out = Outcome::Answered {
                    name: spec.name.clone(),
                    answer: answer.get(lang).to_string(),
                };
                self.waiting.pop_front();
                out
            }
        }
    }
}

/// A sample question for the rent-reminder example, used by tests and demos.
pub fn sample_spec() -> ClarifySpec {
    ClarifySpec {
        name: "clarify_reminder_days".to_string(),
        question: Text::new(
            "How many days before rent is due should Reeve remind tenants?",
            "Berapa hari sebelum sewa jatuh tempo Reeve mengingatkan penyewa?",
        ),
        answers: vec![
            Text::new("3 days before", "3 hari sebelum"),
            Text::new("1 day before", "1 hari sebelum"),
            Text::new("7 days before", "7 hari sebelum"),
        ],
        recommended: 0,
        reason: Text::new(
            "Three days gives tenants time to pay without nagging them early.",
            "Tiga hari memberi penyewa waktu membayar tanpa terasa menagih terlalu awal.",
        ),
        impact: Text::new(
            "Reeve drafts reminders on the day you pick. You still approve each one before it is sent.",
            "Reeve menyiapkan pengingat pada hari yang Anda pilih. Anda tetap menyetujui tiap pengingat sebelum terkirim.",
        ),
        risk: Text::new(
            "Too early may annoy tenants. Too late leaves little time to pay.",
            "Terlalu awal bisa mengganggu penyewa. Terlalu mepet memberi sedikit waktu membayar.",
        ),
        cost: Text::new("Free. This question does not use your monthly limit.", "Gratis. Pertanyaan ini tidak memakai batas bulanan Anda."),
        explain: Text::new(
            "Reeve needs one number to write the reminder rule. Nothing is sent and nothing changes until you answer and approve the finished rule.",
            "Reeve butuh satu angka untuk menyusun aturan pengingat. Tidak ada yang terkirim dan tidak ada yang berubah sampai Anda menjawab dan menyetujui aturan jadinya.",
        ),
        silence_after: Text::new("24 hours, then Reeve asks again", "24 jam, lalu Reeve bertanya lagi"),
        undo: Undo::Minutes(60),
    }
}
