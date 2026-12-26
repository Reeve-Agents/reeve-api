//! T-DP-756 (BP-5.8.2.1): what a thing costs the owner. A cost has a first day, so a new one leaves the
//! sales before it as they were. Nobody but the owner says a cost, and nobody but the owner says that
//! two names are one thing. What is not known is not known: it is never Rp0.

use super::line::{Day, Kind, MAX_AMOUNT};
use super::once::Book;
use super::shares::{shares, Called};
use crate::schedule::days_from_civil;
use reeve_receipts::sha256_hex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// "Sell most" looks at so many days up to the last sale in the book.
pub const WINDOW_DAYS: i64 = 30;
/// At most so many questions for each file that is read.
pub const QUESTIONS: usize = 10;
/// Asked again so long after "I do not know".
pub const AGAIN_SECS: u64 = 30 * 86_400;

/// What the owner says that one piece costs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Says {
    /// Whole rupiah for one piece, as it is sold in the file. Rp0 only after one more question.
    Rupiah(u64),
    /// A service, an hour of work: there is nothing to buy for it.
    NoCostOfItsOwn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cost {
    /// The first day on which it holds, until the first day of the next one.
    pub from: Day,
    pub says: Says,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Name {
    pub place: String,
    pub name: String,
    /// The costs it had by itself before it was joined, so that taking it apart loses nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub was: Vec<Cost>,
}

/// A thing the owner has said something about. One that is only in a file is not kept here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thing {
    /// Made from its first name, so the same before and after it is kept.
    pub id: String,
    /// The first is what it is called.
    pub names: Vec<Name>,
    /// By their first day, one for each day.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub costs: Vec<Cost>,
    /// "I do not know", and when.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unknown_at: Option<u64>,
    /// When the owner last answered about it.
    pub said_at: u64,
}

impl Thing {
    fn new(called: Called) -> Thing {
        Thing {
            id: id_of(called),
            names: vec![Name {
                place: called.place.into(),
                name: called.name.into(),
                was: Vec::new(),
            }],
            costs: Vec::new(),
            unknown_at: None,
            said_at: 0,
        }
    }

    fn first_id(&self) -> String {
        let first = &self.names[0];
        id_of(Called {
            place: &first.place,
            name: &first.name,
        })
    }

    /// What one piece cost on this day. `None`: nobody said it. It is not Rp0.
    pub fn cost_on(&self, day: Day) -> Option<Says> {
        let before = self.costs.iter().take_while(|c| c.from <= day);
        before.last().map(|c| c.says)
    }
}

/// `thing-` and 12 signs: the same name in the same place is always the same thing.
pub fn id_of(called: Called) -> String {
    let hash = sha256_hex(format!("{}\n{}", called.place, called.name).as_bytes());
    format!("thing-{}", &hash[..12])
}

/// Why something said about a thing is not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    /// No such thing, name or day.
    NotHere,
    TooLarge,
    /// A thing cannot be joined with itself.
    Same,
    /// The only name of a thing cannot be taken from it.
    OnlyName,
}

/// Everything the owner said about things.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Things(pub Vec<Thing>);

impl Things {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn named(&self, called: Called) -> Option<&Thing> {
        let is = |n: &Name| n.place == called.place && n.name == called.name;
        self.0.iter().find(|t| t.names.iter().any(is))
    }

    pub fn by_id(&self, id: &str) -> Option<&Thing> {
        self.0.iter().find(|t| t.id == id)
    }

    /// Every name as `clean` gives it back: for the erase of a customer whose name is in one. The id
    /// is made from the name, so it changes with it.
    pub fn rename(&mut self, clean: impl Fn(&str) -> String) {
        for thing in &mut self.0 {
            for n in &mut thing.names {
                n.name = clean(&n.name);
            }
            thing.id = thing.first_id();
        }
    }

    /// The thing with this name, kept from now on.
    fn kept(&mut self, called: Called) -> usize {
        let is = |n: &Name| n.place == called.place && n.name == called.name;
        let at = self.0.iter().position(|t| t.names.iter().any(is));
        at.unwrap_or_else(|| {
            self.0.push(Thing::new(called));
            self.0.len() - 1
        })
    }

    /// A cost from this day on. Said again for the same day, it takes the place of the first.
    pub fn say(&mut self, called: Called, cost: Cost, now: u64) -> Result<(), No> {
        if matches!(cost.says, Says::Rupiah(n) if n > MAX_AMOUNT) {
            return Err(No::TooLarge);
        }
        let at = self.kept(called);
        let thing = &mut self.0[at];
        thing.costs.retain(|c| c.from != cost.from);
        thing.costs.push(cost);
        thing.costs.sort_by_key(|c| c.from);
        (thing.unknown_at, thing.said_at) = (None, now);
        Ok(())
    }

    /// "I do not know." A cost that was said before stays.
    pub fn say_unknown(&mut self, called: Called, now: u64) {
        let at = self.kept(called);
        (self.0[at].unknown_at, self.0[at].said_at) = (Some(now), now);
    }

    /// Takes the cost of this first day away.
    pub fn take_back(&mut self, id: &str, from: Day) -> Result<(), No> {
        let thing = self.0.iter_mut().find(|t| t.id == id).ok_or(No::NotHere)?;
        let before = thing.costs.len();
        thing.costs.retain(|c| c.from != from);
        (thing.costs.len() < before)
            .then_some(())
            .ok_or(No::NotHere)
    }

    /// The owner says that `one` is the same thing as `other`. The costs of `other` hold for both from
    /// now on; when it has none, those of `one` do.
    pub fn join(&mut self, one: Called, other: Called, now: u64) -> Result<(), No> {
        let (from, to) = (self.kept(one), self.kept(other));
        if from == to {
            return Err(No::Same);
        }
        let gone = self.0[from].clone();
        let into = &mut self.0[to];
        let mut names = gone.names;
        names[0].was = gone.costs;
        if into.costs.is_empty() {
            into.costs = names[0].was.clone();
        }
        into.names.extend(names);
        (into.unknown_at, into.said_at) = (None, now);
        self.0.remove(from);
        Ok(())
    }

    /// A joined name is a thing of its own again, with the costs it had.
    pub fn apart(&mut self, id: &str, name: Called, now: u64) -> Result<(), No> {
        let thing = self.0.iter_mut().find(|t| t.id == id).ok_or(No::NotHere)?;
        let is = |n: &Name| n.place == name.place && n.name == name.name;
        let at = thing.names.iter().position(is).ok_or(No::NotHere)?;
        if thing.names.len() == 1 {
            return Err(No::OnlyName);
        }
        let gone = thing.names.remove(at);
        thing.id = thing.first_id();
        thing.said_at = now;
        let mut alone = Thing::new(name);
        (alone.costs, alone.said_at) = (gone.was, now);
        self.0.push(alone);
        Ok(())
    }
}

/// A thing as it was sold, joined names together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sold<'a> {
    pub id: String,
    pub names: Vec<Called<'a>>,
    /// Sales less refunds in the [`WINDOW_DAYS`] up to the last sale in the book.
    pub lately: i64,
    /// The first and the last day of a sale.
    pub first: Day,
    pub last: Day,
}

/// Every thing that was sold, what sells most first.
pub fn sold<'a>(book: &Book<'a>, things: &Things) -> Vec<Sold<'a>> {
    let all = shares(book);
    let day_no = |d: Day| days_from_civil(d.date());
    let sales = all
        .iter()
        .filter(|s| s.of.line.kind == Kind::Sale && s.amount > 0);
    let Some(end) = sales.map(|s| day_no(s.of.line.day)).max() else {
        return Vec::new();
    };
    let mut ids: HashMap<Called, String> = HashMap::new();
    let mut out: HashMap<String, Sold> = HashMap::new();
    for s in &all {
        let Some(thing) = s.thing else { continue };
        let day = s.of.line.day;
        let sign = match s.of.line.kind {
            Kind::Sale if s.amount > 0 => 1,
            Kind::Refund => -1,
            _ => continue,
        };
        let id = ids.entry(thing).or_insert_with(|| {
            let kept = things.named(thing);
            kept.map_or_else(|| id_of(thing), |t| t.id.clone())
        });
        let of = out.entry(id.clone()).or_insert_with(|| Sold {
            id: id.clone(),
            names: Vec::new(),
            lately: 0,
            first: day,
            last: day,
        });
        if !of.names.contains(&thing) {
            of.names.push(thing);
        }
        if sign > 0 {
            (of.first, of.last) = (of.first.min(day), of.last.max(day));
        }
        if day_no(day) > end - WINDOW_DAYS {
            of.lately += sign * s.amount as i64;
        }
    }
    let mut out: Vec<Sold> = out.into_values().collect();
    out.iter_mut().for_each(|s| s.names.sort_unstable());
    out.sort_by(|a, b| (b.lately, &a.names).cmp(&(a.lately, &b.names)));
    out
}

/// What to ask now: what sells most and has no cost, at most [`QUESTIONS`] for each file. `file_read`
/// is when the last file was read; what was answered since then is taken off.
pub fn to_ask<'a, 'b>(
    sold: &'b [Sold<'a>],
    things: &Things,
    file_read: u64,
    now: u64,
) -> Vec<&'b Sold<'a>> {
    let answered = things.0.iter().filter(|t| t.said_at >= file_read).count();
    let open = |s: &&Sold| {
        s.lately > 0
            && things.by_id(&s.id).is_none_or(|t| {
                let rests = t.unknown_at.is_some_and(|at| now < at + AGAIN_SECS);
                t.costs.is_empty() && !rests
            })
    };
    let left = QUESTIONS.saturating_sub(answered);
    sold.iter().filter(open).take(left).collect()
}
