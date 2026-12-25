//! BR-034: the same money once. A sale can be in an order file, in a payout file, in a bank statement
//! and in what the owner wrote down. This says which of them is in a sum.
//!
//! - **An order that was paid out counts as the payout file has it.** The order file is right about
//!   what is not paid out yet; of the others its lines stay beside the sum, because only they say what
//!   was sold.
//! - **A bank statement confirms and does not add.** Each line of it is joined with one thing that is
//!   known: the same amount, the same way, and a day from 0 to [`DAYS`] days after it. One line
//!   confirms one thing, and a thing is confirmed once.
//! - **What does not fit is a question, never a figure:** a line that matches nothing, and lines and
//!   things that could be joined in more than one way with somebody left over.

use super::count::{counted, Counted, Import};
use super::line::{Day, Kind, Line, Once, Way};
use super::payout::comes_to;
use crate::schedule::days_from_civil;
use std::collections::{BTreeMap, HashMap, HashSet};

/// So many days after a thing its money may be in the bank. A starting value: the bank days of the
/// first real files say if it is right.
pub const DAYS: i64 = 3;

/// The lines of all imports, each in one place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Book<'a> {
    /// In the sums.
    pub counts: Vec<Counted<'a>>,
    /// Of an order file, about an order whose money a payout file has. It says what was sold.
    pub beside: Vec<Counted<'a>>,
    /// Of a bank statement: for [`seen_in_the_bank`], in no sum.
    pub bank: Vec<Counted<'a>>,
}

/// Puts the lines that count ([`counted`]) in their places. It depends on the imports alone, not on
/// their order, so taking one out leaves the book as if it had never been read.
pub fn book<'a>(imports: &[Import<'a>]) -> Book<'a> {
    let of = |c: &Counted| imports[c.import].head;
    let all = counted(imports);
    // A payout that only takes a fee for an order says nothing about its sale.
    let paid_out: HashSet<(&str, &str)> = all
        .iter()
        .filter(|c| of(c).once == Once::Rows && !of(c).bank && c.line.kind == Kind::Sale)
        .filter_map(|c| Some((&*c.line.place, c.line.order.as_deref()?)))
        .collect();
    let mut out = Book::default();
    for c in all {
        let order = c.line.order.as_deref();
        let in_payout = order.is_some_and(|o| paid_out.contains(&(&*c.line.place, o)));
        let to = match of(&c).once {
            _ if of(&c).bank => &mut out.bank,
            Once::Orders if in_payout => &mut out.beside,
            _ => &mut out.counts,
        };
        to.push(c);
    }
    out
}

/// Money that Reeve knows of: a part that came, a bill or a pay that was marked as paid, an advance,
/// a payout of a shop. `id` is the caller's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub id: String,
    pub way: Way,
    pub amount: u64,
    pub day: Day,
}

/// The payouts in these lines, as the bank shows them: one amount for each place and day.
pub fn payouts(lines: &[Counted]) -> Vec<Known> {
    let mut days: BTreeMap<(&str, Day), Vec<&Line>> = BTreeMap::new();
    for l in lines.iter().map(|c| c.line) {
        if let Some(day) = l.paid_out {
            days.entry((&l.place, day)).or_default().push(l);
        }
    }
    let one = |((place, day), lines): ((&str, Day), Vec<&Line>)| {
        let sum = comes_to(lines);
        (sum != 0).then(|| Known {
            id: format!("payout-{place}-{day}"),
            way: if sum > 0 { Way::In } else { Way::Out },
            amount: sum.unsigned_abs(),
            day,
        })
    };
    days.into_iter().filter_map(one).collect()
}

/// What a line of a bank statement is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// The money of this thing (its place in the list of the known things). It stays counted where it
    /// was.
    Is(usize),
    /// It can be one of these, and somebody would be left over. Nobody but the owner knows which.
    OneOf(Vec<usize>),
    /// Nothing that is known. "Rp250.000 came in on 3 December. What is it?"
    Unknown,
}

/// Joins the lines of a bank statement with what is known, in the order of `bank`. Lines and things
/// that can be joined in several ways are joined when no way leaves anybody over: two parts of
/// Rp400.000 and two lines of Rp400.000 are both seen, whichever is whose.
pub fn seen_in_the_bank(bank: &[&Line], known: &[Known]) -> Vec<Seen> {
    let mut out = vec![Seen::Unknown; bank.len()];
    // Only the same amount and the same way can meet.
    type Same = (Vec<usize>, Vec<usize>);
    let mut same: HashMap<(bool, u64), Same> = HashMap::new();
    for (n, l) in bank.iter().enumerate() {
        let key = (l.kind.way() == Way::In, l.amount);
        same.entry(key).or_default().0.push(n);
    }
    for (n, k) in known.iter().enumerate() {
        if let Some(of) = same.get_mut(&(k.way == Way::In, k.amount)) {
            of.1.push(n);
        }
    }
    let line_day = |n: usize| days_from_civil(bank[n].day.date());
    let known_day = |n: usize| days_from_civil(known[n].day.date());
    for (mut lines, mut things) in same.into_values() {
        lines.sort_by_key(|n| (line_day(*n), *n));
        things.sort_by_key(|n| (known_day(*n), *n));
        let fits = |l: usize, k: usize| (0..=DAYS).contains(&(line_day(l) - known_day(k)));
        // Both stand in the order of their days, so those that belong together stand together.
        let mut groups: Vec<Same> = Vec::new();
        for l in lines {
            let mine: Vec<usize> = things.iter().copied().filter(|k| fits(l, *k)).collect();
            if mine.is_empty() {
                continue;
            }
            match groups.last_mut() {
                Some((lines, of)) if mine.iter().any(|k| of.contains(k)) => {
                    lines.push(l);
                    of.extend(
                        mine.iter()
                            .filter(|k| !of.contains(k))
                            .copied()
                            .collect::<Vec<_>>(),
                    );
                }
                _ => groups.push((vec![l], mine)),
            }
        }
        for (lines, of) in groups {
            // The first line with the first thing, and so on: when everybody can be joined at all,
            // they can be joined this way, because every line has the same number of days.
            let whole = lines.len() == of.len() && lines.iter().zip(&of).all(|(l, k)| fits(*l, *k));
            for (n, l) in lines.into_iter().enumerate() {
                out[l] = if whole {
                    Seen::Is(of[n])
                } else {
                    Seen::OneOf(of.iter().copied().filter(|k| fits(l, *k)).collect())
                };
            }
        }
    }
    out
}
