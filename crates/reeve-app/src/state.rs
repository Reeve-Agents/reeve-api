//! Everything the program knows besides its receipts (`state.json`), and the words for a refusal.

use crate::api::{Change, DecisionKind, ErrorCode, Field, Tongue};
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
    /// The supplier bills the owner wrote down (T-PL-970).
    #[serde(default)]
    pub bills: crate::bills::BillBook,
    /// The money that has not come in yet (T-PL-750).
    #[serde(default)]
    pub promises: crate::promises::PromiseBook,
    /// When Reeve ran (T-UX-751).
    #[serde(default)]
    pub ran: crate::desk::Ran,
    /// The files the owner read in: what they come to and which file holds the lines (T-PL-755).
    #[serde(default, skip_serializing_if = "crate::book_store::BookList::is_empty")]
    pub book: crate::book_store::BookList,
    /// What the owner said that things cost, and which names are one thing (T-DP-756).
    #[serde(
        default,
        skip_serializing_if = "reeve_control::book::costs::Things::is_empty"
    )]
    pub things: reeve_control::book::costs::Things,
    /// What the owner said about ads, by place and days (T-DP-757).
    #[serde(
        default,
        skip_serializing_if = "reeve_control::book::ads::AdBook::is_empty"
    )]
    pub ads: reeve_control::book::ads::AdBook,
    /// What the owner said about money that may be in two files (BR-034).
    #[serde(default, skip_serializing_if = "crate::same_money::Said::is_empty")]
    pub same_money: crate::same_money::Said,
    /// The last presses of the owner with their answers, so that none counts twice (T-VF-975).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub presses: Vec<crate::presses::Press>,
    /// The press that is being written down now. Still here after a start: it was cut off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doing: Option<crate::presses::Doing>,
    /// The pay of each month and the advances given (T-PL-971).
    #[serde(default)]
    pub pay: crate::pay::PayBook,
    /// What the owner typed on the month page (T-CN-972).
    #[serde(default)]
    pub month: crate::month::MonthBook,
    /// The messages the owner sends by hand, and what she said of them (T-CN-980).
    #[serde(default)]
    pub hand: crate::hand::HandBook,
    /// The locked copies of the records (T-PL-964): where, with which keys, how it went. No secret.
    #[serde(default)]
    pub backup: crate::backup::BackupBook,
    /// The last time Reeve was seen running, by the real clock, kept only while a customer's question
    /// is open: the time away is given back to the question (T-WF-961).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub looked_real: Option<u64>,
    /// Set when this Reeve was put back from a copy (T-PL-965): what the owner has to see first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore: Option<crate::restore::RestoreBook>,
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
    /// After how many minutes without a press Reeve locks. `None`: the usual ([`crate::lock`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock_minutes: Option<u16>,
    pub automations: Vec<Automation>,
    /// People whose erase was saved but not finished: the words in the chat file go at the next
    /// start or tick (T-PL-969).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub erasing: Vec<String>,
    /// People who were erased while the folder of the copies could not be written: their note
    /// (the code, and when) is written there as soon as it can be (T-PL-969).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub erased_note: std::collections::BTreeMap<String, u64>,
    /// What waits in the inbox for the owner to read.
    #[serde(default)]
    pub notes: Vec<Note>,
    pub telling: Option<Telling>,
    /// The language the owner pressed on a screen. Only the screens use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen_language: Option<Tongue>,
    /// Addresses that got the words that say who writes and how to stop (T-CN-956).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub greeted: BTreeSet<String>,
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
    /// The question on the morning of a run about money that goes by itself (T-WF-962).
    #[serde(default)]
    pub who_paid: Option<AskedPaid>,
    /// The owner was asked for another time, because this one runs in the night (T-PL-963).
    #[serde(default)]
    pub time_asked: bool,
}

/// "Has one of these paid since yesterday?", asked for one run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskedPaid {
    /// The moment the run is planned for.
    pub run: u64,
    /// Since when the owner can answer.
    pub asked: u64,
    /// Answered, or the run has started.
    pub over: bool,
}

/// What helps to count the clean runs of the approved version (T-WF-958). The count itself is in
/// the receipts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Trusted {
    pub runs: Vec<OpenRun>,
    /// The amounts in the last message each person got. Somebody who is not in here is new.
    pub sent: BTreeMap<String, Vec<u64>>,
    /// A short hash of the name in the last message each person got: the name is in the state
    /// beside the person and never in a receipt. A person who is not in here (an older state) asks.
    pub names: BTreeMap<String, String>,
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
    /// No permission is written down.
    NoPermission,
    /// The first message to this number or email.
    NewAddress,
    /// The name is not the one in the last message to them.
    Name,
}

/// A run with messages that are not all over yet.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct OpenRun {
    pub id: String,
    pub at: u64,
    /// Who gets a message, with the amounts in it.
    pub to: BTreeMap<String, Vec<u64>>,
    /// The name each of them had in the message, as a short hash.
    pub names: BTreeMap<String, String>,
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
    /// The figures and links in the text that the owner wrote and said yes to: Reeve cannot check them.
    /// Only the answer to that question puts something here; a changed text asks again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub figures_ok: Vec<String>,
    /// The text the yes was for: another text, even with the same figures, asks again.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub figures_text: String,
    /// The text before the last change of the text: nothing when that change was the first (then the
    /// text is the one that came from the words). A "no" to the question about figures goes back to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_before: Option<Vec<String>>,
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
    /// For a developer, never for the owner: where Reeve stopped and what failed there. Only for
    /// [`ErrorCode::Stopped`]. Fixed words, never a name or a text of the owner. For
    /// [`ErrorCode::Asked`] it is the number the owner is asked about, and goes only to the owner.
    /// Boxed so that a refusal stays small.
    pub why: Option<Box<str>>,
    /// The box of the form that is refused: the screen puts the cursor there (W6-4R-9). `None` when
    /// no one box is at fault.
    pub field: Option<Field>,
}

impl No {
    pub fn new(code: ErrorCode, message: [&str; 2], next: [&str; 2]) -> No {
        No {
            code,
            message: Both::new(message[0], message[1]),
            next: Both::new(next[0], next[1]),
            why: None,
            field: None,
        }
    }

    /// The refusal is about this box of the form.
    pub fn at(mut self, field: Field) -> No {
        self.field = Some(field);
        self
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

    /// Reeve cannot trust or write its records. The reason is the place that asked for this.
    #[track_caller]
    pub fn stopped() -> No {
        No::stopped_for(place(std::panic::Location::caller(), None))
    }

    /// The same, with what failed there: a refused receipt, a failed write, a full disk.
    #[track_caller]
    pub fn stopped_by(cause: &dyn std::fmt::Debug) -> No {
        No::stopped_for(place(std::panic::Location::caller(), Some(cause)))
    }

    /// The same, with a reason that is already written.
    pub fn stopped_for(why: String) -> No {
        let mut no = No::new(
            ErrorCode::Stopped,
            [
                "Reeve could not write its records, so it did nothing.",
                "Reeve tidak bisa menulis catatannya, jadi tidak melakukan apa pun.",
            ],
            [
                "Check that the disk is not full. Reeve tries again by itself.",
                "Periksa apakah disk penuh. Reeve mencoba lagi sendiri.",
            ],
        );
        no.why = Some(why.into_boxed_str());
        no
    }
}

/// "decide.rs:759 RawPii([Finding { path: "", kind: Phone }])": the file and line that stopped, and
/// the name of what failed there. Everything a text can hold is cut out: only names, kinds and
/// numbers of the error stay, so no name or word of the owner is ever in it.
fn place(at: &std::panic::Location<'_>, cause: Option<&dyn std::fmt::Debug>) -> String {
    let file = at.file().rsplit(['/', '\\']).next().unwrap_or("?");
    let mut out = format!("{file}:{}", at.line());
    if let Some(cause) = cause {
        let mut inside = false;
        let mut text = String::new();
        let mut letters = format!("{cause:?}").chars().collect::<Vec<_>>().into_iter();
        while let Some(c) = letters.next() {
            match (c, inside) {
                ('"', _) => {
                    inside = !inside;
                    text.push('"');
                }
                // What follows a backslash in a text is part of the text.
                ('\\', true) => {
                    letters.next();
                }
                (_, true) => {}
                (c, false) => text.push(c),
            }
        }
        let text: Vec<&str> = text.split_whitespace().collect();
        out.push(' ');
        out.extend(text.join(" ").chars().take(160));
    }
    out
}

#[cfg(test)]
mod reason_tests {
    use super::*;

    #[derive(Debug)]
    #[allow(dead_code)]
    enum Cause {
        Receipt(Vec<Finding>),
        Said(String),
    }

    #[derive(Debug)]
    #[allow(dead_code)]
    struct Finding {
        path: String,
        kind: Kind,
    }

    #[derive(Debug)]
    enum Kind {
        Phone,
    }

    #[test]
    fn the_reason_holds_names_and_numbers_and_no_text() {
        let cause = Cause::Receipt(vec![Finding {
            path: "$.text".into(),
            kind: Kind::Phone,
        }]);
        let why = No::stopped_by(&cause).why.unwrap();
        assert!(why.starts_with("state.rs:"), "{why}");
        assert!(why.contains("Receipt") && why.contains("Phone"), "{why}");
        assert!(!why.contains("$.text"), "{why}");
        let why = No::stopped_by(&Cause::Said("Sari Contoh, 0812-0000-0001".into()))
            .why
            .unwrap();
        assert!(!why.contains("Sari") && !why.contains("0812"), "{why}");
        // Never longer than a line.
        let long = format!("{:?}", "x".repeat(1000));
        assert!(No::stopped_by(&long).why.unwrap().chars().count() < 200);
    }
}
