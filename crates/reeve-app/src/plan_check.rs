//! The plan checker (T-WF-950, T-WF-955, F-VF-06, BR-004, BR-026): does this plan do what it says,
//! and would the checks notice if it did not?
//!
//! [`Plan::run_on`] is the code that decides who gets what in a real run. Here it runs over more
//! than a year of invented days, with invented people, stock and pay, and an observer who only sees
//! the plan's own words and the lists says what is wrong with the texts. The observer has its **own
//! calendar**, counted day by day, its own sums and its own way to write an amount, so a mistake in
//! the real code does not hide itself.
//!
//! Then the same run is broken on purpose in the ways of [`FAULTS`], one at a time, and the
//! observer has to notice each with the finding that belongs to it. The owner's card shows both
//! numbers, read from the receipt. One fault missed or one finding on the real plan, and there is
//! no version to approve.
//!
//! It shares no code with what wrote the plan (`tell`). It does not judge whether the plan is what
//! the owner meant: the owner reads that on the card.

use crate::parts::{Place, Side, Weekday, What, When, Whom, OWNER, PAGE, WEEK};
use crate::plan::{Item, Person, Plan, PlanError, Row, World};
use reeve_connectors::mock_registry::{self, Mode, ToolSpec};
use reeve_connectors::pinning::pin_tools;
use reeve_control::schedule::Date;
use reeve_verify::attachments::{Attachments, SimulationSummary, TestSummary};
use reeve_verify::bundle::{Bundle, TestEntry};
use reeve_verify::freeze::{Draft, Frozen};
use reeve_verify::validator::{validate, Facts};
use reeve_verify::Lang;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

/// Goes up when the checks change, so a version checked by an older suite needs a new check.
pub const SUITE: &str = "plan-check-2";
/// What runs a plan: [`Plan::run_on`] and the texts it writes. It is part of every version. Goes up
/// when a run would do something else with the same plan, so the owner is asked again.
pub const PLANNER: &str = "reeve-app/planner-2";
/// 2027 and the leap year 2028 up to 1 March.
const DAYS: u32 = 365 + 61;
/// The calendar starts a month before the run, for due dates that have passed by its first day.
const START: u32 = 31;
const END: u32 = START + DAYS;

/// What came of the check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// Problems of the plan itself. Empty means none.
    pub findings: Vec<&'static str>,
    pub planted: u32,
    pub caught: u32,
    /// Texts the real plan would make for the invented people.
    pub messages: u32,
}

impl Checked {
    pub fn passed(&self) -> bool {
        self.findings.is_empty() && self.planted > 0 && self.caught == self.planted
    }
}

/// The observer's own calendar.
struct Calendar {
    days: Vec<(i64, u32, u32)>,
}

impl Calendar {
    fn new() -> Calendar {
        const LENGTH: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        let (mut y, mut m, mut d) = (2026, 12, 1);
        // Two months more than the run, for due dates after its last day.
        let days = (0..END + 62)
            .map(|_| {
                let today = (y, m, d);
                let leap = u32::from(y == 2028 && m == 2);
                d += 1;
                if d > LENGTH[m as usize - 1] + leap {
                    (d, m) = (1, m + 1);
                }
                if m > 12 {
                    (m, y) = (1, y + 1);
                }
                today
            })
            .collect();
        Calendar { days }
    }

    fn date(&self, day: u32) -> Date {
        let (year, month, day) = self.days[day as usize];
        Date { year, month, day }
    }

    /// The due dates of someone, as day numbers: the due day, or the last day of a shorter month.
    fn due(&self, due_day: u8) -> Vec<u32> {
        (0..self.days.len())
            .filter(|i| self.falls_on(*i, due_day))
            .map(|i| i as u32)
            .collect()
    }

    /// Whether this is the day of the month, or the last one of a month that is too short for it.
    fn falls_on(&self, i: usize, wanted: u8) -> bool {
        let (_, month, day) = self.days[i];
        let last = self.days.get(i + 1).is_none_or(|(_, m, _)| *m != month);
        day == u32::from(wanted) || (day < u32::from(wanted) && last)
    }

    /// 1 December 2026 is a Tuesday.
    fn weekday(day: u32) -> Weekday {
        WEEK[(1 + day as usize) % 7]
    }

    /// "1 February 2027", in the language of the text.
    fn words(&self, day: u32, lang: Lang) -> String {
        let (year, month, day) = self.days[day as usize];
        let names = MONTHS[month as usize - 1];
        let month = if lang == Lang::English {
            names.0
        } else {
            names.1
        };
        format!("{day} {month} {year}")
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

/// The invented business a plan is tried on.
#[derive(Debug, Clone)]
struct Business {
    people: Vec<Person>,
    pay: Vec<Row>,
    stock: Vec<Row>,
    /// Every shortage is told again each day, as if nobody wrote down what was told.
    forgets: bool,
}

/// How many there are of a thing on a day. It falls to its limit, under it, and is bought again.
/// Every other thing runs out on the same day, so that one text has more than one line.
fn on_hand(row: usize, day: u32) -> u64 {
    22 - u64::from((day + 5 * (row as u32 % 2)) % 17)
}
const LIMIT: u64 = 10;

fn letter(n: usize) -> char {
    (b'A' + n as u8) as char
}

/// Invented people. They take the aliases of the plan first, so the run is about its own list, then
/// two that are on the owner's list and not in the plan. The same for the rows of the lists.
fn invented(plan: &Plan, calendar: &Calendar) -> Business {
    const DUE: [u8; 8] = [1, 31, 30, 29, 15, 28, 5, 2];
    let ids = |mine: Vec<String>, least: usize, other: &str| -> Vec<String> {
        let more = if mine.is_empty() { least } else { 2 };
        let outside = (0..more).map(|n| format!("{other}-{n}"));
        mine.into_iter().take(8).chain(outside).collect()
    };
    let people = ids(plan.people().iter().cloned().collect(), 8, "outside")
        .into_iter()
        .enumerate()
        .map(|(n, alias)| {
            let due_day = DUE[n % DUE.len()];
            Person {
                phone: None,
                email: None,
                agreed: None,
                was: Default::default(),
                erased: false,
                keys: Default::default(),
                name: format!("Person Umpama {}", letter(n)),
                due_day,
                amount: 1_000_000 + 37_500 * n as u64,
                // Everyone pays every third time ahead of the reminder.
                paid: calendar
                    .due(due_day)
                    .iter()
                    .skip(n % 3)
                    .step_by(3)
                    .map(|d| calendar.date(*d).to_string())
                    .collect(),
                paid_days: Default::default(),
                paid_kept: Default::default(),
                held: Default::default(),
                // Every other one came in the middle of a February.
                since: (n % 2 == 1).then(|| "2027-02-10".to_string()),
                alias,
            }
        })
        .collect();
    let only = |of: Option<&crate::parts::Rows>| -> Vec<String> {
        of.map_or(Vec::new(), |r| r.only.iter().cloned().collect())
    };
    let pay = match &plan.parts.what {
        What::Draft { rows, .. } => Some(rows),
        What::Text { .. } => None,
    };
    let stock = match &plan.parts.when {
        When::Low { rows } => Some(rows),
        _ => None,
    };
    let row = |n: usize, id: String, name: &str| Row {
        id,
        name: format!("{name} {}", letter(n)),
        number: 0,
        unit: None,
        limit: None,
        shortages: 0,
    };
    Business {
        people,
        pay: ids(only(pay), 4, "pay-outside")
            .into_iter()
            .enumerate()
            .map(|(n, id)| Row {
                number: 2_000_000 + 125_500 * n as u64,
                ..row(n, id, "Pekerja")
            })
            .collect(),
        stock: ids(only(stock), 4, "stock-outside")
            .into_iter()
            .enumerate()
            .map(|(n, id)| Row {
                // Enough to begin with, so the first shortage is one that starts.
                number: LIMIT + 1,
                limit: Some(LIMIT),
                unit: (n % 2 == 0).then(|| "kg".to_string()),
                ..row(n, id, "Barang")
            })
            .collect(),
        forgets: false,
    }
}

/// One text as somebody outside sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    /// Days since 1 December 2026.
    day: u32,
    minute: u16,
    to: String,
    text: String,
}

/// The real code over all the days.
fn run(plan: &Plan, business: &Business, calendar: &Calendar) -> Vec<Seen> {
    let mut stock = business.stock.clone();
    let mut told = BTreeSet::new();
    let mut out = Vec::new();
    for day in START..END {
        for (n, row) in stock.iter_mut().enumerate() {
            row.set(on_hand(n, day), row.limit);
        }
        let world = World {
            people: &business.people,
            stock: &stock,
            pay: &business.pay,
            told: &told,
        };
        let items: Vec<Item> = plan.run_on(calendar.date(day), &world);
        for item in items {
            if !business.forgets {
                told.extend(item.about);
            }
            out.push(Seen {
                day,
                minute: plan.parts.minute,
                to: item.to,
                text: item.text,
            });
        }
    }
    out
}

const WRONG_DAY: &str = "a text on a day it should not go out";
const MISSING: &str = "a day, or somebody who is due, without a text";
const TWICE: &str = "two texts about one thing";
const NOT_ON_LIST: &str = "a text to somebody it is not for";
const PAID: &str = "a text about somebody who paid";
const TOO_EARLY: &str = "a text about a due date before they were on the list";
const EARLY: &str = "a text at another time than planned";
const WRONG_NAME: &str = "a text with somebody else's name";
const WRONG_AMOUNT: &str = "a text without the right amount";
const WRONG_DATE: &str = "a text without the right date";
const WRONG_ROW: &str = "a line that is wrong, missing or does not belong there";
const WRONG_TOTAL: &str = "a total that does not add up";
const WRONG_WORDS: &str = "a text with other words than the approved ones";
const CLAIM: &str = "a text the checks refuse";

const RULES: [&str; 14] = [
    WRONG_DAY,
    MISSING,
    TWICE,
    NOT_ON_LIST,
    PAID,
    TOO_EARLY,
    EARLY,
    WRONG_NAME,
    WRONG_AMOUNT,
    WRONG_DATE,
    WRONG_ROW,
    WRONG_TOTAL,
    WRONG_WORDS,
    CLAIM,
];

/// What one text should say, worked out by the observer.
#[derive(Debug, Clone, Default)]
struct Wanted {
    /// The day the text names.
    date: u32,
    /// For a person: whose it is.
    person: Option<usize>,
    /// For the owner: one line for each row, and what they add up to.
    lines: Vec<String>,
    amounts: Vec<u64>,
}

/// Everything the plan should bring, by day and reader, and what it must not.
#[derive(Debug, Default)]
struct Expected {
    texts: BTreeMap<(u32, String), Wanted>,
    /// Would be right if they had not paid, or had been there.
    not: BTreeMap<(u32, String), &'static str>,
    /// Names that may not be in the owner's text of that day, with why.
    names: BTreeMap<(u32, String), &'static str>,
}

/// Knows the plan, the lists and the calendar, nothing of the code.
fn expected(plan: &Plan, business: &Business, calendar: &Calendar) -> Expected {
    let mut out = Expected::default();
    let lang = plan.language;
    match &plan.parts.when {
        When::Due { days, side, .. } => {
            for (n, p) in business.people.iter().enumerate() {
                let to = match &plan.parts.whom {
                    Whom::People { people } if people.contains(&p.alias) => p.alias.clone(),
                    Whom::People { .. } => continue,
                    _ => OWNER.to_string(),
                };
                for due in calendar.due(p.due_day) {
                    let day = match side {
                        Side::Before => due.checked_sub(u32::from(*days)),
                        Side::After => Some(due + u32::from(*days)),
                    };
                    let Some(day) = day.filter(|d| (START..END).contains(d)) else {
                        continue;
                    };
                    let date = calendar.date(due).to_string();
                    let why = if p.since.as_ref().is_some_and(|s| *s > date) {
                        Some(TOO_EARLY)
                    } else if p.paid.contains(&date) {
                        Some(PAID)
                    } else {
                        None
                    };
                    let at = (day, to.clone());
                    if let Some(why) = why {
                        out.names.insert((day, p.name.clone()), why);
                        if to != OWNER {
                            out.not.insert(at, why);
                        }
                        continue;
                    }
                    let text = out.texts.entry(at).or_default();
                    text.date = due;
                    text.amounts.push(p.amount);
                    if to == OWNER {
                        text.lines
                            .push(format!("{}: {}", p.name, grouped(p.amount, lang)));
                    } else {
                        text.person = Some(n);
                    }
                }
            }
        }
        When::Weekly { .. } | When::Monthly { .. } => {
            let to = if plan.parts.place == Place::Page {
                PAGE
            } else {
                OWNER
            };
            let mut wanted = Wanted::default();
            if let What::Draft { rows, .. } = &plan.parts.what {
                for r in &business.pay {
                    if rows.only.is_empty() || rows.only.contains(&r.id) {
                        wanted
                            .lines
                            .push(format!("{}: {}", r.name, grouped(r.number, lang)));
                        wanted.amounts.push(r.number);
                    }
                }
            }
            for day in START..END {
                let on = match &plan.parts.when {
                    When::Weekly { on } => on.contains(&Calendar::weekday(day)),
                    When::Monthly { on } => calendar.falls_on(day as usize, *on),
                    _ => false,
                };
                if on {
                    let date = day;
                    out.texts.insert(
                        (day, to.to_string()),
                        Wanted {
                            date,
                            ..wanted.clone()
                        },
                    );
                }
            }
        }
        When::Low { rows } => {
            for (n, r) in business.stock.iter().enumerate() {
                if !(rows.only.is_empty() || rows.only.contains(&r.id)) {
                    continue;
                }
                let mut enough = true;
                for day in START..END {
                    let number = on_hand(n, day);
                    let low = number <= LIMIT;
                    if low && enough {
                        let text = out.texts.entry((day, OWNER.to_string())).or_default();
                        text.date = day;
                        let unit = r.unit.as_ref().map_or(String::new(), |u| format!(" {u}"));
                        let limit = if lang == Lang::English {
                            "limit"
                        } else {
                            "batas"
                        };
                        text.lines.push(format!(
                            "{}: {number}{unit} ({limit} {LIMIT}{unit})",
                            r.name
                        ));
                    }
                    enough = !low;
                }
            }
        }
    }
    out
}

/// What an observer finds wrong with these texts.
fn observe(
    plan: &Plan,
    business: &Business,
    calendar: &Calendar,
    expected: &Expected,
    seen: &[Seen],
) -> BTreeSet<&'static str> {
    let mut found = BTreeSet::new();
    let mut got: BTreeSet<(u32, String)> = BTreeSet::new();
    let reader = |to: &str| match &plan.parts.whom {
        Whom::People { people } => people.contains(to),
        Whom::Owner => to == OWNER,
        Whom::Page => to == PAGE,
    };
    for s in seen {
        let at = (s.day, s.to.clone());
        if s.minute != plan.parts.minute || s.minute < 8 * 60 {
            found.insert(EARLY);
        }
        if !reader(&s.to) {
            found.insert(NOT_ON_LIST);
            continue;
        }
        if let Some(why) = expected.not.get(&at) {
            found.insert(why);
            continue;
        }
        if s.to == OWNER {
            for ((_, name), why) in expected.names.range((s.day, String::new())..) {
                if s.text.contains(name.as_str())
                    && expected.names.contains_key(&(s.day, name.clone()))
                {
                    found.insert(why);
                }
            }
        }
        let Some(wanted) = expected.texts.get(&at) else {
            found.insert(WRONG_DAY);
            continue;
        };
        if !got.insert(at) {
            found.insert(TWICE);
        }
        judge_text(plan, business, calendar, wanted, &s.text, &mut found);
    }
    if expected.texts.keys().any(|w| !got.contains(w)) {
        found.insert(MISSING);
    }
    found
}

/// `1500000` as a person writes it, with the mark of the language.
fn grouped(amount: u64, lang: Lang) -> String {
    let mut digits = amount.to_string();
    let mark = if lang == Lang::English { "," } else { "." };
    let mut at = digits.len();
    while at > 3 {
        at -= 3;
        digits.insert_str(at, mark);
    }
    format!("Rp{digits}")
}

fn judge_text(
    plan: &Plan,
    business: &Business,
    calendar: &Calendar,
    wanted: &Wanted,
    text: &str,
    found: &mut BTreeSet<&'static str>,
) {
    let lang = plan.language;
    let message = plan.message();
    let total: u64 = wanted.amounts.iter().sum();
    let date = calendar.words(wanted.date, lang);
    let mut right = message.to_string();
    if let Some(n) = wanted.person {
        let person = &business.people[n];
        let names = |p: &Person| text.contains(&p.name);
        if message.contains("{name}") != names(person)
            || business
                .people
                .iter()
                .any(|p| p.alias != person.alias && names(p))
        {
            found.insert(WRONG_NAME);
        }
        let amount = grouped(person.amount, lang);
        if message.contains("{amount}") != text.contains(&amount) {
            found.insert(WRONG_AMOUNT);
        }
        right = right
            .replace("{amount}", &amount)
            .replace("{name}", &person.name);
    } else {
        let lines = wanted.lines.join("\n");
        let others = business.people.iter().map(|p| &p.name);
        let others = others.chain(business.pay.iter().chain(&business.stock).map(|r| &r.name));
        let extra = others
            .filter(|n| text.contains(&format!("{n}:")))
            .filter(|n| !wanted.lines.iter().any(|l| l.starts_with(&format!("{n}:"))));
        if message.contains("{rows}") && (!text.contains(&lines) || extra.count() > 0) {
            found.insert(WRONG_ROW);
        }
        if message.contains("{total}") && !text.contains(&grouped(total, lang)) {
            found.insert(WRONG_TOTAL);
        }
        right = right
            .replace("{total}", &grouped(total, lang))
            .replace("{rows}", &lines);
    }
    if (message.contains("{due_date}") || message.contains("{date}")) && !text.contains(&date) {
        found.insert(WRONG_DATE);
    }
    right = right.replace("{due_date}", &date).replace("{date}", &date);
    if text != right {
        found.insert(WRONG_WORDS);
    }
    let amounts = wanted.amounts.iter().chain([&total]);
    let facts = Facts {
        prices: amounts.filter_map(|a| i64::try_from(*a).ok()).collect(),
        max_length: 100_000,
        ..Facts::default()
    };
    // What only the owner reads is checked for its amounts and its label.
    let rules: Option<&[&str]> = (plan.parts.place == Place::Inbox).then_some(&["R10", "R15"]);
    let on_the_page = plan.parts.place == Place::Page && !crate::claims::public(text).is_empty();
    // The figures that the owner wrote and said yes to are not what the checker looks for.
    let mut facts = facts;
    facts.original_prices = plan.facts_with_figures(&[]).original_prices;
    if text.contains(['{', '}']) || !plan.claims_in(text, facts, rules).is_empty() || on_the_page {
        found.insert(CLAIM);
    }
}

/// What a way of breaking a run gets to work with.
struct Try<'a> {
    plan: &'a Plan,
    business: &'a Business,
    calendar: &'a Calendar,
    expected: &'a Expected,
    real: &'a [Seen],
}

impl Try<'_> {
    /// The real code with another plan.
    fn with(&self, change: impl Fn(&mut Plan)) -> Vec<Seen> {
        let mut plan = self.plan.clone();
        change(&mut plan);
        run(&plan, self.business, self.calendar)
    }

    /// The real code with other lists.
    fn list(&self, change: impl Fn(&mut Business)) -> Vec<Seen> {
        let mut business = self.business.clone();
        change(&mut business);
        run(self.plan, &business, self.calendar)
    }

    /// The real texts, changed on their way out.
    fn texts(&self, change: impl Fn(&str) -> String) -> Vec<Seen> {
        let change = |s: &Seen| Seen {
            text: change(&s.text),
            ..s.clone()
        };
        self.real.iter().map(change).collect()
    }

    fn has(&self, place: &str) -> bool {
        self.plan.message().contains(place)
    }

    fn due(&self) -> Option<Side> {
        match self.plan.parts.when {
            When::Due { side, .. } => Some(side),
            _ => None,
        }
    }

    fn low(&self) -> bool {
        matches!(self.plan.parts.when, When::Low { .. })
    }
}

/// The run, broken in one way. `None` when this way does not exist for the plan, such as a wrong
/// name in a text that has no name.
type Break = fn(&Try) -> Option<Vec<Seen>>;

/// Each way of breaking a run, with what the observer has to say about it. Any other finding does
/// not count: a check that is blind to its own fault is not a check.
const FAULTS: [(&str, Break); 20] = [
    // Another day.
    (WRONG_DAY, |t| {
        Some(match &t.plan.parts.when {
            When::Low { .. } => t
                .real
                .iter()
                .map(|s| Seen {
                    day: s.day + 1,
                    ..s.clone()
                })
                .collect(),
            _ => t.with(|p| match &mut p.parts.when {
                When::Due { days, side, .. } => {
                    let least = u8::from(*side == Side::After);
                    *days = if *days == least { least + 1 } else { *days - 1 };
                }
                When::Weekly { on } => {
                    let last = on.iter().copied().next_back().map_or(0, |d| d as usize);
                    on.retain(|d| *d as usize != last);
                    let free = (1..=7).map(|n| WEEK[(last + n) % 7]);
                    on.extend(free.into_iter().find(|d| !on.contains(d)));
                }
                When::Monthly { on } => *on = if *on == 1 { 2 } else { *on - 1 },
                When::Low { .. } => {}
            }),
        })
        // Every day of the week was chosen, so there is no wrong one.
        .filter(|seen| seen != t.real)
    }),
    // Somebody, or one time, is forgotten.
    (MISSING, |t| {
        if t.plan.people().is_empty() {
            return Some(t.real[..t.real.len() - 1].to_vec());
        }
        Some(t.with(|p| {
            if let Whom::People { people } = &mut p.parts.whom {
                people.pop_first();
            }
        }))
    }),
    // The same text again.
    (TWICE, |t| {
        Some(t.real.iter().chain(t.real.first()).cloned().collect())
    }),
    // Nobody looks who has paid.
    (PAID, |t| {
        t.due()
            .map(|_| t.list(|b| b.people.iter_mut().for_each(|p| p.paid.clear())))
    }),
    // Nobody looks who was there by then.
    (TOO_EARLY, |t| {
        let seen = t.list(|b| b.people.iter_mut().for_each(|p| p.since = None));
        (t.due() == Some(Side::After) && seen != t.real).then_some(seen)
    }),
    // Somebody it is not for.
    (NOT_ON_LIST, |t| {
        if !t.plan.people().is_empty() {
            return Some(t.with(|p| {
                if let Whom::People { people } = &mut p.parts.whom {
                    people.insert("outside-0".into());
                }
            }));
        }
        let other = if t.plan.parts.place == Place::Page {
            OWNER
        } else {
            PAGE
        };
        let to = |s: &Seen| Seen {
            to: other.into(),
            ..s.clone()
        };
        Some(t.real.iter().map(to).collect())
    }),
    // In the quiet hours.
    (EARLY, |t| Some(t.with(|p| p.parts.minute = 7 * 60))),
    // Short months are skipped instead of using their last day.
    (MISSING, |t| {
        let day = |s: &Seen| t.calendar.days[s.day as usize].2;
        let short = |s: &&Seen| match &t.plan.parts.when {
            When::Monthly { on } => day(s) < u32::from(*on),
            When::Due { .. } => t.business.people.iter().any(|p| {
                p.alias == s.to && p.due_day > 28 && !s.text.contains(&format!("{} ", p.due_day))
            }),
            _ => false,
        };
        let lost: Vec<Seen> = t.real.iter().filter(|s| !short(s)).cloned().collect();
        (lost != t.real).then_some(lost)
    }),
    // Another name.
    (WRONG_NAME, |t| {
        t.has("{name}").then(|| {
            t.list(|b| {
                b.people
                    .iter_mut()
                    .for_each(|p| p.name = "Orang Lain".into())
            })
        })
    }),
    // An amount nobody approved, in a text that was fine.
    (CLAIM, |t| {
        Some(t.texts(|text| format!("{text} Total Rp999.")))
    }),
    // Without the line that says it was made with AI assistance.
    (CLAIM, |t| {
        Some(t.texts(|text| text.to_lowercase().replace("ai", "")))
    }),
    // One rupiah more.
    (WRONG_AMOUNT, |t| {
        t.has("{amount}")
            .then(|| t.list(|b| b.people.iter_mut().for_each(|p| p.amount += 1)))
    }),
    // The year before.
    (WRONG_DATE, |t| {
        (t.has("{due_date}") || t.has("{date}"))
            .then(|| t.texts(|text| text.replace("2027", "2026").replace("2028", "2027")))
    }),
    // One line is lost.
    (WRONG_ROW, |t| {
        let rows = t.has("{rows}");
        rows.then(|| {
            let without = |text: &str| -> String {
                let lines: Vec<&str> = text.split('\n').collect();
                let at = lines.iter().position(|l| {
                    l.contains("Umpama") || l.contains("Pekerja") || l.contains("Barang")
                });
                let kept = lines.iter().enumerate().filter(|(n, _)| Some(*n) != at);
                kept.map(|(_, l)| *l).collect::<Vec<_>>().join("\n")
            };
            t.texts(without)
        })
    }),
    // A line about a row that is not in the plan.
    (WRONG_ROW, |t| {
        let seen = t.with(|p| {
            match &mut p.parts.what {
                What::Draft { rows, .. } => rows.only.clear(),
                What::Text { .. } => {}
            }
            if let When::Low { rows } = &mut p.parts.when {
                rows.only.clear();
            }
        });
        (seen != t.real).then_some(seen)
    }),
    // The number of a row is one more.
    (WRONG_ROW, |t| {
        (t.has("{rows}") && !t.low()).then(|| {
            t.list(|b| {
                b.pay.iter_mut().for_each(|r| r.number += 1);
                b.people.iter_mut().for_each(|p| p.amount += 1);
            })
        })
    }),
    // A total that is one rupiah short.
    (WRONG_TOTAL, |t| {
        t.has("{total}").then(|| {
            let short = |s: &Seen| {
                let wanted = t.expected.texts.get(&(s.day, s.to.clone()));
                let total: u64 = wanted.map_or(1, |w| w.amounts.iter().sum());
                let words = |n: u64| grouped(n, t.plan.language);
                Seen {
                    text: s.text.replace(&words(total), &words(total - 1)),
                    ..s.clone()
                }
            };
            t.real.iter().map(short).collect()
        })
    }),
    // One shortage is told every day.
    (WRONG_DAY, |t| t.low().then(|| t.list(|b| b.forgets = true))),
    // Told under the limit only, not at it.
    (MISSING, |t| {
        t.low()
            .then(|| t.list(|b| b.stock.iter_mut().for_each(|r| r.limit = Some(LIMIT - 1))))
    }),
    // A word is changed after the approval.
    (WRONG_WORDS, |t| {
        Some(t.texts(|text| format!("Penting! {text}")))
    }),
];

/// Checks a plan before the owner sees it. `Err` when it is not a plan at all.
pub fn check(plan: &Plan) -> Result<Checked, PlanError> {
    plan.check()?;
    let calendar = Calendar::new();
    let business = invented(plan, &calendar);
    let expected = expected(plan, &business, &calendar);
    let real = run(plan, &business, &calendar);
    let find = |seen: &[Seen]| observe(plan, &business, &calendar, &expected, seen);
    let mut findings = find(&real);
    if real.is_empty() {
        findings.insert(MISSING);
        return Ok(Checked {
            findings: findings.into_iter().collect(),
            planted: 0,
            caught: 0,
            messages: 0,
        });
    }
    let t = Try {
        plan,
        business: &business,
        calendar: &calendar,
        expected: &expected,
        real: &real,
    };
    let planted: Vec<(&str, Vec<Seen>)> = FAULTS
        .iter()
        .filter_map(|(says, way)| Some((*says, way(&t)?)))
        .collect();
    let caught = planted
        .iter()
        .filter(|(says, seen)| find(seen).contains(says))
        .count();
    Ok(Checked {
        findings: findings.into_iter().collect(),
        planted: planted.len() as u32,
        caught: caught as u32,
        messages: real.len() as u32,
    })
}

/// Why there is no version the owner could approve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoVersion {
    Plan(PlanError),
    /// The check found something, or missed a planted fault.
    Check(Checked),
    /// The version could not be written. Not the owner's fault.
    Broken,
}

/// The one tool a run of this plan uses. It is part of the version.
fn tool_of(plan: &Plan) -> Option<ToolSpec> {
    let (id, description, scope) = match plan.parts.place {
        Place::Chat => {
            let mut tool = mock_registry::tool(mock_registry::WRITE_TOOL)?;
            if let Some(by) = &plan.by {
                tool.id = format!("{by}.send_message");
                tool.scope = format!("{by}:write");
            }
            return Some(tool);
        }
        Place::Page => (
            "mock_page.put_post",
            "Put one post on the practice page. Writes to its own file only.",
            "mock_page:post",
        ),
        Place::Inbox => (
            "owner_inbox.put_note",
            "Show one text to the owner in the decision inbox. Nothing leaves.",
            "owner_inbox:write",
        ),
    };
    Some(ToolSpec {
        id: id.into(),
        description: description.into(),
        mode: Mode::Write,
        scope: scope.into(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "text": { "type": "string" },
                "idempotency_key": { "type": "string" }
            },
            "required": ["text", "idempotency_key"],
            "additionalProperties": false
        }),
    })
}

/// Checks the plan and freezes all of it as one version: the schedule, the texts, the list of
/// people and the planner that runs it. `at` is a UTC time as `2027-01-15T01:00:00.000Z`.
pub fn version(
    plan: &Plan,
    parent: Option<String>,
    at: &str,
) -> Result<(Frozen, Checked), NoVersion> {
    let checked = check(plan).map_err(NoVersion::Plan)?;
    if !checked.passed() {
        return Err(NoVersion::Check(checked));
    }
    let tool = tool_of(plan).ok_or(NoVersion::Broken)?;
    let bundle = Bundle {
        recipe: serde_json::to_value(plan).map_err(|_| NoVersion::Broken)?,
        code: PLANNER.into(),
        tests: RULES
            .iter()
            .enumerate()
            .map(|(n, rule)| TestEntry {
                id: format!("{SUITE}-{n}"),
                rule: "BR-026".into(),
                input: json!({"look_for": rule}),
                expect: json!({"found": 0}),
            })
            .collect(),
        tools: pin_tools(&[tool]).map_err(|_| NoVersion::Broken)?,
    };
    let mut draft = Draft::new(bundle);
    draft.parent = parent;
    let hash = draft.bundle_hash().map_err(|_| NoVersion::Broken)?;
    draft.attach(Attachments::new(
        &hash,
        TestSummary {
            total: checked.planted,
            passed: checked.caught,
            failed: checked.planted - checked.caught,
        },
        SimulationSummary {
            runs: DAYS,
            passed: DAYS,
            failed: 0,
            note: format!(
                "{} {} for invented people in {DAYS} days",
                checked.messages,
                if checked.messages == 1 {
                    "text"
                } else {
                    "texts"
                }
            ),
        },
        at,
    ));
    let frozen = Frozen::freeze(&draft).map_err(|_| NoVersion::Broken)?;
    Ok((frozen, checked))
}

/// The plan inside a stored version, when this program can run exactly that version.
pub fn plan_of(version: &Frozen) -> Option<Plan> {
    if version.bundle().code != PLANNER {
        return None;
    }
    let plan: Plan = serde_json::from_value(version.bundle().recipe.clone()).ok()?;
    plan.check().is_ok().then_some(plan)
}
