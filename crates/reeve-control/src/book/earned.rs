//! T-DP-758 (BP-5.8.2): what is left of the sales of a month, how sure that is, and where it comes
//! from.
//!
//! ```text
//! left = sales - refunds - fees - shipping - vouchers - tax withheld - ads - cost, and what the file
//!        calls something else or what the payout does not explain
//! ```
//!
//! **What makes it safe:** there is no figure without its entries. A part is the sum of its
//! [`Entry`]s, and each one is a line of a file (or the share of a thing in it) or a named rule with
//! what the owner said. What is not known makes the figure `None`; there is no way to write it as Rp0.
//!
//! A sum of orders ([`super::once`]) names no order: its fees are of the month of the sum, over what was
//! sold there in that month. What is not known of its orders is in [`Missing`] and [`Open`].
//!
//! An order belongs to the month in which it was sold, with everything that comes for it later. A
//! refund in December for a sale in November changes November, and says so ([`Earned::late`]).

use super::ads::{periods, AdBook, Ads, Month};
use super::costs::{id_of, Says, Things};
use super::count::Counted;
use super::line::{Day, Kind, Origin, Way};
use super::once::{Ask, Book};
use super::shares::{sales, shares, split, Called};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The parts of a figure, in the order in which they are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    Sales,
    Refunds,
    Fees,
    Shipping,
    Vouchers,
    Tax,
    /// What the file gives a name that is none of these.
    Other,
    /// What the payout has more or less than its lines.
    Difference,
    Ads,
    Cost,
}

fn part_of(kind: Kind) -> Option<Part> {
    Some(match kind {
        Kind::Sale => Part::Sales,
        Kind::Refund => Part::Refunds,
        Kind::PlatformFee => Part::Fees,
        Kind::Shipping => Part::Shipping,
        Kind::Voucher => Part::Vouchers,
        Kind::TaxWithheld => Part::Tax,
        Kind::OtherIn | Kind::OtherOut => Part::Other,
        Kind::Difference | Kind::DifferenceMore => Part::Difference,
        Kind::Ad => Part::Ads,
        Kind::Cost => Part::Cost,
        // Paid before the work was done: not earned yet.
        Kind::Deposit => return None,
    })
}

/// Where an amount comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source<'a> {
    /// A line of a file. The amount of the entry can be a share of it.
    Line(Counted<'a>),
    /// The rule "cost": so many pieces of this sale, at what the owner said one costs since that day.
    Cost {
        sale: Counted<'a>,
        pieces: u32,
        each: u64,
        since: Day,
    },
    /// The rule "spread": the ads the owner said for this place and month, by sales.
    Ads {
        place: &'a str,
        month: Month,
        whole: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry<'a> {
    pub part: Part,
    /// Adds to what is left, or takes from it.
    pub way: Way,
    pub amount: u64,
    pub source: Source<'a>,
}

impl Entry<'_> {
    fn signed(&self) -> i64 {
        match self.way {
            Way::In => self.amount as i64,
            Way::Out => -(self.amount as i64),
        }
    }
}

/// How sure a figure is. The worst one of its parts wins, so the order here is the rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mark {
    Sure,
    /// It can still change ([`Open`]).
    Provisional,
    Unknown,
}

/// Why a figure is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Missing {
    /// Nobody said what it cost on the day of the sale.
    Cost,
    /// The file does not say how many pieces were sold.
    Pieces,
    /// The files do not say what was sold.
    Name,
    /// The payout does not come to what its lines say.
    Payout,
    /// Days of this month are in no order file, and a sum of orders was paid out for them.
    Orders,
    /// All that is known of the month is money that may be the same as other money.
    SameMoney,
}

/// Why a figure can still change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Open {
    /// Something of it is not paid out yet, or no file says that it was.
    NotPaid,
    /// Only the sum of its orders is known: no thing, and no cost.
    NoDetails,
    /// Some days have no order in any file.
    Gap,
    /// Its fees may belong to orders of the month before.
    Before,
    /// Money that a sum took away: perhaps a refund that the order file has already.
    Adjustment,
    /// Another source may tell about the same money, and is held.
    SameMoney,
}

/// One thing in one month, or what belongs to no thing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Earned<'a> {
    /// `None`: the files do not say for what thing it was.
    pub thing: Option<String>,
    /// Its names in the files, by place.
    pub names: BTreeSet<Called<'a>>,
    /// `None`: a row does not say how many.
    pub pieces: Option<u64>,
    pub entries: Vec<Entry<'a>>,
    pub missing: BTreeSet<Missing>,
    pub open: BTreeSet<Open>,
    /// The ads of a place where it was sold are not known for the whole month.
    pub before_ads: bool,
    /// Refunds that came after the sale had been paid out: they changed this month afterwards.
    pub late: Vec<(Day, u64)>,
}

/// A figure that may carry a proposal to keep, raise or stop: it is known, and after ads. Only
/// [`Earned::settled`] makes one.
///
/// ```compile_fail
/// let made_up = reeve_control::book::earned::Settled { left: 5_000, mark: todo!() };
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settled {
    left: i64,
    mark: Mark,
}

impl Settled {
    pub fn left(&self) -> i64 {
        self.left
    }

    pub fn mark(&self) -> Mark {
        self.mark
    }
}

/// What is left of several things together, or of one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sum {
    /// The parts that have an entry, signed: what goes out is below zero.
    pub parts: BTreeMap<Part, i64>,
    /// `None`: unknown. It is not Rp0.
    pub left: Option<i64>,
    pub mark: Mark,
    pub before_ads: bool,
}

/// The sum of these figures, with the worst mark of them.
pub fn sum<'a, 'b: 'a>(of: impl IntoIterator<Item = &'a Earned<'b>>) -> Sum {
    let mut out = Sum {
        parts: BTreeMap::new(),
        left: None,
        mark: Mark::Sure,
        before_ads: false,
    };
    for e in of {
        for entry in &e.entries {
            *out.parts.entry(entry.part).or_default() += entry.signed();
        }
        out.mark = out.mark.max(e.mark());
        out.before_ads |= e.before_ads;
    }
    out.left = (out.mark != Mark::Unknown).then(|| out.parts.values().sum());
    out
}

/// `n` for each of `of`, in whole rupiah, half up.
pub fn each(n: i64, of: u64) -> Option<i64> {
    let (n, of) = (i128::from(n), i128::from(of));
    (of > 0).then(|| (2 * n + of).div_euclid(2 * of) as i64)
}

impl<'a> Earned<'a> {
    fn new(thing: Option<String>) -> Earned<'a> {
        Earned {
            thing,
            names: BTreeSet::new(),
            pieces: Some(0),
            entries: Vec::new(),
            missing: BTreeSet::new(),
            open: BTreeSet::new(),
            before_ads: false,
            late: Vec::new(),
        }
    }

    pub fn mark(&self) -> Mark {
        match (self.missing.is_empty(), self.open.is_empty()) {
            (false, _) => Mark::Unknown,
            (_, false) => Mark::Provisional,
            _ => Mark::Sure,
        }
    }

    pub fn sum(&self) -> Sum {
        sum([self])
    }

    /// What is left of one piece. The division comes last. `None`: unknown.
    pub fn left_of_one(&self) -> Option<i64> {
        each(self.sum().left?, self.pieces?)
    }

    pub fn settled(&self) -> Option<Settled> {
        let left = self.sum().left.filter(|_| !self.before_ads)?;
        Some(Settled {
            left,
            mark: self.mark(),
        })
    }

    fn sold(&self) -> u64 {
        let sales = self.entries.iter().filter(|e| e.part == Part::Sales);
        sales.map(|e| e.amount).sum()
    }
}

/// The row of a sheet that a line was read from: the import, "Sales" and "7" of `Sales!B7`.
fn row_of<'a>(c: &Counted<'a>) -> Option<(usize, &'a str, &'a str)> {
    let Origin::Cell(at) = &c.line.origin else {
        return None;
    };
    let (sheet, cell) = at.rsplit_once('!').unwrap_or(("", at));
    let row = cell.trim_start_matches(|c: char| !c.is_ascii_digit());
    Some((c.import, sheet, row))
}

type Months<'a> = BTreeMap<Month, HashMap<Option<String>, Earned<'a>>>;

/// Every month with money in it, and in it every thing, what sold most first. What belongs to no
/// thing comes last.
pub fn earned<'a>(
    book: &Book<'a>,
    things: &Things,
    ads: &AdBook,
) -> BTreeMap<Month, Vec<Earned<'a>>> {
    // The month and the last known payout of each order, by its sale.
    let mut of_order: HashMap<(&str, &str), (Day, Option<Day>)> = HashMap::new();
    for l in book.counts.iter().chain(&book.beside).map(|c| c.line) {
        if let (Kind::Sale, Some(order), true) = (l.kind, l.order.as_deref(), l.amount > 0) {
            let of = of_order
                .entry((&l.place, order))
                .or_insert((l.day, l.paid_out));
            // Of an order in two files the payout comes first, and its day is the one that counts.
            of.1 = of.1.max(l.paid_out);
        }
    }
    let order_of = |c: &Counted<'a>| {
        let order = c.line.order.as_deref()?;
        of_order.get(&(c.line.place.as_str(), order))
    };
    let month_of = |c: &Counted<'a>| Month::of(order_of(c).map_or(c.line.day, |(day, _)| *day));
    let mut ids: HashMap<Called<'a>, String> = HashMap::new();
    let mut id = |t: Called<'a>| {
        let known = || things.named(t).map_or_else(|| id_of(t), |k| k.id.clone());
        ids.entry(t).or_insert_with(known).clone()
    };
    let mut months: Months<'a> = BTreeMap::new();

    // 1. The money, shared out to the things.
    let mut ad_lines: Vec<Counted<'a>> = Vec::new();
    let mut fee_lines: Vec<(Part, Counted<'a>)> = Vec::new();
    for s in shares(book) {
        let l = s.of.line;
        let Some(part) = part_of(l.kind).filter(|_| l.amount > 0) else {
            continue;
        };
        if part == Part::Ads {
            // Once for a line, however many shares it has.
            if ad_lines.last() != Some(&s.of) {
                ad_lines.push(s.of);
            }
            continue;
        }
        // A fee of the place that is of no order: of everything that was sold there in the month.
        let whole = matches!(part, Part::Fees | Part::Shipping | Part::Tax);
        if whole && l.order.is_none() && s.thing.is_none() {
            fee_lines.push((part, s.of));
            continue;
        }
        let thing = s.thing.map(&mut id);
        let e = entry(&mut months, month_of(&s.of), thing);
        e.names.extend(s.thing);
        e.entries.push(Entry {
            part,
            way: l.kind.way(),
            amount: s.amount,
            source: Source::Line(s.of),
        });
        match part {
            // A sum of orders with no order file: known, but not what was in it.
            Part::Sales if l.sum.is_some() => {
                e.open.insert(Open::NoDetails);
            }
            Part::Sales if s.thing.is_none() => {
                e.missing.insert(Missing::Name);
            }
            Part::Difference => {
                e.missing.insert(Missing::Payout);
            }
            Part::Refunds => {
                let paid = order_of(&s.of).and_then(|(_, paid)| *paid);
                if paid.is_some_and(|paid| l.day > paid) {
                    e.late.push((l.day, s.amount));
                }
            }
            _ => {}
        }
        // A cost in a sheet of the owner is no money of a payout.
        if l.paid_out.is_none() && part != Part::Cost {
            e.open.insert(Open::NotPaid);
        }
    }

    for (part, line) in fee_lines {
        let (l, month) = (line.line, Month::of(line.line.day));
        spread(
            &mut months,
            &l.place,
            month,
            part,
            l.amount,
            Source::Line(line),
        );
    }

    // 2. What was sold cost something: what the file says in the same row, or what the owner said.
    // An order file whose money a payout has still says what the thing cost: no payout knows that.
    let beside = book.beside.iter().filter(|c| c.line.kind == Kind::Cost);
    for c in beside.filter(|c| c.line.amount > 0) {
        let place = &c.line.place;
        let thing = c.line.thing.as_deref().map(|name| Called { place, name });
        let e = entry(&mut months, month_of(c), thing.map(&mut id));
        e.names.extend(thing);
        e.entries.push(Entry {
            part: Part::Cost,
            way: Way::Out,
            amount: c.line.amount,
            source: Source::Line(*c),
        });
    }
    let in_file: HashSet<_> = {
        let costs = book.counts.iter().chain(&book.beside);
        let costs = costs.filter(|c| c.line.kind == Kind::Cost);
        costs.filter_map(row_of).collect()
    };
    for sale in sales(book) {
        let Some(name) = sale.line.thing.as_deref() else {
            continue;
        };
        let called = Called {
            place: &sale.line.place,
            name,
        };
        let e = entry(&mut months, month_of(&sale), Some(id(called)));
        let pieces = sale.line.pieces;
        e.pieces = e.pieces.zip(pieces).map(|(all, n)| all + u64::from(n));
        if row_of(&sale).is_some_and(|r| in_file.contains(&r)) {
            continue;
        }
        let kept = things.named(called);
        let cost = kept.and_then(|t| t.costs.iter().rfind(|c| c.from <= sale.line.day));
        match (cost.map(|c| (c.says, c.from)), pieces) {
            (None, _) => {
                e.missing.insert(Missing::Cost);
            }
            (Some((Says::NoCostOfItsOwn, _)), _) => {}
            (Some((Says::Rupiah(0), _)), None) => {}
            (Some((Says::Rupiah(_), _)), None) => {
                e.missing.insert(Missing::Pieces);
            }
            (Some((Says::Rupiah(each), since)), Some(pieces)) => e.entries.push(Entry {
                part: Part::Cost,
                way: Way::Out,
                amount: each.saturating_mul(u64::from(pieces)),
                source: Source::Cost {
                    sale,
                    pieces,
                    each,
                    since,
                },
            }),
        }
    }

    // 3. Ads over what was sold in the place and month, by sales.
    let known: HashMap<(&str, Month), Ads> = periods(book)
        .iter()
        .map(|p| ((p.place, p.month), ads.ads(p)))
        .collect();
    let mut told: Vec<(&'a str, Month, u64)> = Vec::new();
    for ((place, month), a) in &known {
        if let Ads::Known(spent) = a {
            told.push((place_in(book, place), *month, spent.amount()));
        }
    }
    told.sort_unstable_by_key(|(place, month, _)| (*month, *place));
    for (place, month, whole) in told.into_iter().filter(|(.., whole)| *whole > 0) {
        let source = Source::Ads {
            place,
            month,
            whole,
        };
        spread(&mut months, place, month, Part::Ads, whole, source);
    }
    for line in ad_lines {
        let (place, month) = (line.line.place.as_str(), Month::of(line.line.day));
        // The amount of the owner holds what the payout took.
        if !matches!(known.get(&(place, month)), Some(Ads::Known(_))) {
            let source = Source::Line(line);
            spread(
                &mut months,
                place,
                month,
                Part::Ads,
                line.line.amount,
                source,
            );
        }
    }
    unsure(book, &mut months);
    let mut out = BTreeMap::new();
    for (month, of) in months {
        let mut all: Vec<Earned> = of.into_values().collect();
        for e in &mut all {
            let mut places = e.entries.iter().filter_map(|x| match x.source {
                Source::Line(c) | Source::Cost { sale: c, .. } => Some(c.line.place.as_str()),
                Source::Ads { .. } => None,
            });
            e.before_ads = places.any(|p| !matches!(known.get(&(p, month)), Some(Ads::Known(_))));
            e.late.sort_unstable();
        }
        all.sort_by_cached_key(|e| {
            (
                e.thing.is_none(),
                std::cmp::Reverse(e.sold()),
                e.thing.clone(),
            )
        });
        out.insert(month, all);
    }
    out
}

fn entry<'m, 'a>(
    months: &'m mut Months<'a>,
    month: Month,
    thing: Option<String>,
) -> &'m mut Earned<'a> {
    let of = months.entry(month).or_default();
    of.entry(thing.clone())
        .or_insert_with(|| Earned::new(thing))
}

/// The same place, with the life of the book.
fn place_in<'a>(book: &Book<'a>, place: &str) -> &'a str {
    let mut all = book.counts.iter().map(|c| c.line.place.as_str());
    all.find(|p| *p == place).unwrap_or("")
}

/// What the book itself is not sure of: days without orders, adjustments, money that may be the same.
fn unsure<'a>(book: &Book<'a>, months: &mut Months<'a>) {
    let here = |e: &Earned, place: &str| {
        e.entries.iter().any(|x| match x.source {
            Source::Line(c) | Source::Cost { sale: c, .. } => c.line.place == place,
            Source::Ads { place: p, .. } => p == place,
        })
    };
    for c in &book.cover {
        let Some(of) = months.get_mut(&c.month) else {
            continue;
        };
        let mine: Vec<&mut Earned> = of.values_mut().filter(|e| here(e, c.place)).collect();
        let sold = mine.iter().any(|e| e.sold() > 0);
        for e in mine {
            // Fees with no sale beside them are no loss: their orders are in another month.
            if (c.has_sum || !c.missing.is_empty()) && (!sold || c.has_sum && !c.missing.is_empty())
            {
                e.missing.insert(Missing::Orders);
            }
            if !(c.missing.is_empty() && c.gaps.is_empty()) {
                e.open.insert(Open::Gap);
            }
            if c.before && c.has_sum {
                e.open.insert(Open::Before);
            }
        }
    }
    for ask in &book.asks {
        match ask {
            Ask::Orders { .. } => {}
            Ask::Refund { line, .. } => {
                let of = months.entry(Month::of(line.line.day)).or_default();
                let mine = of
                    .values_mut()
                    .filter(|e| e.entries.iter().any(|x| x.source == Source::Line(*line)));
                mine.for_each(|e| {
                    e.open.insert(Open::Adjustment);
                });
            }
            Ask::SameMoney { place, later, .. } => {
                let held = book
                    .aside
                    .iter()
                    .filter(|c| c.line.place == *place && book.sources[c.import] == *later);
                let days: BTreeSet<Month> = held.map(|c| Month::of(c.line.day)).collect();
                for month in days {
                    let of = months.entry(month).or_default();
                    let mut mine: Vec<&mut Earned> =
                        of.values_mut().filter(|e| here(e, place)).collect();
                    mine.iter_mut().for_each(|e| {
                        e.open.insert(Open::SameMoney);
                    });
                    if mine.is_empty() {
                        entry(months, month, None)
                            .missing
                            .insert(Missing::SameMoney);
                    }
                }
            }
        }
    }
}

/// Shares an amount out to what was sold in this place and month. Without a sale it belongs
/// to no thing.
fn spread<'a>(
    months: &mut Months<'a>,
    place: &str,
    month: Month,
    part: Part,
    amount: u64,
    source: Source<'a>,
) {
    let of = months.entry(month).or_default();
    let mut sold: Vec<(Option<String>, u64)> = of
        .values()
        .map(|e| {
            let here = e.entries.iter().filter(|x| {
                let line = matches!(x.source, Source::Line(c) if c.line.place == place);
                x.part == Part::Sales && line
            });
            (e.thing.clone(), here.map(|x| x.amount).sum())
        })
        .filter(|(_, n)| *n > 0)
        .collect();
    sold.sort_unstable();
    if sold.is_empty() {
        sold.push((None, 1));
    }
    let weights: Vec<u64> = sold.iter().map(|(_, n)| *n).collect();
    for ((thing, _), amount) in sold.into_iter().zip(split(amount, &weights)) {
        if amount == 0 {
            continue;
        }
        let e = entry(months, month, thing);
        let paid = |c: &Counted| c.line.paid_out.is_some();
        if part != Part::Ads && !matches!(&source, Source::Line(c) if paid(c)) {
            e.open.insert(Open::NotPaid);
        }
        e.entries.push(Entry {
            part,
            way: Way::Out,
            amount,
            source,
        });
    }
}
