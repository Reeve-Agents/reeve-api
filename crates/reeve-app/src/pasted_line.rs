//! How one pasted line is read (T-PL-962, T-PL-966): a name, a day of the month and an amount, maybe
//! a phone number and an email after them, with a comma, a tab or a semicolon between them. A line is read by its place in it and by nothing it says, and an
//! amount that can mean two numbers gives both.

use crate::address::{email, looks_like_phone};

/// What the words for an amount can mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Amount {
    One(u64),
    /// The smaller and the larger reading. The owner says which.
    Two(u64, u64),
    Unreadable,
}

/// "Rp1.500.000", "1,5jt", "1500000" and "1.500.000" are one amount. "1.500" can be two, so it is
/// not guessed.
pub fn read_amount(words: &str) -> Amount {
    let mut s = words.trim().to_lowercase();
    for before in ["rp.", "rp", "idr"] {
        if let Some(rest) = s.strip_prefix(before) {
            s = rest.trim().to_string();
            break;
        }
    }
    for after in [",-", ".-"] {
        if let Some(rest) = s.strip_suffix(after) {
            s = rest.trim().to_string();
        }
    }
    let unit = [
        ("juta", 1_000_000),
        ("jt", 1_000_000),
        ("ribu", 1_000),
        ("rb", 1_000),
        ("k", 1_000),
    ]
    .into_iter()
    .find_map(|(word, times)| Some((s.strip_suffix(word)?.trim().to_string(), times)));
    match unit {
        Some((number, times)) => with_unit(&number, times),
        None => bare(&s),
    }
}

fn digits(s: &str) -> Option<u64> {
    let fine = !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    fine.then(|| s.parse().ok()).flatten()
}

/// "1.500.000": one kind of mark, one to three digits first and three after every mark.
fn grouped(s: &str) -> Option<(u64, usize)> {
    let mark = s.chars().find(|c| !c.is_ascii_digit())?;
    if !matches!(mark, '.' | ',') {
        return None;
    }
    let mut parts = s.split(mark);
    let first = parts.next()?;
    let rest: Vec<&str> = parts.collect();
    let fine = (1..=3).contains(&first.len()) && rest.iter().all(|p| p.len() == 3);
    let whole = digits(&format!("{first}{}", rest.concat()))?;
    fine.then_some((whole, rest.len()))
}

fn bare(s: &str) -> Amount {
    // "1.500.000,00": no cents in rupiah, so two zeros after the other mark say nothing.
    let cut = [(",00", '.'), (".00", ',')]
        .into_iter()
        .find_map(|(cents, mark)| s.strip_suffix(cents).filter(|rest| rest.contains(mark)));
    if let Some(rest) = cut {
        return grouped(rest).map_or(Amount::Unreadable, |(n, _)| Amount::One(n));
    }
    if let Some(n) = digits(s) {
        return Amount::One(n);
    }
    match grouped(s) {
        // One mark and a small number: fifteen hundred, or a million and a half.
        Some((n, 1)) if n < 10_000 => Amount::Two(n, n * 1_000),
        Some((n, _)) => Amount::One(n),
        None => Amount::Unreadable,
    }
}

/// "1,5jt" and "500rb". "1,250jt" can be a million and a quarter, or a thousand times that.
fn with_unit(number: &str, times: u64) -> Amount {
    if let Some(n) = digits(number) {
        return n.checked_mul(times).map_or(Amount::Unreadable, Amount::One);
    }
    let Some((whole, part)) = number.split_once(['.', ',']) else {
        return Amount::Unreadable;
    };
    let (Some(a), Some(b)) = (digits(whole), digits(part)) else {
        return Amount::Unreadable;
    };
    let scale = 10_u64.pow(part.len().min(3) as u32);
    let Some(decimal) = a
        .checked_mul(times)
        .and_then(|x| b.checked_mul(times).map(|y| x + y / scale))
    else {
        return Amount::Unreadable;
    };
    match part.len() {
        1 | 2 => Amount::One(decimal),
        3 => match grouped(number).and_then(|(n, _)| n.checked_mul(times)) {
            // A thousand thousands is a million: "1.500rb".
            Some(all) if times == 1_000 => Amount::One(all),
            Some(all) => Amount::Two(decimal, all),
            None => Amount::Unreadable,
        },
        _ => Amount::Unreadable,
    }
}

/// "5", "tanggal 5", "5th".
pub fn read_day(words: &str) -> Option<u8> {
    let mut s = words.trim().to_lowercase();
    for before in ["tanggal", "tgl.", "tgl"] {
        if let Some(rest) = s.strip_prefix(before) {
            s = rest.trim().to_string();
            break;
        }
    }
    for after in ["st", "nd", "rd", "th"] {
        if let Some(rest) = s.strip_suffix(after) {
            s = rest.to_string();
        }
    }
    u8::try_from(digits(&s)?)
        .ok()
        .filter(|d| (1..=31).contains(d))
}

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

/// Takes a line apart, without a list mark in front. An amount may hold commas itself.
pub fn parts(line: &str) -> Result<Line, Fault> {
    let mut line = line.trim();
    for mark in ["- ", "• ", "* "] {
        line = line.strip_prefix(mark).unwrap_or(line);
    }
    if let Some((number, rest)) = line.split_once(['.', ')']) {
        if digits(number).is_some() && number.len() <= 3 && rest.starts_with(' ') {
            line = rest.trim();
        }
    }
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
    fn an_amount_is_read_or_asked_about_and_never_guessed() {
        for (words, n) in [
            ("1500000", 1_500_000),
            ("1.500.000", 1_500_000),
            ("1,500,000", 1_500_000),
            ("Rp1.500.000", 1_500_000),
            ("Rp 1.500.000,-", 1_500_000),
            ("rp. 1.500.000,00", 1_500_000),
            ("IDR 750.000", 750_000),
            ("1,5jt", 1_500_000),
            ("1.5 juta", 1_500_000),
            ("1,25jt", 1_250_000),
            ("2jt", 2_000_000),
            ("500rb", 500_000),
            ("500 ribu", 500_000),
            ("750k", 750_000),
            ("1.500rb", 1_500_000),
            ("1500", 1_500),
        ] {
            assert_eq!(read_amount(words), Amount::One(n), "{words}");
        }
        for (words, a, b) in [
            ("1.500", 1_500, 1_500_000),
            ("Rp1,500", 1_500, 1_500_000),
            ("1,250jt", 1_250_000, 1_250_000_000),
        ] {
            assert_eq!(read_amount(words), Amount::Two(a, b), "{words}");
        }
        for words in [
            "",
            "abc",
            "1.5",
            "1.50.000",
            "1,500.000",
            "-5",
            "5 ratus",
            "1.500.000 lunas",
            "jt",
            "1,2345jt",
            "99999999999999999999jt",
        ] {
            assert_eq!(read_amount(words), Amount::Unreadable, "{words}");
        }
    }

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
