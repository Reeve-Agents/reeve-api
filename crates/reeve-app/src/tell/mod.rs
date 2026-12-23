//! "Tell Reeve what you want" (T-WF-951, T-WF-952, T-WF-953): from the owner's sentence to a
//! proposed automation in plain words.
//!
//! - [`kinds`] is the one table of what Reeve can propose. The first family is a reminder about
//!   something with a due day. A second family is another table, not a change in the rest.
//! - [`read`] turns the words into a [`Reading`] behind one door, [`Proposer`]. The rules are the
//!   first version; a model can come later behind the same door. Pasted text is counted and never
//!   handed to a proposer, so it cannot pick anything.
//! - [`session`] keeps one conversation: one question at a time, the people step, and what
//!   survives a restart.
//! - [`show`] writes what the owner reads, in English and Indonesian.
//!
//! Nothing here sends, saves, schedules or approves. A proposal is words until the owner says yes
//! in the decision inbox.

mod kinds;
mod read;
mod session;
mod show;

pub use kinds::{Info, Kind, Pair, KINDS};
pub use read::{read, Cannot, Draft, Hm, Later, Missing, Note, Proposer, Reading, Request, Rules};
pub use session::{Applied, Refused, Session, MAX_QUESTIONS};
pub use show::{days_phrase, people_noun, when_text};
