//! T-CN-970: BP-5.2.1.1, F-CN-07. How the words of a supplier bill are read: an amount, a quantity,
//! a date and a part. The bill itself is put together in the next step of the same task.
//!
//! Whole rupiah only. A quantity may have a comma (`12,5 kg`), a price may not (`28.000,50` is a
//! fraction of a rupiah and is refused). What can mean two numbers is asked about, never guessed.
//! A word of another currency is refused. Reading changes nothing.
//! Plan: `docs/06-design/delivery/INC-5-plan.md`.

use crate::amount_words::{digits, read_amount, Amount};
use crate::schedule::{civil_from_days, days_from_civil, days_in_month, Date};

/// The largest amount, as for the pay list.
pub const MAX_AMOUNT: i64 = 100_000_000_000;
/// 100.000 units, in thousandths.
pub const MAX_QTY_MILLI: i64 = 100_000_000;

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
    low.split(|c: char| !c.is_alphanumeric())
        .any(|w| CURRENCY_WORDS.contains(&w))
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
