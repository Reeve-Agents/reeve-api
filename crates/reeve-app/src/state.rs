//! Everything the program knows besides its receipts (`state.json`), and the words for a refusal.

use crate::api::{Change, DecisionKind, ErrorCode, Tongue};
use crate::owner_code::OwnerCode;
use crate::plan::{Both, Person, Plan, Row};
use crate::plan_check::plan_of;
use crate::tell::Reading;
use reeve_control::saved_work::SavedWork;
use reeve_verify::freeze::Frozen;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub revision: u64,
    pub setup: Option<Settings>,
    /// Seconds the practice clock is ahead. `None`: this workspace runs on the real clock.
    pub practice: Option<u64>,
    /// Signs the messages of the mock chat, so that only this program can bring one in.
    pub chat_key: String,
    /// How many lines of the chat were taken in.
    pub heard: usize,
    pub people: Vec<Person>,
    /// Taken off the list. Their codes are never given again and their names stay out of receipts.
    pub gone: Vec<Person>,
    #[serde(default)]
    pub lists: NumberLists,
    /// What the owner answered before, and what the business says about itself.
    #[serde(default)]
    pub answers: crate::answers::AnswerBook,
    /// When messages may leave. A value of this business, without a screen for it yet (T-PL-963).
    #[serde(default)]
    pub hours: crate::hours::Hours,
    /// By which way messages to customers travelled last. `None`: the practice chat. Everything the
    /// owner approved and everything that was counted is for this one ([`crate::channel`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    pub automations: Vec<Automation>,
    /// What waits in the inbox for the owner to read.
    #[serde(default)]
    pub notes: Vec<Note>,
    pub telling: Option<Telling>,
    /// The language the owner pressed on a screen. Only the screens use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen_language: Option<Tongue>,
    /// The words of a second wish, kept once the first is approved or dropped (T-UX-960).
    #[serde(default)]
    pub rest: Option<String>,
    pub tellings: u32,
    pub lines: Vec<Line>,
    pub closed: Vec<Closed>,
    pub scopes: Option<String>,
    pub work: SavedWork,
}

/// The lists with a number for each row (T-PL-958).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NumberLists {
    pub stock: Vec<Row>,
    pub pay: Vec<Row>,
    /// How many ids were given in each, so that none is given twice.
    pub stock_ids: u32,
    pub pay_ids: u32,
    /// Names that are or were on the pay list. They stay out of the receipts.
    pub names: BTreeSet<String>,
}

/// One text for the owner (T-PL-960).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    pub id: String,
    pub automation: String,
    pub name: Both,
    pub draft: bool,
    pub text: String,
    /// The shortages it tells about. When all of them are over it is not needed any more.
    pub shortages: BTreeSet<String>,
    /// Since when it is in the inbox, or when it comes back.
    pub at: u64,
    pub open: bool,
    /// How many days in a row nobody answered it.
    pub unanswered: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub business_name: String,
    pub language: Tongue,
    pub owner_code: OwnerCode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Automation {
    pub id: String,
    pub approved: Option<Version>,
    pub waiting: Option<Waiting>,
    pub stopped: bool,
    /// Stopped for a newer one that took its place: the owner's "no" for this version is still to
    /// be written (`Core::settle_replaced`). The state is the truth until then; the receipt follows.
    #[serde(default)]
    pub owes_decline: bool,
    /// Every moment up to here was looked at: started, empty or told as missed.
    pub looked_until: u64,
    /// The shortages it has told.
    #[serde(default)]
    pub told: BTreeSet<String>,
    /// What the version before it had not finished when this one took its place: whom it still
    /// owes a message about which due date. Taken up once, at the first look at or after its time
    /// of day, also when the day of its own schedule is behind us.
    #[serde(default)]
    pub owed: Vec<Owed>,
    /// What was taken back inside its ten minutes: the key of that message is spent, so the one
    /// that replaces it asks under another.
    #[serde(default)]
    pub fresh: Vec<Owed>,
    /// The automations (and this one, for its earlier versions) whose cards and waiting messages
    /// are still to be taken back, now that the state which replaces them is saved.
    #[serde(default)]
    pub taking: Vec<String>,
    #[serde(default)]
    pub trust: Trusted,
    /// The owner was asked for another time, because this one runs in the night (T-PL-963).
    #[serde(default)]
    pub time_asked: bool,
}

/// What helps to count the clean runs of the approved version (T-WF-958). The count itself is in
/// the receipts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Trusted {
    pub runs: Vec<OpenRun>,
    /// The amounts in the last message each person got. Somebody who is not in here is new.
    pub sent: BTreeMap<String, Vec<u64>>,
    /// The most messages a clean run had.
    pub most: u32,
    /// Since when the offer to ask less is open.
    pub offered: Option<u64>,
    /// Nobody answered it for a week. The next clean run brings it again.
    pub silent: bool,
}

/// Why a message is not like the ones before it, and so a question (BR-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unusual {
    New,
    Amount,
    Open,
    More,
}

/// A run with messages that are not all over yet.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct OpenRun {
    pub id: String,
    pub at: u64,
    /// Who gets a message, with the amounts in it.
    pub to: BTreeMap<String, Vec<u64>>,
    /// Who is a question, and why, when the others went by themselves.
    pub why: BTreeMap<String, Unusual>,
    /// Something went wrong meanwhile, so it does not count.
    pub spoiled: bool,
}

/// A message that is still to be asked about: for this person, about this due date or day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Owed {
    pub alias: String,
    /// `due-2027-02-01`, `day-2027-01-29`: what a message is about, without any ending.
    pub about: String,
}

impl Automation {
    pub fn runs(&self) -> Option<&Version> {
        self.approved.as_ref().filter(|_| !self.stopped)
    }
}

/// One frozen version, as text. The hash in it is checked again whenever it is read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Version {
    pub hash: String,
    pub stored: String,
}

impl Version {
    pub fn plan(&self) -> Option<Plan> {
        let frozen = Frozen::from_json(&self.stored).ok()?;
        (frozen.hash() == self.hash)
            .then(|| plan_of(&frozen))
            .flatten()
    }
}

/// A checked version that waits for the owner's yes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Waiting {
    pub version: Version,
    pub planted: u32,
    pub caught: u32,
    pub asked_at: u64,
    /// The words it came from.
    pub telling: Option<String>,
    /// Ids of automations that this version takes the place of. The yes stops them, in the same
    /// step. The own id in the list means: the version before this one is replaced.
    #[serde(default)]
    pub replaces: Vec<String>,
    /// Ids of automations of the same kind that keep running next to this one.
    #[serde(default)]
    pub beside: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Telling {
    pub id: String,
    pub words: String,
    /// What came of the words, with the owner's answers filled in.
    pub reading: Reading,
    /// The people list is the one the owner means: it was there, or they said "go on".
    pub listed: bool,
    pub change: Change,
    /// What the owner answered to "should this take the place of the one you have?".
    #[serde(default)]
    pub replace: Option<crate::replace::Replace>,
}

/// Something that happened, for the owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub at: u64,
    pub text: Both,
    pub receipt: Option<u64>,
    /// Went wrong or was missed.
    pub attention: bool,
    /// What it is about, so that one thing is told once.
    pub about: Option<String>,
    /// Sent without a question.
    #[serde(default)]
    pub by_itself: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Closed {
    pub id: String,
    pub kind: DecisionKind,
    pub question: Both,
    pub answer: Both,
    pub at: u64,
    pub receipt: Option<u64>,
}

/// A refusal, in both languages. Nothing changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct No {
    pub code: ErrorCode,
    pub message: Both,
    pub next: Both,
}

impl No {
    pub fn new(code: ErrorCode, message: [&str; 2], next: [&str; 2]) -> No {
        No {
            code,
            message: Both::new(message[0], message[1]),
            next: Both::new(next[0], next[1]),
        }
    }

    pub fn not_accepted(message: [&str; 2]) -> No {
        No::new(
            ErrorCode::NotAccepted,
            message,
            ["Change it and try again.", "Ubah lalu coba lagi."],
        )
    }

    pub fn not_here() -> No {
        No::new(
            ErrorCode::NotFound,
            ["This is not here.", "Ini tidak ada di sini."],
            ["Go back to your day.", "Kembali ke hari Anda."],
        )
    }

    pub fn changed(message: [&str; 2]) -> No {
        No::new(
            ErrorCode::Changed,
            message,
            ["Reload the page.", "Muat ulang halaman."],
        )
    }

    /// Reeve cannot trust or write its records.
    pub fn stopped() -> No {
        No::new(
            ErrorCode::Stopped,
            [
                "Reeve could not write its records, so it did nothing.",
                "Reeve tidak bisa menulis catatannya, jadi tidak melakukan apa pun.",
            ],
            [
                "Check that the disk is not full. Reeve tries again by itself.",
                "Periksa apakah disk penuh. Reeve mencoba lagi sendiri.",
            ],
        )
    }
}
