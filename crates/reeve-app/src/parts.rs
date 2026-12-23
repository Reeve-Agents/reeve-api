//! The four parts of an automation (T-WF-954, KEP-29): **when** it works, **for whom**, **what** it
//! makes and **where** that goes. "Tell Reeve" (`tell`) ends in one of each; the plan holds them,
//! the checker tests them and the owner approves them as one version.
//!
//! The parts are free, but not every four belong together. [`Parts::fits`] is the one place that
//! says which do; it is asked before anything is frozen. Nothing that moves money can be said here:
//! there is no part for it (BR-009, KEP-21).

use crate::api::{Schedule, ScheduleKind, Tongue};
use crate::plan::Both;
use crate::tell::days_phrase;
use crate::words::{lang, pick};
use reeve_control::schedule::MAX_DAYS_BEFORE_DUE;
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The code of the owner as somebody who gets something. No person can have it.
pub const OWNER: &str = "owner";
/// The code of the public page.
pub const PAGE: &str = "page";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

pub const WEEK: [Weekday; 7] = [
    Weekday::Mon,
    Weekday::Tue,
    Weekday::Wed,
    Weekday::Thu,
    Weekday::Fri,
    Weekday::Sat,
    Weekday::Sun,
];

impl Weekday {
    pub fn word(self, lang: Lang) -> &'static str {
        const WORDS: [(&str, &str); 7] = [
            ("Monday", "Senin"),
            ("Tuesday", "Selasa"),
            ("Wednesday", "Rabu"),
            ("Thursday", "Kamis"),
            ("Friday", "Jumat"),
            ("Saturday", "Sabtu"),
            ("Sunday", "Minggu"),
        ];
        let (en, id) = WORDS[self as usize];
        match lang {
            Lang::English => en,
            Lang::Indonesian => id,
        }
    }
}

/// The lists that hold a number for each row. Both are there from the start, empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ListId {
    /// Things in stock: how many, and the number at which there are too few.
    Stock,
    /// The people who work here and their pay, in whole rupiah.
    Pay,
}

pub const LISTS: [ListId; 2] = [ListId::Stock, ListId::Pay];

/// Rows of one list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rows {
    pub list: ListId,
    /// The ids of these rows only. Empty: every row, also one that is added later. Rows are only
    /// ever shown to the owner, so a new one needs no new yes.
    pub only: BTreeSet<String>,
}

impl Rows {
    pub fn has(&self, id: &str) -> bool {
        self.only.is_empty() || self.only.contains(id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// 0 to 28 days before the due day. 0 is the day itself.
    Before,
    /// 1 to 28 days after it, for who has not paid by then.
    After,
}

/// WHEN. The time of day is beside it, in [`Parts::minute`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum When {
    /// Before or after the due day of each person on the people list.
    Due {
        /// What is due: "the rent".
        thing: Both,
        days: u8,
        side: Side,
    },
    /// Each week on these days. At least one.
    Weekly { on: BTreeSet<Weekday> },
    /// Each month on this day, 1 to 31. A shorter month uses its last day.
    Monthly { on: u8 },
    /// The number of a row is at its limit or under it. Looked at once a day. Told once for each
    /// shortage: again only after the number was above the limit.
    Low { rows: Rows },
}

/// FOR WHOM.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Whom {
    /// These people of the people list. Nobody else, ever (BR-031).
    People { people: BTreeSet<String> },
    /// The owner only. Nothing leaves the business.
    Owner,
    /// Everyone who reads the public page.
    Page,
}

/// WHAT.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum What {
    /// A text with fields.
    Text { message: String },
    /// Something prepared for the owner to look over and use themselves: a text with one line for
    /// each row and their total. Reeve never acts on it.
    Draft { message: String, rows: Rows },
}

/// WHERE.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// The practice chat with each customer.
    Chat,
    /// The owner's decision inbox.
    Inbox,
    /// The practice page.
    Page,
}

/// What "Tell Reeve" hands over: one of each part. The core adds the id and the language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parts {
    /// "Rent reminders".
    pub name: Both,
    pub when: When,
    /// Minutes after midnight in Jakarta, from 08:00.
    pub minute: u16,
    pub whom: Whom,
    pub what: What,
    pub place: Place,
}

/// Why four parts do not belong together, or one of them cannot be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Misfit {
    Days,
    NoWeekday,
    MonthDay,
    /// The place is not where these readers are.
    Place,
    /// A due day belongs to a person. A public page may never say who owes something.
    DueOnPage,
    /// The same text to many customers again and again may be advertising. That needs the consent
    /// of each (BP-2.1.2), which Reeve does not keep yet.
    RepeatToPeople,
    /// What is running out is for the owner only.
    LowNotForOwner,
    /// A draft is for the owner only.
    DraftNotForOwner,
    /// This list has no limits to watch, or no amounts to add up.
    List,
}

impl Misfit {
    pub fn message(self, lang: Lang) -> &'static str {
        let (en, id) = match self {
            Misfit::Days => (
                "Reeve can remind up to 28 days before the due day, or 1 to 28 days after it.",
                "Reeve bisa mengingatkan sampai 28 hari sebelum jatuh tempo, atau 1 sampai 28 hari sesudahnya.",
            ),
            Misfit::NoWeekday => (
                "Choose at least one day of the week.",
                "Pilih minimal satu hari dalam seminggu.",
            ),
            Misfit::MonthDay => (
                "The day of the month is 1 to 31.",
                "Tanggal dalam bulan adalah 1 sampai 31.",
            ),
            Misfit::Place => (
                "This cannot go there: customers get it in their chat, you in your decision inbox, everyone else on your page.",
                "Tujuannya tidak cocok: pelanggan menerimanya di obrolan, Anda di kotak keputusan, orang lain di halaman Anda.",
            ),
            Misfit::DueOnPage => (
                "Reeve never writes on a public page who has something to pay.",
                "Reeve tidak pernah menulis di halaman umum siapa yang harus membayar.",
            ),
            Misfit::RepeatToPeople => (
                "Reeve does not send the same message to customers every week or month yet. They have to agree to that first.",
                "Reeve belum mengirim pesan yang sama ke pelanggan setiap minggu atau bulan. Mereka harus setuju dulu.",
            ),
            Misfit::LowNotForOwner => (
                "What is running out is told to you only.",
                "Stok yang menipis hanya diberitahukan kepada Anda.",
            ),
            Misfit::DraftNotForOwner => (
                "A draft goes to you only. You decide what happens with it.",
                "Draf hanya untuk Anda. Anda yang menentukan dipakai untuk apa.",
            ),
            Misfit::List => (
                "This list does not have the numbers for that.",
                "Daftar ini tidak punya angka untuk itu.",
            ),
        };
        match lang {
            Lang::English => en,
            Lang::Indonesian => id,
        }
    }
}

impl What {
    pub fn message(&self) -> &str {
        match self {
            What::Text { message } | What::Draft { message, .. } => message,
        }
    }
}

impl When {
    /// When it runs, as the screens show it. `minute` is after midnight in Jakarta.
    pub fn schedule(&self, minute: u16, t: Tongue) -> Schedule {
        let time = format!("{:02}:{:02}", minute / 60, minute % 60);
        let at = |day: String, comma: &str| {
            let mut letters = day.chars();
            let first = letters.next().map(|c| c.to_uppercase().to_string());
            format!(
                "{}{}{comma} {time}",
                first.unwrap_or_default(),
                letters.as_str()
            )
        };
        let mut out = Schedule {
            kind: ScheduleKind::WhenLow,
            days: None,
            weekdays: Vec::new(),
            month_day: None,
            text: String::new(),
        };
        out.text = match self {
            When::Due { thing, days, side } => {
                out.days = Some(*days);
                let thing = thing.get(lang(t));
                let before = days_phrase(*days, t);
                let (kind, words) = match (side, t) {
                    (Side::Before, Tongue::En) => {
                        (ScheduleKind::BeforeDue, format!("{before} {thing} is due"))
                    }
                    (Side::Before, Tongue::Id) => (
                        ScheduleKind::BeforeDue,
                        format!("{before} {thing} jatuh tempo"),
                    ),
                    (Side::After, Tongue::En) => (
                        ScheduleKind::AfterDue,
                        format!("{} {thing} was due", before.replace("before", "after")),
                    ),
                    (Side::After, Tongue::Id) => (
                        ScheduleKind::AfterDue,
                        format!(
                            "{} {thing} jatuh tempo",
                            before.replace("sebelum", "setelah")
                        ),
                    ),
                };
                out.kind = kind;
                at(words, pick(t, ", at", ", pukul"))
            }
            When::Weekly { on } => {
                out.kind = ScheduleKind::EachWeek;
                out.weekdays = on.iter().copied().collect();
                let days: Vec<&str> = on.iter().map(|d| d.word(lang(t))).collect();
                let days = match days.split_last() {
                    Some((last, [])) => (*last).to_string(),
                    Some((last, rest)) => {
                        format!("{} {} {last}", rest.join(", "), pick(t, "and", "dan"))
                    }
                    None => String::new(),
                };
                at(
                    format!("{} {days}", pick(t, "every", "setiap")),
                    pick(t, " at", " pukul"),
                )
            }
            When::Monthly { on } => {
                out.kind = ScheduleKind::EachMonth;
                out.month_day = Some(*on);
                let words = match t {
                    Tongue::En => format!("every month on the {}", nth(*on)),
                    Tongue::Id => format!("setiap tanggal {on}"),
                };
                at(words, pick(t, " at", " pukul"))
            }
            When::Low { .. } => at(
                pick(
                    t,
                    "when a number is at its limit, looked at every day at",
                    "saat angkanya sampai di batas, diperiksa setiap hari pukul",
                )
                .into(),
                "",
            ),
        };
        out
    }
}

/// "25th".
fn nth(day: u8) -> String {
    let end = match (day % 10, day % 100) {
        (1, n) if n != 11 => "st",
        (2, n) if n != 12 => "nd",
        (3, n) if n != 13 => "rd",
        _ => "th",
    };
    format!("{day}{end}")
}

impl Whom {
    /// Where these readers are.
    pub fn place(&self) -> Place {
        match self {
            Whom::People { .. } => Place::Chat,
            Whom::Owner => Place::Inbox,
            Whom::Page => Place::Page,
        }
    }
}

impl Parts {
    /// What the id of such an automation starts with.
    pub fn slug(&self) -> &'static str {
        match (&self.when, &self.what, self.place) {
            (_, _, Place::Chat) => "reminders",
            (_, _, Place::Page) => "post",
            (_, What::Draft { .. }, _) => "draft",
            (When::Low { .. }, _, _) => "stock-notice",
            _ => "notice",
        }
    }

    /// Whether the four belong together. Says nothing about the words of the text.
    pub fn fits(&self) -> Result<(), Misfit> {
        match &self.when {
            When::Due { days, side, .. } => {
                let least = u8::from(*side == Side::After);
                if !(least..=MAX_DAYS_BEFORE_DUE).contains(days) {
                    return Err(Misfit::Days);
                }
            }
            When::Weekly { on } if on.is_empty() => return Err(Misfit::NoWeekday),
            When::Monthly { on } if !(1..=31).contains(on) => return Err(Misfit::MonthDay),
            When::Low { rows } if rows.list != ListId::Stock => return Err(Misfit::List),
            _ => {}
        }
        let draft = matches!(self.what, What::Draft { .. });
        match (&self.when, &self.whom) {
            (_, Whom::People { .. } | Whom::Page) if draft => return Err(Misfit::DraftNotForOwner),
            (When::Due { .. }, Whom::Page) => return Err(Misfit::DueOnPage),
            (When::Weekly { .. } | When::Monthly { .. }, Whom::People { .. }) => {
                return Err(Misfit::RepeatToPeople)
            }
            (When::Low { .. }, Whom::People { .. } | Whom::Page) => {
                return Err(Misfit::LowNotForOwner)
            }
            // The rows of these two come from who is due and from what is low.
            (When::Due { .. } | When::Low { .. }, _) if draft => return Err(Misfit::List),
            _ => {}
        }
        if matches!(&self.what, What::Draft { rows, .. } if rows.list != ListId::Pay) {
            return Err(Misfit::List);
        }
        if self.place != self.whom.place() {
            return Err(Misfit::Place);
        }
        Ok(())
    }

    /// What the text may have between braces. Everything else there is refused.
    ///
    /// `{rows}` is one line for each: who is due with the amount, what is low with its number and
    /// limit, or who gets which pay. `{total}` adds up amounts. `{date}` is the day of the run.
    pub fn places(&self) -> &'static [&'static str] {
        match (&self.when, &self.whom, &self.what) {
            (When::Due { .. }, Whom::People { .. }, _) => &["{name}", "{amount}", "{due_date}"],
            (When::Due { .. }, _, _) => &["{rows}", "{total}", "{due_date}"],
            (When::Low { .. }, _, _) => &["{rows}", "{date}"],
            (_, _, What::Draft { .. }) => &["{rows}", "{total}", "{date}"],
            _ => &["{date}"],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_when() -> [When; 5] {
        let due = |side| When::Due {
            thing: Both::new("the rent", "sewa"),
            days: 3,
            side,
        };
        [
            due(Side::Before),
            due(Side::After),
            When::Weekly {
                on: [Weekday::Mon].into(),
            },
            When::Monthly { on: 25 },
            When::Low {
                rows: rows(ListId::Stock),
            },
        ]
    }

    fn rows(list: ListId) -> Rows {
        Rows {
            list,
            only: BTreeSet::new(),
        }
    }

    fn parts(when: &When, whom: &Whom, draft: bool) -> Parts {
        let message = String::new();
        Parts {
            name: Both::new("x", "x"),
            when: when.clone(),
            minute: 480,
            place: whom.place(),
            whom: whom.clone(),
            what: if draft {
                What::Draft {
                    message,
                    rows: rows(ListId::Pay),
                }
            } else {
                What::Text { message }
            },
        }
    }

    /// The whole table: which when, for whom and what belong together.
    #[test]
    fn only_these_parts_belong_together() {
        let people = Whom::People {
            people: ["K01".to_string()].into(),
        };
        let fits: Vec<String> = all_when()
            .iter()
            .enumerate()
            .flat_map(|(n, when)| {
                [&people, &Whom::Owner, &Whom::Page]
                    .into_iter()
                    .flat_map(move |whom| [false, true].map(|draft| (n, when.clone(), whom, draft)))
            })
            .filter(|(_, when, whom, draft)| parts(when, whom, *draft).fits().is_ok())
            .map(|(n, _, whom, draft)| format!("{n} {:?} {draft}", whom.place()))
            .collect();
        assert_eq!(
            fits,
            [
                "0 Chat false",
                "0 Inbox false",
                "1 Chat false",
                "1 Inbox false",
                "2 Inbox false",
                "2 Inbox true",
                "2 Page false",
                "3 Inbox false",
                "3 Inbox true",
                "3 Page false",
                "4 Inbox false",
            ]
        );
    }

    #[test]
    fn a_part_that_cannot_be_is_refused() {
        let due = |days, side| When::Due {
            thing: Both::new("the rent", "sewa"),
            days,
            side,
        };
        let why = |when: When| parts(&when, &Whom::Owner, false).fits();
        assert_eq!(why(due(0, Side::Before)), Ok(()));
        assert_eq!(why(due(28, Side::After)), Ok(()));
        assert_eq!(why(due(29, Side::Before)), Err(Misfit::Days));
        assert_eq!(why(due(0, Side::After)), Err(Misfit::Days));
        assert_eq!(why(due(29, Side::After)), Err(Misfit::Days));
        let none = When::Weekly { on: [].into() };
        assert_eq!(why(none), Err(Misfit::NoWeekday));
        assert_eq!(why(When::Monthly { on: 0 }), Err(Misfit::MonthDay));
        assert_eq!(why(When::Monthly { on: 32 }), Err(Misfit::MonthDay));
        let pay = When::Low {
            rows: rows(ListId::Pay),
        };
        assert_eq!(why(pay), Err(Misfit::List));
        let mut wrong = parts(&all_when()[2], &Whom::Page, false);
        wrong.place = Place::Chat;
        assert_eq!(wrong.fits(), Err(Misfit::Place));
        let mut wrong = parts(&all_when()[3], &Whom::Owner, true);
        wrong.what = What::Draft {
            message: String::new(),
            rows: rows(ListId::Stock),
        };
        assert_eq!(wrong.fits(), Err(Misfit::List));
    }

    /// The words of the example data are the words of this code.
    #[test]
    fn a_schedule_is_told_in_plain_words() {
        let both =
            |when: &When, minute| [Tongue::En, Tongue::Id].map(|t| when.schedule(minute, t).text);
        let [before, after, weekly, monthly, low] = all_when();
        assert_eq!(
            both(&before, 480),
            [
                "Three days before the rent is due, at 08:00",
                "Tiga hari sebelum sewa jatuh tempo, pukul 08:00"
            ]
        );
        assert_eq!(
            both(&after, 605),
            [
                "Three days after the rent was due, at 10:05",
                "Tiga hari setelah sewa jatuh tempo, pukul 10:05"
            ]
        );
        assert_eq!(
            both(&weekly, 480),
            ["Every Monday at 08:00", "Setiap Senin pukul 08:00"]
        );
        let three = When::Weekly {
            on: [Weekday::Fri, Weekday::Mon, Weekday::Wed].into(),
        };
        assert_eq!(
            both(&three, 480),
            [
                "Every Monday, Wednesday and Friday at 08:00",
                "Setiap Senin, Rabu dan Jumat pukul 08:00"
            ]
        );
        assert_eq!(
            both(&monthly, 480),
            [
                "Every month on the 25th at 08:00",
                "Setiap tanggal 25 pukul 08:00"
            ]
        );
        assert_eq!(
            both(&low, 480),
            [
                "When a number is at its limit, looked at every day at 08:00",
                "Saat angkanya sampai di batas, diperiksa setiap hari pukul 08:00"
            ]
        );
        let ends = [1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 30, 31].map(nth);
        assert_eq!(
            ends.join(" "),
            "1st 2nd 3rd 4th 11th 12th 13th 21st 22nd 23rd 30th 31st"
        );
    }

    #[test]
    fn parts_are_the_same_after_saving() {
        for when in all_when() {
            let p = parts(&when, &Whom::Owner, true);
            let text = serde_json::to_string(&p).unwrap();
            assert_eq!(serde_json::from_str::<Parts>(&text).unwrap(), p);
            let odd = text.replacen("\"minute\"", "\"minutes\"", 1);
            assert!(serde_json::from_str::<Parts>(&odd).is_err());
        }
    }
}
