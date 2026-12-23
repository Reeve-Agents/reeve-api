//! Days and times in plain words, in Jakarta time.

use crate::api::{Tongue, When};
use crate::plan::{month_word, Both};
use reeve_control::schedule::{wib_day, Date};
use reeve_verify::Lang;

pub fn lang(tongue: Tongue) -> Lang {
    match tongue {
        Tongue::En => Lang::English,
        Tongue::Id => Lang::Indonesian,
    }
}

/// The one of two texts for this language.
pub fn pick<'a>(tongue: Tongue, en: &'a str, id: &'a str) -> &'a str {
    match tongue {
        Tongue::En => en,
        Tongue::Id => id,
    }
}

const DAYS: [(&str, &str); 7] = [
    // 1 January 1970 was a Thursday.
    ("Thursday", "Kamis"),
    ("Friday", "Jumat"),
    ("Saturday", "Sabtu"),
    ("Sunday", "Minggu"),
    ("Monday", "Senin"),
    ("Tuesday", "Selasa"),
    ("Wednesday", "Rabu"),
];

/// "Friday 29 January".
pub fn day(at: u64, tongue: Tongue) -> When {
    let (date, _) = wib_day(at);
    let name = DAYS[((at + 7 * 3_600) / 86_400 % 7) as usize];
    let text = format!(
        "{} {} {}",
        pick(tongue, name.0, name.1),
        date.day,
        month_word(date.month, lang(tongue))
    );
    When { at, text }
}

/// "08:00".
pub fn clock(at: u64) -> String {
    let (_, seconds) = wib_day(at);
    format!("{:02}:{:02}", seconds / 3_600, seconds % 3_600 / 60)
}

/// "Friday 29 January, 08:00".
pub fn moment(at: u64, tongue: Tongue) -> When {
    let mut when = day(at, tongue);
    when.text = format!("{}, {}", when.text, clock(at));
    when
}

/// Both languages at once, for a text that is saved.
pub fn both(write: impl Fn(Tongue) -> String) -> Both {
    Both {
        en: write(Tongue::En),
        id: write(Tongue::Id),
    }
}

/// The Unix time at which a Jakarta day starts.
pub fn start_of(date: Date) -> u64 {
    // Howard Hinnant's day count, the inverse of `wib_day`.
    let y = date.year - i64::from(date.month <= 2);
    let era = y.div_euclid(400);
    let year = y.rem_euclid(400);
    let month = (i64::from(date.month) + 9) % 12;
    let of_year = (153 * month + 2) / 5 + i64::from(date.day) - 1;
    let days = era * 146_097 + year * 365 + year / 4 - year / 100 + of_year - 719_468;
    u64::try_from(days * 86_400 - 7 * 3_600).unwrap_or(0)
}

/// `08:30` as minutes after midnight.
pub fn minutes(time: &str) -> Option<u16> {
    let (h, m) = time.split_once(':')?;
    let part = |s: &str, below: u16| {
        (s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u16>().ok())
            .flatten()
            .filter(|n| *n < below)
    };
    Some(part(h, 24)? * 60 + part(m, 60)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_times_are_the_ones_of_a_calendar() {
        // `date -r 1801184400` in Jakarta: Friday 29 January 2027, 08:00.
        assert_eq!(
            moment(1_801_184_400, Tongue::En).text,
            "Friday 29 January, 08:00"
        );
        assert_eq!(
            moment(1_801_184_400, Tongue::Id).text,
            "Jumat 29 Januari, 08:00"
        );
        for at in (86_400..4_000_000_000u64).step_by(86_400 * 13 + 3_601) {
            let (date, seconds) = wib_day(at);
            assert_eq!(start_of(date) + u64::from(seconds), at);
        }
    }

    #[test]
    fn a_time_is_two_digits_and_two_digits() {
        assert_eq!(minutes("08:30"), Some(510));
        for wrong in ["8:30", "24:00", "08:60", "0830", "08:3a", "", "+8:30"] {
            assert_eq!(minutes(wrong), None, "{wrong}");
        }
    }
}
