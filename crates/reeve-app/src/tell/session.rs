//! One "tell Reeve" conversation, from the owner's first sentence to "yes, this is what I mean"
//! (T-WF-952).
//!
//! - **One question at a time**, at most [`MAX_QUESTIONS`], each with one recommended answer. The
//!   kind comes first, then the days. The people list is not a question: when it is empty the step
//!   is `needs_people`, in the same place, and `go_on` looks again.
//! - **Only a real answer counts.** An answer that is not one of the options shown is refused and
//!   nothing changes. An answer that is sent twice does the same as once. A different answer to a
//!   question that was already answered is refused: changing a proposal is T-WF-953.
//! - **It survives a restart.** The whole session is plain data: [`Session::to_json`] and
//!   [`Session::from_json`]. A saved session that was edited into something impossible is refused.
//!
//! The session holds words and choices, nothing else. It sends, saves and approves nothing: the
//! last step, [`Session::confirm`], only records that the approval card is open.

use super::kinds::{Kind, KINDS};
use super::read::{Cannot, Draft, Missing, Proposer, Reading, Request};
use super::show::people_noun;
use crate::api::{ErrorCode, PersonRow, Question, TellStep, Telling, Tongue};
use reeve_control::schedule::MAX_DAYS_BEFORE_DUE;
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};

/// The most questions one session asks. Today the most it needs is two.
pub const MAX_QUESTIONS: usize = 3;

// Each thing to ask is asked once, so a session asks at most as many questions as there are things.
const _: () = assert!(Missing::ALL.len() <= MAX_QUESTIONS);

/// The days a question offers.
const DAY_ANSWERS: [u8; 3] = [1, 3, 7];

/// The days of an answer, only when it is written exactly as the button sends it ("3", not "03").
fn day_answer(answer: &str) -> Option<u8> {
    DAY_ANSWERS.into_iter().find(|d| d.to_string() == answer)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    id: String,
    /// The owner's own words, cleaned.
    words: String,
    state: State,
    /// What was answered, in order.
    answered: Vec<Answer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
enum State {
    Open(Draft),
    NotPossible(Cannot),
    /// The approval card is open in the decision inbox.
    WaitingForYes {
        draft: Draft,
        decision: String,
    },
    Dropped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    to: Missing,
    answer: String,
}

/// What an answer did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    Yes,
    /// The same answer had been given before. Nothing changed.
    Same,
}

/// Why an answer, a drop or a confirm was refused. Nothing changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Not one of the answers shown.
    NotAnOption,
    /// That question was answered already, with something else.
    AlreadyAnswered,
    /// No question is open now.
    NoQuestion,
    /// The session is closed, or not ready for this.
    NotOpen,
}

impl Refused {
    pub fn code(&self) -> ErrorCode {
        match self {
            Refused::NotAnOption => ErrorCode::NotAccepted,
            _ => ErrorCode::Changed,
        }
    }

    pub fn message(&self, t: Tongue) -> String {
        let (en, id) = match self {
            Refused::NotAnOption => (
                "That is not one of the answers. Please pick one of the buttons.",
                "Itu bukan salah satu jawaban. Silakan pilih salah satu tombol.",
            ),
            Refused::AlreadyAnswered => (
                "You answered this already. To change it, change the proposal.",
                "Pertanyaan ini sudah Anda jawab. Untuk mengubahnya, ubah usulannya.",
            ),
            Refused::NoQuestion => (
                "There is no question open now. Read the page again.",
                "Tidak ada pertanyaan yang terbuka sekarang. Muat ulang halamannya.",
            ),
            Refused::NotOpen => (
                "This is not open any more, or not ready for that. Read the page again.",
                "Ini sudah tidak terbuka, atau belum siap untuk itu. Muat ulang halamannya.",
            ),
        };
        match t {
            Tongue::En => en,
            Tongue::Id => id,
        }
        .to_string()
    }
}

impl Session {
    /// Read the owner's first words. The pasted text, if any, is only counted.
    pub fn start(
        id: &str,
        words: &str,
        pasted: Option<&str>,
        lang: Lang,
        proposer: &dyn Proposer,
    ) -> Session {
        let (words, state) = match Request::new(words, pasted, lang) {
            Err(cannot) => (String::new(), State::NotPossible(cannot)),
            Ok(request) => (
                request.words().to_string(),
                match proposer.read(&request) {
                    Reading::Draft(d) => State::Open(d),
                    Reading::Cannot(c) => State::NotPossible(c),
                },
            ),
        };
        Session {
            id: id.to_string(),
            words,
            state,
            answered: vec![],
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// The draft, while the session is open or waiting for the owner's yes.
    pub fn draft(&self) -> Option<&Draft> {
        match &self.state {
            State::Open(d) | State::WaitingForYes { draft: d, .. } => Some(d),
            _ => None,
        }
    }

    /// The question open now, if any. Never more than one.
    pub fn question(&self, t: Tongue) -> Option<Question> {
        match &self.state {
            State::Open(d) => d.question(t),
            _ => None,
        }
    }

    /// Answer the open question with the `answer` of one of its options.
    pub fn answer(&mut self, answer: &str) -> Result<Applied, Refused> {
        let State::Open(draft) = &mut self.state else {
            return Err(Refused::NotOpen);
        };
        if self.answered.iter().any(|a| a.answer == answer) {
            return Ok(Applied::Same);
        }
        let Some(open) = draft
            .missing()
            .filter(|_| self.answered.len() < MAX_QUESTIONS)
        else {
            // Nothing is asked now: a real answer to something answered before is a change.
            let known = Kind::of_answer(answer).is_some() || day_answer(answer).is_some();
            return Err(if known {
                Refused::AlreadyAnswered
            } else {
                Refused::NoQuestion
            });
        };
        match open {
            Missing::Kind => {
                let kind = Kind::of_answer(answer).ok_or(Refused::NotAnOption)?;
                let offered = if draft.options.is_empty() {
                    KINDS.iter().any(|i| i.kind == kind)
                } else {
                    draft.options.contains(&kind)
                };
                if !offered {
                    return Err(Refused::NotAnOption);
                }
                draft.kind = Some(kind);
                draft.options.clear();
            }
            Missing::Days => {
                let days = day_answer(answer).ok_or(if Kind::of_answer(answer).is_some() {
                    Refused::AlreadyAnswered
                } else {
                    Refused::NotAnOption
                })?;
                draft.days_before = Some(days);
            }
        }
        self.answered.push(Answer {
            to: open,
            answer: answer.to_string(),
        });
        Ok(Applied::Yes)
    }

    /// "No, forget it." Allowed while the session is open or waiting for the yes.
    pub fn drop_it(&mut self) -> Result<(), Refused> {
        match self.state {
            State::Open(_) | State::WaitingForYes { .. } => {
                self.state = State::Dropped;
                Ok(())
            }
            _ => Err(Refused::NotOpen),
        }
    }

    /// "Yes, this is what I mean": the approval card `decision` is open in the decision inbox. This
    /// approves nothing. Only a complete draft that has people to reach can get here; the same
    /// card twice is the same call.
    pub fn confirm(&mut self, decision: &str, people: &[PersonRow]) -> Result<(), Refused> {
        match &self.state {
            State::WaitingForYes { decision: d, .. } if d == decision => Ok(()),
            State::Open(draft)
                if draft.missing().is_none() && people.iter().any(|p| !p.stopped) =>
            {
                self.state = State::WaitingForYes {
                    draft: draft.clone(),
                    decision: decision.to_string(),
                };
                Ok(())
            }
            _ => Err(Refused::NotOpen),
        }
    }

    /// What the owner sees now. `people` is the list as it is at this moment, so the same session
    /// asks for people, shows the proposal, or both, depending on what was added since.
    pub fn view(&self, t: Tongue, revision: u64, people: &[PersonRow], now: u64) -> Telling {
        let say = |en: &str, id: &str| match t {
            Tongue::En => en.to_string(),
            Tongue::Id => id.to_string(),
        };
        let mut view = Telling {
            revision,
            id: self.id.clone(),
            words: self.words.clone(),
            step: TellStep::Dropped,
            message: String::new(),
            question: None,
            proposal: None,
            decision: None,
        };
        match &self.state {
            State::Dropped => {
                view.message = say(
                    "Dropped. Nothing was set up.",
                    "Dibatalkan. Belum ada yang disiapkan.",
                );
            }
            State::NotPossible(why) => {
                view.step = TellStep::NotPossible;
                view.message = why.message(t);
            }
            State::Open(draft) => match self.question(t) {
                Some(question) => {
                    view.step = TellStep::Question;
                    view.message = say("One question first.", "Satu pertanyaan dulu.");
                    view.question = Some(question);
                }
                None => match draft.proposal(t, people, now) {
                    Some(proposal) => {
                        view.step = TellStep::Proposal;
                        view.message = say(
                            "This is what I understood. Nothing runs until you approve it.",
                            "Ini yang saya pahami. Tidak ada yang berjalan sampai Anda menyetujuinya.",
                        );
                        view.proposal = Some(proposal);
                    }
                    None => {
                        view.step = TellStep::NeedsPeople;
                        view.message = match draft.kind {
                            Some(kind) => kind.info().who.get(t).to_string(),
                            None => format!("{}?", people_noun(None, t)),
                        };
                    }
                },
            },
            State::WaitingForYes { draft, decision } => {
                view.step = TellStep::WaitingForYes;
                view.message = say(
                    "Checked. The approval is in your decision inbox.",
                    "Sudah diperiksa. Persetujuannya ada di kotak keputusan Anda.",
                );
                view.proposal = draft.proposal(t, people, now);
                view.decision = Some(decision.clone());
            }
        }
        view
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a session is plain data")
    }

    /// Read a saved session back. Something that cannot have come from this code is refused.
    pub fn from_json(text: &str) -> Result<Session, String> {
        let session: Session = serde_json::from_str(text).map_err(|e| e.to_string())?;
        session.check()?;
        Ok(session)
    }

    fn check(&self) -> Result<(), String> {
        let draft_ok = |d: &Draft| -> Result<(), String> {
            if d.days_before.is_some_and(|n| n > MAX_DAYS_BEFORE_DUE) {
                return Err("days before is beyond the limit".into());
            }
            if d.time.hour > 23 || d.time.minute > 59 || d.time.secs() < super::Hm::EARLIEST.secs()
            {
                return Err("the time is not allowed".into());
            }
            if d.kind.is_some() && !d.options.is_empty() {
                return Err("a kind and a list of kinds to choose from".into());
            }
            let known = |to: Missing| match to {
                Missing::Kind => d.kind.is_some(),
                Missing::Days => d.days_before.is_some(),
            };
            if !self.answered.iter().all(|a| known(a.to)) {
                return Err("an answer to something that is still open".into());
            }
            Ok(())
        };
        if self.id.is_empty() || self.id.len() > 64 || self.answered.len() > MAX_QUESTIONS {
            return Err("the session is not valid".into());
        }
        match &self.state {
            State::Open(d) => draft_ok(d),
            State::WaitingForYes { draft, decision } => {
                draft_ok(draft)?;
                if draft.missing().is_some() || decision.is_empty() {
                    return Err("waiting for a yes with nothing to approve".into());
                }
                Ok(())
            }
            State::NotPossible(_) | State::Dropped => Ok(()),
        }
    }
}
