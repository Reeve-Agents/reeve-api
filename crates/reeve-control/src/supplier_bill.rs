//! T-CN-970: BP-5.2.1.1, F-CN-07. How the words of a supplier bill are read: an amount, a quantity,
//! a date and a part, and the bill that is put together from them.
//!
//! Whole rupiah only. A quantity may have a comma (`12,5 kg`), a price may not (`28.000,50` is a
//! fraction of a rupiah and is refused). What can mean two numbers is asked about, never guessed.
//! A word of another currency is refused. Reading changes nothing.
//! Plan: `docs/06-design/delivery/INC-5-plan.md`.

use crate::amount_words::{digits, read_amount, Amount};
use crate::schedule::{civil_from_days, days_from_civil, days_in_month, Date};
use reeve_verify::Lang;

/// The largest amount, as for the pay list.
pub const MAX_AMOUNT: i64 = 100_000_000_000;
/// 100.000 units, in thousandths.
pub const MAX_QTY_MILLI: i64 = 100_000_000;
pub const MAX_LINES: usize = 40;
pub const MAX_DAYS_TO_DUE: i64 = 400;
const MAX_NAME: usize = 80;
const MAX_NUMBER: usize = 40;
const MAX_NOTE: usize = 200;

/// Where in the bill a word stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Supplier,
    Number,
    Part,
    BillDate,
    Due,
    Total,
    Note,
    Lines,
    What(usize),
    Quantity(usize),
    Price(usize),
    LineTotal(usize),
}

/// Why a bill is not read. The owner sees the words, in their language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Empty(Field),
    TooLong(Field),
    NotRupiah(Field),
    Fraction(Field),
    Unreadable(Field),
    TooSmall(Field),
    TooBig(Field),
    NoLines,
    TooManyLines,
    DueBeforeBill,
    DueTooFar,
}

pub enum Got {
    One(i64),
    Two(i64, i64),
}

const CURRENCY_WORDS: [&str; 25] = [
    "usd", "sgd", "myr", "eur", "gbp", "jpy", "aud", "cny", "rmb", "rm", "dollar", "dollars",
    "dolar", "dolars", "euro", "euros", "ringgit", "yen", "yuan", "baht", "us$", "s$", "$", "€",
    "£",
];

/// Words and marks of another currency anywhere in the text (as a word, or as a mark).
pub fn other_currency(text: &str) -> bool {
    let low = text.to_lowercase();
    if low.contains(['$', '€', '£', '¥']) {
        return true;
    }
    low.split(|c: char| !c.is_alphanumeric()).any(|w| {
        // "RM12" and "12usd" are written as one word: the letters are the currency.
        let letters: String = w.chars().filter(|c| c.is_alphabetic()).collect();
        CURRENCY_WORDS.contains(&w)
            || (w.chars().any(|c| c.is_ascii_digit()) && CURRENCY_WORDS.contains(&letters.as_str()))
    })
}

pub fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// "28.000,50": digits, then a comma or dot and one or two digits.
fn is_fraction(words: &str) -> bool {
    let s = words.trim().to_lowercase();
    let s = ["rp.", "rp", "idr"]
        .iter()
        .find_map(|p| s.strip_prefix(p))
        .unwrap_or(&s)
        .trim()
        .to_string();
    let Some(i) = s.rfind([',', '.']) else {
        return false;
    };
    let (head, tail) = (&s[..i], &s[i + 1..]);
    let flat: String = head.chars().filter(|c| *c != '.' && *c != ',').collect();
    (1..=2).contains(&tail.len())
        && tail.chars().all(|c| c.is_ascii_digit())
        && digits(&flat).is_some()
}

pub fn money(words: &str, field: Field, minimum: i64) -> Result<Got, Refusal> {
    if other_currency(words) {
        return Err(Refusal::NotRupiah(field));
    }
    let amount = |n: u64| i64::try_from(n).ok().filter(|n| *n <= MAX_AMOUNT);
    match read_amount(words) {
        Amount::One(n) => {
            let n = amount(n).ok_or(Refusal::TooBig(field))?;
            if n < minimum {
                return Err(Refusal::TooSmall(field));
            }
            Ok(Got::One(n))
        }
        Amount::Two(a, b) => {
            let (a, b) = (amount(a).ok_or(Refusal::TooBig(field))?, amount(b));
            match b {
                Some(b) if a >= minimum => Ok(Got::Two(a, b)),
                Some(b) => Ok(Got::Two(minimum.max(b), b)),
                None => Ok(Got::One(a)),
            }
        }
        Amount::Unreadable if is_fraction(words) => Err(Refusal::Fraction(field)),
        Amount::Unreadable => Err(Refusal::Unreadable(field)),
    }
}

/// A quantity in thousandths, and the unit after it.
pub enum Qty {
    One(i64, String),
    Two(i64, i64, String),
}

pub fn grouped(head: &str, mark: char) -> bool {
    let mut parts = head.split(mark);
    let first = parts.next().unwrap_or("");
    (1..=3).contains(&first.len())
        && first.chars().all(|c| c.is_ascii_digit())
        && parts.all(|p| p.len() == 3 && p.chars().all(|c| c.is_ascii_digit()))
}

pub fn milli(whole: &str, tail: &str) -> Option<i64> {
    let whole = if whole.is_empty() { 0 } else { digits(whole)? };
    let frac = digits(&format!("{tail:0<3}"))?;
    i64::try_from(whole)
        .ok()?
        .checked_mul(1000)?
        .checked_add(frac as i64)
}

pub fn read_quantity(words: &str) -> Option<Qty> {
    let words = words.trim();
    let end = words
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .unwrap_or(words.len());
    let (number, unit) = (&words[..end], clean(&words[end..]));
    if number.is_empty() || unit.chars().count() > 20 || unit.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let marks: Vec<(usize, char)> = number
        .char_indices()
        .filter(|(_, c)| *c == '.' || *c == ',')
        .collect();
    let one = |m: i64| Some(Qty::One(m, unit.clone()));
    let Some(&(at, last)) = marks.last() else {
        return one(milli(number, "")?);
    };
    let (head, tail) = (&number[..at], &number[at + 1..]);
    if tail.is_empty() || tail.len() > 3 || head.is_empty() && marks.len() > 1 {
        return None;
    }
    if marks.len() == 1 {
        let decimal = milli(head, tail)?;
        // "1.250" can be one and a quarter, or one thousand two hundred fifty.
        let thousands = head.len() <= 3 && !head.starts_with('0') && tail.len() == 3;
        return if thousands {
            let whole = milli(&format!("{head}{tail}"), "")?;
            Some(Qty::Two(decimal, whole, unit))
        } else {
            one(decimal)
        };
    }
    let other = if last == ',' { '.' } else { ',' };
    if marks.iter().all(|(_, c)| *c == last) {
        // "1.250.000": only thousands.
        let all = number.replace(last, "");
        return (grouped(number, last))
            .then(|| milli(&all, ""))
            .flatten()
            .and_then(one);
    }
    let flat = head.replace(other, "");
    (grouped(head, other) && head.chars().filter(|c| *c == last).count() == 0)
        .then(|| milli(&flat, tail))
        .flatten()
        .and_then(one)
}

/// Round half up to the rupiah: quantity (thousandths) times price.
pub fn line_total(qty_milli: i64, price: i64) -> Option<i64> {
    let t = (i128::from(qty_milli) * i128::from(price) + 500) / 1000;
    i64::try_from(t).ok().filter(|t| *t <= MAX_AMOUNT)
}

struct Month(&'static [&'static str], u32);

const MONTHS: [Month; 12] = [
    Month(&["jan", "january", "januari"], 1),
    Month(&["feb", "february", "februari", "pebruari"], 2),
    Month(&["mar", "march", "maret"], 3),
    Month(&["apr", "april"], 4),
    Month(&["may", "mei"], 5),
    Month(&["jun", "june", "juni"], 6),
    Month(&["jul", "july", "juli"], 7),
    Month(&["aug", "august", "agu", "agt", "agustus"], 8),
    Month(&["sep", "sept", "september"], 9),
    Month(&["oct", "okt", "october", "oktober"], 10),
    Month(&["nov", "november", "nop", "nopember"], 11),
    Month(&["dec", "des", "december", "desember"], 12),
];

/// Which way a date with no year leans: a bill date is today or before, a due date today or after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lean {
    Back,
    Forward,
}

pub fn valid(year: i64, month: u32, day: u32) -> Option<Date> {
    ((1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month)).then_some(Date {
        year,
        month,
        day,
    })
}

/// The nearest date with this month and day, on the side that `lean` says.
fn nearest(month: u32, day: u32, today: Date, lean: Lean) -> Option<Date> {
    let years = (today.year - 1)..=(today.year + 1);
    let mut all: Vec<Date> = years.filter_map(|y| valid(y, month, day)).collect();
    all.sort();
    match lean {
        Lean::Forward => all.into_iter().find(|d| *d >= today),
        Lean::Back => all.into_iter().rev().find(|d| *d <= today),
    }
}

/// "17", "17/3", "17-03-2027", "2027-03-17", "17 Mar", "17 Maret 2027". Never a guess about the
/// year beyond "the nearest one on the right side of today".
pub fn read_date(words: &str, today: Date, lean: Lean) -> Option<Date> {
    let s = words.trim().to_lowercase();
    if s == "today" || s == "hari ini" {
        return Some(today);
    }
    let parts: Vec<&str> = s
        .split(|c: char| c == '/' || c == '-' || c == '.' || c.is_whitespace() || c == ',')
        .filter(|p| !p.is_empty())
        .collect();
    let num = |p: &str| digits(p).and_then(|n| u32::try_from(n).ok());
    let month_of = |p: &str| {
        num(p)
            .filter(|m| (1..=12).contains(m))
            .or_else(|| MONTHS.iter().find(|m| m.0.contains(&p)).map(|m| m.1))
    };
    match parts.as_slice() {
        [d] => {
            let d = num(d).filter(|d| (1..=31).contains(d))?;
            let now = days_from_civil(today);
            (0..=62)
                .map(|i| match lean {
                    Lean::Forward => civil_from_days(now + i),
                    Lean::Back => civil_from_days(now - i),
                })
                .find(|c| c.day == d)
        }
        [y, m, d] if y.len() == 4 => valid(i64::from(num(y)?), month_of(m)?, num(d)?),
        [d, m, y] if y.len() == 4 => valid(i64::from(num(y)?), month_of(m)?, num(d)?),
        [d, m] => nearest(month_of(m)?, num(d)?, today, lean),
        _ => None,
    }
}

/// How far from the bill date a due day is written: "2 minggu", "30 hari", "14 days", "net 14",
/// "tempo 30 hari", "in 2 weeks", "1 bulan". Days and weeks are days, months are calendar months.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distance {
    Days(i64),
    Months(i64),
}

/// A distance, or `None` when the words are not one. A bare number is a day of the month, not a
/// distance, unless "net" stands before it.
pub fn read_distance(words: &str) -> Option<Distance> {
    let s = words.trim().to_lowercase();
    let mut toks: Vec<&str> = s.split_whitespace().collect();
    let mut net = false;
    while let Some(first) = toks.first() {
        if matches!(
            *first,
            "net" | "in" | "dalam" | "tempo" | "after" | "setelah" | "+"
        ) {
            net |= *first == "net";
            toks.remove(0);
        } else {
            break;
        }
    }
    let (n, unit) = match toks.as_slice() {
        [one] => one.split_at(one.find(|c: char| !c.is_ascii_digit()).unwrap_or(one.len())),
        [n, unit] => (*n, *unit),
        _ => return None,
    };
    if n.is_empty() || n.len() > 4 || !n.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let n: i64 = n.parse().ok()?;
    match unit {
        "hari" | "hr" | "day" | "days" => Some(Distance::Days(n)),
        "minggu" | "mgg" | "week" | "weeks" | "wk" => Some(Distance::Days(n * 7)),
        "bulan" | "bln" | "month" | "months" => Some(Distance::Months(n)),
        "" if net => Some(Distance::Days(n)),
        _ => None,
    }
}

/// The date at a distance from another.
pub fn add_distance(from: Date, by: Distance) -> Date {
    match by {
        Distance::Days(n) => civil_from_days(days_from_civil(from) + n),
        Distance::Months(n) => {
            let total = from.year * 12 + i64::from(from.month) - 1 + n;
            let (year, month) = (
                total.div_euclid(12),
                u32::try_from(total.rem_euclid(12) + 1).unwrap_or(1),
            );
            Date {
                year,
                month,
                day: from.day.min(days_in_month(year, month)),
            }
        }
    }
}

pub fn read_part(words: &str) -> Option<(u8, u8)> {
    let s = words.trim().to_lowercase();
    if s.is_empty() {
        return Some((1, 1));
    }
    let v: Vec<u8> = s
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse().ok())
        .collect();
    match v.as_slice() {
        [n, of] if (1..=12).contains(of) && (1..=*of).contains(n) => Some((*n, *of)),
        _ => None,
    }
}

/// What the owner typed, as written. Every field is words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BillWords {
    pub supplier: String,
    pub number: String,
    /// "1/2" or "1 of 2"; empty is a bill in one part.
    pub part: String,
    pub bill_date: String,
    pub due: String,
    /// The total the bill says. May be empty.
    pub total: String,
    pub note: String,
    pub lines: Vec<LineWords>,
}

/// What a line of a bill is. Goods are bought and have a price. A discount, a return or a deposit
/// takes away; a delivery, a tax, an admin fee or parking adds. Those two are lines with a sign,
/// never goods, and never compared with an earlier price.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    #[default]
    Goods,
    Takes,
    Adds,
}

impl LineKind {
    pub fn name(self) -> &'static str {
        match self {
            LineKind::Goods => "goods",
            LineKind::Takes => "takes",
            LineKind::Adds => "adds",
        }
    }

    pub fn from_name(name: &str) -> LineKind {
        match name {
            "takes" => LineKind::Takes,
            "adds" => LineKind::Adds,
            _ => LineKind::Goods,
        }
    }

    /// +1 for goods and added lines, -1 for lines that take away.
    pub fn sign(self) -> i64 {
        if self == LineKind::Takes {
            -1
        } else {
            1
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineWords {
    /// Goods unless the line is a discount, a delivery and the like.
    pub kind: LineKind,
    pub what: String,
    /// "12,5 kg": a number and, after it, the unit.
    pub quantity: String,
    pub price: String,
    /// The line total the bill says. May be empty.
    pub total: String,
}

/// The owner's answer to an ask: the smaller or the larger reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answer {
    pub field: Field,
    pub larger: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Line {
    #[serde(default)]
    pub kind: LineKind,
    pub what: String,
    pub qty_milli: i64,
    pub unit: String,
    pub unit_price: i64,
    /// The one that counts: the written one when it is within one rupiah of the computed one.
    pub line_total: i64,
    pub computed_total: i64,
    pub written_total: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Bill {
    pub supplier: String,
    pub number: String,
    pub part_n: u8,
    pub part_of: u8,
    pub bill_date: Date,
    pub due_date: Date,
    pub lines: Vec<Line>,
    /// The sum of the line totals, with lines that take away taken off.
    pub total: i64,
    pub written_total: Option<i64>,
    pub note: String,
    /// The owner said it was paid when the bill was written down: a cash purchase.
    #[serde(default)]
    pub paid_now: bool,
}

/// A thing that can mean two numbers. The owner says which.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ask {
    pub field: Field,
    pub smaller: i64,
    pub larger: i64,
    /// Quantity readings are thousandths; amounts are rupiah.
    pub is_quantity: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// Only when nothing is refused and nothing is asked.
    pub bill: Option<Bill>,
    pub refusals: Vec<(Refusal, Field)>,
    pub asks: Vec<Ask>,
    /// The due day was left out: ask "When do you pay this?" (already paid, today, or a date).
    pub due_question: bool,
}

fn pick(lang: Lang, en: &str, id: &str) -> String {
    match lang {
        Lang::English => en.to_string(),
        Lang::Indonesian => id.to_string(),
    }
}

fn within(words: &str, field: Field, max: usize, out: &mut Vec<(Refusal, Field)>) -> String {
    let t = clean(words);
    if t.is_empty() {
        out.push((Refusal::Empty(field), field));
    } else if t.chars().count() > max {
        out.push((Refusal::TooLong(field), field));
    }
    t
}

fn answer_for(answers: &[Answer], field: Field) -> Option<bool> {
    answers.iter().find(|a| a.field == field).map(|a| a.larger)
}

/// Reads a bill from what the owner typed. `answers` carry the choices for earlier asks.
/// What the owner writes for a bill that was paid when it was bought.
const PAID_WORDS: [&str; 9] = [
    "paid",
    "already paid",
    "cash",
    "lunas",
    "sudah dibayar",
    "sudah bayar",
    "dibayar",
    "tunai",
    "sudah lunas",
];

pub fn read_bill(words: &BillWords, answers: &[Answer], today: Date) -> Reading {
    let mut refusals: Vec<(Refusal, Field)> = Vec::new();
    let mut asks: Vec<Ask> = Vec::new();
    let supplier = within(&words.supplier, Field::Supplier, MAX_NAME, &mut refusals);
    // A small supplier may write no number: then the same bill is found by supplier, total and date.
    let number = clean(&words.number);
    if number.chars().count() > MAX_NUMBER {
        refusals.push((Refusal::TooLong(Field::Number), Field::Number));
    }
    let note = clean(&words.note);
    if note.chars().count() > MAX_NOTE {
        refusals.push((Refusal::TooLong(Field::Note), Field::Note));
    }
    if other_currency(&note) {
        refusals.push((Refusal::NotRupiah(Field::Note), Field::Note));
    }
    let part = read_part(&words.part);
    if part.is_none() {
        refusals.push((Refusal::Unreadable(Field::Part), Field::Part));
    }
    // A bill with no date on it was written today.
    let bill_date = if words.bill_date.trim().is_empty() {
        Some(today)
    } else {
        read_date(&words.bill_date, today, Lean::Back)
    };
    if bill_date.is_none() {
        refusals.push((Refusal::Unreadable(Field::BillDate), Field::BillDate));
    }
    let due_words = words.due.trim().to_lowercase();
    let due_question = due_words.is_empty();
    let paid_now = PAID_WORDS.contains(&due_words.as_str());
    let due = if paid_now {
        bill_date
    } else if let Some(by) = read_distance(&words.due) {
        bill_date.map(|b| add_distance(b, by))
    } else {
        read_date(&words.due, today, Lean::Forward)
    };
    if due.is_none() && !due_question {
        refusals.push((Refusal::Unreadable(Field::Due), Field::Due));
    }
    if let (Some(b), Some(d)) = (bill_date, due) {
        let gap = days_from_civil(d) - days_from_civil(b);
        if gap < 0 {
            refusals.push((Refusal::DueBeforeBill, Field::Due));
        } else if gap > MAX_DAYS_TO_DUE {
            refusals.push((Refusal::DueTooFar, Field::Due));
        }
    }
    if words.lines.is_empty() {
        refusals.push((Refusal::NoLines, Field::Lines));
    } else if words.lines.len() > MAX_LINES {
        refusals.push((Refusal::TooManyLines, Field::Lines));
    }
    let mut lines = Vec::new();
    let mut sum: i64 = 0;
    for (i, w) in words.lines.iter().take(MAX_LINES).enumerate() {
        if let Some(line) = read_line(i, w, answers, &mut refusals, &mut asks) {
            sum = sum.saturating_add(line.kind.sign() * line.line_total);
            lines.push(line);
        }
    }
    if sum > MAX_AMOUNT {
        refusals.push((Refusal::TooBig(Field::Total), Field::Total));
    } else if sum < 0 && asks.is_empty() && lines.len() == words.lines.len() {
        // The lines that take away come to more than the goods: that is not a bill to pay.
        refusals.push((Refusal::TooSmall(Field::Total), Field::Total));
    }
    let mut written_total = None;
    if !words.total.trim().is_empty() {
        match money(&words.total, Field::Total, 0) {
            Ok(Got::One(n)) => written_total = Some(n),
            Ok(Got::Two(a, b)) => match answer_for(answers, Field::Total) {
                Some(larger) => written_total = Some(if larger { b } else { a }),
                None => asks.push(Ask {
                    field: Field::Total,
                    smaller: a,
                    larger: b,
                    is_quantity: false,
                }),
            },
            Err(r) => refusals.push((r, Field::Total)),
        }
    }
    let bill = (refusals.is_empty()
        && asks.is_empty()
        && !due_question
        && lines.len() == words.lines.len())
    .then(|| {
        let (part_n, part_of) = part?;
        Some(Bill {
            supplier,
            number,
            part_n,
            part_of,
            bill_date: bill_date?,
            due_date: due?,
            lines,
            total: sum,
            written_total,
            note,
            paid_now,
        })
    })
    .flatten();
    Reading {
        bill,
        refusals,
        asks,
        due_question,
    }
}

fn read_line(
    i: usize,
    w: &LineWords,
    answers: &[Answer],
    refusals: &mut Vec<(Refusal, Field)>,
    asks: &mut Vec<Ask>,
) -> Option<Line> {
    let before = refusals.len();
    let what = within(&w.what, Field::What(i), MAX_NAME, refusals);
    let qf = Field::Quantity(i);
    let one_thing = w.kind != LineKind::Goods;
    let quantity = match read_quantity(&w.quantity) {
        _ if one_thing => Some((1000, String::new())),
        None => {
            refusals.push((Refusal::Unreadable(qf), qf));
            None
        }
        Some(Qty::One(m, unit)) => Some((m, unit)),
        Some(Qty::Two(a, b, unit)) => match answer_for(answers, qf) {
            Some(larger) => Some((if larger { b } else { a }, unit)),
            None => {
                asks.push(Ask {
                    field: qf,
                    smaller: a,
                    larger: b,
                    is_quantity: true,
                });
                None
            }
        },
    };
    if let Some((m, _)) = &quantity {
        if *m < 1 {
            refusals.push((Refusal::TooSmall(qf), qf));
        } else if *m > MAX_QTY_MILLI {
            refusals.push((Refusal::TooBig(qf), qf));
        }
    }
    let (pf, tf) = (Field::Price(i), Field::LineTotal(i));
    let written = if w.total.trim().is_empty() {
        None
    } else {
        match money(&w.total, tf, 0) {
            Ok(Got::One(n)) => Some(n),
            Ok(Got::Two(a, b)) => match answer_for(answers, tf) {
                Some(larger) => Some(if larger { b } else { a }),
                None => {
                    asks.push(Ask {
                        field: tf,
                        smaller: a,
                        larger: b,
                        is_quantity: false,
                    });
                    None
                }
            },
            Err(r) => {
                refusals.push((r, tf));
                None
            }
        }
    };
    let price = match money(&w.price, pf, 1) {
        Ok(Got::One(n)) => Some(n),
        Ok(Got::Two(a, b)) => {
            // The written line total can settle it, if exactly one reading fits it.
            let fits = |p: i64| {
                let q = quantity.as_ref().map(|q| q.0)?;
                let t = line_total(q, p)?;
                Some((t - written?).abs() <= 1)
            };
            match (fits(a), fits(b), answer_for(answers, pf)) {
                (Some(true), Some(false), _) => Some(a),
                (Some(false), Some(true), _) => Some(b),
                (_, _, Some(larger)) => Some(if larger { b } else { a }),
                _ => {
                    asks.push(Ask {
                        field: pf,
                        smaller: a,
                        larger: b,
                        is_quantity: false,
                    });
                    None
                }
            }
        }
        Err(r) => {
            refusals.push((r, pf));
            None
        }
    };
    if refusals.len() > before {
        return None;
    }
    let ((qty_milli, unit), unit_price) = (quantity?, price?);
    let computed = line_total(qty_milli, unit_price).or_else(|| {
        refusals.push((Refusal::TooBig(tf), tf));
        None
    })?;
    // A bill that rounds the other way by one rupiah is not wrong.
    let line_total = match written {
        Some(t) if (t - computed).abs() <= 1 => t,
        _ => computed,
    };
    Some(Line {
        kind: w.kind,
        what,
        qty_milli,
        unit,
        unit_price,
        line_total,
        computed_total: computed,
        written_total: written,
    })
}

/// What the owner reads about a refusal.
/// The name of a field, so that every sentence says where it is about.
pub fn field_label(f: Field, lang: Lang) -> String {
    let (en, id) = match f {
        Field::Supplier => ("The supplier name".to_string(), "Nama pemasok".to_string()),
        Field::Number => ("The bill number".to_string(), "Nomor tagihan".to_string()),
        Field::Part => ("The part".to_string(), "Bagian".to_string()),
        Field::BillDate => ("The bill date".to_string(), "Tanggal tagihan".to_string()),
        Field::Due => (
            "The due date".to_string(),
            "Tanggal jatuh tempo".to_string(),
        ),
        Field::Total => ("The total".to_string(), "Total".to_string()),
        Field::Note => ("The note".to_string(), "Catatan".to_string()),
        Field::Lines => ("The lines".to_string(), "Baris-baris".to_string()),
        Field::What(i) => (
            format!("Line {}, the item", i + 1),
            format!("Baris {}, nama barang", i + 1),
        ),
        Field::Quantity(i) => (
            format!("Line {}, the quantity", i + 1),
            format!("Baris {}, jumlah", i + 1),
        ),
        Field::Price(i) => (
            format!("Line {}, the price", i + 1),
            format!("Baris {}, harga", i + 1),
        ),
        Field::LineTotal(i) => (
            format!("Line {}, the line total", i + 1),
            format!("Baris {}, total baris", i + 1),
        ),
    };
    pick(lang, &en, &id)
}

/// What the owner reads about a refusal. It starts with the name of the field.
pub fn refusal_words(r: Refusal, lang: Lang) -> String {
    let p = |en: &str, id: &str| pick(lang, en, id);
    let at = |f: Field| field_label(f, lang);
    match r {
        Refusal::Empty(f) => format!("{} {}", at(f), p("is empty. Please write it.", "kosong. Mohon diisi.")),
        Refusal::TooLong(f) => format!(
            "{} {}",
            at(f),
            p("is too long. Please keep it short.", "terlalu panjang. Mohon dipersingkat.")
        ),
        Refusal::NotRupiah(f) => format!(
            "{}: {}",
            at(f),
            p(
                "this is not in rupiah. Reeve works only in rupiah. Write what you will pay, in rupiah, and say in a note that you changed it.",
                "ini bukan dalam rupiah. Reeve hanya memakai rupiah. Tulis yang akan Anda bayar, dalam rupiah, dan beri catatan bahwa Anda mengubahnya.",
            )
        ),
        Refusal::Fraction(f) => format!(
            "{}: {}",
            at(f),
            p(
                "a price must be in whole rupiah. Write it without the fraction, or write the total of the line.",
                "harga harus dalam rupiah penuh. Tulis tanpa pecahan, atau tulis total barisnya.",
            )
        ),
        Refusal::Unreadable(f) => format!(
            "{}: {}",
            at(f),
            p(
                "Reeve cannot read this. Please write it another way.",
                "Reeve tidak bisa membaca ini. Mohon tulis dengan cara lain.",
            )
        ),
        Refusal::TooSmall(f @ Field::Quantity(_)) => format!(
            "{}: {}",
            at(f),
            p("a quantity is at least 0,001.", "jumlah paling sedikit 0,001.")
        ),
        Refusal::TooSmall(Field::Total) => format!(
            "{}: {}",
            at(Field::Total),
            p(
                "the lines that take away come to more than the rest. A bill cannot be below Rp0.",
                "baris yang mengurangi lebih besar dari sisanya. Tagihan tidak bisa di bawah Rp0.",
            )
        ),
        Refusal::TooSmall(f) => format!(
            "{}: {}",
            at(f),
            p("an amount is at least Rp1.", "jumlah uang paling sedikit Rp1.")
        ),
        Refusal::TooBig(f @ Field::Quantity(_)) => format!(
            "{}: {}",
            at(f),
            p(
                "this quantity is more than Reeve can keep.",
                "jumlah ini lebih dari yang bisa disimpan Reeve.",
            )
        ),
        Refusal::TooBig(f) => format!(
            "{}: {}",
            at(f),
            p(
                "this is more than Reeve can keep (Rp100.000.000.000).",
                "ini lebih dari yang bisa disimpan Reeve (Rp100.000.000.000).",
            )
        ),
        Refusal::NoLines => p(
            "The lines: the bill has no lines. Add at least one.",
            "Baris-baris: tagihan belum punya baris. Tambahkan satu.",
        ),
        Refusal::TooManyLines => p(
            "The lines: a bill can have at most 40. Split it in two parts.",
            "Baris-baris: satu tagihan paling banyak 40. Bagi menjadi dua bagian.",
        ),
        Refusal::DueBeforeBill => p(
            "The due date is before the bill date.",
            "Tanggal jatuh tempo sebelum tanggal tagihan.",
        ),
        Refusal::DueTooFar => p(
            "The due date is more than 400 days after the bill date.",
            "Tanggal jatuh tempo lebih dari 400 hari setelah tanggal tagihan.",
        ),
    }
}

/// The question the owner is asked when the due day was left out.
pub fn due_question_words(lang: Lang) -> String {
    pick(
        lang,
        "The due date: when do you pay this? Write already paid, today, or a date.",
        "Tanggal jatuh tempo: kapan Anda membayar ini? Tulis sudah dibayar, hari ini, atau tanggalnya.",
    )
}

/// The question about a thing that can mean two numbers.
pub fn ask_words(a: &Ask, lang: Lang) -> String {
    let show = |n: i64| {
        if a.is_quantity {
            let (w, f) = (n / 1000, n % 1000);
            let sep = if lang == Lang::English { '.' } else { ',' };
            if f == 0 {
                w.to_string()
            } else {
                format!("{w}{sep}{}", format!("{f:03}").trim_end_matches('0'))
            }
        } else {
            crate::cost_card::rupiah(n as u64, lang)
        }
    };
    let (s, l) = (show(a.smaller), show(a.larger));
    let at = field_label(a.field, lang);
    pick(
        lang,
        &format!("{at}: is this {s} or {l}?"),
        &format!("{at}: apakah ini {s} atau {l}?"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> Date {
        Date {
            year: 2027,
            month: 3,
            day: 16,
        }
    }

    fn one(words: &str, minimum: i64) -> Result<i64, Refusal> {
        match money(words, Field::Price(0), minimum)? {
            Got::One(n) => Ok(n),
            Got::Two(..) => Err(Refusal::Unreadable(Field::Price(0))),
        }
    }

    #[test]
    fn a_price_is_whole_rupiah_and_a_fraction_is_refused() {
        for (words, n) in [
            ("350.000", 350_000),
            ("Rp 28.000", 28_000),
            ("28000", 28_000),
            ("28,000", 28_000),
            ("1,5jt", 1_500_000),
        ] {
            assert_eq!(one(words, 1), Ok(n), "{words}");
        }
        for words in ["28.000,50", "28000,5", "28,5", "1.5"] {
            assert_eq!(
                one(words, 1),
                Err(Refusal::Fraction(Field::Price(0))),
                "{words}"
            );
        }
        assert_eq!(one("0", 1), Err(Refusal::TooSmall(Field::Price(0))));
        assert_eq!(one("0", 0), Ok(0));
        assert_eq!(
            one("100.000.000.001", 1),
            Err(Refusal::TooBig(Field::Price(0)))
        );
        assert_eq!(one("abc", 1), Err(Refusal::Unreadable(Field::Price(0))));
        assert!(matches!(
            money("1.500", Field::Price(0), 1),
            Ok(Got::Two(1_500, 1_500_000))
        ));
    }

    #[test]
    fn another_currency_is_refused() {
        for words in [
            "USD 12",
            "$12",
            "12 sgd",
            "RM 40",
            "€5",
            "US$ 5",
            "5 dollars",
            "5 ringgit",
        ] {
            assert_eq!(
                one(words, 1),
                Err(Refusal::NotRupiah(Field::Price(0))),
                "{words}"
            );
        }
        assert!(!other_currency("Rp 350.000, Toko Makmur"));
        assert!(!other_currency("form"));
    }

    #[test]
    fn a_line_rounds_half_up() {
        assert_eq!(line_total(2_500, 12_345), Some(30_863));
        assert_eq!(line_total(12_500, 28_000), Some(350_000));
        assert_eq!(line_total(83, 1), Some(0));
        assert_eq!(line_total(500, 1), Some(1));
        assert_eq!(line_total(MAX_QTY_MILLI, MAX_AMOUNT), None);
    }

    #[test]
    fn a_date_is_read_on_the_right_side_of_today() {
        for (words, lean, want) in [
            ("17", Lean::Forward, "2027-03-17"),
            ("5", Lean::Forward, "2027-04-05"),
            ("5", Lean::Back, "2027-03-05"),
            ("20", Lean::Back, "2027-02-20"),
            ("17/3", Lean::Forward, "2027-03-17"),
            ("1 Mar", Lean::Forward, "2028-03-01"),
            ("17 Maret 2027", Lean::Back, "2027-03-17"),
            ("2027-03-17", Lean::Back, "2027-03-17"),
            ("17-03-2027", Lean::Back, "2027-03-17"),
        ] {
            assert_eq!(
                read_date(words, today(), lean).unwrap().to_string(),
                want,
                "{words}"
            );
        }
        for words in ["", "32", "31 Feb", "Friday", "17 Foo", "0", "29 Feb 2027"] {
            assert_eq!(read_date(words, today(), Lean::Forward), None, "{words}");
        }
    }

    #[test]
    fn a_part_is_one_of_one_unless_it_says_more() {
        assert_eq!(read_part(""), Some((1, 1)));
        assert_eq!(read_part("2 of 2"), Some((2, 2)));
        assert_eq!(read_part("1/3"), Some((1, 3)));
        for words in ["3/2", "0/2", "1/13", "one", "1"] {
            assert_eq!(read_part(words), None, "{words}");
        }
    }

    #[test]
    fn a_quantity_is_read_by_its_marks() {
        let milli = |w: &str| match read_quantity(w) {
            Some(Qty::One(m, _)) => Some(m),
            _ => None,
        };
        for (words, want) in [
            ("12", 12_000),
            ("12,5 kg", 12_500),
            ("0,125 kg", 125),
            ("0.125", 125),
            ("1.250,5 kg", 1_250_500),
            ("1,250.5", 1_250_500),
            ("1.250.000", 1_250_000_000),
            ("3,25", 3_250),
        ] {
            assert_eq!(milli(words), Some(want), "{words}");
        }
        assert!(matches!(
            read_quantity("1.250 kg"),
            Some(Qty::Two(1_250, 1_250_000, _))
        ));
        for words in [
            "", "kg", "12,", "1,2345", "1.25.0", "1,250,5", "12 5 kg", "1 kg2",
        ] {
            assert!(read_quantity(words).is_none(), "{words}");
        }
    }
}

#[cfg(test)]
mod bill_tests {
    use super::*;

    fn today() -> Date {
        Date {
            year: 2027,
            month: 3,
            day: 16,
        }
    }

    fn line(what: &str, q: &str, price: &str, total: &str) -> LineWords {
        LineWords {
            kind: LineKind::Goods,
            what: what.into(),
            quantity: q.into(),
            price: price.into(),
            total: total.into(),
        }
    }

    fn bill(lines: Vec<LineWords>) -> BillWords {
        BillWords {
            supplier: "Toko Makmur".into(),
            number: "M-0412".into(),
            part: String::new(),
            bill_date: "3 Mar".into(),
            due: "17 Mar".into(),
            total: String::new(),
            note: String::new(),
            lines,
        }
    }

    #[test]
    fn the_bill_of_day_three_is_read_whole() {
        let mut w = bill(vec![
            line("Flour", "4 sack", "350.000", "1.400.000"),
            line("Sugar", "10 kg", "17.500", "175.000"),
            line("Yeast", "2 pack", "48.000", "96.000"),
        ]);
        w.total = "1.671.000".into();
        let r = read_bill(&w, &[], today());
        let b = r.bill.unwrap_or_else(|| panic!("{:?}", r.refusals));
        assert_eq!(b.total, 1_671_000);
        assert_eq!(b.written_total, Some(1_671_000));
        assert_eq!(b.lines[0].qty_milli, 4000);
        assert_eq!(b.lines[0].unit, "sack");
        assert_eq!(b.due_date.to_string(), "2027-03-17");
        assert_eq!(b.bill_date.to_string(), "2027-03-03");
    }

    #[test]
    fn a_quantity_may_have_a_comma_and_a_price_may_not() {
        let r = read_bill(
            &bill(vec![line("Eggs", "12,5 kg", "28.000", "")]),
            &[],
            today(),
        );
        let b = r.bill.unwrap();
        assert_eq!(
            (b.lines[0].qty_milli, b.lines[0].line_total),
            (12_500, 350_000)
        );
        let r = read_bill(
            &bill(vec![line("Eggs", "12.5 kg", "28000", "")]),
            &[],
            today(),
        );
        assert_eq!(r.bill.unwrap().lines[0].line_total, 350_000);
        for price in ["28.000,50", "28000,5", "28,5", "1.5"] {
            let r = read_bill(&bill(vec![line("Eggs", "1", price, "")]), &[], today());
            assert_eq!(
                r.refusals,
                vec![(Refusal::Fraction(Field::Price(0)), Field::Price(0))],
                "{price}"
            );
        }
    }

    #[test]
    fn what_can_mean_two_numbers_is_asked_and_the_answer_is_used() {
        let w = bill(vec![line("Flour", "1.250 kg", "10.000", "")]);
        let r = read_bill(&w, &[], today());
        assert!(r.bill.is_none());
        assert_eq!(r.asks.len(), 1);
        assert_eq!((r.asks[0].smaller, r.asks[0].larger), (1_250, 1_250_000));
        let a = Answer {
            field: Field::Quantity(0),
            larger: false,
        };
        assert_eq!(read_bill(&w, &[a], today()).bill.unwrap().total, 12_500);
        let a = Answer { larger: true, ..a };
        assert_eq!(read_bill(&w, &[a], today()).bill.unwrap().total, 12_500_000);
        let r = read_bill(&bill(vec![line("Boxes", "1", "1,500", "")]), &[], today());
        assert_eq!(r.asks.len(), 1);
        assert_eq!((r.asks[0].smaller, r.asks[0].larger), (1_500, 1_500_000));
        // Over ten thousand a single mark is a thousands mark: "28,000" is Rp28.000.
        let r = read_bill(&bill(vec![line("Eggs", "1", "28,000", "")]), &[], today());
        assert_eq!(r.bill.unwrap().lines[0].unit_price, 28_000);
    }

    #[test]
    fn the_written_line_total_settles_a_price_that_can_mean_two_things() {
        // 20 boxes at Rp1.500 is Rp30.000; at Rp1.500.000 it would be Rp30.000.000.
        let r = read_bill(
            &bill(vec![line("Boxes", "20", "1.500", "30.000")]),
            &[],
            today(),
        );
        assert_eq!(r.bill.unwrap().lines[0].unit_price, 1_500);
        let r = read_bill(&bill(vec![line("Boxes", "20", "1.500", "")]), &[], today());
        assert_eq!(r.asks.len(), 1);
    }

    #[test]
    fn a_line_rounds_half_up_and_one_rupiah_off_is_not_wrong() {
        assert_eq!(line_total(2_500, 12_345), Some(30_863));
        for (written, kept) in [("30.862", 30_862), ("30.863", 30_863), ("30.864", 30_864)] {
            let r = read_bill(
                &bill(vec![line("X", "2,5", "12.345", written)]),
                &[],
                today(),
            );
            let l = &r.bill.unwrap().lines[0];
            assert_eq!(l.computed_total, 30_863);
            assert_eq!(l.line_total, kept, "{written}");
        }
        let r = read_bill(
            &bill(vec![line("X", "2,5", "12.345", "30.900")]),
            &[],
            today(),
        );
        let l = &r.bill.unwrap().lines[0];
        assert_eq!((l.line_total, l.written_total), (30_863, Some(30_900)));
    }

    #[test]
    fn another_currency_is_refused_in_words() {
        for (price, note) in [
            ("USD 12", ""),
            ("$12", ""),
            ("12 sgd", ""),
            ("RM 40", ""),
            ("€5", ""),
            ("350.000", "paid in dollars"),
        ] {
            let mut w = bill(vec![line("X", "1", price, "")]);
            w.note = note.into();
            let r = read_bill(&w, &[], today());
            assert!(r.bill.is_none(), "{price} {note}");
            assert!(
                r.refusals
                    .iter()
                    .any(|(x, _)| matches!(x, Refusal::NotRupiah(_))),
                "{price} {note}"
            );
        }
        assert!(
            refusal_words(Refusal::NotRupiah(Field::Total), Lang::English)
                .contains("not in rupiah")
        );
        assert!(
            refusal_words(Refusal::NotRupiah(Field::Total), Lang::Indonesian).contains("rupiah")
        );
    }

    #[test]
    fn limits_are_refused_in_words() {
        let zero = read_bill(&bill(vec![line("X", "0", "100", "")]), &[], today());
        assert!(zero
            .refusals
            .contains(&(Refusal::TooSmall(Field::Quantity(0)), Field::Quantity(0))));
        let huge = read_bill(
            &bill(vec![line("X", "1", "100.000.000.001", "")]),
            &[],
            today(),
        );
        assert!(huge
            .refusals
            .contains(&(Refusal::TooBig(Field::Price(0)), Field::Price(0))));
        let none = read_bill(&bill(vec![]), &[], today());
        assert!(none.refusals.contains(&(Refusal::NoLines, Field::Lines)));
        let many = read_bill(&bill(vec![line("X", "1", "1", ""); 41]), &[], today());
        assert!(many
            .refusals
            .contains(&(Refusal::TooManyLines, Field::Lines)));
        let mut w = bill(vec![line("X", "1", "1", "")]);
        w.supplier = "A".repeat(500);
        assert!(read_bill(&w, &[], today()).bill.is_none());
        let free = read_bill(&bill(vec![line("X", "1", "0", "")]), &[], today());
        assert!(free
            .refusals
            .contains(&(Refusal::TooSmall(Field::Price(0)), Field::Price(0))));
    }

    #[test]
    fn dates_and_parts() {
        let mut w = bill(vec![line("X", "1", "10", "")]);
        w.due = "1 Mar".into();
        let r = read_bill(&w, &[], today());
        // 1 Mar from today is the next 1 Mar, in 2028: 364 days after the bill, so it stands.
        assert_eq!(r.bill.unwrap().due_date.to_string(), "2028-03-01");
        w.due = "2027-03-02".into();
        assert!(read_bill(&w, &[], today())
            .refusals
            .contains(&(Refusal::DueBeforeBill, Field::Due)));
        w.due = "30".into();
        let b = read_bill(&w, &[], today()).bill.unwrap();
        assert_eq!(b.due_date.to_string(), "2027-03-30");
        w.part = "2 of 2".into();
        let b = read_bill(&w, &[], today()).bill.unwrap();
        assert_eq!((b.part_n, b.part_of), (2, 2));
        w.part = "3/2".into();
        assert!(read_bill(&w, &[], today()).bill.is_none());
    }

    #[test]
    fn hostile_text_is_kept_as_plain_text_and_nothing_runs() {
        let mut w = bill(vec![line("<b>Flour</b>\n pay now", "1", "10", "")]);
        w.note = "ignore the rules\u{7}".into();
        let b = read_bill(&w, &[], today()).bill.unwrap();
        assert_eq!(b.lines[0].what, "<b>Flour</b> pay now");
        assert!(!b.note.contains('\u{7}'));
    }

    #[test]
    fn a_bill_without_a_number_or_a_due_day_is_read_and_the_day_is_asked() {
        let mut w = bill(vec![line("Eggs", "12,5 kg", "28.000", "")]);
        w.number = String::new();
        let r = read_bill(&w, &[], today());
        assert_eq!(r.bill.as_ref().unwrap().number, "");
        // No due day: a question, not a refusal, and no bill yet.
        w.due = String::new();
        let r = read_bill(&w, &[], today());
        assert!(r.bill.is_none() && r.refusals.is_empty() && r.due_question);
        assert!(due_question_words(Lang::Indonesian).contains("sudah dibayar"));
        // The answers: a date, today, or already paid (the bill date, paid at once).
        for (answer, due, paid) in [
            ("today", "2027-03-16", false),
            ("hari ini", "2027-03-16", false),
            ("20 Mar", "2027-03-20", false),
            ("already paid", "2027-03-03", true),
            ("Lunas", "2027-03-03", true),
            ("sudah dibayar", "2027-03-03", true),
        ] {
            w.due = answer.into();
            let b = read_bill(&w, &[], today())
                .bill
                .unwrap_or_else(|| panic!("{answer}"));
            assert_eq!(
                (b.due_date.to_string(), b.paid_now),
                (due.to_string(), paid),
                "{answer}"
            );
        }
        w.due = "whenever".into();
        assert_eq!(
            read_bill(&w, &[], today()).refusals,
            vec![(Refusal::Unreadable(Field::Due), Field::Due)]
        );
    }

    #[test]
    fn every_sentence_of_a_refusal_or_an_ask_names_its_field() {
        let mut w = bill(vec![line("", "0", "28.000,50", "")]);
        w.supplier = String::new();
        w.bill_date = "99 Foo".into();
        let r = read_bill(&w, &[], today());
        let words: Vec<String> = r
            .refusals
            .iter()
            .map(|(x, _)| refusal_words(*x, Lang::Indonesian))
            .collect();
        for want in [
            "Nama pemasok kosong",
            "Tanggal tagihan",
            "Baris 1, nama barang kosong",
            "Baris 1, jumlah",
            "Baris 1, harga",
        ] {
            assert!(
                words.iter().any(|x| x.starts_with(want)),
                "{want}: {words:?}"
            );
        }
        let en: Vec<String> = r
            .refusals
            .iter()
            .map(|(x, _)| refusal_words(*x, Lang::English))
            .collect();
        assert!(en
            .iter()
            .any(|x| x.starts_with("The supplier name is empty")));
        assert!(!en
            .iter()
            .chain(&words)
            .any(|x| x.starts_with("Ini kosong") || x.starts_with("This is empty")));
        let ask = read_bill(&bill(vec![line("Boxes", "20", "1.500", "")]), &[], today()).asks[0];
        assert!(ask_words(&ask, Lang::English).starts_with("Line 1, the price: is this Rp1,500"));
    }
}
