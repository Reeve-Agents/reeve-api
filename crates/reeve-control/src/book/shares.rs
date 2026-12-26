//! T-DP-756, T-DP-758: whose money it is. A payout says what came for an order; the order file says
//! what was in it. Here the money of an order is shared out to its things, by what each of them was
//! sold for, in whole rupiah and with nothing lost.

use super::count::Counted;
use super::line::{Kind, Line};
use super::once::Book;
use std::collections::{HashMap, HashSet};

/// A thing by the name a place gives it. Two names for one thing are joined by the owner alone
/// ([`super::costs`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Called<'a> {
    pub place: &'a str,
    pub name: &'a str,
}

/// A part of a line that counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Share<'a> {
    pub of: Counted<'a>,
    /// `None`: the files do not say for what it was.
    pub thing: Option<Called<'a>>,
    pub amount: u64,
}

fn called(l: &Line) -> Option<Called<'_>> {
    Some(Called {
        place: &l.place,
        name: l.thing.as_deref()?,
    })
}

/// The amount in parts like the weights, rounded down. What is left goes to the largest, the first of
/// equals. Without any weight all of it goes to the first.
pub fn split(amount: u64, weights: &[u64]) -> Vec<u64> {
    let all: u128 = weights.iter().map(|w| u128::from(*w)).sum();
    let part = |w: &u64| match all {
        0 => 0,
        // Not more than the amount, so it fits.
        all => (u128::from(amount) * u128::from(*w) / all) as u64,
    };
    let mut parts: Vec<u64> = weights.iter().map(part).collect();
    let rest = amount - parts.iter().sum::<u64>();
    let largest = (0..weights.len()).max_by_key(|n| (weights[*n], std::cmp::Reverse(*n)));
    if let Some(n) = largest {
        parts[n] += rest;
    }
    parts
}

/// The sales by thing, one for each row that was sold: what there were pieces of. Of an order that two
/// files tell about, the one whose money counts is asked first.
pub fn sales<'a>(book: &Book<'a>) -> Vec<Counted<'a>> {
    let sale =
        |c: &&Counted| c.line.kind == Kind::Sale && c.line.amount > 0 && c.line.thing.is_some();
    let order = |l: &'a Line| Some((l.place.as_str(), l.order.as_deref()?));
    let mut out: Vec<Counted> = book.counts.iter().filter(sale).copied().collect();
    let told: HashSet<_> = out.iter().filter_map(|c| order(c.line)).collect();
    let beside = book.beside.iter().filter(sale);
    let more: Vec<Counted> = beside
        .filter(|c| order(c.line).is_none_or(|o| !told.contains(&o)))
        .copied()
        .collect();
    out.extend(more);
    out
}

/// Every line that counts, shared out. The shares of a line come to the line.
pub fn shares<'a>(book: &Book<'a>) -> Vec<Share<'a>> {
    let mut inside: HashMap<(&str, &str), Vec<(Called, u64)>> = HashMap::new();
    for c in sales(book) {
        if let (Some(thing), Some(order)) = (called(c.line), c.line.order.as_deref()) {
            let of = inside.entry((&c.line.place, order)).or_default();
            match of.iter_mut().find(|(t, _)| *t == thing) {
                Some((_, sum)) => *sum += c.line.amount,
                None => of.push((thing, c.line.amount)),
            }
        }
    }
    let mut out = Vec::new();
    for of in book.counts.iter().copied() {
        let order = of.line.order.as_deref();
        let things = order.and_then(|o| inside.get(&(of.line.place.as_str(), o)));
        match (called(of.line), things) {
            (None, Some(things)) => {
                let weights: Vec<u64> = things.iter().map(|(_, sum)| *sum).collect();
                let parts = split(of.line.amount, &weights);
                out.extend(things.iter().zip(parts).map(|((thing, _), amount)| Share {
                    of,
                    thing: Some(*thing),
                    amount,
                }));
            }
            (thing, _) => out.push(Share {
                of,
                thing,
                amount: of.line.amount,
            }),
        }
    }
    out
}
