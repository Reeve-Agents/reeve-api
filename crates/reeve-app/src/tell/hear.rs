//! The rules behind the program's one door, `crate::proposer::Proposer` (T-WF-951, T-WF-952).
//!
//! `hear` is a plain function of what the owner told so far: the words and the answers picked, in
//! order. It reads the words, then replays the answers one by one, each against the question that
//! was open at that point. The same told text always gives the same answer, so a conversation that
//! was saved and read back after a restart goes on exactly where it was.
//!
//! - **One question at a time.** The kind comes first, then the days; at most two questions in all
//!   today. The first option of a question is the recommended one.
//! - **Only a real answer counts.** An answer must be for the question that is open and exactly one
//!   of its options ("03" is not "3"). Anything else means the saved conversation was changed: it
//!   is not read, and Reeve says so plainly. Nothing is guessed.
//! - **Pasted text is never read.** It is counted so the owner is told it was information only.
//! - **People are not a question.** With nobody on the list the step is `NeedsPeople`, and the same
//!   told text gives the plan as soon as the list has someone.

use super::kinds::Kind;
use super::read::{Cannot, Draft, Missing, Reading, Request, Rules};
use super::show::{day_answer, days_phrase};
use crate::api::Tongue;
use crate::plan::{Both, Plan, FORMAT};
use crate::proposer::{Business, Heard, Pick, Proposer, Told};
use reeve_verify::Lang;

/// The id of the question "what should I remind them about?".
pub const KIND_QUESTION: &str = "thing";
/// The id of the question "how many days before?".
pub const DAYS_QUESTION: &str = "days";

fn both(f: impl Fn(Tongue) -> String) -> Both {
    Both {
        en: f(Tongue::En),
        id: f(Tongue::Id),
    }
}

fn lang(t: Tongue) -> Lang {
    match t {
        Tongue::En => Lang::English,
        Tongue::Id => Lang::Indonesian,
    }
}

fn question_id(what: Missing) -> &'static str {
    match what {
        Missing::Kind => KIND_QUESTION,
        Missing::Days => DAYS_QUESTION,
    }
}

/// Put one answer into the draft. Only for the question that is open, and only an option shown.
fn apply(draft: &mut Draft, id: &str, answer: &str) -> Result<(), ()> {
    let open = draft.missing().ok_or(())?;
    if id != question_id(open) {
        return Err(());
    }
    match open {
        Missing::Kind => {
            let kind = Kind::of_answer(answer).ok_or(())?;
            let offered = draft.options.is_empty() || draft.options.contains(&kind);
            if !offered {
                return Err(());
            }
            draft.kind = Some(kind);
            draft.options.clear();
        }
        Missing::Days => draft.days_before = Some(day_answer(answer).ok_or(())?),
    }
    Ok(())
}

fn not_possible(cannot: &Cannot) -> Heard {
    Heard::NotPossible {
        message: both(|t| cannot.message(t)),
    }
}

fn unreadable() -> Heard {
    Heard::NotPossible {
        message: Both::new(
            "I cannot read this conversation any more. Please tell me again what you want.",
            "Saya tidak bisa lagi membaca percakapan ini. Mohon tulis lagi apa yang Anda inginkan.",
        ),
    }
}

/// The open question, the recommended answer first.
fn question(draft: &Draft, id: &str) -> Heard {
    let en = draft.question(Tongue::En).expect("something is missing");
    let idn = draft.question(Tongue::Id).expect("something is missing");
    let mut options: Vec<(bool, Pick)> = en
        .options
        .iter()
        .zip(&idn.options)
        .map(|(a, b)| {
            let pick = Pick {
                answer: a.answer.clone(),
                label: Both::new(&a.label, &b.label),
            };
            (a.recommended, pick)
        })
        .collect();
    // The recommended answer first, the others in their usual order (the sort is stable).
    options.sort_by_key(|(recommended, _)| !*recommended);
    let options = options.into_iter().map(|(_, pick)| pick).collect();
    Heard::Question {
        id: id.to_string(),
        question: Both::new(&en.question, &idn.question),
        options,
    }
}

fn plan(draft: &Draft, kind: Kind, days: u8, business: &Business<'_>) -> Heard {
    let info = kind.info();
    Heard::Plan {
        goal: both(|t| info.goal.get(t).replace("{when}", &days_phrase(days, t))),
        plan: Box::new(Plan {
            format: FORMAT,
            id: format!("{}-reminders", info.answer),
            name: Both::new(info.name.en, info.name.id),
            thing: Both::new(info.thing.en, info.thing.id),
            days_before: days,
            minute: (draft.time.secs() / 60) as u16,
            language: lang(business.language),
            message: info.message.get(business.language).to_string(),
            people: business.people.clone(),
        }),
        notes: draft.notes.iter().map(|n| both(|t| n.text(t))).collect(),
    }
}

impl Proposer for Rules {
    fn hear(&self, told: &Told, business: &Business<'_>) -> Heard {
        let request =
            match Request::new(&told.words, told.pasted.as_deref(), lang(business.language)) {
                Ok(request) => request,
                Err(cannot) => return not_possible(&cannot),
            };
        let mut draft = match self.read(&request) {
            Reading::Draft(draft) => draft,
            Reading::Cannot(cannot) => return not_possible(&cannot),
        };
        for (id, answer) in &told.answers {
            if apply(&mut draft, id, answer).is_err() {
                return unreadable();
            }
        }
        match (draft.missing(), draft.kind, draft.days_before) {
            (Some(what), ..) => question(&draft, question_id(what)),
            (None, Some(kind), Some(days)) => {
                if business.people.is_empty() {
                    Heard::NeedsPeople {
                        message: both(|t| kind.info().who.get(t).to_string()),
                    }
                } else {
                    plan(&draft, kind, days, business)
                }
            }
            // `missing` is `None` only when both are known.
            (None, ..) => unreadable(),
        }
    }
}
