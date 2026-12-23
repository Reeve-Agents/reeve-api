//! "Tell Reeve what you want" (T-WF-951, T-WF-952): from the owner's sentence to a proposed
//! automation in plain words.
//!
//! - [`kinds`] is the one table of what Reeve can propose. The first family is a reminder about
//!   something with a due day. A second family is another table, not a change in the rest.
//! - [`read`] turns the owner's words into a draft, or into a plain "not yet" (`Rules::read`).
//! - [`hear`] puts [`Rules`] behind the program's one door, `crate::proposer::Proposer`: it replays
//!   the answers the owner picked and gives the next question, the people step or the plan.
//! - [`show`] writes the questions, notes and "not yet" in English and Indonesian.
//!
//! Nothing here sends, saves, schedules or approves. A proposal is words until the owner says yes
//! in the decision inbox.

mod hear;
mod kinds;
mod read;
mod show;

pub use hear::{DAYS_QUESTION, KIND_QUESTION};
pub use kinds::{Info, Kind, Pair, KINDS};
pub use read::{Cannot, Draft, Hm, Later, Missing, Note, Reading, Request, Rules};
pub use show::{day_answer, days_phrase, DAY_ANSWERS};
