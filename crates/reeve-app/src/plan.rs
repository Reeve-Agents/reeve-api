//! The plan: everything one automation does, as plain data (T-WF-950, BR-004, BR-026, BR-031).
//!
//! The owner's words become a [`Plan`] (`tell`, T-WF-951). The whole plan is what gets checked,
//! frozen and approved, so a change of any field is another version that needs its own yes. What a
//! run does is computed from the plan and the people list by plain code here; nothing else decides
//! who gets a message, when, or what it says.
//!
//! This first version runs one kind of plan: a reminder some days before something is due. The word
//! for the thing (rent, invoice, plan, appointment) is the owner's.

use reeve_control::cost_card::rupiah;
use reeve_control::dispatch::MOCK_CHANNEL;
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::class_name;
use reeve_control::schedule::{
    due_date, reminder_date, Date, MAX_DAYS_BEFORE_DUE, QUIET_UNTIL_SECS,
};
use reeve_control::workflow_scope::{ApprovedScope, ScopeLimits};
use reeve_verify::validator::{validate, Facts, AI_LABEL, AI_LABEL_EN};
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const FORMAT: u8 = 1;
/// The longest text of one message, counted as the Validator counts.
pub const MAX_TEXT: usize = 600;
/// What a text may use. Everything else between braces is refused.
pub const PLACES: [&str; 3] = ["{name}", "{amount}", "{due_date}"];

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
    /// "Rent reminders".
    pub name: Both,
    /// What is due: "the rent".
    pub thing: Both,
    pub days_before: u8,
    /// Minutes after midnight in Jakarta. Never before 08:00 (BR-005).
    pub minute: u16,
    /// The language the customers get.
    pub language: Lang,
    /// With `{name}`, `{amount}` and `{due_date}`.
    pub message: String,
    /// The aliases it may reach. Nobody else, ever.
    pub people: BTreeSet<String>,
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
}

/// One reminder a run would send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reminder {
    pub alias: String,
    pub due: Date,
    pub amount: u64,
    pub text: String,
}

/// Why this is not a plan Reeve can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanError {
    Id,
    Name,
    DaysBefore,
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
            PlanError::DaysBefore => (
                "The reminder can go out 0 to 28 days before the due date.",
                "Pengingat bisa dikirim 0 sampai 28 hari sebelum jatuh tempo.",
            ),
            PlanError::Time => (
                "Reeve sends nothing before 08:00. Please choose a time from 08:00.",
                "Reeve tidak mengirim apa pun sebelum pukul 08:00. Pilih waktu mulai 08:00.",
            ),
            PlanError::Text => (
                "The text is empty or too long, or the line that says it was made with AI assistance is gone.",
                "Teksnya kosong atau terlalu panjang, atau baris yang menyebut bantuan AI hilang.",
            ),
            PlanError::Place => (
                "Between braces, only {name}, {amount} and {due_date} can be used.",
                "Di dalam kurung kurawal hanya bisa {name}, {amount}, dan {due_date}.",
            ),
            PlanError::Claim => (
                "The text has an amount, a link or a claim that Reeve cannot check. Use {amount} for the amount.",
                "Teksnya memuat jumlah, tautan, atau klaim yang tidak bisa diperiksa Reeve. Pakai {amount} untuk jumlahnya.",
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

const MONTHS: [(&str, &str); 12] = [
    ("January", "Januari"),
    ("February", "Februari"),
    ("March", "Maret"),
    ("April", "April"),
    ("May", "Mei"),
    ("June", "Juni"),
    ("July", "Juli"),
    ("August", "Agustus"),
    ("September", "September"),
    ("October", "Oktober"),
    ("November", "November"),
    ("December", "Desember"),
];

pub fn month_word(month: u32, lang: Lang) -> &'static str {
    let month = MONTHS[(month as usize).clamp(1, 12) - 1];
    match lang {
        Lang::English => month.0,
        Lang::Indonesian => month.1,
    }
}

/// "1 February 2027". The year is in it: an amount that is due has one date.
pub fn day_words(day: Date, lang: Lang) -> String {
    format!("{} {} {}", day.day, month_word(day.month, lang), day.year)
}

impl Plan {
    /// Everything about the plan that does not depend on today or on the list.
    pub fn check(&self) -> Result<(), PlanError> {
        let slug = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if self.format != FORMAT || !(1..=40).contains(&self.id.len()) || !self.id.chars().all(slug)
        {
            return Err(PlanError::Id);
        }
        let words = [&self.name.en, &self.name.id, &self.thing.en, &self.thing.id];
        if words
            .iter()
            .any(|w| w.trim().is_empty() || w.chars().count() > 60 || w.contains(char::is_control))
        {
            return Err(PlanError::Name);
        }
        if self.days_before > MAX_DAYS_BEFORE_DUE {
            return Err(PlanError::DaysBefore);
        }
        if !(QUIET_UNTIL_SECS / 60..24 * 60).contains(&u32::from(self.minute)) {
            return Err(PlanError::Time);
        }
        let rest = PLACES
            .iter()
            .fold(self.message.clone(), |text, place| text.replace(place, ""));
        if rest.contains(['{', '}']) {
            return Err(PlanError::Place);
        }
        let label = match self.language {
            Lang::English => AI_LABEL_EN,
            Lang::Indonesian => AI_LABEL,
        };
        if rest.trim().is_empty()
            || self.message.encode_utf16().count() > MAX_TEXT
            || !rest.to_lowercase().contains(&label.to_lowercase())
        {
            return Err(PlanError::Text);
        }
        // The text without its amount may not name any figure or claim.
        if !validate(&rest, &self.facts(&[]), None).is_empty() {
            return Err(PlanError::Claim);
        }
        if self.people.is_empty() {
            return Err(PlanError::NoPeople);
        }
        Ok(())
    }

    /// What the Validator may accept in a message of this run: exactly these amounts.
    pub fn facts(&self, amounts: &[u64]) -> Facts {
        Facts {
            prices: amounts
                .iter()
                .filter_map(|a| i64::try_from(*a).ok())
                .collect(),
            max_length: MAX_TEXT + 200,
            ..Facts::default()
        }
    }

    pub fn text_for(&self, person: &Person, due: Date) -> String {
        // In one pass, so a name that looks like a place is written as it is.
        let mut out = String::new();
        let mut rest = self.message.as_str();
        while let Some(at) = rest.find('{') {
            out.push_str(&rest[..at]);
            rest = &rest[at..];
            let Some(place) = PLACES.iter().find(|p| rest.starts_with(**p)) else {
                out.push('{');
                rest = &rest[1..];
                continue;
            };
            out.push_str(&match *place {
                "{name}" => person.name.clone(),
                "{amount}" => rupiah(person.amount, self.language),
                _ => day_words(due, self.language),
            });
            rest = &rest[place.len()..];
        }
        out.push_str(rest);
        out
    }

    /// The due date a reminder on `today` is about, for someone with this due day.
    fn due_for(&self, due_day: u8, today: Date) -> Option<Date> {
        let next = if today.month == 12 {
            (today.year + 1, 1)
        } else {
            (today.year, today.month + 1)
        };
        // At most 28 days ahead, so it is this month's date or the next one's.
        [(today.year, today.month), next]
            .into_iter()
            .map(|(year, month)| due_date(year, month, due_day))
            .find(|due| reminder_date(*due, self.days_before) == today)
    }

    /// What a run on this day sends: everyone on the approved list who is still on the owner's
    /// list, is due that many days later and has not paid. Sorted by alias.
    pub fn run_on(&self, today: Date, people: &[Person]) -> Vec<Reminder> {
        let mut out: BTreeMap<&str, Reminder> = BTreeMap::new();
        for person in people.iter().filter(|p| self.people.contains(&p.alias)) {
            let Some(due) = self.due_for(person.due_day, today) else {
                continue;
            };
            if person.paid.contains(&due.to_string()) || person.amount == 0 {
                continue;
            }
            out.insert(
                &person.alias,
                Reminder {
                    alias: person.alias.clone(),
                    due,
                    amount: person.amount,
                    text: self.text_for(person, due),
                },
            );
        }
        out.into_values().collect()
    }

    /// What the owner's yes covers, and nothing more (BR-031).
    pub fn scope(&self, version_hash: &str) -> ApprovedScope {
        let people: Vec<&str> = self.people.iter().map(String::as_str).collect();
        ApprovedScope::new(
            &self.id,
            &self.name.en,
            version_hash,
            &[class_name(ActionClass::OutboundMessage)],
            &[MOCK_CHANNEL],
            &people,
            ScopeLimits {
                // One each, and once more each: a send that was cut off can be sent again when
                // the owner says so.
                max_messages: u32::try_from(2 * people.len()).unwrap_or(u32::MAX),
                max_amount: 0,
                max_level: Level::Ask,
            },
        )
    }
}
