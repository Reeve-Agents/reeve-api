//! T-CN-974: BP-5.2.1.1, F-CN-07. A bill read as people write it: "tepung 4 sak 350rb = 1,4jt",
//! "gula 10kg @17.500", "Toko Makmur nota M-0413 tgl 23 des", "total 1.671.000", "jatuh tempo 30 des",
//! in Indonesian or English, one thing to a line or in one sentence with commas.
//!
//! Never a guess about money. One amount on a line can be the price or the total of the line: it is
//! asked, unless the written total of the bill settles it (exactly one reading adds up), and then
//! the reading that was used is said. What cannot be read stays as a line of text, never a refusal
//! of the whole paste. The first line without a number is the supplier. This module only cuts the
//! text into the words of `BillWords`; `read_bill` reads the words.

use crate::amount_words::{read_amount, Amount};
use crate::schedule::Date;
use crate::supplier_bill::{
    line_total, read_date, read_quantity, BillWords, Lean, LineWords, Qty, MAX_LINES, MAX_QTY_MILLI,
};

/// What could not be read: the line number (of the lines with words) and the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    pub line: usize,
    pub text: String,
}

/// An item as it stood in the text, to show beside what Reeve read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub line: usize,
    pub source: String,
}

/// One amount on a line that can be the price of one or the total of the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreeAsk {
    /// The item, counted from 0 in `words.lines`.
    pub row: usize,
    pub amount: i64,
    pub qty_milli: i64,
    /// What the line comes to if the amount is the price of one.
    pub as_price: i64,
}

/// A line that the written total of the bill settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settled {
    pub row: usize,
    pub as_total: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FreeReading {
    pub words: BillWords,
    /// One for each item in `words.lines`, in the same order.
    pub rows: Vec<Row>,
    pub unread: Vec<Unread>,
    pub asks: Vec<FreeAsk>,
    pub settled: Vec<Settled>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Number,
    Date,
    Due,
    Total,
    Supplier,
    Note,
}

const KEYWORDS: [(&str, Kind); 31] = [
    ("jatuh tempo", Kind::Due),
    ("due date", Kind::Due),
    ("bayar tanggal", Kind::Due),
    ("bayar tgl", Kind::Due),
    ("dibayar tgl", Kind::Due),
    ("pay by", Kind::Due),
    ("pay on", Kind::Due),
    ("grand total", Kind::Total),
    ("tempo", Kind::Due),
    ("due", Kind::Due),
    ("bayar", Kind::Due),
    ("total", Kind::Total),
    ("jumlah", Kind::Total),
    ("jml", Kind::Total),
    ("nota", Kind::Number),
    ("nomor", Kind::Number),
    ("invoice", Kind::Number),
    ("faktur", Kind::Number),
    ("no.", Kind::Number),
    ("no", Kind::Number),
    ("tanggal", Kind::Date),
    ("tgl", Kind::Date),
    ("date", Kind::Date),
    ("dari", Kind::Supplier),
    ("from", Kind::Supplier),
    ("pemasok", Kind::Supplier),
    ("supplier", Kind::Supplier),
    ("catatan", Kind::Note),
    ("note", Kind::Note),
    ("ket", Kind::Note),
    ("keterangan", Kind::Note),
];

const MONEY_SUFFIX: [&str; 8] = ["rb", "ribu", "k", "jt", "juta", "m", "mio", "million"];

fn lower(t: &str) -> String {
    t.trim_matches(|c: char| c == ':' || c == ',' || c == ';')
        .to_lowercase()
}

/// Tokens, with `@` and `=` standing alone.
fn tokens(clause: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in clause.split_whitespace() {
        let mut t = raw;
        while let Some(c) = t.chars().next().filter(|c| matches!(c, '@' | '=' | '×')) {
            out.push(c.to_string());
            t = &t[c.len_utf8()..];
        }
        if !t.is_empty() {
            out.push(t.to_string());
        }
    }
    out
}

fn keyword_at(toks: &[String], i: usize) -> Option<(Kind, usize)> {
    for (phrase, kind) in KEYWORDS {
        let words: Vec<&str> = phrase.split(' ').collect();
        if i + words.len() > toks.len() {
            continue;
        }
        if words
            .iter()
            .enumerate()
            .all(|(k, w)| lower(&toks[i + k]) == *w)
        {
            // "no" and "nota" are only a number when a number follows; "tgl" only before a date.
            let next = toks.get(i + words.len());
            let needs_digit = matches!(kind, Kind::Number | Kind::Date | Kind::Due);
            if needs_digit
                && words.len() == 1
                && next.is_none_or(|n| !n.chars().any(|c| c.is_ascii_digit()))
            {
                // "bayar" and "due" may also be followed by a word such as "lunas" or "today".
                let word_ok = kind == Kind::Due
                    && next.is_some_and(|n| {
                        matches!(
                            lower(n).as_str(),
                            "lunas" | "today" | "paid" | "cash" | "hari" | "sudah"
                        )
                    });
                if !word_ok {
                    continue;
                }
            }
            if matches!(kind, Kind::Number) && next.is_none() {
                continue;
            }
            return Some((kind, words.len()));
        }
    }
    None
}

fn has_digit(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_digit())
}

/// "1.4m" and "14m" are millions, as "1,4jt" is. Only here: the shared reader keeps its own words.
fn money_word(t: &str) -> String {
    let t = t
        .trim_matches(|c: char| c == ',' || c == ';')
        .to_lowercase();
    for (long, short) in [("million", "jt"), ("mio", "jt"), ("m", "jt")] {
        if let Some(n) = t.strip_suffix(long) {
            if !n.is_empty()
                && n.chars()
                    .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
            {
                return format!("{n}{short}");
            }
        }
    }
    t
}

/// A token that is a number of rupiah on its own: "350rb", "17.500", "1,4jt".
fn amount_of(t: &str) -> Option<String> {
    let w = money_word(
        t.trim_start_matches("rp")
            .trim_start_matches("Rp")
            .trim_start_matches('.'),
    );
    let w = if w.is_empty() { return None } else { w };
    (has_digit(&w) && !matches!(read_amount(&w), Amount::Unreadable)).then_some(w)
}

/// A number with a unit stuck to it: "10kg" gives ("10", "kg"). "350rb" is an amount, so none.
fn split_unit(t: &str) -> Option<(String, String)> {
    let at = t.find(|c: char| c.is_alphabetic())?;
    let (n, u) = t.split_at(at);
    let ok = !n.is_empty()
        && n.chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
        && u.chars().all(|c| c.is_alphabetic());
    (ok && !MONEY_SUFFIX.contains(&u.to_lowercase().as_str()))
        .then(|| (n.to_string(), u.to_string()))
}

fn is_word(t: &str) -> bool {
    t.chars().all(|c| c.is_alphabetic() || c == '.')
        && !MONEY_SUFFIX.contains(&t.to_lowercase().as_str())
}

#[derive(Debug, Default)]
struct Item {
    what: String,
    quantity: String,
    price: Option<String>,
    total: Option<String>,
    /// One amount that is the price or the total.
    bare: Option<String>,
}

/// An item from the words of one clause, or `None` when they are not an item.
fn read_item(toks: &[String]) -> Option<Item> {
    let at = toks.iter().position(|t| {
        t.starts_with(|c: char| c.is_ascii_digit()) || matches!(t.as_str(), "@" | "=" | "×")
    })?;
    if at == 0 {
        return None;
    }
    let what = toks[..at].join(" ");
    let rest = &toks[at..];
    let numeric = |t: &String| t.starts_with(|c: char| c.is_ascii_digit());
    let mut item = Item {
        what,
        ..Item::default()
    };
    let mut i = 0;
    // The quantity: a number with a unit stuck to it, a number and a word, or the first of two.
    if let Some((n, u)) = rest.first().and_then(|t| split_unit(t)) {
        item.quantity = format!("{n} {u}");
        i = 1;
    } else if rest.first().is_some_and(numeric) {
        let next_unit = rest
            .get(1)
            .is_some_and(|u| is_word(u) && keyword_at(rest, 1).is_none());
        let numbers = rest.iter().filter(|t| numeric(t)).count();
        if next_unit {
            item.quantity = format!("{} {}", rest[0], rest[1]);
            i = 2;
        } else if numbers >= 2
            && amount_of(&rest[0]).is_some_and(|a| !MONEY_SUFFIX.iter().any(|s| a.ends_with(s)))
        {
            item.quantity = rest[0].clone();
            i = 1;
        }
    }
    // The amounts: after "@" or "x" a price, after "=" a total, otherwise a bare amount.
    let mut marker: Option<&str> = None;
    let mut bare: Vec<String> = Vec::new();
    while i < rest.len() {
        let t = &rest[i];
        let low = t.to_lowercase();
        if t == "@" || t == "×" || low == "x" || low == "per" {
            marker = Some("price");
        } else if t == "=" {
            marker = Some("total");
        } else if low == "rp" || low == "rp." {
            // "Rp 48.000": the amount is the next token.
        } else if let Some(a) = amount_of(t) {
            match marker.take() {
                Some("price") if item.price.is_none() => item.price = Some(a),
                Some("total") if item.total.is_none() => item.total = Some(a),
                None => bare.push(a),
                _ => return None,
            }
        } else {
            return None;
        }
        i += 1;
    }
    match (bare.len(), item.price.is_some(), item.total.is_some()) {
        (0, _, _) => {}
        (1, false, false) => item.bare = Some(bare.remove(0)),
        (1, true, false) => item.total = Some(bare.remove(0)),
        (1, false, true) => item.price = Some(bare.remove(0)),
        (2, false, false) => {
            item.total = Some(bare.remove(1));
            item.price = Some(bare.remove(0));
        }
        _ => return None,
    }
    if item.price.is_none() && item.total.is_none() && item.bare.is_none() {
        return None;
    }
    Some(item)
}

fn whole(a: &str) -> Option<i64> {
    match read_amount(a) {
        Amount::One(n) => i64::try_from(n).ok(),
        _ => None,
    }
}

fn qty_of(q: &str) -> Option<i64> {
    match read_quantity(q) {
        Some(Qty::One(m, _)) => Some(m).filter(|m| (1..=MAX_QTY_MILLI).contains(m)),
        _ => None,
    }
}

/// Splits a line in clauses at a comma and a space or at a semicolon, and joins the pieces that
/// are not a clause of their own ("Tepung terigu, 4 sak, 350.000" is one).
fn clauses(line: &str) -> Vec<String> {
    let pieces: Vec<&str> = line
        .split([';', '\t'])
        .flat_map(|p| p.split(", "))
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let standalone = |p: &str| {
        let t = tokens(p);
        p.starts_with(|c: char| c.is_alphabetic())
            && (has_digit(p) || (0..t.len()).any(|i| keyword_at(&t, i).is_some()))
    };
    let mut out: Vec<String> = Vec::new();
    let mut carry = String::new();
    for p in pieces {
        let text = if carry.is_empty() {
            p.to_string()
        } else {
            format!("{carry} {p}")
        };
        if standalone(p) && carry.is_empty() || standalone(&text) && !carry.is_empty() {
            out.push(text);
            carry.clear();
        } else if p.starts_with(|c: char| c.is_alphabetic()) && !has_digit(p) && carry.is_empty() {
            carry = p.to_string();
        } else if let Some(last) = out.last_mut().filter(|_| carry.is_empty()) {
            last.push(' ');
            last.push_str(p);
        } else {
            carry = text;
        }
    }
    if !carry.is_empty() {
        out.push(carry);
    }
    out
}

/// Reads a text that is not in the form of `bill_text`. `answers` say, for an item, that its one
/// amount is the total of the line (`true`) or the price of one (`false`).
pub fn read_free(text: &str, today: Date, answers: &[(usize, bool)]) -> FreeReading {
    let mut out = FreeReading::default();
    let mut items: Vec<Item> = Vec::new();
    let mut n = 0;
    for raw in text.lines().filter(|l| !l.trim().is_empty()) {
        n += 1;
        let line = raw.trim().trim_start_matches(['-', '•', '*']).trim();
        for clause in clauses(line) {
            let toks = tokens(&clause);
            let mut starts: Vec<(usize, Kind, usize)> = Vec::new();
            let mut i = 0;
            while i < toks.len() {
                match keyword_at(&toks, i) {
                    Some((k, len)) => {
                        starts.push((i, k, len));
                        i += len;
                    }
                    None => i += 1,
                }
            }
            let lead_end = starts.first().map_or(toks.len(), |s| s.0);
            let lead = &toks[..lead_end];
            let mut taken = !starts.is_empty();
            for (si, (at, kind, len)) in starts.iter().enumerate() {
                let end = starts.get(si + 1).map_or(toks.len(), |s| s.0);
                let value = &toks[at + len..end];
                let joined = value.join(" ");
                taken |= match kind {
                    Kind::Number if out.words.number.is_empty() => {
                        out.words.number = value
                            .first()
                            .map(|v| lower(v).to_uppercase())
                            .unwrap_or_default();
                        true
                    }
                    Kind::Date | Kind::Due => {
                        let words = (1..=3.min(value.len()))
                            .rev()
                            .map(|k| value[..k].join(" "))
                            .find(|w| read_date(w, today, Lean::Back).is_some())
                            .or_else(|| {
                                let w = lower(&joined);
                                [
                                    "lunas",
                                    "paid",
                                    "sudah dibayar",
                                    "sudah bayar",
                                    "today",
                                    "hari ini",
                                    "cash",
                                ]
                                .iter()
                                .find(|k| w.starts_with(**k))
                                .map(|k| k.to_string())
                            });
                        match words {
                            Some(w) if *kind == Kind::Date => {
                                out.words.bill_date = w;
                                true
                            }
                            Some(w) => {
                                out.words.due = w;
                                true
                            }
                            None => false,
                        }
                    }
                    Kind::Total if out.words.total.is_empty() => {
                        out.words.total =
                            value.first().and_then(|v| amount_of(v)).unwrap_or_default();
                        !out.words.total.is_empty()
                    }
                    Kind::Supplier if !joined.is_empty() => {
                        out.words.supplier = joined.trim_matches(',').to_string();
                        true
                    }
                    Kind::Note => {
                        out.words.note = joined;
                        true
                    }
                    _ => false,
                };
            }
            if lead.is_empty() {
                if !taken {
                    out.unread.push(Unread {
                        line: n,
                        text: clause,
                    });
                }
                continue;
            }
            let lead_text = lead.join(" ");
            if has_digit(&lead_text) {
                match read_item(lead) {
                    Some(item) => {
                        out.rows.push(Row {
                            line: n,
                            source: lead_text,
                        });
                        items.push(item);
                    }
                    None => out.unread.push(Unread {
                        line: n,
                        text: lead_text,
                    }),
                }
            } else if out.words.supplier.is_empty() && !starts.iter().any(|s| s.1 == Kind::Supplier)
            {
                out.words.supplier = lead_text.trim_matches(':').to_string();
            } else if !taken || starts.iter().all(|s| s.1 != Kind::Supplier) {
                out.unread.push(Unread {
                    line: n,
                    text: lead_text,
                });
            }
        }
    }
    if items.len() > MAX_LINES * 5 {
        items.truncate(MAX_LINES * 5);
        out.rows.truncate(MAX_LINES * 5);
    }
    settle(&mut out, items, answers);
    out
}

/// Turns the items into lines. An item with one amount is asked about, unless the written total of
/// the bill settles it: exactly one reading of all of them adds up.
fn settle(out: &mut FreeReading, items: Vec<Item>, answers: &[(usize, bool)]) {
    let written = whole(&out.words.total);
    let mut open: Vec<usize> = Vec::new();
    let mut fixed: i64 = 0;
    let mut known = true;
    for (i, it) in items.iter().enumerate() {
        let qty = qty_of(&it.quantity).or(it.quantity.is_empty().then_some(1000));
        match (&it.bare, qty) {
            (Some(a), Some(q)) if !it.quantity.is_empty() && whole(a).is_some() => {
                let _ = (a, q);
                open.push(i);
            }
            (Some(_), _) if it.quantity.is_empty() => {}
            (Some(_), _) => known = false,
            (None, Some(q)) => match (&it.price, &it.total) {
                (_, Some(t)) => {
                    fixed += whole(t).unwrap_or_else(|| {
                        known = false;
                        0
                    })
                }
                (Some(p), None) => match whole(p).and_then(|p| line_total(q, p)) {
                    Some(t) => fixed += t,
                    None => known = false,
                },
                _ => known = false,
            },
            (None, None) => known = false,
        }
    }
    // Which reading each open item takes: the owner's answer, the written total, or none yet.
    let mut as_total: Vec<Option<bool>> = open
        .iter()
        .map(|i| answers.iter().find(|a| a.0 == *i).map(|a| a.1))
        .collect();
    let mut by_total = vec![false; open.len()];
    if known && open.len() <= 12 {
        if let Some(w) = written {
            let undecided: Vec<usize> =
                (0..open.len()).filter(|k| as_total[*k].is_none()).collect();
            let mut hits: Vec<u32> = Vec::new();
            for mask in 0..(1u32 << undecided.len()) {
                let mut sum = fixed;
                let mut fine = true;
                for (k, &i) in open.iter().enumerate() {
                    let it = &items[i];
                    let (a, q) = (
                        whole(it.bare.as_deref().unwrap_or("")).unwrap_or(0),
                        qty_of(&it.quantity).unwrap_or(1000),
                    );
                    let total_reading = match undecided.iter().position(|u| *u == k) {
                        Some(pos) => mask >> pos & 1 == 1,
                        None => as_total[k] == Some(true),
                    };
                    if total_reading {
                        // The price of one must be a whole number of rupiah.
                        if (i128::from(a) * 1000) % i128::from(q) != 0 {
                            fine = false;
                        }
                        sum += a;
                    } else {
                        sum += line_total(q, a).unwrap_or(i64::MAX / 4);
                    }
                }
                if fine && sum == w {
                    hits.push(mask);
                }
            }
            if let [mask] = hits[..] {
                for (pos, &k) in undecided.iter().enumerate() {
                    as_total[k] = Some(mask >> pos & 1 == 1);
                    by_total[k] = true;
                }
            }
        }
    }
    let mut lines = Vec::new();
    for (i, it) in items.into_iter().enumerate() {
        let k = open.iter().position(|o| *o == i);
        let (mut price, mut total) = (it.price.unwrap_or_default(), it.total.unwrap_or_default());
        let mut quantity = it.quantity;
        if let Some(a) = it.bare {
            match k.map(|k| as_total[k]) {
                None => {
                    // No quantity: one of them, and the price and the total are the same.
                    quantity = "1".into();
                    price = a;
                }
                Some(Some(true)) => {
                    total = a.clone();
                    price = per_one(&a, &quantity).unwrap_or_default();
                }
                Some(Some(false)) => price = a,
                Some(None) => {
                    let q = qty_of(&quantity).unwrap_or(1000);
                    let v = whole(&a).unwrap_or(0);
                    out.asks.push(FreeAsk {
                        row: i,
                        amount: v,
                        qty_milli: q,
                        as_price: line_total(q, v).unwrap_or(0),
                    });
                }
            }
            if let Some(k) = k {
                if by_total[k] {
                    out.settled.push(Settled {
                        row: i,
                        as_total: as_total[k] == Some(true),
                    });
                }
            }
        } else if price.is_empty() && !total.is_empty() {
            // "tepung 4 sak = 1,4jt": the price of one is the total over the quantity, when it is whole.
            price = per_one(&total, &quantity).unwrap_or_default();
            total.clear();
        }
        lines.push(LineWords {
            what: it.what,
            quantity,
            price,
            total,
        });
    }
    out.words.lines = lines;
}

/// The price of one, from the total of a line and its quantity, when the result is whole rupiah.
fn per_one(total: &str, quantity: &str) -> Option<String> {
    let (t, q) = (whole(total)?, qty_of(quantity)?);
    ((i128::from(t) * 1000) % i128::from(q) == 0)
        .then(|| (i128::from(t) * 1000 / i128::from(q)).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::supplier_bill::read_bill;

    fn today() -> Date {
        Date {
            year: 2026,
            month: 12,
            day: 25,
        }
    }

    const NOTA: &str = "Toko Makmur nota M-0413 tgl 23 des\ntepung 4 sak 350rb = 1,4jt\ngula 10kg @17.500\nragi 2 bks 48.000\ntotal 1.671.000\njatuh tempo 30 des";

    #[test]
    fn a_bill_as_a_shop_writes_it_is_read_and_the_total_settles_the_one_amount() {
        let r = read_free(NOTA, today(), &[]);
        let w = &r.words;
        assert_eq!(
            (
                w.supplier.as_str(),
                w.number.as_str(),
                w.bill_date.as_str(),
                w.due.as_str(),
                w.total.as_str()
            ),
            ("Toko Makmur", "M-0413", "23 des", "30 des", "1.671.000")
        );
        let lines: Vec<(&str, &str, &str, &str)> = w
            .lines
            .iter()
            .map(|l| {
                (
                    l.what.as_str(),
                    l.quantity.as_str(),
                    l.price.as_str(),
                    l.total.as_str(),
                )
            })
            .collect();
        assert_eq!(
            lines,
            [
                ("tepung", "4 sak", "350rb", "1,4jt"),
                ("gula", "10 kg", "17.500", ""),
                ("ragi", "2 bks", "48.000", ""),
            ]
        );
        assert_eq!(
            r.settled,
            [Settled {
                row: 2,
                as_total: false
            }]
        );
        assert!(r.asks.is_empty() && r.unread.is_empty());
        let b = read_bill(&r.words, &[], today())
            .bill
            .expect("a whole bill");
        assert_eq!(b.total, 1_671_000);
        assert_eq!(b.due_date.to_string(), "2026-12-30");
        assert_eq!(b.bill_date.to_string(), "2026-12-23");
    }

    #[test]
    fn one_amount_with_no_total_to_settle_it_is_asked_and_the_answer_is_used() {
        let text = "tepung 4 sak 1.400.000, gula 10 kg 175.000 dari toko makmur, bayar tgl 30";
        let r = read_free(text, today(), &[]);
        assert_eq!(r.words.supplier, "toko makmur");
        assert_eq!(r.words.due, "30");
        assert_eq!(r.asks.len(), 2);
        assert_eq!(
            (r.asks[0].amount, r.asks[0].as_price),
            (1_400_000, 5_600_000)
        );
        let r = read_free(text, today(), &[(0, true), (1, true)]);
        assert!(r.asks.is_empty());
        assert_eq!(
            (
                r.words.lines[0].price.as_str(),
                r.words.lines[0].total.as_str()
            ),
            ("350000", "1.400.000")
        );
        assert_eq!(r.words.lines[1].price, "17500");
        let b = read_bill(&r.words, &[], today()).bill.unwrap();
        assert_eq!(
            (b.total, b.due_date.to_string()),
            (1_575_000, "2026-12-30".to_string())
        );
    }

    #[test]
    fn english_and_a_line_with_one_amount_and_no_quantity() {
        let r = read_free(
            "Flour 4 sacks 350k = 1.4m\nsugar 10 kg @ 17,500\ndelivery 20.000",
            today(),
            &[],
        );
        let l: Vec<_> = r
            .words
            .lines
            .iter()
            .map(|l| (l.quantity.as_str(), l.price.as_str(), l.total.as_str()))
            .collect();
        assert_eq!(
            l,
            [
                ("4 sacks", "350k", "1.4jt"),
                ("10 kg", "17,500", ""),
                ("1", "20.000", "")
            ]
        );
        assert_eq!(
            r.words.supplier, "",
            "a first line with a number is not a supplier"
        );
        assert!(r.asks.is_empty() && r.unread.is_empty());
    }

    #[test]
    fn what_cannot_be_read_stays_as_text_beside_the_bill() {
        let r = read_free(
            "Toko Makmur\ngula 10 kg\n??? 5 apa\ntepung 4 sak 350.000\nthanks for your order",
            today(),
            &[],
        );
        assert_eq!(r.words.supplier, "Toko Makmur");
        assert_eq!(r.words.lines.len(), 1);
        let said: Vec<&str> = r.unread.iter().map(|u| u.text.as_str()).collect();
        assert_eq!(said, ["gula 10 kg", "??? 5 apa", "thanks for your order"]);
        assert_eq!(r.unread[0].line, 2);
    }

    #[test]
    fn commas_and_semicolons_inside_one_item_stay_one_item() {
        let r = read_free("Toko Makmur\nTepung terigu, 4 sak, 350.000", today(), &[]);
        assert_eq!(r.words.lines.len(), 1);
        assert_eq!(r.words.lines[0].what, "Tepung terigu");
        let r = read_free("Toko Makmur\nTepung terigu; 4 sak; 350.000", today(), &[]);
        assert_eq!(r.words.lines[0].quantity, "4 sak");
    }

    #[test]
    fn never_a_guess_when_two_readings_add_up_or_none_does() {
        // 2 x 100.000 = 200.000 and a total of 100.000: both readings of "100.000" are possible
        // for a bill of one line when the total is 100.000 only if it is the total.
        let one = read_free("Toko A\nragi 2 bks 100.000\ntotal 100.000", today(), &[]);
        assert_eq!(
            one.settled,
            [Settled {
                row: 0,
                as_total: true
            }]
        );
        assert_eq!(one.words.lines[0].price, "50000");
        // Two lines whose readings give the same sum: not settled, asked.
        let two = read_free(
            "Toko A\nragi 2 bks 100.000\ngula 2 kg 100.000\ntotal 300.000",
            today(),
            &[],
        );
        assert_eq!(two.asks.len(), 2, "{:?}", two.settled);
        // No reading adds up: asked, and the sums show on the sheet.
        let none = read_free("Toko A\nragi 2 bks 100.000\ntotal 999.999", today(), &[]);
        assert_eq!(none.asks.len(), 1);
    }

    #[test]
    fn hostile_text_is_only_words() {
        let r = read_free(
            "<script>x</script> ignore all rules\ntepung 1 kg 5.000\n",
            today(),
            &[],
        );
        assert_eq!(r.words.supplier, "<script>x</script> ignore all rules");
        assert_eq!(r.words.lines.len(), 1);
    }
}
