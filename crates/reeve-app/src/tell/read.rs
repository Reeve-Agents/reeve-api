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
    /// The hour fits two times of the day and the words do not say which: this one was taken.
    TimeAssumed { took: String, other: String },
    /// The words order or buy goods. Reeve does not; `items` are the rows it watches instead.
    NoBuying { items: Vec<String> },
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
    /// The hour fits two times of the day: the owner is asked which (the first is the likely one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_choice: Option<[Hm; 2]>,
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
    Time,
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
        } else if self.time_choice.is_some() {
            Some(Missing::Time)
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
        let mut reading = self.read_wishes(request);
        // Reeve never orders or buys for the owner (BR-004): where such words became a note about stock
        // or something else, the first line says so, and the yes stands under it.
        let words = request.words();
        let tokens = tokens_of(words);
        if !has_any(&tokens, &REMIND) && buys_goods(&tokens, &words.to_lowercase()) {
            if let Reading::Parts { parts, notes } = &mut reading {
                let items = match &parts.when {
                    When::Low { rows } => rows
                        .only
                        .iter()
                        .map(|id| {
                            let known = request.stock.iter().find(|(code, _)| code == id);
                            known.map_or_else(|| id.clone(), |(_, name)| name.clone())
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                notes.insert(0, Note::NoBuying { items });
            }
        }
        reading
    }
}

impl Rules {
    fn read_wishes(&self, request: &Request) -> Reading {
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
        let mut time_choice = None;
        let time = match clock_of(&lower) {
            Clock::At(t) if t.secs() < Hm::EARLIEST.secs() => {
                notes.push(Note::EarlyTimeMoved);
                Hm::EARLIEST
            }
            Clock::At(t) => t,
            // Asked: until the owner says, the likely one stands.
            Clock::Either(a, b) => {
                time_choice = Some([a, b]);
                if a.secs() < Hm::EARLIEST.secs() {
                    Hm::EARLIEST
                } else {
                    a
                }
            }
            Clock::None => Hm::EARLIEST,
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
            time_choice,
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

const REMIND: [&str; 24] = [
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
    // Said in the passive: "customers reminded", "pelanggan diingatkan".
    "reminded",
    "diingatkan",
    "diingetin",
    "dikabari",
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

/// What the words say about the time of day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Clock {
    /// No time of day is said.
    None,
    At(Hm),
    /// The hour fits two times of the day: 3 is 03:00 or 15:00, and "pagi jam 7 malam" says both. The
    /// first is the one that suits sending.
    Either(Hm, Hm),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Morning,
    Noon,
    Afternoon,
    Evening,
}

#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Num {
        value: u32,
        digits: usize,
        minute: Option<u32>,
        colon: bool,
    },
    Word(String),
}

/// Words in front of an hour that say how it is said, and that are not a part of the day.
const MARKERS: [&str; 4] = ["at", "jam", "pukul", "@"];
const FILLER: [&str; 15] = [
    "sekitar", "kira", "around", "about", "nanti", "pada", "di", "in", "the", "at", "on", "this",
    "ini", "besok", "tomorrow",
];
/// A number in front of one of these is a count and not an hour: "3 hari", "2 jam".
const UNITS: [&str; 18] = [
    "hari", "day", "days", "minggu", "week", "weeks", "bulan", "month", "months", "tahun", "year",
    "years", "jam", "hour", "hours", "menit", "minutes", "minute",
];

fn part_of(word: &str) -> Option<Part> {
    Some(match word {
        "pagi" | "subuh" | "morning" | "am" => Part::Morning,
        "siang" | "noon" | "midday" => Part::Noon,
        "sore" | "afternoon" | "pm" => Part::Afternoon,
        "malam" | "night" | "evening" | "tonight" => Part::Evening,
        _ => return None,
    })
}

fn pieces_of(lower: &str) -> Vec<Piece> {
    let chars: Vec<char> = lower.chars().collect();
    let mut out: Vec<Piece> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_digit() {
            let mut j = i;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            let digits = j - i;
            let value: u32 = chars[i..j]
                .iter()
                .collect::<String>()
                .parse()
                .unwrap_or(u32::MAX);
            let (mut minute, mut colon) = (None, false);
            if digits <= 2
                && j + 2 < chars.len()
                && matches!(chars[j], ':' | '.')
                && chars[j + 1].is_ascii_digit()
                && chars[j + 2].is_ascii_digit()
                && !chars.get(j + 3).is_some_and(char::is_ascii_digit)
            {
                colon = chars[j] == ':';
                minute = chars[j + 1..j + 3].iter().collect::<String>().parse().ok();
                j += 3;
            }
            out.push(Piece::Num {
                value,
                digits,
                minute,
                colon,
            });
            i = j;
        } else if c.is_alphabetic() {
            let mut j = i;
            while j < chars.len() && (chars[j].is_alphabetic() || (chars[j] == '\'' && j > i)) {
                j += 1;
            }
            let word: String = chars[i..j].iter().collect();
            // "a.m" and "p.m" are two letters in a row.
            match (out.last(), word.as_str()) {
                (Some(Piece::Word(w)), "m") if w == "a" || w == "p" => {
                    let joined = format!("{w}m");
                    out.pop();
                    out.push(Piece::Word(joined));
                }
                _ => out.push(Piece::Word(word)),
            }
            i = j;
        } else {
            if c == '@' {
                out.push(Piece::Word("@".into()));
            }
            i += 1;
        }
    }
    out
}

fn at_part(hour: u32, part: Part) -> u32 {
    match part {
        Part::Morning if hour == 12 => 0,
        Part::Noon if hour <= 6 => hour + 12,
        Part::Afternoon | Part::Evening if hour < 12 => hour + 12,
        _ => hour,
    }
}

fn hm(hour: u32, minute: u32) -> Hm {
    Hm {
        hour: hour as u8,
        minute: minute as u8,
    }
}

/// Reads the time of day from the words. An hour is read when something says it is one: a marker in
/// front of it (at, jam, pukul), a colon, "o'clock", or a part of the day next to it, on either side
/// and a few words away ("nanti malam jam 7", "in the evening at 7", "7 in the evening").
pub(super) fn clock_of(lower: &str) -> Clock {
    let t = pieces_of(lower);
    let word = |i: usize| match t.get(i) {
        Some(Piece::Word(w)) => Some(w.as_str()),
        _ => None,
    };
    for (i, piece) in t.iter().enumerate() {
        let Piece::Num {
            value,
            digits,
            minute,
            colon,
        } = piece
        else {
            continue;
        };
        if *digits > 2 || *value > 23 {
            continue;
        }
        // "jam setengah 4" is half past three; "jam 3 lewat 15" is a quarter past; "jam 4 kurang 15" a
        // quarter to.
        let half = i >= 1 && word(i - 1) == Some("setengah");
        let lead = if half { i - 1 } else { i };
        let marker = lead >= 1 && word(lead - 1).is_some_and(|w| MARKERS.contains(&w));
        let oclock = matches!(word(i + 1), Some("o'clock" | "oclock"));
        let (mut hour, mut mins, mut end) = (*value, minute.unwrap_or(0), i + 1);
        if half {
            if hour == 0 {
                continue;
            }
            hour -= 1;
            mins = 30;
        } else if let (
            Some(rel @ ("lewat" | "lebih" | "kurang")),
            Some(Piece::Num { value: n, .. }),
        ) = (word(i + 1), t.get(i + 2))
        {
            if *n < 60 {
                if rel == "kurang" {
                    hour = hour.checked_sub(1).unwrap_or(23);
                    mins = 60 - *n;
                } else {
                    mins = *n;
                }
                end = i + 3;
                if matches!(word(end), Some("menit" | "minutes" | "minute")) {
                    end += 1;
                }
            }
        }
        if !marker && !colon && !oclock && word(i + 1).is_some_and(|w| UNITS.contains(&w)) {
            continue;
        }
        // The parts of the day a few words behind the hour, and a few in front of its marker.
        let mut parts: Vec<Part> = Vec::new();
        let mut next_to = false;
        let from = if marker { lead - 1 } else { lead };
        for (step, k) in (0..from).rev().take(3).enumerate() {
            match word(k) {
                Some(w) if part_of(w).is_some() => {
                    next_to |= step == 0;
                    parts.extend(part_of(w));
                }
                Some(w) if FILLER.contains(&w) => {}
                _ => break,
            }
        }
        for (step, k) in (end..t.len()).take(3).enumerate() {
            match word(k) {
                Some(w) if part_of(w).is_some() => {
                    next_to |= step == 0 || parts.is_empty();
                    parts.extend(part_of(w));
                }
                Some(w) if FILLER.contains(&w) => {}
                _ => break,
            }
        }
        let evidence = *colon || marker || oclock || next_to || (*value >= 13 && minute.is_some());
        if !evidence {
            continue;
        }
        if hour >= 13 || hour == 0 {
            return Clock::At(hm(hour, mins));
        }
        let mut seen: Vec<u32> = Vec::new();
        for part in &parts {
            let h = at_part(hour, *part);
            if !seen.contains(&h) {
                seen.push(h);
            }
        }
        return match seen.as_slice() {
            [] if (1..=7).contains(&hour) => Clock::Either(hm(hour + 12, mins), hm(hour, mins)),
            [] => Clock::At(hm(hour, mins)),
            [one] => Clock::At(hm(*one, mins)),
            [..] => {
                // Two that disagree. The one inside the hours for sending comes first.
                let inside = |h: &&u32| (8..=20).contains(*h);
                let first = seen.iter().filter(inside).max().or(seen.first()).copied();
                let first = first.unwrap_or(hour);
                let other = seen.iter().copied().find(|h| *h != first).unwrap_or(hour);
                Clock::Either(hm(first, mins), hm(other, mins))
            }
        };
    }
    Clock::None
}

/// Words that order or buy goods: from a supplier, or as the first thing a wish says. "Pesan" is also a
/// message in Indonesian: "pesan untuk penghuni" is not an order.
fn buys_goods(tokens: &[String], lower: &str) -> bool {
    const SUPPLIER: [&str; 7] = [
        "supplier",
        "suppliers",
        "vendor",
        "vendors",
        "wholesaler",
        "pemasok",
        "grosir",
    ];
    const ORDER: [&str; 9] = [
        "order", "orders", "ordering", "buy", "purchase", "beli", "pesan", "pesanan", "belikan",
    ];
    const VERBS: [&str; 7] = [
        "order", "buy", "purchase", "beli", "belikan", "pesan", "pesankan",
    ];
    const STARTS: [&str; 9] = [
        "please", "tolong", "then", "lalu", "terus", "and", "dan", "also", "juga",
    ];
    const MESSAGE: [&str; 9] = [
        "untuk",
        "ke",
        "kepada",
        "ini",
        "itu",
        "singkat",
        "otomatis",
        "pengingat",
        "terima",
    ];
    if has_any(tokens, &SUPPLIER) && has_any(tokens, &ORDER) {
        return true;
    }
    VERBS.iter().any(|verb| {
        let message =
            |next: Option<&str>| *verb == "pesan" && next.is_none_or(|n| MESSAGE.contains(&n));
        let first = tokens.iter().enumerate().any(|(at, t)| {
            t == verb
                && (at == 0 || STARTS.contains(&tokens[at - 1].as_str()))
                && at + 1 < tokens.len()
                && !message(tokens.get(at + 1).map(String::as_str))
        });
        let after_comma = [", ", "; ", ". "].iter().any(|b| {
            lower.match_indices(&format!("{b}{verb} ")).any(|(at, _)| {
                let rest = lower[at + b.len() + verb.len()..].trim_start();
                !(*verb == "pesan" && MESSAGE.iter().any(|m| rest.starts_with(m)))
            })
        });
        first || after_comma
    })
}
