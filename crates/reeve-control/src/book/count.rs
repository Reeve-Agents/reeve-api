//! Which lines count. A month is often read twice: the same file again, or a file of a longer period
//! that holds the month too. Nothing is thrown away at the import; it is decided here, each time the
//! book is read, from the imports that are there and from nothing else.
//!
//! - [`Once::Rows`]: a row that several imports hold counts as often as in the import that holds it
//!   most often. Two equal transfers on one day are two rows in each file that has that day, so they
//!   stay two; the second file adds none.
//! - [`Once::Orders`]: an order counts as the newest file of its source shows it, with all its lines.
//!   What an older file said about it does not count.
//!
//! Known limit: two different transfers of the same amount on the same day, one in the first file and
//! one in the second, look like one row. The reader of a bank statement therefore puts what tells its
//! rows apart (a reference, or the balance after it) into `order`.

use super::line::{Day, Head, Kind, Line, Once};
use std::collections::HashMap;

/// One import as it was read.
#[derive(Debug, Clone, Copy)]
pub struct Import<'a> {
    pub head: &'a Head,
    pub lines: &'a [Line],
}

/// A line that counts: which import, which line of it (from 1), and the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counted<'a> {
    pub import: usize,
    pub row: u32,
    pub line: &'a Line,
}

/// What makes two rows the same one. The day it was paid out is not in it: it is filled in later.
type Row<'a> = (
    &'a str,
    &'a str,
    Option<&'a str>,
    Option<&'a str>,
    Kind,
    Option<&'a str>,
    Option<&'a str>,
    Option<u32>,
    Day,
    u64,
);

/// The lines of one import that are one and the same row.
struct Held<'a> {
    import: usize,
    lines: Vec<(u32, &'a Line)>,
}

/// The lines that count, in the order of the imports and of their lines. The imports are given in the
/// order they were read in.
pub fn counted<'a>(imports: &[Import<'a>]) -> Vec<Counted<'a>> {
    // Which import is right about an order: the newest file, and of two of one day the later read.
    let mut right: HashMap<(&str, &str, &str), (Day, usize)> = HashMap::new();
    let mut rows: HashMap<Row, Vec<Held>> = HashMap::new();
    for (n, i) in imports.iter().enumerate() {
        let source = i.head.source.as_str();
        for (at, l) in i.lines.iter().enumerate() {
            let row = at as u32 + 1;
            match (i.head.once, l.order.as_deref()) {
                (Once::Orders, Some(order)) => {
                    let of = right
                        .entry((source, &l.place, order))
                        .or_insert((i.head.as_of, n));
                    *of = (*of).max((i.head.as_of, n));
                }
                _ => {
                    let thing = l.thing.as_deref();
                    let key = (
                        source,
                        &*l.place,
                        l.order.as_deref(),
                        l.sum.as_deref(),
                        l.kind,
                        thing,
                        l.name.as_deref(),
                        l.pieces,
                        l.day,
                        l.amount,
                    );
                    let held = rows.entry(key).or_default();
                    match held.last_mut() {
                        Some(last) if last.import == n => last.lines.push((row, l)),
                        _ => held.push(Held {
                            import: n,
                            lines: vec![(row, l)],
                        }),
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    for (n, i) in imports
        .iter()
        .enumerate()
        .filter(|(_, i)| i.head.once == Once::Orders)
    {
        for (at, l) in i.lines.iter().enumerate() {
            let order = l.order.as_deref();
            let says = order.and_then(|o| right.get(&(i.head.source.as_str(), &*l.place, o)));
            if says.is_some_and(|(_, import)| *import == n) {
                out.push(Counted {
                    import: n,
                    row: at as u32 + 1,
                    line: l,
                });
            }
        }
    }
    for held in rows.into_values() {
        // The import that has the row most often; of equals the one that knows more about the day it
        // was paid out, and then the one that was read first.
        let known = |h: &Held| h.lines.iter().filter(|(_, l)| l.paid_out.is_some()).count();
        let best = held
            .into_iter()
            .max_by_key(|h| (h.lines.len(), known(h), std::cmp::Reverse(h.import)));
        if let Some(best) = best {
            out.extend(best.lines.into_iter().map(|(row, line)| Counted {
                import: best.import,
                row,
                line,
            }));
        }
    }
    out.sort_unstable_by_key(|c| (c.import, c.row));
    out
}
