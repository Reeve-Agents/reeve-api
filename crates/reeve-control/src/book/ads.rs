//! T-DP-757 (BP-5.8.3): what was spent on ads. A payout file shows at most the ads that were taken from
//! the payout itself. What the owner paid from a bank or a card is in no such file, so a month is
//! "before ads" until the owner says the whole amount or "no ads", for every day of it.
//!
//! **What makes it safe:** [`Spent`] is made only here, by [`AdBook::ads`], and only when every day is
//! covered. What tells an owner to keep, raise or stop something takes a `&Spent`, so a figure before
//! ads does not even compile there:
//!
//! ```compile_fail
//! use reeve_control::book::ads::{Ads, Before, Spent};
//! fn raise_the_price(_after: &Spent) {}
//! let ads = Ads::Before { why: Before::NotSaid, taken: 0 };
//! raise_the_price(&ads);
//! ```
//!
//! ```compile_fail
//! // And nobody makes one by hand.
//! let spent = reeve_control::book::ads::Spent { amount: 0, by_owner: true };
//! ```

use super::line::{Day, Kind, MAX_AMOUNT};
use super::once::Book;
use super::shares::split;
use crate::schedule::{civil_from_days, days_from_civil, days_in_month, Date};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use super::costs::AGAIN_SECS;

/// What the owner says about the ads of a place in some days.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Says {
    /// All that was spent, together with what the place took from the payout.
    Rupiah(u64),
    NoAds,
    /// "I do not know." The figure stays "before ads".
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Told {
    pub place: String,
    /// The first and the last day it is about.
    pub from: Day,
    pub to: Day,
    pub says: Says,
    pub said_at: u64,
}

impl Told {
    fn days(&self) -> (i64, i64) {
        (no(self.from), no(self.to))
    }
}

fn no(d: Day) -> i64 {
    days_from_civil(d.date())
}

fn day(n: i64) -> Option<Day> {
    Day::new(civil_from_days(n))
}

/// The month of a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Month {
    pub year: i64,
    pub month: u32,
}

impl Month {
    pub fn of(d: Day) -> Month {
        let Date { year, month, .. } = d.date();
        Month { year, month }
    }

    fn days(self) -> (i64, i64) {
        let first = days_from_civil(Date {
            year: self.year,
            month: self.month,
            day: 1,
        });
        (
            first,
            first + i64::from(days_in_month(self.year, self.month)) - 1,
        )
    }
}

/// A month in which a place sold something, and the days of it that the files tell about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Period<'a> {
    pub place: &'a str,
    pub month: Month,
    /// The whole month, but the first month of a place starts with its first sale, and the last one
    /// ends with its last.
    pub from: Day,
    pub to: Day,
    /// What the place took from the payout for ads. The rest, if there is any, only the owner knows.
    pub taken: u64,
}

/// Every place and month with a sale, the newest first.
pub fn periods<'a>(book: &Book<'a>) -> Vec<Period<'a>> {
    let mut ends: BTreeMap<&str, (i64, i64)> = BTreeMap::new();
    let mut months: BTreeMap<(&str, Month), u64> = BTreeMap::new();
    let lines = || book.counts.iter().map(|c| c.line);
    for l in lines().filter(|l| l.kind == Kind::Sale && l.amount > 0) {
        let n = no(l.day);
        let e = ends.entry(&l.place).or_insert((n, n));
        *e = (e.0.min(n), e.1.max(n));
        months.entry((&l.place, Month::of(l.day))).or_default();
    }
    for l in lines().filter(|l| l.kind == Kind::Ad) {
        if let Some(taken) = months.get_mut(&(l.place.as_str(), Month::of(l.day))) {
            *taken += l.amount;
        }
    }
    let mut out: Vec<Period> = months
        .into_iter()
        .filter_map(|((place, month), taken)| {
            let ((first, last), (from, to)) = (ends[place], month.days());
            Some(Period {
                place,
                month,
                from: day(from.max(first))?,
                to: day(to.min(last))?,
                taken,
            })
        })
        .collect();
    out.sort_by(|a, b| (b.month, a.place).cmp(&(a.month, b.place)));
    out
}

/// What was spent on ads in a period, for every day of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spent {
    amount: u64,
    by_owner: bool,
}

impl Spent {
    pub fn amount(&self) -> u64 {
        self.amount
    }

    /// The owner said an amount. `false`: the owner said that there were no ads.
    pub fn by_owner(&self) -> bool {
        self.by_owner
    }
}

/// Why a period is "before ads".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Before {
    NotSaid,
    /// Said for some of its days only.
    Part,
    /// "I do not know."
    Unknown,
    /// The payout took more for ads than the owner said, or something although there were "no ads".
    TookMore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ads {
    Known(Spent),
    /// `taken` is all that is known: what the place took from the payout.
    Before {
        why: Before,
        taken: u64,
    },
}

/// Why something said about ads is not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum No {
    TooLarge,
    /// Rp0 is "no ads", and has a button of its own.
    Zero,
    /// The last day is before the first.
    Days,
    /// An amount for more than one month: nobody can say how much of it is for which.
    Months,
    /// The payouts of these days took more for ads already.
    TookMore(u64),
    /// An amount was said for some of these days, and it is not clear if this one holds it too.
    Overlaps(Told),
    NotHere,
}

/// Everything the owner said about ads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AdBook(pub Vec<Told>);

impl AdBook {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// What was said of this place and month, by its days.
    pub fn of(&self, place: &str, month: Month) -> impl Iterator<Item = &Told> {
        let (first, last) = month.days();
        let of = self.0.iter().filter(move |t| {
            let (from, to) = t.days();
            from <= last && to >= first
        });
        let place = place.to_string();
        of.filter(move |t| t.place == place)
    }

    /// Takes one answer. It holds for its days instead of what was said of them before; an amount is
    /// only replaced by one for the same days or for all of them and more.
    pub fn say(&mut self, periods: &[Period], new: Told) -> Result<(), No> {
        let (from, to) = new.days();
        if from > to {
            return Err(No::Days);
        }
        match new.says {
            Says::Rupiah(0) => return Err(No::Zero),
            Says::Rupiah(n) if n > MAX_AMOUNT => return Err(No::TooLarge),
            Says::Rupiah(_) if Month::of(new.from) != Month::of(new.to) => return Err(No::Months),
            _ => {}
        }
        let mut kept = Vec::new();
        for old in &self.0 {
            let (a, b) = old.days();
            if old.place != new.place || b < from || a > to {
                kept.push(old.clone());
                continue;
            }
            let held = from <= a && b <= to;
            let amounts = |t: &Told| matches!(t.says, Says::Rupiah(_));
            if amounts(old) && (a, b) != (from, to) && !(held && amounts(&new)) {
                return Err(No::Overlaps(old.clone()));
            }
            // What is left of it on both sides still holds.
            let rest = [(a, b.min(from - 1)), (a.max(to + 1), b)];
            for (first, last) in rest.into_iter().filter(|(x, y)| x <= y) {
                if let (Some(from), Some(to)) = (day(first), day(last)) {
                    kept.push(Told {
                        from,
                        to,
                        ..old.clone()
                    });
                }
            }
        }
        let place = new.place.clone();
        kept.push(new);
        kept.sort_by(|x, y| (&x.place, x.from).cmp(&(&y.place, y.from)));
        let kept = AdBook(kept);
        // With this answer the whole month is told, and it comes to less than the payout shows.
        let mine = periods.iter().filter(|p| p.place == place);
        let mut touched = mine.filter(|p| no(p.from) <= to && no(p.to) >= from);
        let less = |p: &&Period| {
            matches!(
                kept.ads(p),
                Ads::Before {
                    why: Before::TookMore,
                    ..
                }
            )
        };
        if let Some(p) = touched.find(less) {
            return Err(No::TookMore(p.taken));
        }
        *self = kept;
        Ok(())
    }

    /// Takes away what was said for exactly these days.
    pub fn take_back(&mut self, place: &str, from: Day, to: Day) -> Result<(), No> {
        let before = self.0.len();
        self.0
            .retain(|t| (t.place.as_str(), t.from, t.to) != (place, from, to));
        (self.0.len() < before).then_some(()).ok_or(No::NotHere)
    }

    /// What is known of the ads of a period. Known is only what holds for every single day.
    pub fn ads(&self, p: &Period) -> Ads {
        let before = |why| Ads::Before {
            why,
            taken: p.taken,
        };
        let told: Vec<&Told> = self.of(p.place, p.month).collect();
        if told.iter().any(|t| t.says == Says::Unknown) {
            return before(Before::Unknown);
        }
        let covered = |n: i64| told.iter().any(|t| t.days().0 <= n && n <= t.days().1);
        let open = (no(p.from)..=no(p.to)).filter(|n| !covered(*n)).count();
        if open > 0 {
            let none = told.is_empty();
            return before(if none { Before::NotSaid } else { Before::Part });
        }
        let amounts = told.iter().filter_map(|t| match t.says {
            Says::Rupiah(n) => Some(n),
            _ => None,
        });
        let (amount, many) = amounts.fold((0_u64, 0), |(sum, k), n| (sum.saturating_add(n), k + 1));
        if amount < p.taken {
            return before(Before::TookMore);
        }
        Ads::Known(Spent {
            amount,
            by_owner: many > 0,
        })
    }

    /// The days of a period to ask about: from the first one that nobody said anything of to the last
    /// one before something that holds. `None`: nothing to ask now.
    fn gap(&self, p: &Period, now: u64) -> Option<(Day, Day)> {
        let told: Vec<&Told> = self.of(p.place, p.month).collect();
        let rests = |t: &Told| t.says == Says::Unknown && now < t.said_at + AGAIN_SECS;
        if told.iter().any(|t| rests(t)) {
            return None;
        }
        if self.ads(p)
            == (Ads::Before {
                why: Before::TookMore,
                taken: p.taken,
            })
        {
            return Some((p.from, p.to));
        }
        let holds = |n: i64| {
            let mut on = told.iter().filter(|t| t.days().0 <= n && n <= t.days().1);
            on.any(|t| t.says != Says::Unknown)
        };
        let first = (no(p.from)..=no(p.to)).find(|n| !holds(*n))?;
        let last = (first..=no(p.to)).take_while(|n| !holds(*n)).last()?;
        Some((day(first)?, day(last)?))
    }

    /// The questions, the newest month first.
    pub fn to_ask<'a, 'p>(
        &self,
        periods: &'p [Period<'a>],
        now: u64,
    ) -> Vec<(&'p Period<'a>, Day, Day)> {
        let ask = periods
            .iter()
            .filter_map(|p| self.gap(p, now).map(|(from, to)| (p, from, to)));
        ask.collect()
    }
}

/// The ads of a period over the things that were sold in it, by their sales: nobody knows better.
/// Whole rupiah, and what is left goes to the thing that sold most. `None`: nothing was sold.
pub fn spread(spent: u64, sales: &[u64]) -> Option<Vec<u64>> {
    (!sales.is_empty()).then(|| split(spent, sales))
}
