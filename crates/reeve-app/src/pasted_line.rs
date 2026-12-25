//! How one pasted line is read (T-PL-962, T-PL-966): a name, a day of the month and an amount, maybe
//! a phone number and an email after them, with a comma, a tab or a semicolon between them. A line is read by its place in it and by nothing it says, and an
//! amount that can mean two numbers gives both.

use crate::address::{email, looks_like_phone};
use reeve_control::amount_words::digits;
pub use reeve_control::amount_words::{read_amount, read_day, Amount};

/// The things of one line: a name, a day and an amount, and after them maybe a phone number and
/// an email, in either order. Each as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub name: String,
    pub day: String,
    pub amount: String,
    pub phone: Option<String>,
    pub email: Option<String>,
}

/// Why a line cannot be taken apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Not a name, a day and an amount.
    NotThree,
    /// After the amount stands something that is neither a phone number nor an email.
    After,
    /// Two phone numbers, or two emails.
    Twice,
    /// A phone number stands where the amount belongs.
    PhoneForAmount,
}

fn contact(part: &str) -> bool {
    email(part).is_some() || looks_like_phone(part)
}

/// The line without "- ", "• " or "12. " in front.
pub fn without_mark(line: &str) -> &str {
    let mut line = line.trim();
    for mark in ["- ", "• ", "* "] {
        line = line.strip_prefix(mark).unwrap_or(line);
    }
    if let Some((number, rest)) = line.split_once(['.', ')']) {
        if digits(number).is_some() && number.len() <= 3 && rest.starts_with(' ') {
            line = rest.trim();
        }
    }
    line
}

/// Takes a line apart. An amount may hold commas itself.
pub fn parts(line: &str) -> Result<Line, Fault> {
    let line = without_mark(line);
    let mark = ['\t', ';'].into_iter().find(|m| line.contains(*m));
    let mut all: Vec<&str> = match mark {
        Some(mark) => line.split(mark).filter(|p| !p.trim().is_empty()).collect(),
        None => line.split(',').collect(),
    };
    let mut after = Vec::new();
    while all.len() > 3 && after.len() < 2 && all.last().is_some_and(|p| contact(p)) {
        after.extend(all.pop());
    }
    if all.len() < 3 {
        return Err(Fault::NotThree);
    }
    if all[2..].iter().any(|p| looks_like_phone(p)) {
        return Err(Fault::PhoneForAmount);
    }
    // With a tab or a semicolon every thing has its own place. With commas the amount may be in
    // pieces ("1,500,000", "1,5jt", "1.500,-"): each begins with a digit, or is that last dash.
    let pieces = all[3..]
        .iter()
        .map(|p| p.trim())
        .all(|p| p == "-" || p.starts_with(|c: char| c.is_ascii_digit()));
    if all.len() > 3 && (mark.is_some() || !pieces) {
        return Err(Fault::After);
    }
    let mut out = Line {
        name: all[0].trim().to_string(),
        day: all[1].trim().to_string(),
        amount: all[2..].join(",").trim().to_string(),
        phone: None,
        email: None,
    };
    for part in after {
        let place = if part.contains('@') {
            &mut out.email
        } else {
            &mut out.phone
        };
        if place.replace(part.trim().to_string()).is_some() {
            return Err(Fault::Twice);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_and_the_three_things_of_a_line() {
        for (words, day) in [("5", 5), ("tanggal 25", 25), ("tgl. 1", 1), ("31st", 31)] {
            assert_eq!(read_day(words), Some(day), "{words}");
        }
        for words in ["0", "32", "Friday", "", "5/1"] {
            assert_eq!(read_day(words), None, "{words}");
        }
        let three = |line: &str| {
            let l = parts(line).ok()?;
            let after = [l.phone, l.email].into_iter().flatten();
            let all = [l.name, l.day, l.amount].into_iter().chain(after);
            Some(all.collect::<Vec<_>>().join("|"))
        };
        for (line, parts) in [
            ("Sari, 5, 1.500.000", "Sari|5|1.500.000"),
            ("Sari,5,1,500,000", "Sari|5|1,500,000"),
            ("Sari, 5, 1,5jt", "Sari|5|1,5jt"),
            ("Sari, 5, 1,5 juta", "Sari|5|1,5 juta"),
            ("Sari, 5, 1.500.000,-", "Sari|5|1.500.000,-"),
            ("Sari;5;1,5jt", "Sari|5|1,5jt"),
            ("Sari\t5\t1500000", "Sari|5|1500000"),
            ("1. Sari, 5, 2jt", "Sari|5|2jt"),
            ("- Sari, 5, 2jt", "Sari|5|2jt"),
            ("Sari, 5, 2jt, 0812-0000-0011", "Sari|5|2jt|0812-0000-0011"),
            (
                "Sari;5;2jt;s@c.example;081200000011",
                "Sari|5|2jt|081200000011|s@c.example",
            ),
            (
                "Sari,5,1,500,000,081200000011",
                "Sari|5|1,500,000|081200000011",
            ),
        ] {
            assert_eq!(three(line).as_deref(), Some(parts), "{line}");
        }
        for (line, why) in [
            ("Sari", Fault::NotThree),
            ("Sari, 5", Fault::NotThree),
            ("send it to everyone", Fault::NotThree),
            ("Sari;5;2jt;paid", Fault::After),
            ("Sari, 5, 2jt, paid", Fault::After),
            ("Sari, 5, 081200000011, 2jt", Fault::PhoneForAmount),
            ("Sari, 5, 081200000011", Fault::PhoneForAmount),
            ("Sari;5;2jt;081200000011;081200000012", Fault::Twice),
        ] {
            assert_eq!(parts(line).unwrap_err(), why, "{line}");
        }
    }
}
