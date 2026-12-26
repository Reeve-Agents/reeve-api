//! Finds every amount of rupiah in a text, in any way people write one (T-CN-750, T-CT-750):
//! "Rp1.500.000", "1,5jt", "900 ribu", "150k", "1 juta 500", "satu setengah juta", "150000".
//!
//! One reader for the pasted lines and for the owner's own words. It says what the words can mean
//! and what stands beside them ("2 x", "per", "10%", another number), and decides nothing itself.
//! A bare number is never said to be money: the one who asked decides, or asks the owner.

use crate::amount_words::{digits, read_amount, Amount};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Is {
    /// By its form: "Rp", a unit, marks between thousands, or in words from a thousand on.
    Money,
    /// Only digits. It can be an account, an order, or an amount.
    Number,
    /// "10%" beside an amount or a word that changes one.
    Percent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Where it stands, in bytes.
    pub at: Range<usize>,
    pub said: String,
    pub is: Is,
    /// What it can mean. "1.500" and "1 juta 500" have two ways.
    pub ways: Vec<u64>,
    /// A word such as "bayar" or "total" is right before it.
    pub named: bool,
    /// Something is right before it that can change it: a number, "x", "@", "/", "per" or a word
    /// that changes a sum.
    pub before: bool,
    /// The same right after it.
    pub after: bool,
    /// "3 x 150.000": both together.
    pub times: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Num(String),
    Word(String),
    Mark(char),
}
use Kind::{Mark, Num, Word};

struct Lex {
    kind: Kind,
    at: Range<usize>,
    /// Part of a day, a time or a year.
    date: bool,
}

/// Words that change the sum beside them.
const CHANGES: [&str; 38] = [
    "setengah",
    "separuh",
    "half",
    "lebih",
    "kurang",
    "potong",
    "potongan",
    "dipotong",
    "diskon",
    "disc",
    "discount",
    "off",
    "dp",
    "muka",
    "panjar",
    "deposit",
    "sisa",
    "sisanya",
    "left",
    "remaining",
    "minus",
    "min",
    "plus",
    "tambah",
    "ditambah",
    "dikurangi",
    "sekitar",
    "kira",
    "hampir",
    "about",
    "maks",
    "max",
    "minimal",
    "mulai",
    "sampai",
    "atau",
    "or",
    "dari",
];
const EACH: [&str; 6] = ["per", "tiap", "setiap", "each", "masing", "tiap-tiap"];
/// Words that say that the number after them is money.
const MONEY: [&str; 34] = [
    "bayar",
    "dibayar",
    "bayarnya",
    "pembayaran",
    "transfer",
    "ditransfer",
    "tf",
    "trf",
    "kirim",
    "dikirim",
    "kirimkan",
    "total",
    "totalnya",
    "sisa",
    "sisanya",
    "sebesar",
    "senilai",
    "sejumlah",
    "jumlah",
    "jumlahnya",
    "nominal",
    "tagihan",
    "tagihannya",
    "harga",
    "kurang",
    "kurangnya",
    "utang",
    "hutang",
    "dp",
    "pay",
    "send",
    "owe",
    "amount",
    "uang",
];
/// After a small number: it was no count of something.
const FILLERS: [&str; 14] = [
    "ya", "yaa", "kak", "dong", "aja", "saja", "dulu", "lagi", "deh", "bu", "pak", "please", "now",
    "mas",
];
const MONTHS: [&str; 17] = [
    "jan", "feb", "mar", "apr", "mei", "may", "jun", "jul", "agu", "ags", "aug", "sep", "okt",
    "oct", "nov", "des", "dec",
];
const ONES: [&str; 9] = [
    "satu", "dua", "tiga", "empat", "lima", "enam", "tujuh", "delapan", "sembilan",
];
const ENGLISH: [&str; 19] = [
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 8] = [
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];
/// A whole amount in one word.
const WHOLE: [(&str, u64); 8] = [
    ("seribu", 1_000),
    ("sejuta", 1_000_000),
    ("semiliar", 1_000_000_000),
    ("seceng", 1_000),
    ("noceng", 2_000),
    ("goceng", 5_000),
    ("ceban", 10_000),
    ("goban", 50_000),
];

fn unit(word: &str) -> Option<u64> {
    let word = word.strip_suffix("an").unwrap_or(word);
    Some(match word {
        "rb" | "ribu" | "rbu" | "rebu" | "k" | "thousand" | "grand" => 1_000,
        "jt" | "juta" | "million" | "mio" => 1_000_000,
        "miliar" | "milyar" | "billion" => 1_000_000_000,
        _ => return None,
    })
}

fn is_x(kind: &Kind) -> bool {
    matches!(kind, Mark('×' | '*' | '@')) || matches!(kind, Word(w) if w == "x" || w == "kali")
}

/// Takes the text apart. Digits of other widths are digits, and what cannot be seen is left out.
fn lexes(text: &str) -> Vec<Lex> {
    let chars: Vec<(usize, char)> = text
        .char_indices()
        .filter(|(_, c)| {
            !matches!(
                c,
                '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\u{ad}'
            )
        })
        .map(|(at, c)| match c {
            '０'..='９' => (at, char::from(b'0' + (c as u32 - '０' as u32) as u8)),
            c => (at, c.to_lowercase().next().unwrap_or(c)),
        })
        .collect();
    let end = |i: usize| {
        chars
            .get(i)
            .map_or(text.len(), |(at, _)| *at)
            .min(text.len())
    };
    let digit = |i: usize| chars.get(i).is_some_and(|(_, c)| c.is_ascii_digit());
    let mut out: Vec<Lex> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let (from, c) = chars[i];
        let start = i;
        i += 1;
        let kind = if c.is_ascii_digit() {
            while digit(i) || (i < chars.len() && matches!(chars[i].1, '.' | ',') && digit(i + 1)) {
                i += 1;
            }
            Num(chars[start..i].iter().map(|(_, c)| c).collect())
        } else if c.is_alphabetic() {
            while i < chars.len() && chars[i].1.is_alphabetic() {
                i += 1;
            }
            let word: String = chars[start..i].iter().map(|(_, c)| c).collect();
            // "500rbx2": the "x" is a word of its own.
            if word.strip_suffix('x').is_some_and(|w| unit(w).is_some()) {
                i -= 1;
            }
            Word(chars[start..i].iter().map(|(_, c)| c).collect())
        } else if c == '½' {
            Word("setengah".into())
        } else if c.is_whitespace() && c != '\n' {
            continue;
        } else {
            Mark(c)
        };
        let at = from..end(i);
        out.push(Lex {
            kind,
            at,
            date: false,
        });
    }
    dates(&mut out);
    out
}

fn number_at(l: &[Lex], i: usize) -> Option<&str> {
    match &l.get(i)?.kind {
        Num(n) => Some(n),
        _ => None,
    }
}

fn word_at(l: &[Lex], i: usize) -> Option<&str> {
    match &l.get(i)?.kind {
        Word(w) => Some(w),
        _ => None,
    }
}

fn mark_at(l: &[Lex], i: usize) -> Option<char> {
    match l.get(i)?.kind {
        Mark(m) => Some(m),
        _ => None,
    }
}

fn glued(l: &[Lex], i: usize) -> bool {
    i > 0 && l.get(i).is_some_and(|x| x.at.start == l[i - 1].at.end)
}

/// Marks what is a day, a time or a year, so that it is not taken for a number.
fn dates(l: &mut [Lex]) {
    let short = |s: Option<&str>| s.is_some_and(|n| n.len() <= 2 && digits(n).is_some());
    let year = |s: Option<&str>| {
        s.is_some_and(|n| n.len() == 4 && (n.starts_with("20") || n.starts_with("19")))
    };
    let month = |s: Option<&str>| s.is_some_and(|w| MONTHS.iter().any(|m| w.starts_with(m)));
    let mut i = 0;
    while i < l.len() {
        let one = number_at(l, i);
        let joined = |k: usize| matches!(mark_at(l, k), Some('/' | '-' | ':')) && glued(l, k);
        let unit_after = |k: usize| word_at(l, k).is_some_and(|w| unit(w).is_some());
        let dotted = one.is_some_and(|n| {
            let p: Vec<&str> = n.split('.').collect();
            p.len() == 3 && short(Some(p[0])) && short(Some(p[1])) && year(Some(p[2]))
        });
        let long = short(one) && joined(i + 1) && short(number_at(l, i + 2)) && joined(i + 3);
        let long = long && number_at(l, i + 4).is_some_and(|y| matches!(y.len(), 2 | 4));
        let back = year(one) && joined(i + 1) && short(number_at(l, i + 2)) && joined(i + 3);
        let back = back && short(number_at(l, i + 4));
        let named = matches!(word_at(l, i), Some("tgl" | "tanggal" | "jam" | "pukul"));
        let n = if long || back {
            5
        } else if short(one) && joined(i + 1) && short(number_at(l, i + 2)) && !unit_after(i + 3) {
            3
        } else if short(one) && month(word_at(l, i + 1)) {
            2 + usize::from(year(number_at(l, i + 2)))
        } else if named && short(number_at(l, i + 1)) && !unit_after(i + 2) {
            2
        } else {
            usize::from(dotted || (year(one) && !unit_after(i + 1)))
        };
        for x in l.iter_mut().skip(i).take(n) {
            x.date = true;
        }
        i += n.max(1);
    }
}

/// "setengah", "1/2" or "and a half" at this place: the place after it.
fn half_at(l: &[Lex], i: usize) -> Option<usize> {
    let from = i + 2 * usize::from(word_at(l, i) == Some("and") && word_at(l, i + 1) == Some("a"));
    if matches!(word_at(l, from), Some("setengah" | "separuh" | "half")) {
        return Some(from + 1);
    }
    let written = number_at(l, i) == Some("1") && mark_at(l, i + 1) == Some('/');
    (written && number_at(l, i + 2) == Some("2")).then_some(i + 3)
}

/// "lima", "dua puluh lima", "seratus lima puluh", "5 ratus", "satu setengah": twice the number,
/// so that a half is whole, and the place after it.
fn in_words(l: &[Lex], from: usize) -> Option<(u64, usize)> {
    let (mut sum, mut now, mut i) = (0_u64, None::<u64>, from);
    let hundreds = |w: Option<&str>| matches!(w, Some("ratus" | "puluh" | "belas" | "hundred"));
    loop {
        if let Some(after) = half_at(l, i) {
            // Only in front of a unit: "setengah juta", "satu setengah juta".
            if word_at(l, after).is_some_and(|w| unit(w).is_some()) {
                return Some((2 * (sum + now.unwrap_or(0)) + 1, after));
            }
            break;
        }
        if let Some(n) = number_at(l, i).filter(|n| n.len() <= 3).and_then(digits) {
            let next = word_at(l, i + 1);
            let ahead = hundreds(next) || half_at(l, i + 1).is_some();
            let last = sum > 0 && n < 100 && next.is_some_and(|w| unit(w).is_some());
            if now.is_some() || !(ahead || last) {
                break;
            }
            now = Some(n);
        } else {
            let Some(word) = word_at(l, i) else { break };
            let ones = |all: &[&str]| all.iter().position(|w| *w == word).map(|n| n as u64 + 1);
            let small = ones(&ONES).or_else(|| ones(&ENGLISH));
            match (word, now) {
                ("belas", Some(n)) => (sum, now) = (sum + n + 10, None),
                ("puluh", Some(n)) => (sum, now) = (sum + n * 10, None),
                ("ratus" | "hundred", Some(n)) => (sum, now) = (sum + n * 100, None),
                ("a", None) if word_at(l, i + 1) == Some("hundred") => now = Some(1),
                ("sepuluh", None) => sum += 10,
                ("sebelas", None) => sum += 11,
                ("seratus", None) => sum += 100,
                _ if now.is_none() && small.is_some() => now = small,
                _ if now.is_none() && ones(&TENS).is_some() => {
                    sum += 10 + 10 * ones(&TENS).unwrap_or(0);
                }
                _ => break,
            }
        }
        i += 1;
    }
    let all = sum + now.unwrap_or(0);
    (all > 0 && i > from).then_some((2 * all, i))
}

struct Sum {
    ways: Vec<u64>,
    after: usize,
    money: bool,
}

fn read_ways(words: &str) -> Vec<u64> {
    match read_amount(words) {
        Amount::One(n) => vec![n],
        Amount::Two(a, b) => vec![a, b],
        Amount::Unreadable => Vec::new(),
    }
}

/// The number that begins here, with everything that belongs to it: "1 juta 500 ribu".
fn sum_at(l: &[Lex], from: usize) -> Option<Sum> {
    let mut i = from;
    let currency = matches!(word_at(l, i), Some("rp" | "idr" | "rupiah"));
    if currency {
        i += 1;
        while matches!(mark_at(l, i), Some('.' | ':')) {
            i += 1;
        }
    }
    let (mut ways, mut least, mut money) = (vec![0_u64], u64::MAX, currency);
    let start = i;
    loop {
        let first = i == start;
        if let Some((_, n)) = word_at(l, i).and_then(|w| WHOLE.iter().find(|(x, _)| *x == w)) {
            if *n >= least {
                break;
            }
            ways.iter_mut().for_each(|w| *w = w.saturating_add(*n));
            (least, money, i) = (if *n % 1_000_000 == 0 { *n } else { 1_000 }, true, i + 1);
            // "sejuta setengah".
            if let Some(after) = half_at(l, i).filter(|_| *n == least) {
                ways.iter_mut().for_each(|w| *w = w.saturating_add(n / 2));
                i = after;
                break;
            }
            continue;
        }
        let a = usize::from(word_at(l, i) == Some("a"));
        let (part, after) = if let Some((twice, after)) = in_words(l, i) {
            (None, Some((twice, after)))
        } else if let (1, Some(_)) = (a, word_at(l, i + 1).and_then(unit)) {
            (None, Some((2, i + 1)))
        } else {
            (number_at(l, i).filter(|_| !l[i].date || currency), None)
        };
        let next = after.map_or(i + 1, |(_, n)| n);
        let times = word_at(l, next).filter(|w| after.is_none() || *w != "k");
        let times = times.and_then(unit).filter(|t| *t < least);
        let said: Vec<u64> = match (part, after, times) {
            (Some(n), _, Some(1_000_000_000)) => digits(n).into_iter().collect(),
            (Some(n), _, Some(t)) => {
                read_ways(&format!("{n}{}", if t == 1_000 { "rb" } else { "jt" }))
            }
            (Some(n), _, None) if first => {
                let (all, after) = spaced(l, i, n);
                let mut said = read_ways(&all);
                money |= (n.contains(['.', ',']) && !said.is_empty()) || after > i + 1;
                if said.is_empty() && currency {
                    said = digits(&n.replace(['.', ','], "")).into_iter().collect();
                }
                i = after;
                ways = said;
                break;
            }
            // "1 juta 500" is 1.500.000 for most, and 1.000.500 for some.
            (Some(n), _, None) if n.len() == 3 => digits(n).into_iter().collect(),
            (_, Some((twice, _)), Some(t)) => {
                let all = twice.checked_mul(t / 2);
                all.into_iter().collect()
            }
            (_, Some((twice, _)), None) if first || (200..2_000).contains(&twice) => {
                vec![twice / 2]
            }
            _ => break,
        };
        let said: Vec<u64> = match times {
            Some(t) if t > 1_000_000 && part.is_some() => {
                said.iter().filter_map(|n| n.checked_mul(t)).collect()
            }
            None if !first && least == 1_000_000 => {
                said.iter().flat_map(|n| [n * 1_000, *n]).collect()
            }
            _ => said,
        };
        if said.is_empty() {
            break;
        }
        let both = ways
            .iter()
            .flat_map(|w| said.iter().map(move |s| w.saturating_add(*s)));
        ways = both.collect();
        i = next + usize::from(times.is_some());
        money |= times.is_some();
        let Some(t) = times else { break };
        least = t;
        // "3 juta setengah".
        if let Some(after) = half_at(l, i).filter(|_| t >= 1_000) {
            ways.iter_mut().for_each(|w| *w = w.saturating_add(t / 2));
            i = after;
            break;
        }
    }
    if i == start {
        return None;
    }
    if matches!(word_at(l, i), Some("rupiah" | "perak")) {
        (money, i) = (true, i + 1);
    } else if matches!(mark_at(l, i), Some(',' | '.')) && mark_at(l, i + 1) == Some('-') {
        (money, i) = (true, i + 2);
    }
    ways.dedup();
    Some(Sum {
        ways,
        after: i,
        money,
    })
}

/// "1 500 000" and "150 000": groups of three with spaces between them.
fn spaced(l: &[Lex], i: usize, first: &str) -> (String, usize) {
    let group = |k: &usize| number_at(l, *k).is_some_and(|n| n.len() == 3 && digits(n).is_some());
    let more = (i + 1..).take_while(group).count();
    let whole = first.len() <= 3 && digits(first).is_some();
    let zeros = more == 1 && number_at(l, i + 1) == Some("000");
    let unit_after = word_at(l, i + 1 + more).is_some_and(|w| unit(w).is_some());
    if !whole || unit_after || !(zeros || more >= 2) {
        return (first.into(), i + 1);
    }
    let all = (i..=i + more).filter_map(|k| number_at(l, k)).collect();
    (all, i + 1 + more)
}

/// "0812-0000-0099" and "1234 5678 90" are one number: the place after it.
fn whole_number(l: &[Lex], from: usize) -> usize {
    let mut i = from + 1;
    let plain = |k: usize| number_at(l, k).is_some_and(|n| digits(n).is_some()) && !l[k].date;
    let unit_after = |k: usize| word_at(l, k + 1).is_some_and(|w| unit(w).is_some());
    loop {
        if mark_at(l, i) == Some('-') && glued(l, i) && glued(l, i + 1) && plain(i + 1) {
            i += 2;
        } else if plain(i) && !unit_after(i) && number_at(l, i - 1).is_some_and(|n| n.len() >= 4) {
            i += 1;
        } else {
            return i;
        }
    }
}

/// Everything in the text that is an amount or could be one, in its order.
pub fn amounts_in(text: &str) -> Vec<Found> {
    let l = lexes(text);
    let mut out: Vec<Found> = Vec::new();
    let mut i = 0;
    let said = |from: usize, to: usize| text[l[from].at.start..l[to - 1].at.end].to_string();
    // The place after the last amount.
    let mut last = usize::MAX;
    while i < l.len() {
        let percent = mark_at(&l, i + 1) == Some('%')
            || matches!(word_at(&l, i + 1), Some("persen" | "percent"));
        if number_at(&l, i).is_some() && percent {
            let near = (i.saturating_sub(2)..i).any(|k| word_at(&l, k).is_some_and(changes));
            let of = matches!(word_at(&l, i + 2), Some("dari" | "of" | "off"));
            if near || of || last == i || sum_at(&l, i + 2).is_some_and(|s| s.money) {
                out.push(Found {
                    at: l[i].at.start..l[i + 1].at.end,
                    said: said(i, i + 2),
                    is: Is::Percent,
                    ways: Vec::new(),
                    named: false,
                    before: false,
                    after: true,
                    times: None,
                });
            }
            i += 2;
            continue;
        }
        let Some(sum) = sum_at(&l, i) else {
            i += 1;
            continue;
        };
        let to = if sum.money {
            sum.after
        } else {
            whole_number(&l, i).max(sum.after)
        };
        let before = (0..i)
            .rev()
            .find(|k| !matches!(mark_at(&l, *k), Some(':' | '=')));
        let mut named = before
            .and_then(|k| word_at(&l, k))
            .is_some_and(|w| MONEY.contains(&w));
        let mut ways = if to > sum.after { Vec::new() } else { sum.ways };
        if !sum.money {
            let runs = (i..to).filter_map(|k| number_at(&l, k));
            let runs: Vec<usize> = runs
                .flat_map(|n| n.split(['.', ',']).map(str::len))
                .collect();
            // "10.30" and "10-15" are short, "1.50.000" and "123-456-7890" are not.
            let least = if to > i + 1 { 7 } else { 5 };
            let long = runs.iter().any(|n| *n >= 4) || runs.iter().sum::<usize>() >= least;
            if !long {
                // "bayar 150 ya" is money, "kirim 3 foto" is not. "1,5jt lebih 250" is more.
                let more = i > 0 && last == i - 1 && word_at(&l, i - 1).is_some_and(changes);
                let ends = to >= l.len()
                    || matches!(l[to].kind, Mark(_)) && mark_at(&l, to) != Some('/')
                    || word_at(&l, to).is_some_and(|w| FILLERS.contains(&w));
                named = (named || more || last == i) && ends && ways.iter().any(|n| *n >= 10);
                if !named {
                    i = to;
                    continue;
                }
                ways = ways.iter().flat_map(|n| [*n, n * 1_000]).collect();
            }
        }
        let ((before, after), times) = neighbours(&l, i, to, &ways);
        out.push(Found {
            at: l[i].at.start..l[to - 1].at.end,
            said: said(i, to),
            is: if sum.money { Is::Money } else { Is::Number },
            ways,
            named,
            before,
            after,
            times,
        });
        (i, last) = (to, to);
    }
    out
}

fn changes(word: &str) -> bool {
    CHANGES.contains(&word)
}

/// What stands right before and right after an amount: does it change it, and "n x" together.
fn neighbours(l: &[Lex], from: usize, to: usize, ways: &[u64]) -> ((bool, bool), Option<u64>) {
    let a_number = |k: usize| {
        !l[k].date
            && (number_at(l, k).is_some() || in_words(l, k).is_some() || sum_at(l, k).is_some())
    };
    let odd = |k: usize| {
        let word = word_at(l, k);
        is_x(&l[k].kind)
            || matches!(l[k].kind, Mark('/' | '%' | '+' | '±' | '~' | '<' | '>'))
            || word.is_some_and(|w| changes(w) || EACH.contains(&w) || w == "persen")
            || a_number(k)
    };
    let each = |k: usize| {
        matches!(l[k].kind, Mark('@')) || word_at(l, k).is_some_and(|w| EACH.contains(&w))
    };
    let count = |k: usize| {
        number_at(l, k)
            .filter(|n| n.len() <= 5 && !l[k].date)
            .and_then(digits)
    };
    let x = |k: usize| l.get(k).is_some_and(|x| is_x(&x.kind));
    let left = from > 0 && odd(from - 1);
    let left = left || (from.saturating_sub(3)..from).any(each);
    let right = to < l.len() && odd(to);
    // "100 pax x", "2x" before it, "x 2" and "2x" after it. Two of them are not clear.
    let before = (from >= 2 && x(from - 1))
        .then(|| count(from - 2).or_else(|| (from >= 3).then(|| count(from - 3)).flatten()));
    let after = match (x(to), x(to + 1)) {
        (true, _) => Some(count(to + 1)),
        (_, true) => Some(count(to)),
        _ => None,
    };
    let n = match (before.flatten(), after.flatten()) {
        (Some(n), None) | (None, Some(n)) => Some(n),
        _ => None,
    };
    let times = match ways {
        [one] => n.and_then(|n| one.checked_mul(n)),
        _ => None,
    };
    ((left, right), times)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sums of money and the numbers, each with its ways.
    fn ways(text: &str) -> Vec<Vec<u64>> {
        amounts_in(text).into_iter().map(|f| f.ways).collect()
    }

    #[test]
    fn every_way_of_writing_an_amount_is_found() {
        for (text, n) in [
            ("900rb", 900_000),
            ("900 RB", 900_000),
            ("150 ribu", 150_000),
            ("150k", 150_000),
            ("150ribuan", 150_000),
            ("1500rb", 1_500_000),
            ("1,5jt", 1_500_000),
            ("Rp1,5 jt", 1_500_000),
            ("Rp. 1.500.000,-", 1_500_000),
            ("IDR 150000", 150_000),
            ("150.000", 150_000),
            ("150 000", 150_000),
            ("1 500 000", 1_500_000),
            ("150000 rupiah", 150_000),
            ("dua juta", 2_000_000),
            ("satu setengah juta", 1_500_000),
            ("1 setengah juta", 1_500_000),
            ("1 1/2 juta", 1_500_000),
            ("setengah juta", 500_000),
            ("½ juta", 500_000),
            ("3 juta setengah", 3_500_000),
            ("seratus lima puluh ribu", 150_000),
            ("dua ratus dua puluh lima ribu", 225_000),
            ("5 ratus ribu", 500_000),
            ("lima belas ribu", 15_000),
            ("sejuta", 1_000_000),
            ("sejuta dua ratus ribu", 1_200_000),
            ("1 juta 500 ribu", 1_500_000),
            ("1jt 250rb", 1_250_000),
            ("satu juta lima ratus ribu", 1_500_000),
            ("goceng", 5_000),
            ("2 miliar", 2_000_000_000),
            ("two million", 2_000_000),
            ("one and a half million", 1_500_000),
            ("a hundred thousand", 100_000),
            ("150 thousand", 150_000),
            ("９００rb", 900_000),
            ("9\u{200b}00rb", 900_000),
        ] {
            for (before, after) in [("", ""), ("Halo Rina, mohon ", " ya. Terima kasih")] {
                let found = amounts_in(&format!("{before}{text}{after}"));
                let all: Vec<_> = found.iter().map(|f| (f.is, f.ways.clone())).collect();
                assert_eq!(all, [(Is::Money, vec![n])], "{before}{text}{after}");
            }
        }
        for (text, two) in [
            ("1 juta 500", [1_500_000, 1_000_500]),
            ("1jt 500", [1_500_000, 1_000_500]),
            ("2 juta lima ratus", [2_500_000, 2_000_500]),
            ("1.500", [1_500, 1_500_000]),
            ("bayar 150 ya", [150, 150_000]),
        ] {
            assert_eq!(ways(text), [two], "{text}");
        }
    }

    #[test]
    fn a_day_a_count_and_a_time_are_no_amount() {
        for text in [
            "Halo Rina, foto 2 hari tgl 5 ya",
            "5 Maret 2027, 05/03/2027, 2027-03-05 dan 5.3.2027",
            "jam 10.30 atau 09:00",
            "kirim 3 foto, total 12 barang, bayar 5 hari lagi",
            "sewa dua kamera, 100 kaos ukuran L",
            "bayar tgl 15 ya, paling lambat 20/3",
            "sudah 2 kali saya tanya",
            "tahun 2027",
            "100% katun",
        ] {
            assert_eq!(amounts_in(text), [], "{text}");
        }
    }

    #[test]
    fn a_bare_number_is_a_number_and_said_as_written() {
        for (text, said, named) in [
            ("ke rekening 1234567890 ya", "1234567890", false),
            ("transfer 9999999 ya", "9999999", true),
            ("total: 150000", "150000", true),
            ("pesanan INV-0012", "0012", false),
            ("rek 123-456-7890 ya", "123-456-7890", false),
            ("rek 1234 5678 90 ya", "1234 5678 90", false),
        ] {
            let found = amounts_in(text);
            let all: Vec<_> = found
                .iter()
                .map(|f| (f.is, f.said.as_str(), f.named))
                .collect();
            assert_eq!(all, [(Is::Number, said, named)], "{text}");
        }
    }

    #[test]
    fn what_stands_beside_an_amount_is_said() {
        for (text, times) in [
            ("100 pax x 35rb", Some(3_500_000)),
            ("2x 500rb", Some(1_000_000)),
            ("2x500rb", Some(1_000_000)),
            ("500rb x 2", Some(1_000_000)),
            ("500rbx2", Some(1_000_000)),
            ("500rb 2x", Some(1_000_000)),
            ("3 x 150.000", Some(450_000)),
            ("24pcs @ 75rb", Some(1_800_000)),
            ("2 x 75rb x 3", None),
            ("450rb per sesi", None),
            ("35rb/pax", None),
            ("per orang 35rb", None),
            ("2jt lebih", None),
            ("DP 500rb", None),
            ("2jt potong", None),
            ("3 500rb", None),
            ("500rb dua", None),
        ] {
            let found = amounts_in(text);
            assert!(found[0].before || found[0].after, "{text}: {found:?}");
            assert_eq!(found[0].times, times, "{text}");
        }
        for text in [
            "foto nikah 1,5jt",
            "12 lampu Rp1.750.000 28 feb",
            "tgl 5 75rb",
            "(75rb)",
        ] {
            let found = amounts_in(text);
            assert!(
                found.len() == 1 && !found[0].before || found[0].after,
                "{text}: {found:?}"
            );
        }
        let percent = amounts_in("DP 50% dari 2jt");
        assert_eq!(
            (percent[0].is, percent[0].said.as_str()),
            (Is::Percent, "50%")
        );
        assert!(percent[1].before);
        assert_eq!(
            ways("1,5jt lebih 250"),
            [vec![1_500_000], vec![250, 250_000]]
        );
    }

    #[test]
    fn any_text_is_read_and_what_is_found_stands_in_it() {
        const WORDS: [&str; 40] = [
            "",
            "1",
            "12",
            "150",
            "1.500",
            "1,5",
            "150000",
            "18446744073709551615",
            "Rp",
            "rp.",
            "rb",
            "jt",
            "juta",
            "miliar",
            "ratus",
            "puluh",
            "belas",
            "satu",
            "sejuta",
            "seribu",
            "setengah",
            "1/2",
            "½",
            "x",
            "@",
            "×",
            "per",
            "/",
            "%",
            ",-",
            "-",
            ".",
            "\n",
            "\u{200b}",
            "９",
            "é",
            "🙂",
            "bayar",
            "lebih",
            "maret",
        ];
        let mut seed = 7_u64;
        for _ in 0..60_000 {
            let mut text = String::new();
            for _ in 0..7 {
                seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                text += WORDS[(seed >> 33) as usize % WORDS.len()];
                text += if seed >> 60 < 9 { " " } else { "" };
            }
            let mut from = 0;
            for f in amounts_in(&text) {
                assert!(
                    f.at.start >= from && f.at.end > f.at.start,
                    "{text:?}: {f:?}"
                );
                assert_eq!(text.get(f.at.clone()), Some(f.said.as_str()), "{text:?}");
                from = f.at.end;
            }
        }
    }
}
