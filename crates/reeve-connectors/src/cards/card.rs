//! The types of a card. Every struct refuses a field that it does not know, so that a part that is
//! spelled wrong is not read as a part that is missing, and the other way round. Sentences that an
//! owner may read are in English in the card and translated in `words`; no sentence is in two
//! places.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// One card: one place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
    /// Which place: lower case letters, digits and dashes, from a letter, at most 64 characters.
    /// The recorded answers lie in a folder of this name beside the card.
    pub id: String,
    /// Which version of the card, from 1. It goes up when anything else in the card changed.
    pub version: u32,
    /// Which of the four lanes.
    pub lane: Lane,
    /// Who may allow this, and how Reeve knows that the place belongs to the owner.
    pub right: Right,
    /// How Reeve gets in, and which addresses may be called.
    pub way: Way,
    /// The two or three questions that decide before starting.
    pub asks: Vec<Ask>,
    /// Each thing that is read.
    pub read: Vec<Read>,
    /// Each thing that may be changed. Empty at the start.
    pub change: Vec<Change>,
    /// Which number makes a row unique, and which time says it is newer.
    pub count: Count,
    /// In which unit figures come and how each deduction is named. For a place with figures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub money: Option<Money>,
    /// Signs that the meaning changed.
    pub usual: Usual,
    /// How many calls, and what to do when it is too much. For a place with calls.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<Speed>,
    /// What a call or a month costs, in rupiah, or that no price was found.
    pub cost: Cost,
    /// The terms of the place.
    pub terms: Terms,
    /// What stays, and what the owner does, when the place is gone.
    pub gone: String,
    /// Good, empty, broken, repeated, late and hostile answers, all invented.
    pub recorded: Recorded,
    /// Every sentence of the card in Indonesian and English.
    pub words: Vec<Word>,
}

/// The four lanes, by right and by danger. In a file it is the number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub enum Lane {
    /// 1: what the owner downloads or types. On at the start.
    YourFiles,
    /// 2: own shop, own web shop, own accounts. Reading only at the start; each change is approved.
    YourPlaces,
    /// 3: search, news, official figures. Off at the start.
    DataOfOthers,
    /// 4: jobs for people, orders to suppliers, bookings. Always asks, inside a budget.
    PromisesToOutsiders,
}

impl From<Lane> for u8 {
    fn from(lane: Lane) -> u8 {
        match lane {
            Lane::YourFiles => 1,
            Lane::YourPlaces => 2,
            Lane::DataOfOthers => 3,
            Lane::PromisesToOutsiders => 4,
        }
    }
}

impl TryFrom<u8> for Lane {
    type Error = String;

    fn try_from(n: u8) -> Result<Lane, String> {
        match n {
            1 => Ok(Lane::YourFiles),
            2 => Ok(Lane::YourPlaces),
            3 => Ok(Lane::DataOfOthers),
            4 => Ok(Lane::PromisesToOutsiders),
            _ => Err(format!("the lane is 1, 2, 3 or 4, not {n}")),
        }
    }
}

/// `right`: who may allow this, and the proof that the place is the owner's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Right {
    /// "The seller downloads it from the own seller pages." A sentence.
    pub who: String,
    /// How Reeve knows that the place is the owner's: "a file from the owner's own pages", "a key
    /// that the owner made in the shop". A sentence.
    pub proof: String,
}

/// `way`: how Reeve gets in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Way {
    pub kind: WayKind,
    /// For a file: the form of the file. Not there for the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<FileForm>,
    /// The addresses that may be called, and no others: `https://` and a whole host, no wildcard.
    /// Empty for a file and for what is done by hand.
    pub addresses: Vec<String>,
    /// What the platform demands before it lets anybody in (an account of a kind, an audit, a
    /// waiting time). Each one has a question in `asks`.
    pub demands: Vec<Demand>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WayKind {
    /// A file that the owner brings.
    File,
    /// The owner's own key.
    Key,
    /// A bridge to a place that has no interface.
    Bridge,
    /// By hand: Reeve writes, the owner does.
    Hand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileForm {
    Xlsx,
    Csv,
    /// Either of them, said by the file itself.
    Either,
}

/// A demand of the platform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Demand {
    /// A short name, lower case with dashes, that `asks` points to.
    pub id: String,
    /// The demand as a sentence.
    pub text: String,
}

/// `asks`: one question that decides before starting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ask {
    pub id: String,
    /// The question, in one sentence.
    pub question: String,
    /// The answers that the owner can press, as sentences.
    pub answers: Vec<String>,
    /// The demands (`way.demands[].id`) that this question settles.
    pub settles: Vec<String>,
}

/// `read`: one thing that is read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Read {
    /// The name of the thing: `orders`, `payout`, `stock`.
    pub thing: String,
    /// The fields that are kept, each with what it is.
    pub keep: Vec<Kept>,
    /// The fields that are dropped while reading, by the name in the file. A field that can hold a
    /// person is here, never in `keep`.
    pub drop: Vec<String>,
    /// How a file of this thing is read, for a place that gives files (T-CN-757).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<FileRead>,
}

/// How a file is read: what each column is, where the form was taken from, and which of its columns
/// no real file has shown yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileRead {
    /// The `Form` of `reeve-control` (`book/lines.rs`) without `source`, `version` and `once`: those
    /// are the id and the version of the card and `count.by`. The headings of the file are the keys
    /// of `columns`, one key for each language. A kept field of `keep` is a column that is not
    /// `nothing`; a field of `drop` is not in `columns`, because it is cut before anything is read.
    pub form: serde_json::Value,
    /// Another way to write a heading of `form` or `drop`, for example in the other language of the
    /// file: the heading of the file, then the heading of the form that it is. A form has one column
    /// for each role, so a heading in two languages is one column and one alias.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub aliases: std::collections::BTreeMap<String, String>,
    /// Sheets of the file that hold no rows of this thing (a page of notes).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip_sheets: Vec<String>,
    /// Rows under the headings that explain a column and hold no data.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rows_after_heading: u32,
    /// Where the headings were taken from, one entry for each page. At least one.
    pub sources: Vec<Source>,
    /// Headings that no real file has shown: they are in `form`, and the card says so on the screen.
    /// A card with such headings may read and show, and changes nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unseen: Vec<String>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// A public page that a form was taken from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// `https://`, a page that anybody can open without signing in.
    pub link: String,
    /// The day it was read, `YYYY-MM-DD`.
    pub read_on: String,
    /// Who wrote the page.
    pub by: Author,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Author {
    /// The platform itself.
    Platform,
    /// Somebody else (a tool for sellers, a template).
    ThirdParty,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    /// The name of the field in the file.
    pub name: String,
    pub kind: KeptKind,
}

/// What a kept field is. `Person` is a field that can hold a person (a name, a phone number, an
/// address, a note): the check refuses it in `keep`, and the kind exists so that it can say why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeptKind {
    Id,
    Text,
    Number,
    Money,
    Day,
    YesNo,
    Person,
}

/// `change`: one thing that may be changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub thing: String,
    pub limits: Limits,
    /// The way back, or the word that there is none and why.
    pub back: WayBack,
}

/// The limits of a change. A limit that is not there is not set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// The largest step of a price or a stock, in percent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_percent: Option<u32>,
    /// The most changes in one day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_day: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WayBack {
    /// How the old value is put back: a sentence.
    Undo(String),
    /// There is none, and why: a sentence.
    None(String),
}

/// `count`: what makes a row one row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Count {
    /// Whether a file counts by its rows or by its orders.
    pub by: Counting,
    /// The fields that make a row unique, by the name in the file. At least one.
    pub unique: Vec<String>,
    /// The field with the time that says a row is newer.
    pub newer: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Counting {
    /// Each row is its own (a payout, a bank statement): two files that overlap count a row once.
    Rows,
    /// An order is one order: the newest file is right about it.
    Orders,
}

/// `money`: the figures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Money {
    pub unit: Unit,
    /// Each deduction: the field in the file and its name as a sentence.
    pub deductions: Vec<Deduction>,
    /// What happens to a deduction that has no name here.
    pub unknown_deduction: UnknownDeduction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Rupiah,
    ThousandRupiah,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deduction {
    pub field: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownDeduction {
    /// Count it and show it by the name it has in the file.
    CountAndShowByName,
    /// Stop reading and ask.
    Stop,
}

/// `usual`: signs that the meaning changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Usual {
    pub columns: Columns,
    /// The field that holds a version of the form, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_field: Option<String>,
    /// The middle price may jump by this factor and no more: 1 to 5.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub middle_price_factor: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Columns {
    /// The names of the columns are exactly these, in any order: one more or one less is refused by
    /// name.
    Exact,
    /// These are there; others may be.
    AtLeast,
}

/// `speed`: how fast Reeve may call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Speed {
    pub calls_per_minute: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calls_per_day: Option<u32>,
    /// What Reeve does when the platform answers that it is too much.
    pub when_too_much: TooMuch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TooMuch {
    SlowDown,
    Stop,
}

/// `cost`: what the place costs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Cost {
    /// Rp0.
    Free,
    /// Rupiah for a call, a month, or both.
    Rupiah {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        per_call: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        per_month: Option<u64>,
    },
    /// No price was found. Lane 3 stays off.
    NoPriceFound,
}

/// `terms`: the terms of the place, read on a day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Terms {
    /// `https://`, the page of the terms.
    pub link: String,
    /// The day they were read, `YYYY-MM-DD`. Older than 90 days: no change is made, and the card
    /// is due.
    pub read_on: String,
    /// The one rule that matters, in one sentence.
    pub rule: String,
}

/// `recorded`: the answers of the place, all invented, as files in the folder of the card. Each
/// kind has at least one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recorded {
    pub good: Vec<String>,
    pub empty: Vec<String>,
    pub broken: Vec<String>,
    pub repeated: Vec<String>,
    pub late: Vec<String>,
    pub hostile: Vec<String>,
}

/// `words`: one sentence of the card and its two languages. `en` is the sentence as it stands in
/// the card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Word {
    pub en: String,
    pub id: String,
}

impl Card {
    /// Every sentence of the card that an owner may read, once each, in the order of the card.
    /// `words` has to hold each of them in both languages.
    pub fn sentences(&self) -> Vec<&str> {
        let mut all: Vec<&str> = vec![&self.right.who, &self.right.proof];
        all.extend(self.way.demands.iter().map(|d| d.text.as_str()));
        for ask in &self.asks {
            all.push(&ask.question);
            all.extend(ask.answers.iter().map(String::as_str));
        }
        for change in &self.change {
            match &change.back {
                WayBack::Undo(s) | WayBack::None(s) => all.push(s),
            }
        }
        if let Some(money) = &self.money {
            all.extend(money.deductions.iter().map(|d| d.name.as_str()));
        }
        all.push(&self.terms.rule);
        all.push(&self.gone);
        let mut seen = BTreeSet::new();
        all.retain(|s| seen.insert(*s));
        all
    }
}
