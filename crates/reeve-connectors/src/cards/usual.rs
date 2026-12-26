//! T-CN-759 (BP-16.6.2, F-CN-24): stop when a figure jumps. A place can change what its figures mean
//! and keep its version: in the trial, cents became rupiah and the version stayed. The card says how
//! far the middle price may move (`usual.middle_price_factor`, 1 to 5, and 5 when it says nothing);
//! one step further stops the reading and asks the owner about one thing that the owner knows.
//!
//! - **The comparison is exact.** The middle price of the reading against that of the last good one,
//!   in whole rupiah, by multiplying, never by division: 4.9 times passes, 5 times passes, 5.1 stops,
//!   and the same downwards.
//! - **A version that changed is a stop of its own** (the card must be checked again), and a version
//!   that stayed is not a reason to go on.
//! - **A first reading has no comparison** and says so: it goes on, marked as first.
//! - **Nothing is written before the answer.** [`Guard::keep`] runs the writing only when the verdict
//!   is to go on; after a stop the owner answers ([`Answer`]) and only "the new figures are right"
//!   goes on.
//!
//! No clock, no disk, no network: the caller keeps the last good reading and the writing.

use super::card::Usual;
use std::collections::BTreeMap;

/// How far the middle price may move when the card says nothing.
pub const USUAL_FACTOR: u32 = 5;

/// The prices of one reading: the version of the card that read them, and the price of each thing
/// by the name the place gives it, in whole rupiah.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    pub version: u32,
    pub prices: BTreeMap<String, u64>,
}

impl Reading {
    /// The middle price: the middle one of the prices in order, and the mean of the two in the middle
    /// when there are two (rounded down). `None`: no price at all.
    pub fn middle(&self) -> Option<u64> {
        let mut all: Vec<u64> = self.prices.values().copied().collect();
        all.sort_unstable();
        let n = all.len();
        match n {
            0 => None,
            _ if n % 2 == 1 => Some(all[n / 2]),
            _ => {
                let (a, b) = (all[n / 2 - 1], all[n / 2]);
                Some(a / 2 + b / 2 + (a % 2 + b % 2) / 2)
            }
        }
    }
}

/// A question for the owner: one thing that the owner knows the price of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub thing: String,
    pub was: u64,
    pub now: u64,
    /// In both languages of the owner.
    pub en: String,
    pub id: String,
}

/// What the owner says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// The new figures are right: the reading goes on.
    NewIsRight,
    /// The old figures are right: the reading stays stopped and nothing is written.
    OldIsRight,
}

/// Why a reading stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// The version of the card is another: the card is checked again first.
    Version { was: u32, now: u32 },
    /// The middle price moved by more than the card allows.
    Jump(Question),
    /// The last reading had prices and this one has none.
    NoPrices,
}

/// What to do with a reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Go on: the middle price is as before, within the factor.
    Go,
    /// Go on: there was no reading before, so nothing was compared. Says so.
    First,
    /// Go on because the owner said the new figures are right.
    GoOnAnswer,
    /// Stopped. Nothing is written until the owner answers.
    Stopped(Stop),
    /// The owner said the old figures are right: the reading is dropped.
    Dropped,
}

impl Verdict {
    /// Whether the reading may be written.
    pub fn goes_on(&self) -> bool {
        matches!(self, Verdict::Go | Verdict::First | Verdict::GoOnAnswer)
    }

    /// What the owner reads, for the cases with no question of their own.
    pub fn words(&self) -> Option<(&'static str, &'static str)> {
        match self {
            Verdict::First => Some((
                "This is the first reading of this place, so there is nothing to compare its prices with.",
                "Ini pembacaan pertama dari tempat ini, jadi harganya belum bisa dibandingkan dengan apa pun.",
            )),
            Verdict::Stopped(Stop::NoPrices) => Some((
                "The last reading had prices and this one has none. Nothing was written.",
                "Pembacaan terakhir punya harga dan yang ini tidak. Tidak ada yang ditulis.",
            )),
            Verdict::Stopped(Stop::Version { .. }) => Some((
                "This place changed its version. Nothing was written until the card has been checked again.",
                "Tempat ini berganti versi. Tidak ada yang ditulis sampai kartunya diperiksa lagi.",
            )),
            Verdict::Dropped => Some((
                "The old figures stay. This reading was dropped.",
                "Angka lama tetap dipakai. Pembacaan ini dibuang.",
            )),
            _ => None,
        }
    }
}

/// The guard of one place.
#[derive(Debug, Clone, Copy)]
pub struct Guard {
    factor: u32,
}

impl Guard {
    /// The factor of the card: `usual.middle_price_factor`, and 5 when the card says nothing.
    pub fn of(usual: &Usual) -> Guard {
        Guard { factor: usual.middle_price_factor.unwrap_or(USUAL_FACTOR).clamp(1, USUAL_FACTOR) }
    }

    pub fn with_factor(factor: u32) -> Guard {
        Guard { factor: factor.clamp(1, USUAL_FACTOR) }
    }

    /// The reading against the last good one. A stop gives one question, about the thing whose price
    /// moved most (the first by name when two moved as much), or about the first thing of the reading
    /// when no thing is in both.
    pub fn judge(&self, last: Option<&Reading>, now: &Reading) -> Verdict {
        let Some(last) = last else {
            return Verdict::First;
        };
        if last.version != now.version {
            return Verdict::Stopped(Stop::Version { was: last.version, now: now.version });
        }
        let (Some(before), Some(after)) = (last.middle(), now.middle()) else {
            return match (last.middle(), now.middle()) {
                (Some(_), None) => Verdict::Stopped(Stop::NoPrices),
                _ => Verdict::Go,
            };
        };
        let f = u128::from(self.factor);
        let (b, a) = (u128::from(before), u128::from(after));
        // Higher: after is more than factor times before. Lower: before is more than factor times
        // after. A price of Rp0 against one that is not moved infinitely far.
        let jumped = a > b * f || b > a * f;
        if !jumped {
            return Verdict::Go;
        }
        Verdict::Stopped(Stop::Jump(question(last, now, before, after)))
    }

    /// Judges, and writes only when the reading goes on. The writing is the caller's and is not
    /// called before an answer.
    pub fn keep<W: FnOnce()>(&self, last: Option<&Reading>, now: &Reading, write: W) -> Verdict {
        let verdict = self.judge(last, now);
        if verdict.goes_on() {
            write();
        }
        verdict
    }

    /// The owner answered a stop. Only "the new figures are right" goes on, and writes.
    pub fn answered<W: FnOnce()>(&self, stopped: &Verdict, answer: Answer, write: W) -> Verdict {
        match (stopped, answer) {
            (Verdict::Stopped(_), Answer::NewIsRight) => {
                write();
                Verdict::GoOnAnswer
            }
            (Verdict::Stopped(_), Answer::OldIsRight) => Verdict::Dropped,
            // Nothing was stopped: nothing to answer.
            (other, _) => other.clone(),
        }
    }
}

fn question(last: &Reading, now: &Reading, before: u64, after: u64) -> Question {
    // The thing in both readings whose price moved most, by the ratio, compared by multiplying.
    let mut best: Option<(&String, u64, u64)> = None;
    for (name, &new) in &now.prices {
        let Some(&old) = last.prices.get(name) else {
            continue;
        };
        let moved = |(o, n): (u64, u64)| -> (u128, u128) {
            // (bigger, smaller) as a ratio of at least 1.
            let (o, n) = (u128::from(o.max(1)), u128::from(n.max(1)));
            if n >= o {
                (n, o)
            } else {
                (o, n)
            }
        };
        let (x, y) = moved((old, new));
        let better = match best {
            None => true,
            Some((_, bo, bn)) => {
                let (bx, by) = moved((bo, bn));
                x * by > bx * y
            }
        };
        if better {
            best = Some((name, old, new));
        }
    }
    let (thing, was, new) = match best {
        Some((name, was, new)) => (name.clone(), was, new),
        None => match now.prices.iter().next() {
            Some((name, &new)) => (name.clone(), before, new),
            None => (String::new(), before, after),
        },
    };
    let higher = new >= was;
    let (en, id) = (
        format!(
            "The prices of this place look much {} than last time. \"{thing}\" was Rp{was} and now says Rp{new}. Which one is right?",
            if higher { "higher" } else { "lower" }
        ),
        format!(
            "Harga di tempat ini terlihat jauh lebih {} dari yang terakhir. \"{thing}\" tadinya Rp{was} dan sekarang Rp{new}. Mana yang benar?",
            if higher { "tinggi" } else { "rendah" }
        ),
    );
    Question { thing, was, now: new, en, id }
}
