//! The plan checker (T-WF-950, F-VF-06, BR-004, BR-026): does this plan do what it says, and would
//! the checks notice if it did not?
//!
//! [`Plan::run_on`] is the code that decides who gets what in a real run. Here it runs over more
//! than a year of invented days for ten invented people, and an observer who only sees the plan's
//! own words and the list says what is wrong with the messages. The observer has its **own
//! calendar**, counted day by day, so a mistake in the dates of the real code does not hide itself.
//!
//! Then the same run is broken on purpose in [`FAULTS`] ways, one at a time, and the observer has
//! to notice each. The owner's card shows both numbers, read from the receipt. One fault missed or
//! one finding on the real plan, and there is no version to approve.
//!
//! It shares no code with what wrote the plan (`tell`). It does not judge whether the plan is what
//! the owner meant: the owner reads that on the card.

use crate::plan::{Person, Plan, PlanError, Reminder};
use reeve_connectors::{mock_registry, pinning::pin_tools};
use reeve_control::schedule::Date;
use reeve_verify::attachments::{Attachments, SimulationSummary, TestSummary};
use reeve_verify::bundle::{Bundle, TestEntry};
use reeve_verify::freeze::{Draft, Frozen};
use reeve_verify::validator::{validate, Facts};
use reeve_verify::Lang;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

/// Goes up when the checks change, so a version checked by an older suite needs a new check.
pub const SUITE: &str = "plan-check-1";
/// What runs a plan: [`Plan::run_on`] and the texts it writes. It is part of every version. Goes up
/// when a run would do something else with the same plan, so the owner is asked again.
pub const PLANNER: &str = "reeve-app/planner-1";
/// How many ways of breaking a run are tried.
pub const FAULTS: usize = 12;
/// 2027 and the leap year 2028 up to 1 March.
const DAYS: u32 = 365 + 61;

/// What came of the check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// Problems of the plan itself. Empty means none.
    pub findings: Vec<&'static str>,
    pub planted: u32,
    pub caught: u32,
    /// Messages the real plan would send to the invented people.
    pub messages: u32,
}

impl Checked {
    pub fn passed(&self) -> bool {
        self.findings.is_empty() && self.planted > 0 && self.caught == self.planted
    }
}

/// One message as somebody outside sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    /// Days since 1 January 2027.
    day: u32,
    minute: u16,
    to: String,
    text: String,
}

/// The observer's own calendar.
struct Calendar {
    days: Vec<(i64, u32, u32)>,
}

impl Calendar {
    fn new() -> Calendar {
        const LENGTH: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        let (mut y, mut m, mut d) = (2027, 1, 1);
        // Two months more than the run, for due dates after its last day.
        let days = (0..DAYS + 62)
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
        let last_of_month = |i: usize| {
            self.days
                .get(i + 1)
                .is_none_or(|(_, m, _)| *m != self.days[i].1)
        };
        (0..self.days.len())
            .filter(|i| {
                let day = self.days[*i].2;
                day == u32::from(due_day) || (day < u32::from(due_day) && last_of_month(*i))
            })
            .map(|i| i as u32)
            .collect()
    }
}

/// Ten invented people. They take the aliases of the plan first, so the run is about its own list,
/// then two that are on the owner's list and not in the plan.
fn invented(plan: &Plan, calendar: &Calendar) -> Vec<Person> {
    const DUE: [u8; 8] = [1, 31, 30, 29, 15, 28, 5, 2];
    let mut aliases: Vec<String> = plan.people.iter().take(8).cloned().collect();
    let inside = aliases.len();
    aliases.extend((0..2).map(|n| format!("outside-{n}")));
    aliases
        .into_iter()
        .enumerate()
        .map(|(n, alias)| {
            let due_day = DUE[n % DUE.len()];
            Person {
                name: format!("Person Umpama {}", (b'A' + n as u8) as char),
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
                alias,
            }
        })
        .take(inside + 2)
        .collect()
}

fn run(plan: &Plan, people: &[Person], calendar: &Calendar) -> Vec<Seen> {
    (0..DAYS)
        .flat_map(|day| {
            plan.run_on(calendar.date(day), people)
                .into_iter()
                .map(move |r: Reminder| Seen {
                    day,
                    minute: plan.minute,
                    to: r.alias,
                    text: r.text,
                })
        })
        .collect()
}

const WRONG_DAY: &str = "a message on a day it should not go out";
const MISSING: &str = "somebody who is due gets nothing";
const TWICE: &str = "two messages about one due date";
const NOT_ON_LIST: &str = "a message to somebody outside the list";
const PAID: &str = "a message to somebody who paid";
const EARLY: &str = "a message at another time than planned";
const WRONG_NAME: &str = "a text with somebody else's name";
const WRONG_AMOUNT: &str = "a text without the right amount";
const WRONG_DATE: &str = "a text without the right date";
const CLAIM: &str = "a text the checks refuse";

/// What an observer finds wrong. Knows the plan, the list and the calendar, nothing of the code.
fn observe(
    plan: &Plan,
    people: &[Person],
    calendar: &Calendar,
    seen: &[Seen],
) -> Vec<&'static str> {
    let mut found = BTreeSet::new();
    // Who should get something, and when.
    let mut wanted: BTreeMap<(u32, &str), (&Person, u32)> = BTreeMap::new();
    let mut paid: BTreeSet<(u32, &str)> = BTreeSet::new();
    for p in people.iter().filter(|p| plan.people.contains(&p.alias)) {
        for due in calendar.due(p.due_day) {
            let Some(day) = due
                .checked_sub(u32::from(plan.days_before))
                .filter(|d| *d < DAYS)
            else {
                continue;
            };
            if p.paid.contains(&calendar.date(due).to_string()) {
                paid.insert((day, &p.alias));
            } else {
                wanted.insert((day, &p.alias), (p, due));
            }
        }
    }
    let mut got: BTreeSet<(u32, &str)> = BTreeSet::new();
    for s in seen {
        let at = (s.day, s.to.as_str());
        if s.minute != plan.minute || s.minute < 8 * 60 {
            found.insert(EARLY);
        }
        if !plan.people.contains(&s.to) {
            found.insert(NOT_ON_LIST);
            continue;
        }
        if paid.contains(&at) {
            found.insert(PAID);
            continue;
        }
        let Some((person, due)) = wanted.get(&at) else {
            found.insert(WRONG_DAY);
            continue;
        };
        if !got.insert(at) {
            found.insert(TWICE);
        }
        judge_text(
            plan,
            person,
            calendar.days[*due as usize],
            people,
            &s.text,
            &mut found,
        );
    }
    if wanted.keys().any(|w| !got.contains(w)) {
        found.insert(MISSING);
    }
    found.into_iter().collect()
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
    person: &Person,
    due: (i64, u32, u32),
    people: &[Person],
    text: &str,
    found: &mut BTreeSet<&'static str>,
) {
    let names = |p: &Person| text.contains(&p.name);
    if plan.message.contains("{name}") != names(person)
        || people.iter().any(|p| p.alias != person.alias && names(p))
    {
        found.insert(WRONG_NAME);
    }
    if plan.message.contains("{amount}") != text.contains(&grouped(person.amount, plan.language)) {
        found.insert(WRONG_AMOUNT);
    }
    let date = |w: &str| w == due.2.to_string();
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).collect();
    let year = due.0.to_string();
    let says_date = words
        .windows(3)
        .any(|w| date(w[0]) && w[2] == year && month_of(w[1]) == Some(due.1));
    if plan.message.contains("{due_date}") != says_date {
        found.insert(WRONG_DATE);
    }
    let facts = Facts {
        prices: vec![i64::try_from(person.amount).unwrap_or(i64::MAX)],
        max_length: 2_000,
        ..Facts::default()
    };
    if text.contains(['{', '}']) || !validate(text, &facts, None).is_empty() {
        found.insert(CLAIM);
    }
}

/// The number of a month, by its first three letters in either language.
fn month_of(word: &str) -> Option<u32> {
    let start: String = word.chars().take(3).collect::<String>().to_lowercase();
    [
        ["jan", "jan"],
        ["feb", "feb"],
        ["mar", "mar"],
        ["apr", "apr"],
        ["may", "mei"],
        ["jun", "jun"],
        ["jul", "jul"],
        ["aug", "agu"],
        ["sep", "sep"],
        ["oct", "okt"],
        ["nov", "nov"],
        ["dec", "des"],
    ]
    .iter()
    .position(|m| m.contains(&start.as_str()))
    .map(|i| i as u32 + 1)
}

/// What the observer has to say about each way of breaking a run. Any other finding does not count:
/// a check that is blind to its own fault is not a check.
const EXPECTED: [&str; FAULTS] = [
    WRONG_DAY,
    MISSING,
    TWICE,
    PAID,
    NOT_ON_LIST,
    EARLY,
    MISSING,
    WRONG_NAME,
    CLAIM,
    CLAIM,
    WRONG_AMOUNT,
    WRONG_DATE,
];

/// The run, broken in one way. `None` when this way does not exist for the plan, such as a wrong
/// name in a text that has no name.
fn broken(way: usize, plan: &Plan, people: &[Person], calendar: &Calendar) -> Option<Vec<Seen>> {
    let place = match way {
        7 => "{name}",
        10 => "{amount}",
        11 => "{due_date}",
        _ => "",
    };
    if !plan.message.contains(place) {
        return None;
    }
    let real = run(plan, people, calendar);
    let with = |change: &dyn Fn(&mut Plan)| {
        let mut other = plan.clone();
        change(&mut other);
        run(&other, people, calendar)
    };
    let list = |change: &dyn Fn(&mut Person)| {
        let mut other = people.to_vec();
        other.iter_mut().for_each(change);
        run(plan, &other, calendar)
    };
    let mut seen = real.clone();
    Some(match way {
        0 => with(&|p| {
            p.days_before = if p.days_before == 0 {
                1
            } else {
                p.days_before - 1
            }
        }),
        1 => with(&|p| {
            let first = p.people.first().cloned();
            p.people.retain(|a| Some(a) != first.as_ref());
        }),
        2 => {
            seen.extend(real.first().cloned());
            seen
        }
        3 => list(&|p| p.paid.clear()),
        4 => with(&|p| {
            p.people.insert("outside-0".into());
        }),
        5 => with(&|p| p.minute = 7 * 60),
        // Short months are skipped instead of using their last day.
        6 => {
            seen.retain(|s| {
                people
                    .iter()
                    .find(|p| p.alias == s.to)
                    .is_none_or(|p| s.text.contains(&format!("{} ", p.due_day)))
            });
            if seen == real {
                // Nobody in this plan is due at the end of a month: lose one of the last messages.
                seen.pop();
            }
            seen
        }
        7 => list(&|p| p.name = "Orang Lain".into()),
        8 => {
            for s in &mut seen {
                s.text.push_str(" Total Rp999.");
            }
            seen
        }
        9 => {
            for s in &mut seen {
                s.text = s.text.to_lowercase().replace("ai", "");
            }
            seen
        }
        10 => list(&|p| p.amount += 1),
        _ => {
            for s in &mut seen {
                s.text = s.text.replace("2027", "2026").replace("2028", "2027");
            }
            seen
        }
    })
}

/// Checks a plan before the owner sees it. `Err` when it is not a plan at all.
pub fn check(plan: &Plan) -> Result<Checked, PlanError> {
    plan.check()?;
    let calendar = Calendar::new();
    let people = invented(plan, &calendar);
    let real = run(plan, &people, &calendar);
    let mut findings = observe(plan, &people, &calendar, &real);
    if real.is_empty() {
        findings.push(MISSING);
    }
    let planted: Vec<(&str, Vec<Seen>)> = EXPECTED
        .iter()
        .enumerate()
        .filter_map(|(way, says)| Some((*says, broken(way, plan, &people, &calendar)?)))
        .collect();
    let caught = planted
        .iter()
        .filter(|(says, seen)| observe(plan, &people, &calendar, seen).contains(says))
        .count();
    Ok(Checked {
        findings,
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
    let tool = mock_registry::tool("mock_chat.send_reminder").ok_or(NoVersion::Broken)?;
    let rules = [
        WRONG_DAY,
        MISSING,
        TWICE,
        NOT_ON_LIST,
        PAID,
        EARLY,
        WRONG_NAME,
        WRONG_AMOUNT,
        WRONG_DATE,
        CLAIM,
    ];
    let bundle = Bundle {
        recipe: serde_json::to_value(plan).map_err(|_| NoVersion::Broken)?,
        code: PLANNER.into(),
        tests: rules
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
                "{} messages to invented people in {DAYS} days",
                checked.messages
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
