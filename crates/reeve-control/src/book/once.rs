//! BR-034 (T-DP-755): the same money counts once, also when an order file, a payout file and a bank
//! statement tell about it. The questions are in `docs/06-design/engine/book-and-trials.md`.
//!
//! - An order that a payout file has is counted as the payout file has it. The order file stays beside
//!   it: it says what was in the order.
//! - A **sum of orders** (a statement of TikTok Shop) names no order. Where an order file has orders of
//!   the [`SUM_DAYS`] days before it, the orders give the sales, vouchers and refunds, and those of the
//!   sum stand beside. Its fees count. Without such orders its revenue counts, as sales of no thing.
//! - A source without order numbers beside another source of the same place, and a sum beside another
//!   payout, are never added by themselves. The owner is asked once; until then the later one is held.
//! - A line of a bank statement confirms money that is known and adds none.
//!
//! Under-counted and said so is right, twice is never right. Nothing is thrown away: each line that is
//! not counted is `beside`, `aside` or in `bank`, and what the owner can settle is in `asks`. All of it
//! depends on the imports and the answers alone.

use super::ads::Month;
use super::count::{counted, Counted, Import};
use super::line::{Day, Kind, Line, Once, Way};
use super::payout::comes_to;
use crate::schedule::{civil_from_days, days_from_civil};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// So many days after it is known, money may be seen in the bank. A starting value until the bank days
/// of the first real files are known.
pub const DAYS: i64 = 3;
/// So many days before a sum the orders in it can be from. A starting value too.
pub const SUM_DAYS: i64 = 60;
/// So many days without an order in any file are a note and no question: a small shop has them.
pub const GAP_DAYS: usize = 7;

/// What the owner said about money that may be the same.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Answers {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub no_orders: Vec<NoOrders>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub refunds: Vec<Taken>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub same: Vec<Same>,
}

/// "There were no orders on those days."
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoOrders {
    pub place: String,
    pub from: Day,
    pub to: Day,
}

/// Money that a sum took away: is it a refund that the order file has already?
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Taken {
    pub place: String,
    pub sum: String,
    pub amount: u64,
    pub in_orders: bool,
}

/// Two sources of a place: do they tell about the same money?
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Same {
    pub place: String,
    /// The ids of the two sources, in any order.
    pub sources: [String; 2],
    pub same: bool,
}

/// What only the owner can settle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask<'a> {
    /// "Add the order file of TikTok Shop for 1 to 30 November." Longer gaps than [`GAP_DAYS`].
    Orders {
        place: &'a str,
        days: Vec<(Day, Day)>,
    },
    /// "Is this a refund that the order file has already?"
    Refund {
        place: &'a str,
        sum: &'a str,
        line: Counted<'a>,
    },
    /// "Is it the same money?" The later one is held until then.
    SameMoney {
        place: &'a str,
        first: &'a str,
        later: &'a str,
        /// The days that the later one tells about.
        from: Day,
        to: Day,
    },
}

/// The days that a place with sums has no order for, in one month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cover<'a> {
    pub place: &'a str,
    pub month: Month,
    /// A sum stands in it whose sales come from the orders.
    pub has_sum: bool,
    /// Longer than [`GAP_DAYS`]: orders are missing.
    pub missing: Vec<(Day, Day)>,
    /// Up to [`GAP_DAYS`], or after the last sum of the month: a note.
    pub gaps: Vec<(Day, Day)>,
    /// Days before this month are open, so its fees may belong to orders of the month before.
    pub before: bool,
}

/// The lines of all imports, each in one place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Book<'a> {
    /// In the sums.
    pub counts: Vec<Counted<'a>>,
    /// Told better by another file: of an order file, about an order whose money a payout file has; of
    /// a sum, the revenue whose orders are in an order file.
    pub beside: Vec<Counted<'a>>,
    /// Of a bank statement: for [`seen_in_the_bank`], in no sum.
    pub bank: Vec<Counted<'a>>,
    /// Of a source that tells about the same money as another one, or may do. In no sum.
    pub aside: Vec<Counted<'a>>,
    pub asks: Vec<Ask<'a>>,
    pub cover: Vec<Cover<'a>>,
    /// The source of each import.
    pub sources: Vec<&'a str>,
}

/// The book when the owner has not answered anything.
pub fn book<'a>(imports: &[Import<'a>]) -> Book<'a> {
    book_with(imports, &Answers::default())
}

/// Puts the lines that count ([`counted`]) in their places. It depends on the imports and the answers,
/// so taking an import out leaves the book as if it had never been read. Which import was read first
/// matters only for which of two sources is held.
pub fn book_with<'a>(imports: &[Import<'a>], answers: &Answers) -> Book<'a> {
    let of = |c: &Counted| imports[c.import].head;
    let all = counted(imports);
    let mut out = Book {
        sources: imports.iter().map(|i| i.head.source.as_str()).collect(),
        ..Book::default()
    };
    let held = same_money(imports, answers, &mut out.asks);
    // A payout that only takes a fee for an order says nothing about its sale.
    let paid_out: HashSet<(&str, &str)> = all
        .iter()
        .filter(|c| of(c).once == Once::Rows && !of(c).bank && c.line.kind == Kind::Sale)
        .filter(|c| !held.contains(&(&*c.line.place, &*of(c).source)))
        .filter_map(|c| Some((&*c.line.place, c.line.order.as_deref()?)))
        .collect();
    let orders = OrderDays::of(imports, &held);
    let mut sums: BTreeMap<&'a str, BTreeSet<i64>> = BTreeMap::new();
    for c in all {
        let l = c.line;
        let order = l.order.as_deref();
        let in_payout = order.is_some_and(|o| paid_out.contains(&(&*l.place, o)));
        let to = if of(&c).bank {
            &mut out.bank
        } else if held.contains(&(&*l.place, &*of(&c).source)) {
            &mut out.aside
        } else if of(&c).once == Once::Orders && in_payout {
            &mut out.beside
        } else if let (Some(sum), true) = (l.sum.as_deref(), orders.before(&l.place, l.day)) {
            sums.entry(&l.place).or_default().insert(no(l.day));
            match l.kind {
                Kind::Sale | Kind::Voucher | Kind::Refund => &mut out.beside,
                // Money taken away under a name of its own: perhaps the order file has it.
                Kind::OtherOut => {
                    let mine =
                        |a: &&Taken| (&*a.place, &*a.sum, a.amount) == (&*l.place, sum, l.amount);
                    match answers.refunds.iter().find(mine).map(|a| a.in_orders) {
                        Some(true) => &mut out.beside,
                        Some(false) => &mut out.counts,
                        None => {
                            out.asks.push(Ask::Refund {
                                place: &l.place,
                                sum,
                                line: c,
                            });
                            &mut out.counts
                        }
                    }
                }
                _ => &mut out.counts,
            }
        } else {
            &mut out.counts
        };
        to.push(c);
    }
    for (place, days) in sums {
        orders.cover(place, &days, answers, &mut out);
    }
    out
}

fn no(d: Day) -> i64 {
    days_from_civil(d.date())
}

fn day(n: i64) -> Option<Day> {
    Day::new(civil_from_days(n))
}

/// What a source says about a place.
struct Source<'a> {
    id: &'a str,
    /// It has a sale, and none of its sales has the number of an order or of a sum.
    loose: bool,
    /// It has sums of orders.
    sums: bool,
    /// It has money of its own beside the sales (a fee, a day it was paid out), so it is a payout and no
    /// list of orders.
    payout: bool,
    sells: bool,
    /// It says when something was paid out.
    paid: bool,
    first: i64,
    last: i64,
}

impl Source<'_> {
    /// Can both tell about the same money without a number that says so? A statement and an order file
    /// can stand beside each other: that is what [`Book::beside`] is for.
    fn may_repeat(&self, other: &Source) -> bool {
        let two = |a: &Source, b: &Source| a.loose || (a.sums && b.payout);
        two(self, other) || two(other, self)
    }
}

/// The sources of each place in the order in which they were first read, without bank statements.
fn sources<'a>(imports: &[Import<'a>]) -> BTreeMap<&'a str, Vec<Source<'a>>> {
    let mut out: BTreeMap<&'a str, Vec<Source<'a>>> = BTreeMap::new();
    for i in imports.iter().filter(|i| !i.head.bank) {
        for l in i.lines {
            let (id, n) = (i.head.source.as_str(), no(l.day));
            let of = out.entry(&l.place).or_default();
            let at = of.iter().position(|s| s.id == id).unwrap_or_else(|| {
                of.push(Source {
                    id,
                    loose: true,
                    sums: false,
                    payout: false,
                    sells: false,
                    paid: false,
                    first: n,
                    last: n,
                });
                of.len() - 1
            });
            let s = &mut of[at];
            if l.kind == Kind::Sale && l.amount > 0 {
                s.sells = true;
                s.loose &= l.order.is_none() && l.sum.is_none();
            }
            s.sums |= l.sum.is_some();
            s.payout |= l.paid_out.is_some() || l.kind == Kind::PlatformFee;
            s.paid |= l.paid_out.is_some();
            (s.first, s.last) = (s.first.min(n), s.last.max(n));
        }
    }
    out
}

/// The sources that are in no sum, by place: they tell about the same money as another one, or nobody
/// has said yet that they do not.
fn same_money<'a>(
    imports: &[Import<'a>],
    answers: &Answers,
    asks: &mut Vec<Ask<'a>>,
) -> HashSet<(&'a str, &'a str)> {
    let mut held = HashSet::new();
    for (place, all) in sources(imports) {
        let mut counts: Vec<&Source> = Vec::new();
        'sources: for later in all.iter().filter(|s| s.sells) {
            let mut n = 0;
            while let Some(first) = counts.get(n).copied() {
                n += 1;
                let near =
                    later.first <= first.last + SUM_DAYS && first.first <= later.last + SUM_DAYS;
                if !(near && later.may_repeat(first)) {
                    continue;
                }
                let both = |a: &&Same| {
                    let has = |id: &str| a.sources.iter().any(|s| s == id);
                    a.place == place && has(first.id) && has(later.id)
                };
                match answers.same.iter().find(both).map(|a| a.same) {
                    Some(false) => {}
                    // What says when it was paid out knows the fees too.
                    Some(true) if later.paid && !first.paid => {
                        n -= 1;
                        counts.remove(n);
                        held.insert((place, first.id));
                    }
                    Some(true) => {
                        held.insert((place, later.id));
                        continue 'sources;
                    }
                    None => {
                        held.insert((place, later.id));
                        if let (Some(from), Some(to)) = (day(later.first), day(later.last)) {
                            asks.push(Ask::SameMoney {
                                place,
                                first: first.id,
                                later: later.id,
                                from,
                                to,
                            });
                        }
                        continue 'sources;
                    }
                }
            }
            counts.push(later);
        }
    }
    held
}

/// The days of which there are orders, by place.
struct OrderDays<'a> {
    /// Each day with an order, also with one that was called off.
    days: HashMap<&'a str, BTreeSet<i64>>,
    /// The first and the last of them in each file.
    files: HashMap<&'a str, Vec<(i64, i64)>>,
}

impl<'a> OrderDays<'a> {
    fn of(imports: &[Import<'a>], held: &HashSet<(&str, &str)>) -> OrderDays<'a> {
        let mut out = OrderDays {
            days: HashMap::new(),
            files: HashMap::new(),
        };
        for i in imports.iter().filter(|i| !i.head.bank) {
            let mut ends: BTreeMap<&'a str, (i64, i64)> = BTreeMap::new();
            let orders = i.lines.iter().filter(|l| {
                l.kind == Kind::Sale
                    && l.order.is_some()
                    && !held.contains(&(&*l.place, &*i.head.source))
            });
            for l in orders {
                let n = no(l.day);
                out.days.entry(&l.place).or_default().insert(n);
                let e = ends.entry(&l.place).or_insert((n, n));
                *e = (e.0.min(n), e.1.max(n));
            }
            for (place, file) in ends {
                out.files.entry(place).or_default().push(file);
            }
        }
        out
    }

    /// Is there an order in the days that a sum of this day can hold?
    fn before(&self, place: &str, sum: Day) -> bool {
        let sum = no(sum);
        let days = self.days.get(place);
        days.is_some_and(|d| d.range(sum - SUM_DAYS..=sum).next().is_some())
    }

    /// Which days before the sums of a place no file has, in the months and as one question.
    fn cover(&self, place: &'a str, sums: &BTreeSet<i64>, answers: &Answers, out: &mut Book<'a>) {
        let files = self.files.get(place).map_or(&[][..], Vec::as_slice);
        let said = answers.no_orders.iter().filter(|a| a.place == place);
        let mut known: Vec<(i64, i64)> = said.map(|a| (no(a.from), no(a.to))).collect();
        known.extend(files);
        let covered = |n: i64| known.iter().any(|(from, to)| (*from..=*to).contains(&n));
        let mut open: BTreeSet<i64> = BTreeSet::new();
        for sum in sums {
            open.extend((sum - SUM_DAYS..=*sum).filter(|n| !covered(*n)));
        }
        let asked: Vec<(Day, Day)> = runs(open.iter().copied())
            .into_iter()
            .filter(|(from, to)| (to - from + 1) as usize > GAP_DAYS)
            .filter_map(|(from, to)| Some((day(from)?, day(to)?)))
            .collect();
        if !asked.is_empty() {
            out.asks.push(Ask::Orders { place, days: asked });
        }
        let month = |n: i64| day(n).map(Month::of);
        let last: BTreeMap<Month, i64> =
            sums.iter().filter_map(|n| Some((month(*n)?, *n))).collect();
        let mut months: BTreeMap<Month, Vec<i64>> = BTreeMap::new();
        for m in last.keys() {
            months.entry(*m).or_default();
        }
        for n in &open {
            if let Some(m) = month(*n) {
                months.entry(m).or_default().push(*n);
            }
        }
        for (month, days) in months {
            let (mut missing, mut gaps) = (Vec::new(), Vec::new());
            // After its last sum a month waits for the next one: a note, whatever its length.
            let end = last.get(&month).copied().unwrap_or(i64::MAX);
            let (inside, after): (Vec<i64>, Vec<i64>) = days.into_iter().partition(|n| *n <= end);
            for (from, to) in runs(inside).into_iter().chain(runs(after)) {
                let long = from <= end && (to - from + 1) as usize > GAP_DAYS;
                if let (Some(from), Some(to)) = (day(from), day(to)) {
                    if long { &mut missing } else { &mut gaps }.push((from, to));
                }
            }
            let mut mine = sums
                .iter()
                .filter(|n| day(**n).map(Month::of) == Some(month));
            let first = mine.next();
            // Its first sum reaches back the furthest.
            let before = first.is_some_and(|sum| {
                let mut back = open.range(sum - SUM_DAYS..*sum);
                back.any(|n| day(*n).map(Month::of).is_some_and(|m| m < month))
            });
            out.cover.push(Cover {
                place,
                month,
                has_sum: first.is_some(),
                missing,
                gaps,
                before,
            });
        }
    }
}

/// Days in a row, as their first and last. They come sorted.
fn runs(days: impl IntoIterator<Item = i64>) -> Vec<(i64, i64)> {
    let mut out: Vec<(i64, i64)> = Vec::new();
    for n in days {
        match out.last_mut() {
            Some((_, to)) if *to + 1 == n => *to = n,
            _ => out.push((n, n)),
        }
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

/// The payouts as the bank shows them: one amount for each place and day, and for each sum of orders by
/// its number. A payout is known with all its lines, also those that stand beside or are held: whether
/// they count in the profit does not change what came into the bank.
pub fn payouts(book: &Book) -> Vec<Known> {
    let sums = book.beside.iter().filter(|c| c.line.sum.is_some());
    let all = book.counts.iter().chain(sums).map(|c| (false, c));
    let all = all.chain(book.aside.iter().map(|c| (true, c)));
    // Held money last, so that a payout that two sources tell about is there once.
    type Payout<'p> = (bool, &'p str, Day, Option<&'p str>, &'p str);
    let mut days: BTreeMap<Payout, Vec<&Line>> = BTreeMap::new();
    for (held, c) in all {
        let l = c.line;
        if let Some(day) = l.paid_out {
            let source = if held { book.sources[c.import] } else { "" };
            let of = days.entry((held, &l.place, day, l.sum.as_deref(), source));
            of.or_default().push(l);
        }
    }
    let mut out: Vec<Known> = Vec::new();
    let mut there: HashSet<(&str, Day, i64)> = HashSet::new();
    for ((held, place, day, number, source), lines) in days {
        let sum = comes_to(lines);
        if sum == 0 || (held && there.contains(&(place, day, sum))) {
            continue;
        }
        there.insert((place, day, sum));
        let more = [number.unwrap_or(""), source].into_iter();
        let more: String = more
            .filter(|x| !x.is_empty())
            .map(|x| format!("-{x}"))
            .collect();
        out.push(Known {
            id: format!("payout-{place}-{day}{more}"),
            way: if sum > 0 { Way::In } else { Way::Out },
            amount: sum.unsigned_abs(),
            day,
        });
    }
    out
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
