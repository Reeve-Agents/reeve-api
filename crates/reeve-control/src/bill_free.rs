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
    line_total, read_date, read_distance, read_quantity, BillWords, Lean, LineKind, LineWords, Qty,
    MAX_LINES, MAX_QTY_MILLI,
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
    /// A line with no number, after the items, with no supplier found: "Is Bu Sri the supplier?"
    /// Asked, never taken. Empty once the owner has answered.
    pub supplier_guess: Option<String>,
    /// The last line was the total of the bill, not an item: its amount is the sum of the lines
    /// before it. It is taken out of the lines and is the total.
    pub balance: Option<Balance>,
    /// The same line, but a written total stands as well and does not agree: asked, and still an
    /// item until the owner answers.
    pub balance_ask: Option<Balance>,
}

/// A line of one amount and no quantity that equals the sum of the lines before it, whatever it
/// is called ("sisa", "grand total", "yang harus dibayar", "balance due").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Balance {
    /// Where the line stood among the items.
    pub row: usize,
    pub what: String,
    pub amount: i64,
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

const KEYWORDS: [(&str, Kind); 33] = [
    ("jatuh tempo", Kind::Due),
    ("due date", Kind::Due),
    ("bayar tanggal", Kind::Due),
    ("bayar tgl", Kind::Due),
    ("dibayar tgl", Kind::Due),
    ("pay by", Kind::Due),
    ("pay on", Kind::Due),
    ("grand total", Kind::Total),
    ("tempo", Kind::Due),
    ("net", Kind::Due),
    ("due", Kind::Due),
    ("bayar", Kind::Due),
    ("total", Kind::Total),
    ("jumlah", Kind::Total),
    ("jml", Kind::Total),
    ("nota", Kind::Number),
    ("nomor", Kind::Number),
    ("number", Kind::Number),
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
        // "390rb." at the end of a sentence is 390rb; "net30" is "net" and 30.
        let t = if t.len() > 1 && t.ends_with('.') && has_digit(t) {
            &t[..t.len() - 1]
        } else {
            t
        };
        let low = t.to_lowercase();
        if low.len() > 3 && low.starts_with("net") && low[3..].chars().all(|c| c.is_ascii_digit()) {
            out.push(t[..3].to_string());
            out.push(t[3..].to_string());
        } else if !t.is_empty() {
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
            // "net 14" is a due distance only at the start of a clause: "net 5 pcs" is goods.
            if words[0] == "net" && i != 0 {
                continue;
            }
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
                            "lunas" | "today" | "paid" | "cash" | "hari" | "sudah" | "in"
                        )
                    });
                if !word_ok {
                    continue;
                }
            }
            if matches!(kind, Kind::Number) && next.is_none() {
                continue;
            }
            // "balance due 72.100": a due word with an amount after it is no due day.
            if matches!(kind, Kind::Due | Kind::Date)
                && words.len() == 1
                && next.is_some_and(|n| {
                    has_digit(n)
                        && read_date(
                            n,
                            Date {
                                year: 2027,
                                month: 1,
                                day: 15,
                            },
                            Lean::Back,
                        )
                        .is_none()
                        && read_distance(n).is_none()
                })
            {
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
    kind: LineKind,
    what: String,
    quantity: String,
    price: Option<String>,
    total: Option<String>,
    /// One amount that is the price or the total.
    bare: Option<String>,
}

/// Words that take away from a bill and words that add to it, as the first words of a line.
const TAKES: [&str; 12] = [
    "diskon",
    "discount",
    "potongan",
    "potong",
    "retur",
    "return",
    "refund",
    "dp",
    "uang muka",
    "down payment",
    "panjar",
    "deposit",
];
const ADDS: [&str; 16] = [
    "ongkir",
    "ongkos kirim",
    "ongkos",
    "biaya kirim",
    "biaya pengiriman",
    "biaya admin",
    "biaya layanan",
    "admin",
    "pajak",
    "ppn",
    "tax",
    "vat",
    "parkir",
    "parking",
    "delivery",
    "shipping",
];

/// What a line is, from its first words. Only these words, and nothing beyond them: what is not
/// here is goods.
fn kind_of(what: &str) -> LineKind {
    let w = what.to_lowercase();
    let starts = |phrase: &&str| {
        w == *phrase
            || w.strip_prefix(*phrase)
                .is_some_and(|rest| rest.starts_with(' '))
    };
    if TAKES.iter().any(starts) {
        LineKind::Takes
    } else if ADDS.iter().any(starts) {
        LineKind::Adds
    } else {
        LineKind::Goods
    }
}

/// A plain count of up to three digits: the "3" of "Beras 25kg x 3".
fn is_count(t: &str) -> bool {
    (1..=3).contains(&t.len()) && t.chars().all(|c| c.is_ascii_digit()) && t != "0"
}

/// An item from the words of one clause, or `None` when they are not an item.
fn read_item(toks: &[String]) -> Option<Item> {
    let at = toks.iter().position(|t| {
        t.starts_with(|c: char| c.is_ascii_digit()) || matches!(t.as_str(), "@" | "=" | "×")
    })?;
    if at == 0 {
        return None;
    }
    let mut what = toks[..at].join(" ");
    let mut rest = &toks[at..];
    let numeric = |t: &String| t.starts_with(|c: char| c.is_ascii_digit());
    let mut item = Item {
        kind: kind_of(&what),
        ..Item::default()
    };
    let mut i = 0;
    // The size of a pack is part of the name: "Beras 25kg x 3 = 1.050.000" is 3 of "Beras 25kg", and
    // "gas 3kg 5 tabung 22rb" is 5 tabung of "gas 3kg".
    if item.kind == LineKind::Goods && rest.len() >= 3 && split_unit(&rest[0]).is_some() {
        let times = matches!(rest[1].to_lowercase().as_str(), "x" | "×") && is_count(&rest[2]);
        let counted = numeric(&rest[1]) && is_word(&rest[2]) && keyword_at(rest, 2).is_none();
        if times || counted {
            what = format!("{what} {}", rest[0]);
            rest = &rest[1..];
            if times {
                item.quantity = rest[1].clone();
                i = 2;
            }
        }
    }
    item.what = what;
    // The quantity: a number with a unit stuck to it, a number and a word, or the first of two.
    if i > 0 {
        // Taken above.
    } else if let Some((n, u)) = rest.first().and_then(|t| split_unit(t)) {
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
        } else {
            let a = amount_of(t)?;
            match marker.take() {
                Some("price") if item.price.is_none() => item.price = Some(a),
                Some("total") if item.total.is_none() => item.total = Some(a),
                None => bare.push(a),
                _ => return None,
            }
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
    if item.kind != LineKind::Goods {
        // A discount, a delivery, a tax: one amount and nothing else. It has a sign, no quantity.
        let amounts = [&item.price, &item.total, &item.bare]
            .iter()
            .filter(|a| a.is_some())
            .count();
        if amounts != 1 || !item.quantity.is_empty() {
            return None;
        }
        item.bare = item.bare.take().or(item.price.take()).or(item.total.take());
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

/// "ongkir 15rb. total 390rb" is two sentences: a word that ends in a letter and a point, with a
/// number in it, is the end of one.
fn sentences(piece: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    let words: Vec<&str> = piece.split_whitespace().collect();
    for (k, w) in words.iter().enumerate() {
        let ends = w.len() > 2
            && w.ends_with('.')
            && has_digit(w)
            && w[..w.len() - 1].ends_with(|c: char| c.is_alphabetic())
            && words
                .get(k + 1)
                .is_some_and(|n| n.starts_with(|c: char| c.is_alphabetic()));
        cur.push(w);
        if ends {
            out.push(cur.join(" "));
            cur.clear();
        }
    }
    if !cur.is_empty() {
        out.push(cur.join(" "));
    }
    out
}

/// Splits a line in clauses at a comma and a space or at a semicolon, and joins the pieces that
/// are not a clause of their own ("Tepung terigu, 4 sak, 350.000" is one).
fn clauses(line: &str) -> Vec<String> {
    let pieces: Vec<String> = line
        .split([';', '\t'])
        .flat_map(|p| p.split(", "))
        .flat_map(sentences)
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    let standalone = |p: &str| {
        let t = tokens(p);
        p.starts_with(|c: char| c.is_alphabetic())
            && (has_digit(p) || (0..t.len()).any(|i| keyword_at(&t, i).is_some()))
    };
    let mut out: Vec<String> = Vec::new();
    let mut carry = String::new();
    for p in pieces.iter().map(String::as_str) {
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

/// "1. Beras ..." and "2) Gula ...": the number in front of a line is not part of it.
fn strip_number(line: &str) -> &str {
    let at = line.find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
    if (1..=3).contains(&at) {
        let rest = &line[at..];
        if let Some(after) = rest.strip_prefix(['.', ')']) {
            if after.starts_with(' ') && after.trim_start().starts_with(|c: char| c.is_alphabetic())
            {
                return after.trim();
            }
        }
    }
    line
}

/// A greeting or a thanks with no number in it: passed over, not listed as unread. A line with a
/// number in it is never passed over.
fn is_greeting(line: &str) -> bool {
    const STARTS: [&str; 22] = [
        "pagi",
        "siang",
        "sore",
        "malam",
        "selamat",
        "halo",
        "hallo",
        "hai",
        "hi",
        "hello",
        "hey",
        "permisi",
        "assalamualaikum",
        "salam",
        "terima kasih",
        "makasih",
        "trims",
        "thanks",
        "thank you",
        "ini tagihan",
        "berikut tagihan",
        "here is the bill",
    ];
    let l = line.to_lowercase();
    !has_digit(&l)
        && STARTS.iter().any(|g| {
            l == *g
                || l.strip_prefix(g)
                    .is_some_and(|rest| rest.starts_with([' ', ',', '!', '.']))
        })
}

/// A line that only says the bill was paid already.
fn is_paid_line(line: &str) -> bool {
    let l = line.trim().trim_matches(['.', '!']).to_lowercase();
    matches!(
        l.as_str(),
        "udah dibayar"
            | "sudah dibayar"
            | "udah lunas"
            | "sudah lunas"
            | "udah bayar"
            | "sudah bayar"
            | "lunas"
            | "dibayar"
            | "paid"
            | "already paid"
            | "paid already"
    )
}

/// The words before a colon are a label of the bill (total, nota, tgl ...).
fn is_label(head: &str) -> bool {
    let h = lower(head);
    KEYWORDS
        .iter()
        .any(|(p, _)| h == *p || h.starts_with(&format!("{p} ")) || h.ends_with(&format!(" {p}")))
}

/// Reads a text that is not in the form of `bill_text`. `answers` say, for an item, that its one
/// amount is the total of the line (`true`) or the price of one (`false`).
pub fn read_free(text: &str, today: Date, answers: &[(usize, bool)]) -> FreeReading {
    read_free_with(text, today, answers, None, None)
}

/// As `read_free`, with the answers to "is this the supplier?" and "is this the total, or an
/// item?" when the owner has given them.
pub fn read_free_with(
    text: &str,
    today: Date,
    answers: &[(usize, bool)],
    guess_ok: Option<bool>,
    balance_ok: Option<bool>,
) -> FreeReading {
    let mut out = FreeReading::default();
    let mut items: Vec<Item> = Vec::new();
    let mut guess: Option<Unread> = None;
    let mut paid_line: Option<Unread> = None;
    for (n, raw) in text.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        let n = n + 1;
        let line = strip_number(raw.trim().trim_start_matches(['-', '•', '*']).trim());
        if is_greeting(line) {
            continue;
        }
        if is_paid_line(line) {
            paid_line.get_or_insert(Unread {
                line: n,
                text: line.to_string(),
            });
            continue;
        }
        for clause in clauses(line) {
            // "Toko Plastik: kresek 10 pak 8.500": words before a colon that are no label of the
            // bill are the supplier, when goods follow.
            let clause = match clause.split_once(':') {
                Some((head, tail))
                    if !head.trim().is_empty()
                        && !has_digit(head)
                        && head.split_whitespace().count() <= 4
                        && !is_label(head)
                        && has_digit(tail) =>
                {
                    let head = head.trim();
                    if out.words.supplier.is_empty() {
                        out.words.supplier = head.to_string();
                    } else if lower(&out.words.supplier) != lower(head) {
                        out.unread.push(Unread {
                            line: n,
                            text: head.to_string(),
                        });
                    }
                    tail.trim().to_string()
                }
                _ => clause,
            };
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
                        let due = *kind == Kind::Due;
                        let words = if due && lower(&toks[*at]) == "net" {
                            // "net 14": 14 days after the bill date.
                            value
                                .first()
                                .map(|v| format!("net {v}"))
                                .filter(|w| read_distance(w).is_some())
                        } else {
                            (1..=3.min(value.len()))
                                .rev()
                                .map(|k| value[..k].join(" "))
                                .find(|w| {
                                    (due && read_distance(w).is_some())
                                        || read_date(w, today, Lean::Back).is_some()
                                })
                        }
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
                if items.is_empty() {
                    out.words.supplier = lead_text.trim_matches(':').to_string();
                } else if guess.is_none() && lead.len() <= 4 && lead_text.chars().count() <= 40 {
                    // After the items: a name that may be the supplier. Asked, not taken.
                    guess = Some(Unread {
                        line: n,
                        text: lead_text,
                    });
                } else {
                    out.unread.push(Unread {
                        line: n,
                        text: lead_text,
                    });
                }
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
    let single: Vec<bool> = items
        .iter()
        .map(|i| i.kind == LineKind::Goods && i.quantity.is_empty() && i.bare.is_some())
        .collect();
    settle(&mut out, items, answers);
    take_balance(&mut out, &single, balance_ok);
    if let Some(g) = guess {
        match (guess_ok, out.words.supplier.is_empty()) {
            (Some(true), true) => out.words.supplier = g.text,
            (Some(false), _) => {}
            (None, true) => out.supplier_guess = Some(g.text),
            // A supplier was found after all: the name stays beside the bill.
            (_, false) => out.unread.push(g),
        }
    }
    if let Some(p) = paid_line {
        if out.words.due.is_empty() {
            out.words.due = "already paid".into();
        } else if !matches!(
            lower(&out.words.due).as_str(),
            "already paid" | "lunas" | "paid" | "sudah dibayar" | "sudah bayar" | "cash"
        ) {
            // The bill says paid and says a due day: that is for the owner to settle.
            out.unread.push(p);
        }
    }
    out
}

/// What a line comes to, when it can be known now: a line that is asked about has no price yet.
fn line_amount(l: &LineWords) -> Option<i64> {
    if l.kind != LineKind::Goods {
        return whole(&l.price);
    }
    if !l.price.is_empty() {
        return line_total(qty_of(&l.quantity)?, whole(&l.price)?);
    }
    whole(&l.total)
}

/// The last line, with one amount and no quantity, that is the sum of all the lines before it (with
/// their signs) is the total of the bill, not an item. The words do not matter. It is compared like
/// a written total: one rupiah of allowance; when a written total stands as well and differs, it
/// is asked and stays an item until answered.
fn take_balance(out: &mut FreeReading, single: &[bool], answer: Option<bool>) {
    let n = out.words.lines.len();
    if n < 2 || !single.get(n - 1).copied().unwrap_or(false) || out.rows.len() != n {
        return;
    }
    let Some(amount) = whole(&out.words.lines[n - 1].price) else {
        return;
    };
    let mut sum: i64 = 0;
    for l in &out.words.lines[..n - 1] {
        match line_amount(l) {
            Some(a) => sum += l.kind.sign() * a,
            None => return,
        }
    }
    if amount <= 0 || (amount - sum).abs() > 1 {
        return;
    }
    let found = Balance {
        row: n - 1,
        what: out.words.lines[n - 1].what.clone(),
        amount,
    };
    let text = out.words.lines[n - 1].price.clone();
    let take = match whole(&out.words.total) {
        None => true,
        Some(w) if (w - amount).abs() <= 1 => true,
        Some(_) => match answer {
            Some(yes) => yes,
            None => {
                out.balance_ask = Some(found);
                return;
            }
        },
    };
    if take {
        out.words.lines.pop();
        out.rows.pop();
        if whole(&out.words.total).is_none_or(|w| (w - amount).abs() > 1) {
            out.words.total = text;
        }
        out.balance = Some(found);
    }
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
            (Some(a), _) if it.quantity.is_empty() => match whole(a) {
                Some(v) => fixed += it.kind.sign() * v,
                None => known = false,
            },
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
                    // No quantity: one of them, and the price and the total are the same. An amount
                    // that can mean two numbers keeps its quantity and is asked by `read_bill`.
                    if quantity.is_empty() {
                        quantity = "1".into();
                    }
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
            kind: it.kind,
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
            "Toko Makmur\ngula 10 kg\n??? 5 apa\ntepung 4 sak 350.000\nbeli di pasar kemarin",
            today(),
            &[],
        );
        assert_eq!(r.words.supplier, "Toko Makmur");
        assert_eq!(r.words.lines.len(), 1);
        let said: Vec<&str> = r.unread.iter().map(|u| u.text.as_str()).collect();
        assert_eq!(said, ["gula 10 kg", "??? 5 apa", "beli di pasar kemarin"]);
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

    fn kinds(r: &FreeReading) -> Vec<LineKind> {
        r.words.lines.iter().map(|l| l.kind).collect()
    }

    fn total_of(r: &FreeReading) -> Option<i64> {
        read_bill(&r.words, &[], today()).bill.map(|b| b.total)
    }

    #[test]
    fn a_discount_takes_away_and_a_delivery_adds_and_neither_is_goods() {
        let r = read_free(
            "Toko Makmur\ntepung 4 sak 350rb\nDiskon 50.000\nongkir 15rb\ntotal 1.365.000\ntempo 2 minggu",
            today(),
            &[],
        );
        assert_eq!(
            kinds(&r),
            [LineKind::Goods, LineKind::Takes, LineKind::Adds]
        );
        assert!(r.asks.is_empty() && r.unread.is_empty(), "{:?}", r.asks);
        assert_eq!(total_of(&r), Some(1_365_000));
        // The same words in English, and a retur, DP and a tax.
        let r = read_free(
            "Toko A\nflour 2 sack 100.000\nretur 20.000\nuang muka 30.000\nPPN 11.000\nparkir 12.000\ntempo 7 hari",
            today(),
            &[(0, false)],
        );
        assert_eq!(
            kinds(&r),
            [
                LineKind::Goods,
                LineKind::Takes,
                LineKind::Takes,
                LineKind::Adds,
                LineKind::Adds
            ]
        );
        assert_eq!(total_of(&r), Some(173_000), "{:?}", r.words);
    }

    #[test]
    fn a_discount_with_a_quantity_or_two_amounts_is_not_read() {
        let r = read_free("Toko A\ndiskon 2 x 25.000\ngula 2 kg @10.000", today(), &[]);
        assert_eq!(r.unread.len(), 1);
        assert_eq!(r.words.lines.len(), 1);
    }

    #[test]
    fn a_discount_larger_than_the_goods_is_refused_and_never_a_negative_bill() {
        let r = read_free(
            "Toko A\ngula 2 kg @10.000\ndiskon 50.000\ntempo 7 hari",
            today(),
            &[],
        );
        let reading = read_bill(&r.words, &[], today());
        assert!(reading.bill.is_none());
        assert!(reading
            .refusals
            .iter()
            .any(|(x, _)| matches!(x, crate::supplier_bill::Refusal::TooSmall(_))));
    }

    #[test]
    fn a_due_distance_counts_from_the_bill_date_and_a_bare_number_is_a_day() {
        let due = |t: &str| {
            let r = read_free(
                &format!("Toko A\nnota A1 tgl 23 des\ngula 2 kg @10.000\n{t}"),
                today(),
                &[],
            );
            (
                r.words.due.clone(),
                read_bill(&r.words, &[], today())
                    .bill
                    .map(|b| b.due_date.to_string()),
            )
        };
        assert_eq!(due("tempo 2 minggu").1.as_deref(), Some("2027-01-06"));
        assert_eq!(due("tempo 30 hari").1.as_deref(), Some("2027-01-22"));
        assert_eq!(due("jatuh tempo 14 days").1.as_deref(), Some("2027-01-06"));
        assert_eq!(due("net 14").1.as_deref(), Some("2027-01-06"));
        assert_eq!(due("net30").1.as_deref(), Some("2027-01-22"));
        assert_eq!(due("due in 2 weeks").1.as_deref(), Some("2027-01-06"));
        assert_eq!(due("tempo 1 bulan").1.as_deref(), Some("2027-01-23"));
        // A bare number is a day of the month, as it was.
        assert_eq!(due("tempo 30").1.as_deref(), Some("2026-12-30"));
        // A number that is neither a date nor a distance is asked, not guessed.
        let (words, bill) = due("tempo 45");
        assert_eq!((words.as_str(), bill), ("", None));
    }

    #[test]
    fn the_six_bills_of_the_orchestrator() {
        // 1. numbering, the size of the pack in the name, the count after x
        let r = read_free(
            "1. Beras 25kg x 3 = 1.050.000\n2. Gula 1kg x 10 = 170.000",
            today(),
            &[],
        );
        let l: Vec<_> = r
            .words
            .lines
            .iter()
            .map(|l| (l.what.as_str(), l.quantity.as_str(), l.price.as_str()))
            .collect();
        assert_eq!(
            l,
            [("Beras 25kg", "3", "350000"), ("Gula 1kg", "10", "17000")]
        );
        assert!(r.unread.is_empty() && r.asks.is_empty(), "{:?}", r.unread);
        // x before a price still is a price
        let r = read_free("gula 10kg x 17.500", today(), &[]);
        assert_eq!(
            (
                r.words.lines[0].what.as_str(),
                r.words.lines[0].quantity.as_str(),
                r.words.lines[0].price.as_str()
            ),
            ("gula", "10 kg", "17.500")
        );
        // 2. two quantities: the first belongs to the name
        let r = read_free("Toko Gas\ngas 3kg 5 tabung 22rb", today(), &[]);
        let l = &r.words.lines[0];
        assert_eq!(
            (l.what.as_str(), l.quantity.as_str()),
            ("gas 3kg", "5 tabung")
        );
        assert_eq!(r.asks.len(), 1, "the one amount is asked");
        // 3. already paid on a line of its own
        for said in ["udah dibayar", "sudah lunas", "paid", "Lunas!"] {
            let r = read_free(&format!("Toko A\ngula 2 kg @10.000\n{said}"), today(), &[]);
            assert_eq!(r.words.due, "already paid", "{said}");
            assert!(r.unread.is_empty(), "{said}");
            assert!(read_bill(&r.words, &[], today()).bill.unwrap().paid_now);
        }
        // 4. a name on the last line with no supplier: asked, never taken
        let t = "beras 25kg x 3 = 1.050.000\nBu Sri";
        let r = read_free(t, today(), &[]);
        assert_eq!(r.supplier_guess.as_deref(), Some("Bu Sri"));
        assert_eq!(r.words.supplier, "");
        let yes = read_free_with(t, today(), &[], Some(true), None);
        assert_eq!(
            (yes.words.supplier.as_str(), yes.supplier_guess),
            ("Bu Sri", None)
        );
        let no = read_free_with(t, today(), &[], Some(false), None);
        assert_eq!((no.words.supplier.as_str(), no.supplier_guess), ("", None));
        // as the first line it still is the supplier
        let r = read_free("Bu Sri\nberas 25kg x 3 = 1.050.000", today(), &[]);
        assert_eq!(
            (r.words.supplier.as_str(), r.supplier_guess),
            ("Bu Sri", None)
        );
        // 5. greetings are passed over, a line with a number never
        let r = read_free(
            "Pagi bu, ini tagihannya ya\nToko Makmur\ngula 2 kg @10.000\nTerima kasih\nSelamat siang, besok kirim 5 sak",
            today(),
            &[],
        );
        assert_eq!(r.words.supplier, "Toko Makmur");
        let said: Vec<&str> = r.unread.iter().map(|u| u.text.as_str()).collect();
        assert_eq!(said, ["Selamat siang besok kirim 5 sak"]);
    }

    #[test]
    fn a_name_before_a_colon_is_the_supplier_when_goods_follow_and_one_line_never_stops_the_paste()
    {
        let t = "Toko Plastik: kresek 10 pak 8.500, gelas 2 dus 145rb, ongkir 15rb. total 390rb";
        let r = read_free(t, today(), &[]);
        assert_eq!(r.words.supplier, "Toko Plastik");
        assert_eq!(r.words.total, "390rb");
        assert_eq!(
            kinds(&r),
            [LineKind::Goods, LineKind::Goods, LineKind::Adds]
        );
        assert!(r.unread.is_empty());
        // 8.500 can be two numbers and 145rb can be a price or a total: both are asked, nothing is
        // guessed, and the quantity of the first one is kept.
        assert_eq!(r.words.lines[0].quantity, "10 pak");
        assert_eq!(r.asks.len(), 1);
        let reading = read_bill(&r.words, &[], today());
        assert_eq!(reading.asks.len(), 1);
        // a label of the bill with a colon still is a label
        let r = read_free(
            "Toko A\nTotal: 10.000\nnota: M-1\ngula 2 kg @10.000",
            today(),
            &[],
        );
        assert_eq!(
            (r.words.supplier.as_str(), r.words.number.as_str()),
            ("Toko A", "M-1")
        );
        assert!(r.unread.is_empty());
    }

    #[test]
    fn one_amount_and_no_quantity_is_one_thing_for_that_amount() {
        let r = read_free("listrik bulan ini 450rb", today(), &[]);
        let l = &r.words.lines[0];
        assert_eq!(
            (
                l.what.as_str(),
                l.quantity.as_str(),
                l.price.as_str(),
                l.kind
            ),
            ("listrik bulan ini", "1", "450rb", LineKind::Goods)
        );
        assert!(r.asks.is_empty() && r.unread.is_empty());
        let reading = read_bill(&r.words, &[], today());
        assert!(reading.bill.is_none());
        assert!(reading.refusals.iter().any(|(x, f)| matches!(
            (x, f),
            (
                crate::supplier_bill::Refusal::Empty(_),
                crate::supplier_bill::Field::Supplier
            )
        )));
    }

    const JAYA: &str =
        "Toko Jaya\nkertas 2 rim @55.000\nPPN 12.100\nDP 50.000\nsisa 72.100\nnet 14";

    #[test]
    fn a_last_line_that_is_the_sum_of_the_lines_before_it_is_the_total_whatever_it_is_called() {
        let r = read_free(JAYA, today(), &[]);
        assert_eq!(r.words.lines.len(), 3, "{:?}", r.words.lines);
        assert_eq!(r.words.total, "72.100");
        assert_eq!(
            r.balance,
            Some(Balance {
                row: 3,
                what: "sisa".into(),
                amount: 72_100
            })
        );
        let b = read_bill(&r.words, &[], today()).bill.expect("a bill");
        assert_eq!((b.total, b.written_total), (72_100, Some(72_100)));
        assert_eq!(b.due_date.to_string(), "2027-01-08");
        for name in [
            "grand total",
            "yang harus dibayar",
            "balance due",
            "sisa tagihan",
            "kurang",
        ] {
            let text = JAYA.replace("sisa", name);
            let r = read_free(&text, today(), &[]);
            assert_eq!(r.words.lines.len(), 3, "{name}: {:?}", r.words);
            assert_eq!(r.words.total, "72.100", "{name}");
        }
        // One rupiah of allowance, as for a written total.
        let r = read_free(&JAYA.replace("sisa 72.100", "sisa 72.101"), today(), &[]);
        assert_eq!(r.words.lines.len(), 3);
        // Two rupiah off: an item, as written.
        let r = read_free(&JAYA.replace("sisa 72.100", "sisa 72.103"), today(), &[]);
        assert_eq!((r.words.lines.len(), r.balance), (4, None));
    }

    #[test]
    fn a_written_total_that_agrees_is_kept_and_one_that_differs_is_asked() {
        // Written total after it, same amount: fine.
        let r = read_free(&format!("{JAYA}\ntotal 72.100"), today(), &[]);
        assert_eq!((r.words.lines.len(), r.balance_ask), (3, None));
        // A total before the deposit, as shops write it: it differs, so it is asked.
        let text = "Toko Jaya\nkertas 2 rim @55.000\nPPN 12.100\ntotal 122.100\nDP 50.000\nsisa 72.100\nnet 14";
        let r = read_free(text, today(), &[]);
        assert_eq!(r.words.lines.len(), 4, "still an item until answered");
        assert_eq!(r.balance_ask.map(|b| b.amount), Some(72_100));
        let yes = read_free_with(text, today(), &[], None, Some(true));
        assert_eq!(
            (yes.words.lines.len(), yes.words.total.as_str()),
            (3, "72.100")
        );
        assert!(yes.balance_ask.is_none() && yes.balance.is_some());
        let no = read_free_with(text, today(), &[], None, Some(false));
        assert_eq!(
            (no.words.lines.len(), no.balance_ask, no.balance),
            (4, None, None)
        );
    }

    #[test]
    fn an_item_that_costs_the_sum_by_chance_stays_an_item_when_more_lines_follow() {
        let text = "Toko A\ngula 2 kg @10.000\ndiskon 5.000\nbiaya lain 15.000\nkardus 3 pcs @2.000\ntempo 7 hari";
        let r = read_free(text, today(), &[]);
        assert_eq!(r.words.lines.len(), 4);
        assert!(r.balance.is_none() && r.balance_ask.is_none());
        // And a line with a quantity is never the total.
        let r = read_free(
            "Toko A\ngula 2 kg @10.000\nkopi 1 kg 20.000\ntempo 7 hari",
            today(),
            &[],
        );
        assert_eq!((r.words.lines.len(), r.balance), (2, None));
        // A single line has nothing before it.
        let r = read_free("Toko A\nlistrik bulan ini 450rb", today(), &[]);
        assert_eq!(r.words.lines.len(), 1);
    }
}
