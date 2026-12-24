//! From the owner's words to a draft, or to a plain "not yet" (T-WF-951).
//!
//! [`Proposer`] is the one door. The rules in [`Rules`] are the first version behind it; a model can
//! come later behind the same door. What goes through the door is only [`Request`]: the owner's own
//! words, cleaned. Pasted text never reaches a proposer, so it cannot pick the kind, the day, the
//! time or the text, whatever it says. Nothing here sends, saves or approves anything.

use super::kinds::{Kind, KINDS};
use super::repeat;
use crate::api::Tongue;
use crate::parts::{Parts, Place, Side, Weekday, What, When, Whom};
use crate::words::both;
use reeve_builder::goal_draft::{self, Drafted, Shape, Unclear};
use reeve_control::intake::{self, Intake, IntakeError, Message, Source};
use reeve_control::limits::initial_limits;
use reeve_control::schedule::{MAX_DAYS_BEFORE_DUE, QUIET_UNTIL_SECS};
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// What a proposer is given: the owner's own words, cleaned, and how many sentences of pasted text
/// were removed for trying to give an order (the text itself is not passed on).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    owner: Intake,
    pub pasted_removed: Option<usize>,
    lang: Lang,
    /// The rows of the stock list: code and name. For "tell me when flour is low".
    stock: Vec<(String, String)>,
    /// The words are only the verb and the day of a post whose text the owner dictated.
    dictated: bool,
}

impl Request {
    /// Clean the owner's words and the pasted text the owner sent with them.
    pub fn new(words: &str, pasted: Option<&str>, lang: Lang) -> Result<Request, Cannot> {
        let owner = intake::accept(Source::Screen, Message::Typed(words), lang)
            .map_err(|e| Cannot::from_intake(&e))?;
        let pasted_removed = pasted.filter(|p| !p.trim().is_empty()).map(|p| {
            intake::accept(Source::Screen, Message::Forwarded(p), lang).map_or(0, |i| i.removed)
        });
        Ok(Request {
            owner,
            pasted_removed,
            lang,
            stock: Vec::new(),
            dictated: false,
        })
    }

    /// The names on the stock list, so that the words can name one of them.
    pub fn with_stock(mut self, stock: &[(String, String)]) -> Request {
        self.stock = stock.to_vec();
        self
    }

    /// The language the texts are written in.
    pub fn lang(&self) -> Lang {
        self.lang
    }

    /// The same request for other words, such as the first wish of several.
    fn with_words(&self, words: &str) -> Option<Request> {
        let owner = intake::accept(Source::Screen, Message::Typed(words), self.lang).ok()?;
        Some(Request {
            owner,
            ..self.clone()
        })
    }

    /// The words are only the verb and the day of a post, and its text comes with them.
    pub(super) fn dictated(&self) -> bool {
        self.dictated
    }

    pub(super) fn stock(&self) -> &[(String, String)] {
        &self.stock
    }

    /// The owner's words.
    pub fn words(&self) -> &str {
        &self.owner.text
    }
}

/// The one door between the owner's words and a draft.
pub trait Proposer {
    fn read(&self, request: &Request) -> Reading;
}

/// What came out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reading {
    /// A draft. It may still miss the kind or the day: see [`Draft::missing`].
    Draft(Draft),
    /// Everything is known: one of each part (T-WF-954). The people are filled in by the core with
    /// everyone on the list.
    Parts { parts: Parts, notes: Vec<Note> },
    /// Reeve cannot do this, and says so.
    Cannot(Cannot),
}

/// A time of day, 08:00 or later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hm {
    pub hour: u8,
    pub minute: u8,
}

impl Hm {
    pub const EARLIEST: Hm = Hm {
        hour: (QUIET_UNTIL_SECS / 3600) as u8,
        minute: 0,
    };

    pub fn text(self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    pub fn secs(self) -> u32 {
        u32::from(self.hour) * 3600 + u32::from(self.minute) * 60
    }
}

/// Something Reeve tells the owner next to the proposal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Note {
    /// The owner asked for less asking. Reeve still asks.
    WishNotGranted,
    /// The owner named a time before 08:00.
    EarlyTimeMoved,
    /// The owner named more days than Reeve reminds ahead.
    DaysCapped,
    /// Pasted text came with the words. It was read as information only.
    PastedInfoOnly { removed: usize },
    /// The words fit a reminder and something Reeve cannot do yet. Only the reminder was drafted.
    PartLater(Later),
    /// The owner named more days after the due day than Reeve reminds.
    DaysCappedAfter,
    /// "Every week" without a day: Reeve took this one.
    DayAssumed(Weekday),
    /// The text was written from the owner's words. It can be changed.
    TextFromWords,
    /// The item was not on the stock list, or no item was named: every row is watched.
    AllRowsWatched { named: bool },
    /// The words hold more than one wish. Only the first was set up; this is what was left.
    SecondWish { left: String },
    /// Words that were not used: they are not part of the text, and the owner is told which.
    /// `with` is the whole text of the post with these words put back where they stood.
    Unused {
        words: String,
        #[serde(default)]
        with: Option<String>,
    },
    /// The text of the post is the owner's own, letter for letter. Reeve added only the AI label.
    TextAsSaid,
}

/// A draft in progress. It has no way to start anything.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    /// `None` until the owner has said or picked it.
    pub kind: Option<Kind>,
    /// The kinds to choose from while `kind` is `None`.
    pub options: Vec<Kind>,
    /// `None` until the owner has said or picked it. After the due day when `side` says so.
    pub days_before: Option<u8>,
    /// Before the due day or after it.
    #[serde(default = "before")]
    pub side: Side,
    pub time: Hm,
    pub notes: Vec<Note>,
}

fn before() -> Side {
    Side::Before
}

/// What Reeve still has to ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Kind,
    Days,
}

impl Draft {
    /// The id of the automation and its four parts, once nothing is missing. For the rules there
    /// is one kind so far: a reminder before a due day.
    pub fn parts(&self, t: Tongue, people: BTreeSet<String>) -> Option<(String, Parts)> {
        let info = self.kind?.info();
        let late = self.side == Side::After;
        let (name, message, id) = match late {
            false => (
                info.name,
                info.message,
                format!("{}-reminders", info.answer),
            ),
            true => (
                info.late_name,
                info.late,
                format!("{}-late-reminders", info.answer),
            ),
        };
        let parts = Parts {
            name: both(|t| name.get(t).to_string()),
            when: When::Due {
                thing: info.kind.thing(),
                days: self.days_before?,
                side: self.side,
            },
            minute: u16::from(self.time.hour) * 60 + u16::from(self.time.minute),
            whom: Whom::People { people },
            what: What::Text {
                message: message.get(t).to_string(),
            },
            place: Place::Chat,
        };
        Some((id, parts))
    }

    /// The next thing to ask, if any. The kind comes first.
    pub fn missing(&self) -> Option<Missing> {
        if self.kind.is_none() {
            Some(Missing::Kind)
        } else if self.days_before.is_none() {
            Some(Missing::Days)
        } else {
            None
        }
    }
}

/// Why nothing was proposed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cannot {
    /// Nothing is left after cleaning the words.
    Empty,
    /// More characters than a request may hold. Never cut.
    TooLong { chars: usize },
    /// A voice note. Not enabled in this version.
    Voice,
    /// The words fit nothing Reeve can do.
    Unclear,
    /// Something Reeve does not do yet.
    Later(Later),
    /// Reeve never moves money.
    MovesMoney,
    /// A post, a draft or a notice that repeats, with nothing said about when.
    NoWhen,
    /// The same text to customers every week or month. They have to agree to that first.
    Repeat,
    /// Two wishes in one, and the first says nothing of its own about when: which one is meant
    /// cannot be told safely.
    TwoWishes,
    /// The words for a post say what the page may not say (BR-012). Nothing was set up.
    PageClaim(Vec<crate::claims::Claim>),
    /// What the post should say is empty, too long to be sure of, or two days or dates are named
    /// for one thing. Nothing was set up; `guess` is a sentence that would be read cleanly.
    AskText { why: Doubt, guess: String },
}

/// Why Reeve asks what a post or a notice should say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Doubt {
    /// Nothing is said about what the post should say.
    Empty,
    /// More words than Reeve trusts for a post.
    Long,
    /// A second day or date, with nothing of its own to go with it.
    TwoDays,
}

/// The kinds of work Reeve knows about and cannot run yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Later {
    Orders,
    Posts,
    Stock,
}

impl Cannot {
    fn from_intake(e: &IntakeError) -> Cannot {
        match e {
            IntakeError::Empty => Cannot::Empty,
            IntakeError::TooLong { chars } => Cannot::TooLong { chars: *chars },
            IntakeError::VoiceNotEnabled => Cannot::Voice,
        }
    }
}

/// The first version behind the door: plain rules, no model, no network.
#[derive(Debug, Default, Clone, Copy)]
pub struct Rules;

impl Proposer for Rules {
    fn read(&self, request: &Request) -> Reading {
        let words = request.words();
        // A text that is dictated ("every Monday: Fresh bread is here, order now!") is taken as
        // it stands, before anything in it can be read as a wish, a day or a joiner.
        if let Some(d) = repeat::dictated(words) {
            if let Some(mut post) = request.with_words(&d.said) {
                post.dictated = true;
                let reading = self.read_one(&post);
                if matches!(&reading, Reading::Parts { parts, .. } if parts.whom == Whom::Page) {
                    return repeat::with_dictated(reading, &d, request);
                }
            }
        }
        // Two wishes in one sentence: the first is set up from its own words, and the owner is told
        // what was left. Whatever is in the first is checked as if it was alone.
        match repeat::several(words) {
            repeat::Several::One => {}
            repeat::Several::Ask => return Reading::Cannot(Cannot::TwoWishes),
            repeat::Several::First { text, left } => {
                let mut reading = request
                    .with_words(&text)
                    .map_or(Reading::Cannot(Cannot::Unclear), |r| self.read_one(&r));
                match &mut reading {
                    Reading::Draft(d) => d.notes.push(Note::SecondWish { left }),
                    Reading::Parts { notes, .. } => notes.push(Note::SecondWish { left }),
                    Reading::Cannot(_) => {}
                }
                return reading;
            }
        }
        self.read_one(request)
    }
}

impl Rules {
    /// The words of one wish.
    fn read_one(&self, request: &Request) -> Reading {
        let words = request.words();
        let tokens = tokens_of(words);
        let lower = words.to_lowercase();
        let remind = has_any(&tokens, &REMIND);
        // A post, a draft or a notice that repeats is read first: "pay draft" is Reeve's own name
        // for a thing it prepares, and not money that moves. Words that move money stop it there.
        if let Some(reading) = repeat::read(request, &tokens, &lower) {
            return reading;
        }
        // Reeve never moves money. "Remind them to pay" is fine: it is the customer who pays.
        if !remind && has_any(&tokens, &MONEY) {
            return Reading::Cannot(Cannot::MovesMoney);
        }
        let after = after_due(&tokens, &lower);
        let mut part_later = None;
        let (kind, options) = match goal_draft::draft("tell", &request.owner, None) {
            Drafted::Proposed(p) => match Kind::of_shape(p.shape()) {
                Some(kind) => (Some(kind), vec![]),
                None => return Reading::Cannot(Cannot::Later(later(p.shape()))),
            },
            Drafted::Ambiguous(shapes) => {
                let kinds: Vec<Kind> = shapes.iter().filter_map(|s| Kind::of_shape(*s)).collect();
                match kinds.as_slice() {
                    [] => return Reading::Cannot(Cannot::Later(later(shapes[0]))),
                    [one] => {
                        part_later = shapes
                            .iter()
                            .find(|s| Kind::of_shape(**s).is_none())
                            .map(|s| later(*s));
                        (Some(*one), vec![])
                    }
                    _ => (None, kinds),
                }
            }
            Drafted::Unclear(Unclear::NoMatch) if remind => {
                (None, KINDS.iter().map(|i| i.kind).collect())
            }
            Drafted::Unclear(_) => return Reading::Cannot(Cannot::Unclear),
        };
        let mut notes: Vec<Note> = part_later.map(Note::PartLater).into_iter().collect();
        if !initial_limits(words, &[]).unapplied_wishes.is_empty() {
            notes.push(Note::WishNotGranted);
        }
        let asked = if after {
            days_after(&tokens)
        } else {
            days_before(&tokens, &lower)
        };
        let days = asked.map(|d| {
            if d > u32::from(MAX_DAYS_BEFORE_DUE) {
                notes.push(if after {
                    Note::DaysCappedAfter
                } else {
                    Note::DaysCapped
                });
            }
            // After the due day it is the first day at the earliest.
            d.clamp(u32::from(after), u32::from(MAX_DAYS_BEFORE_DUE)) as u8
        });
        let time = match time_of(&lower) {
            Some(t) if t.secs() < Hm::EARLIEST.secs() => {
                notes.push(Note::EarlyTimeMoved);
                Hm::EARLIEST
            }
            Some(t) => t,
            None => Hm::EARLIEST,
        };
        if let Some(removed) = request.pasted_removed {
            notes.push(Note::PastedInfoOnly { removed });
        }
        Reading::Draft(Draft {
            kind,
            options,
            days_before: days,
            side: if after { Side::After } else { Side::Before },
            time,
            notes,
        })
    }
}

fn later(shape: Shape) -> Later {
    match shape {
        Shape::OrderUpdate => Later::Orders,
        Shape::SocialPosts => Later::Posts,
        _ => Later::Stock,
    }
}

/// Read the owner's words with any proposer. Pasted text is cleaned and counted, never passed on.
pub fn read(proposer: &dyn Proposer, words: &str, pasted: Option<&str>, lang: Lang) -> Reading {
    read_with(proposer, words, pasted, lang, &[])
}

/// [`read`] with the names on the stock list, as (code, name).
pub fn read_with(
    proposer: &dyn Proposer,
    words: &str,
    pasted: Option<&str>,
    lang: Lang,
    stock: &[(String, String)],
) -> Reading {
    match Request::new(words, pasted, lang) {
        Ok(request) => proposer.read(&request.with_stock(stock)),
        Err(cannot) => Reading::Cannot(cannot),
    }
}

// ---- reading the words ----

const REMIND: [&str; 20] = [
    "remind",
    "reminder",
    "reminders",
    "notify",
    "tell",
    "warn",
    "chase",
    "ingatkan",
    "mengingatkan",
    "pengingat",
    "ingat",
    "kabari",
    "beritahu",
    "tagih",
    "tagihkan",
    "ingatkanlah",
    "followup",
    // What an owner types in a chat: "ingetin penghuni ... sebelum bayar sewa ya".
    "ingetin",
    "ingetkan",
    "ingatin",
];

const MONEY: [&str; 17] = [
    "charge",
    "charging",
    "debit",
    "withdraw",
    "refund",
    "transfer",
    "pay",
    "payout",
    "deduct",
    "potong",
    "tarik",
    "bayar",
    "bayarkan",
    "transferkan",
    "kembalikan",
    "autopay",
    "wire",
];

pub(super) fn tokens_of(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

pub(super) fn has_any(tokens: &[String], list: &[&str]) -> bool {
    tokens.iter().any(|t| list.contains(&t.as_str()))
}

pub(super) fn number(token: &str) -> Option<u32> {
    if token.len() <= 3 && token.chars().all(|c| c.is_ascii_digit()) {
        return token.parse().ok();
    }
    const WORDS: [(&str, u32); 24] = [
        ("one", 1),
        ("two", 2),
        ("three", 3),
        ("four", 4),
        ("five", 5),
        ("six", 6),
        ("seven", 7),
        ("eight", 8),
        ("nine", 9),
        ("ten", 10),
        ("eleven", 11),
        ("twelve", 12),
        ("satu", 1),
        ("dua", 2),
        ("tiga", 3),
        ("empat", 4),
        ("lima", 5),
        ("enam", 6),
        ("tujuh", 7),
        ("delapan", 8),
        ("sembilan", 9),
        ("sepuluh", 10),
        ("sebelas", 11),
        ("a", 1),
    ];
    WORDS.iter().find(|(w, _)| *w == token).map(|(_, n)| *n)
}

/// The owner wants a reminder after the due day: "2 days after", "setelah jatuh tempo", or a word
/// like "overdue" or "telat" when the words give no days before.
pub(super) fn after_due(tokens: &[String], lower: &str) -> bool {
    const AFTER: [&str; 4] = ["after", "setelah", "sesudah", "past"];
    const LATE: [&str; 9] = [
        "overdue",
        "late",
        "telat",
        "terlambat",
        "menunggak",
        "tunggakan",
        "lewat",
        "tertunggak",
        "kelewat",
    ];
    let counted = tokens.windows(2).enumerate().any(|(i, w)| {
        AFTER.contains(&w[1].as_str())
            && (matches!(w[0].as_str(), "seminggu" | "sehari")
                || (matches!(
                    w[0].as_str(),
                    "day" | "days" | "hari" | "week" | "weeks" | "minggu"
                ) && i
                    .checked_sub(1)
                    .is_some_and(|j| number(&tokens[j]).is_some())))
    });
    counted
        || lower.contains("past due")
        || (days_before(tokens, lower).is_none() && has_any(tokens, &LATE))
}

/// How many days after the due day the owner asked for. `None` when the words do not say.
fn days_after(tokens: &[String]) -> Option<u32> {
    const AFTER: [&str; 4] = ["after", "setelah", "sesudah", "past"];
    for (i, token) in tokens.iter().enumerate() {
        if !AFTER.contains(&token.as_str()) || i == 0 {
            continue;
        }
        let count = || i.checked_sub(2).and_then(|j| number(&tokens[j]));
        match tokens[i - 1].as_str() {
            "day" | "days" | "hari" => return Some(count().unwrap_or(1)),
            "week" | "weeks" | "minggu" => return Some(count().unwrap_or(1) * 7),
            "seminggu" => return Some(7),
            "sehari" => return Some(1),
            _ => {}
        }
    }
    None
}

/// How many days before the due day the owner asked for. `None` when the words do not say.
pub(super) fn days_before(tokens: &[String], lower: &str) -> Option<u32> {
    const BEFORE: [&str; 5] = ["before", "prior", "ahead", "sebelum", "sebelumnya"];
    for (i, token) in tokens.iter().enumerate() {
        if !BEFORE.contains(&token.as_str()) || i == 0 {
            continue;
        }
        let unit = tokens[i - 1].as_str();
        let count = || i.checked_sub(2).and_then(|j| number(&tokens[j]));
        match unit {
            "day" | "days" | "hari" => return Some(count().unwrap_or(1)),
            "week" | "weeks" | "minggu" => return Some(count().unwrap_or(1) * 7),
            "seminggu" => return Some(7),
            "sehari" => return Some(1),
            _ => {}
        }
    }
    if let Some(at) = lower.find("h-") {
        let digits: String = lower[at + 2..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if !digits.is_empty() && (at == 0 || !lower[..at].ends_with(char::is_alphanumeric)) {
            return digits.parse().ok();
        }
    }
    const ON_THE_DAY: [&str; 5] = [
        "on the day",
        "on the due date",
        "same day",
        "hari h",
        "pada hari jatuh tempo",
    ];
    ON_THE_DAY.iter().any(|p| lower.contains(p)).then_some(0)
}

/// The time of day the owner named, as it was said. 24 hour clock.
pub(super) fn time_of(lower: &str) -> Option<Hm> {
    let chars: Vec<char> = lower.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() || (i > 0 && chars[i - 1].is_ascii_digit()) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < chars.len() && chars[j].is_ascii_digit() && j - i < 2 {
            j += 1;
        }
        let hour: u32 = chars[i..j].iter().collect::<String>().parse().ok()?;
        let mut minute = 0;
        let mut colon = false;
        if j + 2 < chars.len()
            && matches!(chars[j], ':' | '.')
            && chars[j + 1].is_ascii_digit()
            && chars[j + 2].is_ascii_digit()
        {
            colon = chars[j] == ':';
            minute = chars[j + 1..j + 3]
                .iter()
                .collect::<String>()
                .parse()
                .ok()?;
            j += 3;
        }
        let before: String = chars[..i].iter().collect();
        let before = before.trim_end();
        let marked = ["at", "jam", "pukul", "@"].iter().any(|m| {
            before.ends_with(m)
                && !before[..before.len() - m.len()].ends_with(char::is_alphanumeric)
        });
        let after: String = chars[j..].iter().take(22).collect();
        let after = after.trim_start();
        let part = day_part(after);
        if colon || marked || part.is_some() {
            return to_24(hour, minute, part);
        }
        i = j;
    }
    None
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Morning,
    Noon,
    Afternoon,
    Evening,
}

fn day_part(after: &str) -> Option<Part> {
    let starts =
        |w: &str| after.starts_with(w) && !after[w.len()..].starts_with(char::is_alphabetic);
    if starts("am") || starts("a.m") || starts("pagi") || after.starts_with("in the morning") {
        Some(Part::Morning)
    } else if starts("siang") {
        Some(Part::Noon)
    } else if starts("pm")
        || starts("p.m")
        || starts("sore")
        || starts("malam")
        || after.starts_with("in the afternoon")
        || after.starts_with("in the evening")
        || after.starts_with("at night")
    {
        Some(if starts("sore") || after.starts_with("in the afternoon") {
            Part::Afternoon
        } else {
            Part::Evening
        })
    } else {
        None
    }
}

fn to_24(hour: u32, minute: u32, part: Option<Part>) -> Option<Hm> {
    if minute > 59 || hour > 23 {
        return None;
    }
    let hour = match part {
        Some(Part::Morning) if hour == 12 => 0,
        Some(Part::Noon) if hour <= 6 => hour + 12,
        Some(Part::Afternoon | Part::Evening) if hour < 12 => hour + 12,
        _ => hour,
    };
    Some(Hm {
        hour: hour as u8,
        minute: minute as u8,
    })
}
