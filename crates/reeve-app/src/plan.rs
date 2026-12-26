//! The plan: everything one automation does, as plain data (T-WF-950, BR-004, BR-026, BR-031).
//!
//! The owner's words become a [`Plan`] (`tell`, T-WF-951). The whole plan is what gets checked,
//! frozen and approved, so a change of any field is another version that needs its own yes. What a
//! run does is computed from the plan and the people list by plain code here; nothing else decides
//! who gets a message, when, or what it says.
//!
//! A plan is one of each part in [`crate::parts`]: when, for whom, what and where (T-WF-954).

use crate::parts::{
    ListId, Misfit, Parts, Place, Side, Weekday, What, When, Whom, OWNER, PAGE, WEEK,
};
use crate::words::start_of;
use reeve_control::cost_card::rupiah;
use reeve_control::dispatch::MOCK_CHANNEL;
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::class_name;
pub use reeve_control::schedule::month_word;
use reeve_control::schedule::{due_date, reminder_date, wib_day, Date, QUIET_UNTIL_SECS};
use reeve_control::workflow_scope::{ApprovedScope, ScopeLimits};
use reeve_verify::amounts_in_text::amounts_in;
use reeve_verify::figures::figures_in;
use reeve_verify::validator::{validate, Facts, AI_LABEL, AI_LABEL_EN};
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const FORMAT: u8 = 2;
/// The longest text of one message, counted as the Validator counts.
pub const MAX_TEXT: usize = 600;
/// The longest text with a line for each row. Only the owner gets these.
const MAX_WITH_ROWS: usize = 60_000;
/// Texts that go to the public page.
pub const PAGE_CHANNEL: &str = "mock-page";
/// Texts that stay with the owner.
pub const INBOX_CHANNEL: &str = "owner-inbox";
/// What is checked in a text only the owner reads: its amounts, its AI label and its length. The
/// other rules are about claims in public, and an owner may well sell medicine.
pub const OWNER_RULES: [&str; 3] = ["R10", "R15", "R19"];

/// One text in both languages, for the owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Both {
    pub en: String,
    pub id: String,
}

impl Both {
    pub fn new(en: &str, id: &str) -> Both {
        Both {
            en: en.to_string(),
            id: id.to_string(),
        }
    }

    pub fn get(&self, lang: Lang) -> &str {
        match lang {
            Lang::English => &self.en,
            Lang::Indonesian => &self.id,
        }
    }
}

/// One automation. Every field is part of the version the owner approves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub format: u8,
    /// Stays the same over all versions of this automation. Small letters, digits and `-`.
    pub id: String,
    /// The language of the text.
    pub language: Lang,
    pub parts: Parts,
    /// By which way it reaches customers (T-WF-961). `None`: the practice chat, or it goes to nobody
    /// but the page or the owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// Figures and links in the text that the owner wrote and said yes to: Reeve cannot check them
    /// (T-WF-953, KEP-24). The card says so. A text with a figure that is not here is refused.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub figures: Vec<String>,
}

/// What a paid mark kept at the moment of the press.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaidKept {
    /// Whole rupiah that was due then.
    pub amount: u64,
    /// The name then. Of somebody who was erased it is the code.
    pub name: String,
}

/// One person on the owner's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    pub alias: String,
    pub name: String,
    pub due_day: u8,
    /// Whole rupiah.
    pub amount: u64,
    /// The due dates that are paid, as `YYYY-MM-DD`.
    #[serde(default)]
    pub paid: BTreeSet<String>,
    /// The day the owner marked each due date as paid, `YYYY-MM-DD` (due date, day). A due date
    /// marked before this was kept has none: the month page counts it in the month of the due
    /// date.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub paid_days: std::collections::BTreeMap<String, String>,
    /// What each paid due date was worth when it was marked: the amount and the name of that
    /// moment (due date, kept). The month page counts this, never the amount or the name of today,
    /// so that a month that is over does not move.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub paid_kept: std::collections::BTreeMap<String, PaidKept>,
    /// Due dates about which no reminder may go now, although they are not paid: made new at each
    /// look from the list of what is owed (`month_due.rs`).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub held: BTreeSet<String>,
    /// The day they came on the list. A due date before it was never Reeve's business. `None` on
    /// a list from before this was kept.
    #[serde(default)]
    pub since: Option<String>,
    /// With the country, as "+6281200000011" (T-PL-966). In the state only: in no receipt, log,
    /// file name or error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    /// In small letters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// How and when they agreed to get messages. `None`: not yet, and nothing Reeve starts leaves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agreed: Option<Agreement>,
    /// Addresses they had while their STOP stood: it stays with them.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub was: BTreeSet<String>,
    /// Erased at their request (T-PL-969): only the code is left of them. Nothing is written to
    /// them, and nothing of them is shown.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub erased: bool,
    /// Of a person who had stopped and was erased: one keyed code for each address they had, so
    /// that nobody writes to the same number again. The address cannot be read back from it.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub keys: BTreeSet<String>,
}

/// What the owner wrote down about a permission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agreement {
    pub how: crate::api::AgreedHow,
    pub words: Option<String>,
    /// When it was written down.
    pub at: u64,
}

impl Plan {
    /// The first due date this person would be reminded about, but was not yet on the list for:
    /// it was before they were added, so Reeve starts with the next one.
    pub fn before_they_came(&self, p: &Person, now: u64) -> Option<Date> {
        let When::Due { days, side, .. } = &self.parts.when else {
            return None;
        };
        let since = p.since.as_ref()?;
        (0..=31).find_map(|ahead| {
            let day = wib_day(now + ahead * 86_400).0;
            let due = due_for(p.due_day, day, *days, *side)?;
            let text = due.to_string();
            let came_after = text < *since && p.amount > 0 && !p.paid.contains(&text);
            came_after.then_some(due)
        })
    }
}

impl Person {
    fn owes(&self, due: Date) -> bool {
        let due = due.to_string();
        self.amount > 0
            && !self.paid.contains(&due)
            && !self.held.contains(&due)
            && self.since.as_ref().is_none_or(|s| *s <= due)
    }
}

/// One row of a list with numbers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// `stock-1`, `pay-1`. Never given twice.
    pub id: String,
    pub name: String,
    pub number: u64,
    pub unit: Option<String>,
    /// At this number or under it there are too few.
    pub limit: Option<u64>,
    /// How often the number has reached its limit. Each one is told once.
    pub shortages: u32,
}

impl Row {
    pub fn low(&self) -> bool {
        self.limit.is_some_and(|limit| self.number <= limit)
    }

    /// Another number or limit. A shortage starts when it was enough before.
    pub fn set(&mut self, number: u64, limit: Option<u64>) {
        let was = self.low();
        (self.number, self.limit) = (number, limit);
        if self.low() && !was {
            self.shortages += 1;
        }
    }

    /// The name of the shortage it is in now.
    pub fn shortage(&self) -> String {
        format!("low-{}-{}", self.id, self.shortages)
    }

    fn with_unit(&self, number: u64) -> String {
        match &self.unit {
            Some(unit) => format!("{number} {unit}"),
            None => number.to_string(),
        }
    }

    /// "8 kg".
    pub fn number_text(&self) -> String {
        self.with_unit(self.number)
    }

    pub fn limit_text(&self) -> Option<String> {
        self.limit.map(|limit| self.with_unit(limit))
    }
}

/// What a run looks at. All of it is the owner's.
#[derive(Debug, Clone, Copy)]
pub struct World<'a> {
    pub people: &'a [Person],
    pub stock: &'a [Row],
    pub pay: &'a [Row],
    /// The shortages this automation has told already.
    pub told: &'a BTreeSet<String>,
}

/// One text a run makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The code of a person, [`OWNER`] or [`PAGE`].
    pub to: String,
    /// What it is about, for good: a due date, a day, or each shortage in it. The same thing is
    /// never brought twice.
    pub about: Vec<String>,
    /// Every amount the text may name.
    pub amounts: Vec<u64>,
    pub text: String,
}

/// Why this is not a plan Reeve can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanError {
    Id,
    Name,
    Parts(Misfit),
    Time,
    /// Empty, too long, or without its AI label.
    Text,
    /// Something between braces that Reeve does not know.
    Place,
    /// The text names a figure, a link or a claim Reeve cannot back (BR-012).
    Claim,
    NoPeople,
}

impl PlanError {
    pub fn message(self, lang: Lang) -> &'static str {
        let (en, id) = match self {
            PlanError::Id | PlanError::Name => (
                "This automation has no usable name.",
                "Otomatisasi ini belum punya nama yang bisa dipakai.",
            ),
            PlanError::Parts(why) => return why.message(lang),
            // The hours for customers are the business's own: `hours.rs`.
            PlanError::Time => (
                "Reeve sends nothing before 08:00. Please choose a time from 08:00.",
                "Reeve tidak mengirim apa pun sebelum pukul 08:00. Pilih waktu mulai 08:00.",
            ),
            PlanError::Text => (
                "The message is empty or too long, or the line that says it was made with AI assistance is gone.",
                "Teksnya kosong atau terlalu panjang, atau baris yang menyebut bantuan AI hilang.",
            ),
            PlanError::Place => (
                "The message has something between braces that Reeve cannot fill in here.",
                "Teksnya memuat sesuatu di dalam kurung kurawal yang tidak bisa diisi Reeve di sini.",
            ),
            PlanError::Claim => (
                "The message has an amount, a link or a claim that Reeve cannot check. For a reminder, use {amount} for the amount.",
                "Teksnya memuat jumlah, tautan, atau klaim yang tidak bisa diperiksa Reeve. Untuk pengingat, pakai {amount} untuk jumlahnya.",
            ),
            PlanError::NoPeople => (
                "There is nobody on the list yet.",
                "Belum ada orang di daftar.",
            ),
        };
        match lang {
            Lang::English => en,
            Lang::Indonesian => id,
        }
    }
}

/// "1 February 2027". The year is in it: an amount that is due has one date.
pub fn day_words(day: Date, lang: Lang) -> String {
    format!("{} {} {}", day.day, month_word(day.month, lang), day.year)
}

/// The date that many days after another. Reeve lives in Jakarta, which has no summer time.
fn days_after(date: Date, days: u8) -> Date {
    wib_day(start_of(date) + u64::from(days) * 86_400).0
}

fn weekday(date: Date) -> Weekday {
    // Midnight in Jakarta is seven hours before UTC, and 1 January 1970 was a Thursday.
    let days = (start_of(date) + 7 * 3_600) / 86_400;
    WEEK[((days + 3) % 7) as usize]
}

/// The due date that is `days` after `today`, or that was `days` before it, for this due day.
fn due_for(due_day: u8, today: Date, days: u8, side: Side) -> Option<Date> {
    // At most 28 days away, so it is in this month or the one next to it.
    let months = [-1i64, 0, 1].map(|n| {
        let month = today.year * 12 + i64::from(today.month) - 1 + n;
        (month.div_euclid(12), month.rem_euclid(12) as u32 + 1)
    });
    months
        .into_iter()
        .map(|(year, month)| due_date(year, month, due_day))
        .find(|due| match side {
            Side::Before => reminder_date(*due, days) == today,
            Side::After => days_after(*due, days) == today,
        })
}

/// Writes the places of a text in one pass, so a name that looks like a place stays as it is.
fn fill(message: &str, places: &[&'static str], value: impl Fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut rest = message;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(place) = places.iter().find(|p| rest.starts_with(**p)) else {
            out.push('{');
            rest = &rest[1..];
            continue;
        };
        out.push_str(&value(place));
        rest = &rest[place.len()..];
    }
    out.push_str(rest);
    out
}

impl Plan {
    pub fn message(&self) -> &str {
        self.parts.what.message()
    }

    /// The people it may reach. Empty when it is for the owner or the page.
    pub fn people(&self) -> &BTreeSet<String> {
        static NOBODY: BTreeSet<String> = BTreeSet::new();
        match &self.parts.whom {
            Whom::People { people } => people,
            Whom::Owner | Whom::Page => &NOBODY,
        }
    }

    /// The figures and links in the text that Reeve cannot check, as they are written. The places of
    /// the program (`{amount}`, `{due_date}`) are filled in from what it knows and are no figure.
    pub fn unchecked_figures(&self) -> Vec<String> {
        let rest = self
            .parts
            .places()
            .iter()
            .fold(self.message().to_string(), |text, place| {
                text.replace(place, "")
            });
        figures_in(&rest).into_iter().map(|f| f.said).collect()
    }

    /// Everything about the plan that does not depend on today or on the lists.
    pub fn check(&self) -> Result<(), PlanError> {
        let slug = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if self.format != FORMAT || !(1..=40).contains(&self.id.len()) || !self.id.chars().all(slug)
        {
            return Err(PlanError::Id);
        }
        // One way has one spelling: the version is made from it.
        if self.by.as_ref().is_some_and(|by| {
            self.parts.place != Place::Chat
                || !(1..=40).contains(&by.len())
                || !by.chars().all(slug)
                || [MOCK_CHANNEL, PAGE_CHANNEL, INBOX_CHANNEL].contains(&by.as_str())
        }) {
            return Err(PlanError::Id);
        }
        let mut words = vec![&self.parts.name.en, &self.parts.name.id];
        if let When::Due { thing, .. } = &self.parts.when {
            words.extend([&thing.en, &thing.id]);
        }
        if words
            .iter()
            .any(|w| w.trim().is_empty() || w.chars().count() > 60 || w.contains(char::is_control))
        {
            return Err(PlanError::Name);
        }
        self.parts.fits().map_err(PlanError::Parts)?;
        if !(QUIET_UNTIL_SECS / 60..24 * 60).contains(&u32::from(self.parts.minute)) {
            return Err(PlanError::Time);
        }
        let places = self.parts.places();
        let rest = places
            .iter()
            .fold(self.message().to_string(), |text, place| {
                text.replace(place, "")
            });
        if rest.contains(['{', '}']) {
            return Err(PlanError::Place);
        }
        // The line may be in either language: an owner who writes in Indonesian to a business set
        // up in English gets a text in Indonesian, and the check of sending takes either one too.
        let labelled = |text: &str| {
            let lower = text.to_lowercase();
            [AI_LABEL_EN, AI_LABEL]
                .iter()
                .any(|label| lower.contains(&label.to_lowercase()))
        };
        // A text for the owner that has no line of what it is about would say nothing.
        let empty = places.contains(&"{rows}") && !self.message().contains("{rows}");
        if rest.trim().is_empty()
            || empty
            || self.message().encode_utf16().count() > MAX_TEXT
            || !labelled(&rest)
        {
            return Err(PlanError::Text);
        }
        // The text without its places may not name any figure or claim. A figure that the owner wrote
        // and said yes to stands; the rest of the text is checked without it.
        if self
            .unchecked_figures()
            .iter()
            .any(|f| !self.figures.contains(f))
        {
            return Err(PlanError::Claim);
        }
        if !self
            .claims_in(&rest, self.facts_with_figures(&[]), self.rules())
            .is_empty()
        {
            return Err(PlanError::Claim);
        }
        // What the page may not say, in either language (BR-012). A percentage stays what a post may not
        // say, also when the owner wrote it and said yes.
        if self.parts.whom == Whom::Page && !crate::claims::public(&rest).is_empty() {
            return Err(PlanError::Claim);
        }
        if matches!(&self.parts.whom, Whom::People { people } if people.is_empty()) {
            return Err(PlanError::NoPeople);
        }
        Ok(())
    }

    /// What the Validator finds in a text. Every rule reads the whole text, except the three about
    /// figures (a price that is not listed, a link, a long number): those read it without the figures
    /// that the owner wrote and said yes to, which the card names. A figure that is not among them is
    /// found as before, also when it stands next to one that is.
    pub fn claims_in(
        &self,
        text: &str,
        facts: Facts,
        rules: Option<&[&str]>,
    ) -> Vec<reeve_verify::validator::Hit> {
        let about_figures = |rule: &str| matches!(rule, "R10" | "R22" | "R24");
        let mut hits: Vec<_> = validate(text, &facts, rules)
            .into_iter()
            .filter(|hit| self.figures.is_empty() || !about_figures(hit.rule))
            .collect();
        if !self.figures.is_empty() {
            let rest = self.figures.iter().fold(text.to_string(), |text, said| {
                text.replace(said.as_str(), " ")
            });
            hits.extend(
                validate(&rest, &facts, rules)
                    .into_iter()
                    .filter(|hit| about_figures(hit.rule)),
            );
        }
        hits
    }

    /// The facts for a text of this run: these amounts, and the prices the owner wrote and said yes to
    /// stand as the prices that a discount is measured from.
    pub fn facts_with_figures(&self, amounts: &[u64]) -> Facts {
        let mut facts = self.facts(amounts);
        facts.original_prices = self
            .figures
            .iter()
            .flat_map(|said| amounts_in(said))
            .flat_map(|found| found.ways)
            .filter_map(|n| i64::try_from(n).ok())
            .collect();
        facts
    }

    /// What the Validator may accept in a text of this run: exactly these amounts.
    pub fn facts(&self, amounts: &[u64]) -> Facts {
        Facts {
            prices: amounts
                .iter()
                .filter_map(|a| i64::try_from(*a).ok())
                .collect(),
            max_length: match self.parts.whom {
                Whom::Owner => MAX_WITH_ROWS,
                Whom::People { .. } | Whom::Page => MAX_TEXT + 200,
            },
            ..Facts::default()
        }
    }

    /// The Validator's rules for this reader. `None`: all of them.
    pub fn rules(&self) -> Option<&'static [&'static str]> {
        match self.parts.whom {
            Whom::Owner => Some(&OWNER_RULES),
            Whom::People { .. } | Whom::Page => None,
        }
    }

    /// The reminder for one person about one due date.
    pub fn text_for(&self, person: &Person, due: Date) -> String {
        fill(self.message(), self.parts.places(), |place| match place {
            "{name}" => person.name.clone(),
            "{amount}" => rupiah(person.amount, self.language),
            _ => day_words(due, self.language),
        })
    }

    /// One text for the owner about several rows.
    fn for_owner(&self, about: Vec<String>, day: Date, rows: &[String], amounts: Vec<u64>) -> Item {
        let total: u64 = amounts.iter().sum();
        let text = fill(self.message(), self.parts.places(), |place| match place {
            "{rows}" => rows.join("\n"),
            "{total}" => rupiah(total, self.language),
            _ => day_words(day, self.language),
        });
        Item {
            to: OWNER.into(),
            about,
            amounts: amounts.into_iter().chain([total]).collect(),
            text,
        }
    }

    /// What a run on this day makes. Nothing when nobody is due, nothing is low or it is not the
    /// day. Texts for people are sorted by their code.
    pub fn run_on(&self, today: Date, world: &World) -> Vec<Item> {
        let money = |name: &str, amount: u64| format!("{name}: {}", rupiah(amount, self.language));
        let on_the_day = format!("day-{today}");
        match &self.parts.when {
            When::Due { days, side, .. } => {
                let due =
                    |p: &Person| due_for(p.due_day, today, *days, *side).filter(|due| p.owes(*due));
                if let Whom::People { people } = &self.parts.whom {
                    let mut out: BTreeMap<&str, Item> = BTreeMap::new();
                    for p in world.people.iter().filter(|p| people.contains(&p.alias)) {
                        let Some(due) = due(p) else { continue };
                        let item = Item {
                            to: p.alias.clone(),
                            about: vec![format!("due-{due}")],
                            amounts: vec![p.amount],
                            text: self.text_for(p, due),
                        };
                        out.insert(&p.alias, item);
                    }
                    return out.into_values().collect();
                }
                // Everyone it is about today has the same due date.
                let who: Vec<(&Person, Date)> = world
                    .people
                    .iter()
                    .filter_map(|p| Some((p, due(p)?)))
                    .collect();
                let Some((_, date)) = who.first() else {
                    return Vec::new();
                };
                let rows: Vec<String> = who.iter().map(|(p, _)| money(&p.name, p.amount)).collect();
                let amounts = who.iter().map(|(p, _)| p.amount).collect();
                vec![self.for_owner(vec![format!("due-{date}")], *date, &rows, amounts)]
            }
            When::Weekly { on } if !on.contains(&weekday(today)) => Vec::new(),
            When::Monthly { on } if due_date(today.year, today.month, *on) != today => Vec::new(),
            When::Weekly { .. } | When::Monthly { .. } => {
                let to = if self.parts.place == Place::Page {
                    PAGE
                } else {
                    OWNER
                };
                match &self.parts.what {
                    What::Draft { rows, .. } => {
                        let list = match rows.list {
                            ListId::Pay => world.pay,
                            ListId::Stock => world.stock,
                        };
                        let of: Vec<&Row> = list.iter().filter(|r| rows.has(&r.id)).collect();
                        if of.is_empty() {
                            return Vec::new();
                        }
                        let lines: Vec<String> =
                            of.iter().map(|r| money(&r.name, r.number)).collect();
                        let amounts = of.iter().map(|r| r.number).collect();
                        vec![self.for_owner(vec![on_the_day], today, &lines, amounts)]
                    }
                    What::Text { message } => vec![Item {
                        to: to.into(),
                        about: vec![on_the_day],
                        amounts: Vec::new(),
                        text: fill(message, self.parts.places(), |_| {
                            day_words(today, self.language)
                        }),
                    }],
                }
            }
            When::Low { rows } => {
                let low: Vec<&Row> = world
                    .stock
                    .iter()
                    .filter(|r| rows.has(&r.id) && r.low() && !world.told.contains(&r.shortage()))
                    .collect();
                if low.is_empty() {
                    return Vec::new();
                }
                let word = match self.language {
                    Lang::English => "limit",
                    Lang::Indonesian => "batas",
                };
                let lines: Vec<String> = low
                    .iter()
                    .map(|r| {
                        let limit = r.limit_text().unwrap_or_default();
                        format!("{}: {} ({word} {limit})", r.name, r.number_text())
                    })
                    .collect();
                let about = low.iter().map(|r| r.shortage()).collect();
                vec![self.for_owner(about, today, &lines, Vec::new())]
            }
        }
    }

    /// Where it goes, as the receipts and the scope name it.
    pub fn channel(&self) -> &str {
        match self.parts.place {
            Place::Chat => self.by.as_deref().unwrap_or(MOCK_CHANNEL),
            Place::Page => PAGE_CHANNEL,
            Place::Inbox => INBOX_CHANNEL,
        }
    }

    /// The same plan, for this way to customers. The page and the inbox have only their own.
    pub fn sent_by(&self, channel: &str) -> Plan {
        let to_customers = self.parts.place == Place::Chat;
        let by = (to_customers && channel != MOCK_CHANNEL).then(|| channel.to_string());
        Plan { by, ..self.clone() }
    }

    /// What its one step is: a text that leaves, or one prepared for the owner.
    pub fn class(&self) -> ActionClass {
        match self.parts.place {
            Place::Chat | Place::Page => ActionClass::OutboundMessage,
            Place::Inbox => ActionClass::Other,
        }
    }

    /// What the owner's yes covers, and nothing more (BR-031).
    pub fn scope(&self, version_hash: &str) -> ApprovedScope {
        let readers: Vec<&str> = match &self.parts.whom {
            Whom::People { people } => people.iter().map(String::as_str).collect(),
            Whom::Owner => vec![OWNER],
            Whom::Page => vec![PAGE],
        };
        ApprovedScope::new(
            &self.id,
            &self.parts.name.en,
            version_hash,
            &[class_name(self.class())],
            &[self.channel()],
            &readers,
            ScopeLimits {
                // One each, and once more each: a send that was cut off can be sent again when
                // the owner says so.
                max_messages: u32::try_from(2 * readers.len()).unwrap_or(u32::MAX),
                max_amount: 0,
                max_level: Level::Ask,
            },
        )
    }
}
