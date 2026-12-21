//! Ask only the necessary question (T-AG-921, BP-11.1.2, F-AG-03, SEQ-AG-03).
//!
//! After the owner types what they want ([`crate::goal_draft`]), Reeve needs to ask something only
//! when their words fit two or more kinds of job equally well. In every other case it asks
//! nothing:
//!
//! - one clear fit: a proposal, no question;
//! - no fit, or no words of the owner's own: a plain request to say more, not a question card;
//! - a tie: exactly one decision message (built on `reeve_control::clarify`, so it has one plain
//!   question, 2 to 3 answers plus "Explain first", one recommendation, the impact, the risk, the
//!   cost, and a safe wait on silence), in English and Indonesian.
//!
//! One request never gets a second open question, and the owner's pick only chooses the kind of
//! job: the limits still come from the owner's own words and every step still starts at ask.
//! Plain code: no model, no network, no clock. The screen waits for decision D-07.

use crate::goal_draft::{draft, draft_as, Drafted, GoalProposal, Shape, Unclear};
use reeve_control::clarify::{
    build, ClarifyCard, ClarifySpec, Outcome, Queue, Reply, Text, MAX_ANSWERS,
};
use reeve_control::intake::Intake;
use reeve_control::p2_defs::Undo;
use reeve_verify::Lang;
use std::collections::VecDeque;

/// Most kinds one question can offer. One more button is always "Explain first".
pub const MAX_OPTIONS: usize = MAX_ANSWERS;

/// What Reeve does next with the owner's words.
#[derive(Debug, Clone, PartialEq)]
pub enum Next {
    /// One clear fit. No question is needed.
    Propose(Box<GoalProposal>),
    /// The words fit several kinds equally. Ask this one question.
    Ask(Box<GoalQuestion>),
    /// The words fit nothing, or are not the owner's own. Ask the owner to say more, in plain
    /// words, without a question card.
    TellMore(Unclear),
}

/// Look at the owner's words and decide the least Reeve has to ask.
pub fn next(request_id: &str, words: &Intake, pasted: Option<&Intake>) -> Next {
    match draft(request_id, words, pasted) {
        Drafted::Proposed(p) => Next::Propose(p),
        Drafted::Unclear(u) => Next::TellMore(u),
        Drafted::Ambiguous(candidates) => match GoalQuestion::new(request_id, &candidates) {
            Some(q) => Next::Ask(Box::new(q)),
            None => Next::TellMore(Unclear::NoMatch),
        },
    }
}

/// The one question for one request.
#[derive(Debug, Clone, PartialEq)]
pub struct GoalQuestion {
    request_id: String,
    options: Vec<Shape>,
    more_fit: bool,
}

impl GoalQuestion {
    /// Build the question for two or more candidates. Fewer than two is not a question, so it
    /// returns `None`. When more than [`MAX_OPTIONS`] fit, the first ones are offered and the
    /// explanation says that others fit too and the owner can say it again in their own words.
    pub fn new(request_id: &str, candidates: &[Shape]) -> Option<GoalQuestion> {
        let mut options: Vec<Shape> = Vec::new();
        for c in candidates {
            if !options.contains(c) {
                options.push(*c);
            }
        }
        if options.len() < 2 {
            return None;
        }
        let more_fit = options.len() > MAX_OPTIONS;
        options.truncate(MAX_OPTIONS);
        Some(GoalQuestion {
            request_id: request_id.to_string(),
            options,
            more_fit,
        })
    }

    pub fn request_id(&self) -> &str {
        &self.request_id
    }

    /// The kinds offered, in the order the buttons appear.
    pub fn options(&self) -> &[Shape] {
        &self.options
    }

    /// The kind behind answer number `i`.
    pub fn shape_for(&self, answer: usize) -> Option<Shape> {
        self.options.get(answer).copied()
    }

    /// The decision message in both languages.
    pub fn spec(&self) -> ClarifySpec {
        let extra_en = if self.more_fit {
            " Other kinds fit too. If none of these is right, say it again in your own words."
        } else {
            " If none of these is right, say it again in your own words."
        };
        let extra_id = if self.more_fit {
            " Jenis lain juga cocok. Jika tidak ada yang tepat, ceritakan lagi dengan kata Anda sendiri."
        } else {
            " Jika tidak ada yang tepat, ceritakan lagi dengan kata Anda sendiri."
        };
        ClarifySpec {
            name: format!("goal_kind_{}", self.request_id),
            question: Text::new(
                "Which of these is closest to what you want Reeve to do?",
                "Mana yang paling dekat dengan yang Anda ingin Reeve lakukan?",
            ),
            answers: self.options.iter().map(|s| s.name()).collect(),
            recommended: 0,
            reason: Text::new(
                "Your words fit these about equally, so this one is only first on the list. Pick the closest.",
                "Kata-kata Anda cocok dengan semuanya hampir sama, jadi ini hanya yang pertama di daftar. Pilih yang paling dekat.",
            ),
            impact: Text::new(
                "Reeve writes the goal for the one you pick. Nothing starts and nothing is sent until you read it and say yes.",
                "Reeve menulis tujuan untuk yang Anda pilih. Tidak ada yang mulai dan tidak ada yang terkirim sampai Anda membacanya dan setuju.",
            ),
            risk: Text::new(
                "A wrong pick only gives a wrong draft. You can change it or start over before you say yes.",
                "Pilihan yang keliru hanya menghasilkan rancangan yang keliru. Anda bisa mengubahnya atau mulai lagi sebelum setuju.",
            ),
            cost: Text::new(
                "Free. This question does not use your monthly limit.",
                "Gratis. Pertanyaan ini tidak memakai batas bulanan Anda.",
            ),
            explain: Text::new(
                &format!(
                    "Your words fit more than one kind of job equally well, so Reeve will not guess. Nothing has been drafted, sent or changed.{extra_en}"
                ),
                &format!(
                    "Kata-kata Anda cocok dengan lebih dari satu jenis pekerjaan, jadi Reeve tidak menebak. Belum ada yang disusun, dikirim, atau diubah.{extra_id}"
                ),
            ),
            silence_after: Text::new(
                "24 hours, then Reeve asks again",
                "24 jam, lalu Reeve bertanya lagi",
            ),
            undo: Undo::Minutes(60),
        }
    }

    /// What the owner sees, in one language.
    pub fn card(&self, lang: Lang) -> ClarifyCard {
        build(&self.spec(), lang)
    }
}

/// What a reply to the question on screen led to.
#[derive(Debug, Clone, PartialEq)]
pub enum Settled {
    /// The owner picked a kind. Turn it into a proposal with [`propose_chosen`].
    Chosen { request_id: String, shape: Shape },
    /// Plain context to show. The question stays open and unchanged.
    Explained { context: String },
    /// Nothing changed. The question stays first and is asked again.
    AskAgain,
    /// No question is waiting, or the answer does not exist.
    Rejected,
}

/// Questions waiting for the owner, one on screen at a time, at most one per request.
#[derive(Debug, Default)]
pub struct GoalQuestions {
    queue: Queue,
    open: VecDeque<GoalQuestion>,
}

impl GoalQuestions {
    pub fn new() -> Self {
        GoalQuestions::default()
    }

    /// Add a question. Returns `false`, and adds nothing, when that request already has one
    /// open: Reeve never asks the same thing twice.
    pub fn ask(&mut self, question: GoalQuestion) -> bool {
        if self
            .open
            .iter()
            .any(|q| q.request_id == question.request_id)
        {
            return false;
        }
        self.queue.ask(question.spec());
        self.open.push_back(question);
        true
    }

    /// How many questions wait, including the one on screen.
    pub fn waiting(&self) -> usize {
        self.queue.waiting()
    }

    /// The one question on screen, or `None`.
    pub fn current(&self, lang: Lang) -> Option<ClarifyCard> {
        self.queue.current(lang)
    }

    /// Apply the owner's reply to the question on screen.
    pub fn reply(&mut self, reply: Reply, lang: Lang) -> Settled {
        match self.queue.reply(reply, lang) {
            Outcome::Explained { context } => Settled::Explained { context },
            Outcome::AskAgain => Settled::AskAgain,
            Outcome::Rejected => Settled::Rejected,
            Outcome::Answered { .. } => {
                let Some(question) = self.open.pop_front() else {
                    return Settled::Rejected;
                };
                let Reply::Answer(i) = reply else {
                    return Settled::Rejected;
                };
                match question.shape_for(i) {
                    Some(shape) => Settled::Chosen {
                        request_id: question.request_id,
                        shape,
                    },
                    None => Settled::Rejected,
                }
            }
        }
    }
}

/// Turn the owner's pick into a proposal. The limits come from the owner's own words, so the
/// pick cannot loosen anything. `None` when the words are not the owner's own.
pub fn propose_chosen(
    request_id: &str,
    words: &Intake,
    pasted: Option<&Intake>,
    shape: Shape,
) -> Option<GoalProposal> {
    draft_as(request_id, words, pasted, shape)
}
