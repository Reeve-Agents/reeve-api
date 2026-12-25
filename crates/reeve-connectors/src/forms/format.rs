//! What a number in a sheet file is (T-CN-756, step 3): a day, a day with a time, a percent, or
//! only a number. The file does not say it in the cell: it says it in the style of the cell, as a
//! number format. This part reads that format, and turns a serial number into a day by whole
//! numbers, never by a guess.
//!
//! The digits of a number are the digits of the file. Nothing here makes a number longer, shorter
//! or into `e+17`: a number is kept as text, and what is made from it (a day, a percent) stands
//! beside it.

/// What a number format makes of a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    /// A number: with or without a currency, thousands, decimals, an exponent.
    Plain,
    /// `0%`, `0.00%`.
    Percent,
    /// A day, a time of day, or both. `date`: it has a year, a month or a day; `time`: it has an
    /// hour, a minute or a second.
    Moment { date: bool, time: bool },
    /// A format that this part does not understand, or one that stands for something else (a time
    /// that counts hours past 24, a text, an era in another calendar). The number stays a number,
    /// with a mark.
    Unsure,
}

/// The built-in format of a number, by its code (ECMA-376 18.8.30), and the codes that are days in
/// a language of their own (27 to 36 and 50 to 58). `None`: the code is not one that is defined.
pub(super) fn builtin(id: u32) -> Option<Shape> {
    let moment = |date, time| Some(Shape::Moment { date, time });
    match id {
        0..=4 | 37..=44 => Some(Shape::Plain),
        9 | 10 => Some(Shape::Percent),
        // `0.00E+00`, `# ?/?`, `# ??/??`, `##0.0E+0`: numbers
        11..=13 | 48 => Some(Shape::Plain),
        14..=17 | 27..=31 | 36 | 50..=58 => moment(true, false),
        18..=21 | 45 | 47 => moment(false, true),
        22 | 32..=35 => moment(true, true),
        // `[h]:mm:ss`: hours that go past 24 are not a time of day.
        46 => Some(Shape::Unsure),
        // `@`: the number of a cell that is formatted as text.
        49 => Some(Shape::Plain),
        _ => None,
    }
}

/// What a format code makes of a number. Looks at the first part of the code (the one for numbers
/// above zero), and at nothing that is in quotes, in brackets (colours, conditions, currency and
/// language) or after a backslash.
pub(super) fn classify(code: &str) -> Shape {
    let mut plain = String::new();
    let mut percent = false;
    let mut elapsed = false;
    let mut chars = code.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            ';' => break,
            '"' => {
                // A text. A closing quote that is not there ends the code: it cannot be read.
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some(_) => {}
                        None => return Shape::Unsure,
                    }
                }
            }
            '\\' | '_' | '*' => {
                chars.next();
            }
            '[' => {
                let mut inside = String::new();
                loop {
                    match chars.next() {
                        Some(']') => break,
                        Some(c) => inside.push(c),
                        None => return Shape::Unsure,
                    }
                }
                // `[h]`, `[mm]`, `[ss]` count hours, minutes or seconds past their end.
                let bare = inside.to_ascii_lowercase();
                if !bare.is_empty() && bare.chars().all(|c| matches!(c, 'h' | 'm' | 's')) {
                    elapsed = true;
                }
            }
            '%' => percent = true,
            c => plain.push(c.to_ascii_lowercase()),
        }
    }
    if elapsed {
        return Shape::Unsure;
    }
    // Words that are not days: the general format, am and pm, and the e of an exponent.
    let plain = plain
        .replace("general", "")
        .replace("am/pm", "")
        .replace("a/p", "");
    let mut letters = String::new();
    let bytes: Vec<char> = plain.chars().collect();
    for (at, &c) in bytes.iter().enumerate() {
        if c == 'e' && matches!(bytes.get(at + 1), Some('+' | '-')) {
            continue;
        }
        if c.is_ascii_alphabetic() {
            letters.push(c);
        }
    }
    if letters.is_empty() {
        return if percent {
            Shape::Percent
        } else {
            Shape::Plain
        };
    }
    if percent
        || letters
            .chars()
            .any(|c| !matches!(c, 'y' | 'd' | 'm' | 'h' | 's'))
    {
        return Shape::Unsure;
    }
    // An `m` after an `h` or before an `s` is a minute; any other is a month.
    let order: Vec<char> = {
        let mut runs: Vec<char> = Vec::new();
        for c in letters.chars() {
            if runs.last() != Some(&c) {
                runs.push(c);
            }
        }
        runs
    };
    let (mut date, mut time) = (false, false);
    for (at, &c) in order.iter().enumerate() {
        match c {
            'y' | 'd' => date = true,
            'h' | 's' => time = true,
            _ => {
                let minute = at.checked_sub(1).is_some_and(|b| order[b] == 'h')
                    || order.get(at + 1) == Some(&'s');
                if minute {
                    time = true;
                } else {
                    date = true;
                }
            }
        }
    }
    Shape::Moment { date, time }
}

// ---- numbers as text ----

/// The parts of a number as the file writes it: sign, digits before and after the point, and the
/// exponent. `None`: it is not a number (`abc`, `1.2.3`, `1e`, `0x10`, `NaN`, `inf`).
pub(super) struct Digits<'a> {
    pub negative: bool,
    pub whole: &'a str,
    pub fraction: &'a str,
    pub exponent: i32,
}

pub(super) fn digits(text: &str) -> Option<Digits<'_>> {
    let text = text.trim();
    let (negative, rest) = match text.as_bytes().first()? {
        b'-' => (true, &text[1..]),
        b'+' => (false, &text[1..]),
        _ => (false, text),
    };
    let (mantissa, exponent) = match rest.find(['e', 'E']) {
        Some(at) => {
            let (m, e) = (&rest[..at], &rest[at + 1..]);
            let e = e.strip_prefix('+').unwrap_or(e);
            // Up to three digits, as `E+017` of some programs, and no more than a sheet can hold.
            if e.trim_start_matches('-').is_empty()
                || !e
                    .trim_start_matches('-')
                    .bytes()
                    .all(|b| b.is_ascii_digit())
                || e.len() > 6
            {
                return None;
            }
            (m, e.parse::<i32>().ok()?)
        }
        None => (rest, 0),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let all_digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if (whole.is_empty() && fraction.is_empty()) || !all_digits(whole) || !all_digits(fraction) {
        return None;
    }
    Some(Digits {
        negative,
        whole,
        fraction,
        exponent,
    })
}

impl Digits<'_> {
    /// How many digits stand before the point once the exponent is applied.
    pub fn before_the_point(&self) -> i64 {
        let whole = self.whole.trim_start_matches('0').len() as i64;
        if whole > 0 {
            whole + i64::from(self.exponent)
        } else {
            let zeros = self.fraction.len() - self.fraction.trim_start_matches('0').len();
            if zeros == self.fraction.len() {
                0
            } else {
                i64::from(self.exponent) - zeros as i64
            }
        }
    }

    /// More digits before the point than a sheet program keeps exactly: 15. A number of 18 digits
    /// has lost the last ones in the file, and nobody can say which. A number with many digits
    /// after the point (`0.30000000000000004`) is only what a division leaves; it is not this.
    pub fn too_long(&self) -> bool {
        self.before_the_point() > 15
    }
}

/// The errors that a sheet shows in a cell.
const SHEET_ERRORS: [&str; 11] = [
    "#NULL!",
    "#DIV/0!",
    "#VALUE!",
    "#REF!",
    "#NAME?",
    "#NUM!",
    "#N/A",
    "#SPILL!",
    "#CALC!",
    "#GETTING_DATA",
    "#FIELD!",
];

/// What a value of a csv file is, from its form alone. A day stays a text; so does a number with
/// a comma or with more than one dot (which of them is the point is asked later, once, with two
/// examples), a number with a zero in front (an identifier, as a phone number is), and everything
/// that has words in it.
pub(super) fn csv_kind(text: &str) -> super::sheet::CellKind {
    use super::sheet::CellKind;
    let t = text.trim();
    if SHEET_ERRORS.contains(&t) {
        return CellKind::SheetError;
    }
    if t.eq_ignore_ascii_case("true") {
        return CellKind::YesNo(true);
    }
    if t.eq_ignore_ascii_case("false") {
        return CellKind::YesNo(false);
    }
    if t.len() > 1 && t.starts_with('=') {
        return CellKind::Formula;
    }
    if let Some(number) = t.strip_suffix('%') {
        // `10%`, `12.5%`: the form of the file, as it is.
        if digits(number).is_some_and(|d| d.exponent == 0) && !number.contains(['e', 'E']) {
            return CellKind::Percent(t.to_string());
        }
        return CellKind::Text;
    }
    let Some(d) = digits(t) else {
        return CellKind::Text;
    };
    // A zero in front of other digits: an identifier, not an amount.
    let unsigned = t.trim_start_matches(['-', '+']);
    if unsigned.len() > 1 && unsigned.starts_with('0') && !unsigned.starts_with("0.") {
        return CellKind::Text;
    }
    if d.too_long() {
        CellKind::LongNumber
    } else {
        CellKind::Number
    }
}

/// The same number a hundred times as large, in the digits of the file: `0.1` is `10`, `0.125` is
/// `12.5`, `1.5e-3` is `0.15`. No arithmetic on numbers with a point: the point moves.
pub(super) fn percent_of(text: &str) -> Option<String> {
    let d = digits(text)?;
    let shift = i64::from(d.exponent) + 2;
    let all = format!("{}{}", d.whole, d.fraction);
    let point = d.whole.len() as i64 + shift;
    if !(-400..=400).contains(&point) {
        return None;
    }
    let (mut int, mut frac) = if point <= 0 {
        (
            String::from("0"),
            format!("{}{}", "0".repeat((-point) as usize), all),
        )
    } else if point as usize >= all.len() {
        (
            format!("{all}{}", "0".repeat(point as usize - all.len())),
            String::new(),
        )
    } else {
        (
            all[..point as usize].to_string(),
            all[point as usize..].to_string(),
        )
    };
    int = int.trim_start_matches('0').to_string();
    if int.is_empty() {
        int.push('0');
    }
    frac = frac.trim_end_matches('0').to_string();
    let mut out = String::new();
    let zero = int == "0" && frac.is_empty();
    if d.negative && !zero {
        out.push('-');
    }
    out.push_str(&int);
    if !frac.is_empty() {
        out.push('.');
        out.push_str(&frac);
    }
    out.push('%');
    Some(out)
}

// ---- days ----

/// Whole days from 1970-01-01 to a day of the calendar (proleptic Gregorian), and back.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// The last serial number that is a day of the year 9999.
const LAST_1900: i64 = 2_958_465;
const LAST_1904: i64 = 2_957_003;

/// The whole days of a serial number, and the seconds into the day of the part after the point.
/// A time that rounds to the end of the day is the start of the next one. `None`: not a number that
/// a sheet can hold as a day (negative, or past the year 9999, or not finite).
pub(super) fn parts(number: &Digits<'_>) -> Option<(i64, u32)> {
    if number.negative {
        return None;
    }
    let text = format!(
        "{}.{}e{}",
        if number.whole.is_empty() {
            "0"
        } else {
            number.whole
        },
        if number.fraction.is_empty() {
            "0"
        } else {
            number.fraction
        },
        number.exponent
    );
    let value: f64 = text.parse().ok()?;
    if !value.is_finite() || value >= (LAST_1900 + 1) as f64 {
        return None;
    }
    let mut whole = value.floor() as i64;
    let mut seconds = ((value - value.floor()) * 86_400.0).round() as u32;
    if seconds >= 86_400 {
        whole += 1;
        seconds = 0;
    }
    Some((whole, seconds))
}

/// The day of a whole serial number, in the calendar of 1900 (with its false 29 February, the
/// serial number 60, which is shown as that false day, because that is what the sheet shows) or of
/// 1904. `None`: not a day that a sheet can hold.
pub(super) fn day(whole: i64, calendar_1904: bool) -> Option<String> {
    let (y, m, d) = if calendar_1904 {
        if !(0..=LAST_1904).contains(&whole) {
            return None;
        }
        civil_from_days(days_from_civil(1904, 1, 1) + whole)
    } else {
        match whole {
            1..=59 => civil_from_days(days_from_civil(1899, 12, 31) + whole),
            60 => (1900, 2, 29),
            61..=LAST_1900 => civil_from_days(days_from_civil(1899, 12, 30) + whole),
            _ => return None,
        }
    };
    Some(format!("{y:04}-{m:02}-{d:02}"))
}

/// `10:20`, or `10:20:05` when there are seconds.
pub(super) fn clock(seconds: u32) -> String {
    let (h, m, s) = (seconds / 3_600, seconds / 60 % 60, seconds % 60);
    if s == 0 {
        format!("{h:02}:{m:02}")
    } else {
        format!("{h:02}:{m:02}:{s:02}")
    }
}

/// A day and a time as a sheet program of the strict form writes them: `2026-12-26`,
/// `2026-12-26T10:20:00`, with a `Z` or fractions of a second that are zero. `None`: it is not that.
pub(super) fn iso(text: &str) -> Option<(String, Option<String>)> {
    let text = text.trim();
    let (day, time) = match text.split_once('T') {
        Some((d, t)) => (d, Some(t.trim_end_matches('Z'))),
        None => (text, None),
    };
    let mut parts = day.split('-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || y.len() != 4 || m.len() != 2 || d.len() != 2 {
        return None;
    }
    let (y, m, d): (i64, i64, i64) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    if !(1..=12).contains(&m) || d < 1 || civil_from_days(days_from_civil(y, m, d)) != (y, m, d) {
        return None;
    }
    let day = format!("{y:04}-{m:02}-{d:02}");
    let Some(time) = time else {
        return Some((day, None));
    };
    let (clock, fraction) = time.split_once('.').unwrap_or((time, ""));
    if !fraction.bytes().all(|b| b == b'0') {
        return None;
    }
    let mut p = clock.split(':');
    let (h, mi) = (p.next()?, p.next()?);
    let s = p.next().unwrap_or("00");
    if p.next().is_some() || [h, mi, s].iter().any(|x| x.len() != 2) {
        return None;
    }
    let (h, mi, s): (u32, u32, u32) = (h.parse().ok()?, mi.parse().ok()?, s.parse().ok()?);
    if h > 23 || mi > 59 || s > 59 {
        return None;
    }
    Some((day, Some(self::clock(h * 3_600 + mi * 60 + s))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(serial: &str, calendar_1904: bool) -> Option<String> {
        let (whole, seconds) = parts(&digits(serial)?)?;
        let day = day(whole, calendar_1904)?;
        Some(if seconds > 0 {
            format!("{day} {}", clock(seconds))
        } else {
            day
        })
    }

    #[test]
    fn serial_numbers_are_days_in_both_calendars() {
        assert_eq!(at("46382", false).as_deref(), Some("2026-12-26"));
        assert_eq!(
            at("46382.43055555555", false).as_deref(),
            Some("2026-12-26 10:20")
        );
        assert_eq!(
            at("46023.00005787037", false).as_deref(),
            Some("2026-01-01 00:00:05")
        );
        assert_eq!(at("44920", true).as_deref(), Some("2026-12-26"));
        // The first day, the day before the false one, the false one, the day after it.
        assert_eq!(at("1", false).as_deref(), Some("1900-01-01"));
        assert_eq!(at("59", false).as_deref(), Some("1900-02-28"));
        assert_eq!(at("60", false).as_deref(), Some("1900-02-29"));
        assert_eq!(at("61", false).as_deref(), Some("1900-03-01"));
        assert_eq!(at("0", true).as_deref(), Some("1904-01-01"));
        assert_eq!(at("36526", false).as_deref(), Some("2000-01-01"));
        assert_eq!(at("2958465", false).as_deref(), Some("9999-12-31"));
        assert_eq!(at("2957003", true).as_deref(), Some("9999-12-31"));
        // Not days.
        for (n, c) in [
            ("0", false),
            ("-1", false),
            ("2958466", false),
            ("2957004", true),
            ("1e300", false),
        ] {
            assert_eq!(at(n, c), None, "{n}");
        }
        // A time that rounds to the end of the day is the next day.
        assert_eq!(at("46382.9999999999", false).as_deref(), Some("2026-12-27"));
    }

    #[test]
    fn formats_are_read_by_what_is_not_in_quotes() {
        let moment = |date, time| Shape::Moment { date, time };
        for (code, want) in [
            ("General", Shape::Plain),
            ("0", Shape::Plain),
            ("#,##0.00", Shape::Plain),
            ("\"Rp\"#,##0", Shape::Plain),
            ("[$Rp-421]\\ #,##0.00", Shape::Plain),
            ("#,##0\\ \"hari\"", Shape::Plain),
            ("\"d-m-y\"0", Shape::Plain),
            ("0.00E+00", Shape::Plain),
            ("#,##0_);[Red](#,##0)", Shape::Plain),
            ("0%", Shape::Percent),
            ("0.00%;-0.00%", Shape::Percent),
            ("yyyy-mm-dd", moment(true, false)),
            ("dd/mm/yyyy", moment(true, false)),
            ("DD/MM/YYYY", moment(true, false)),
            ("yyyy\\-mm\\-dd", moment(true, false)),
            ("[$-409]d\\-mmm\\-yy;@", moment(true, false)),
            ("yyyy-mm-dd h:mm:ss", moment(true, true)),
            ("dd/mm/yyyy hh:mm", moment(true, true)),
            ("h:mm", moment(false, true)),
            ("h:mm:ss AM/PM", moment(false, true)),
            ("mm:ss", moment(false, true)),
            ("mmm-yy", moment(true, false)),
            ("mm", moment(true, false)),
            ("[h]:mm:ss", Shape::Unsure),
            ("[mm]:ss", Shape::Unsure),
            ("\"unclosed", Shape::Unsure),
            ("0 rp", Shape::Unsure),
            ("yyyy 0%", Shape::Unsure),
        ] {
            assert_eq!(classify(code), want, "{code}");
        }
    }

    #[test]
    fn built_in_codes_are_days_numbers_or_not_defined() {
        assert_eq!(
            builtin(14),
            Some(Shape::Moment {
                date: true,
                time: false
            })
        );
        assert_eq!(
            builtin(22),
            Some(Shape::Moment {
                date: true,
                time: true
            })
        );
        assert_eq!(
            builtin(20),
            Some(Shape::Moment {
                date: false,
                time: true
            })
        );
        assert_eq!(builtin(9), Some(Shape::Percent));
        assert_eq!(builtin(3), Some(Shape::Plain));
        assert_eq!(builtin(46), Some(Shape::Unsure));
        assert_eq!(builtin(23), None);
        assert_eq!(builtin(164), None);
    }

    #[test]
    fn numbers_keep_their_digits_and_long_ones_are_known() {
        let long = |t: &str| digits(t).unwrap().too_long();
        assert!(!long("1500000.5") && !long("-2000") && !long("0.1") && !long("123456789012345"));
        assert!(long("1234567890123456") && long("576012345678901234"));
        // Many digits after the point are a division, not an identifier.
        assert!(
            !long("46382.43055555555")
                && !long("0.30000000000000004")
                && !long("0.1234567890123456")
        );
        // As the programs write them: `e+17`, `E+017`, and 15 digits that stand for 18.
        assert!(long("5.760123456789012e+17") && long("5.76012345678901E+017"));
        assert!(!long("1.5e3") && !long("1E-5"));
        assert!(digits("abc").is_none() && digits("1.2.3").is_none() && digits("1e").is_none());
        assert!(digits("NaN").is_none() && digits("inf").is_none() && digits("").is_none());
        assert!(digits("0x10").is_none() && digits("1 2").is_none() && digits(".").is_none());
    }

    #[test]
    fn a_csv_value_is_known_by_its_form_and_a_day_stays_text() {
        use crate::forms::sheet::CellKind::*;
        for (text, want) in [
            ("1500000", Number),
            ("-2000", Number),
            ("1500000.5", Number),
            ("0", Number),
            ("0.5", Number),
            ("1E+3", Number),
            ("576012345678901234", LongNumber),
            ("5.760123456789012e+17", LongNumber),
            ("10%", Percent("10%".into())),
            ("12.5%", Percent("12.5%".into())),
            ("TRUE", YesNo(true)),
            ("false", YesNo(false)),
            ("#REF!", SheetError),
            ("#N/A", SheetError),
            ("#DIV/0!", SheetError),
            ("=SUM(A1:A3)", Formula),
            ("2026-12-26", Text),
            ("26/12/2026", Text),
            ("2026-12-26 10:20", Text),
            ("1.500.000", Text),
            ("1,5", Text),
            ("Rp35.000", Text),
            ("081234567890", Text),
            ("00123", Text),
            ("abc", Text),
            ("", Text),
            ("=", Text),
            ("%", Text),
            ("1e", Text),
        ] {
            assert_eq!(csv_kind(text), want, "{text:?}");
        }
    }

    #[test]
    fn a_percent_moves_the_point_and_keeps_the_digits() {
        for (n, p) in [
            ("0.1", "10%"),
            ("0", "0%"),
            ("0.125", "12.5%"),
            ("1", "100%"),
            ("-0.05", "-5%"),
            ("0.0001", "0.01%"),
            ("1.5e-3", "0.15%"),
            ("12", "1200%"),
            ("0.333333333333333", "33.3333333333333%"),
        ] {
            assert_eq!(percent_of(n).unwrap(), p, "{n}");
        }
        // Digits that a number holds are all there when the point moves past them.
        let big = percent_of("5.76012345678901E+017").unwrap();
        assert_eq!(big, "57601234567890100000%");
        assert!(percent_of("abc").is_none());
    }

    #[test]
    fn a_day_in_the_strict_form_is_read_or_left() {
        assert_eq!(iso("2026-12-26"), Some(("2026-12-26".into(), None)));
        assert_eq!(
            iso("2026-12-26T10:20:00"),
            Some(("2026-12-26".into(), Some("10:20".into())))
        );
        assert_eq!(
            iso("2026-12-26T10:20:05.000Z"),
            Some(("2026-12-26".into(), Some("10:20:05".into())))
        );
        for bad in [
            "2026-02-30",
            "2026-13-01",
            "26-12-2026",
            "2026-12-26T25:00",
            "2026-12-26T10:20:00.5",
            "x",
            "2026-12-26 10:20",
        ] {
            assert_eq!(iso(bad), None, "{bad}");
        }
    }
}
