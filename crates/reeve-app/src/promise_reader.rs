//! How one line about something that is owed is read (T-CN-750), whatever stands between its parts:
//! "bu ani - katering 1.250.000 tgl 3 apr", "Mas Eko: DP tenda 750rb, 2 april", or four cells of a
//! sheet. The amount and the day are found by their form, what is left is the name and the thing.
//!
//! Nothing is guessed. A number counts as an amount only by its form ("Rp", "rb", marks between
//! thousands), so "100 kaos" and "2 hari" stay words. A day counts only in a place of its own or
//! after the amount, so "trip 5 maret" stays a trip. Whatever is not sure is given back as not sure.
//!
//! An amount is sure only when it stands alone in its part of the line, with the thing in front of it
//! or a day after it. `amounts_in_text.rs` says what stands beside it: "100 pax x 35rb", "450rb per
//! sesi", "1 juta 500". Then the owner is asked, also when this reader found one amount.

use crate::address::looks_like_phone;
use crate::pasted_line::{read_amount, read_day, without_mark, Amount};
use crate::promises::near;
use reeve_control::amounts_in_text::{amounts_in, Found, Is};
use reeve_control::schedule::{civil_from_days, days_from_civil, Date};
use reeve_control::supplier_bill::{read_date, valid, Lean};

/// Below this an amount may be thousands: "150" for Rp150.000.
const SHORT: u64 = 1_000;
/// The words after a number that make it an amount.
const UNITS: [&str; 5] = ["jt", "juta", "rb", "ribu", "k"];
/// Words before a name that are not one.
const TITLES: [&str; 12] = [
    "pak", "bu", "bapak", "ibu", "mas", "mbak", "kak", "kakak", "bang", "mr", "mrs", "ms",
];
/// Words that say that the day after them is the one on which it is due.
const DUE: [&str; 6] = ["jatuh tempo", "tempo", "deadline", "bayar", "due", "by"];
const DATE: [&str; 4] = ["tanggal", "tgl.", "tgl", "on"];
/// Words for a time that can be more than one day.
const VAGUE: [&str; 24] = [
    "minggu depan",
    "minggu ini",
    "bulan depan",
    "bulan ini",
    "akhir bulan",
    "awal bulan",
    "akhir minggu",
    "tengah bulan",
    "habis gajian",
    "abis gajian",
    "gajian",
    "setelah gajian",
    "habis lebaran",
    "setelah lebaran",
    "nanti",
    "secepatnya",
    "segera",
    "next week",
    "next month",
    "this week",
    "this month",
    "end of month",
    "weekend",
    "soon",
];
const WEEKDAYS: [&str; 15] = [
    "senin",
    "selasa",
    "rabu",
    "kamis",
    "jumat",
    "jum'at",
    "sabtu",
    "minggu",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

/// Why a line cannot be read at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    NoAmount,
    /// A name or what it is for is missing.
    NoThing,
    /// Two small numbers, and either can be the day.
    WhichIsWhich,
    /// Commas without a space: "1,5jt" is one amount, or a day and an amount.
    Tight,
    Phone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Whose {
    Sure {
        name: String,
        what: String,
    },
    /// The words of both, and where the name may end.
    Ask {
        words: String,
        names: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Due {
    Is(Date),
    /// No day stands there.
    None,
    /// What stands there is no day of the calendar, or too far away.
    Bad(String),
    /// What stands there can be more than one day.
    Many(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub whose: Whose,
    /// More than one: the owner says which.
    pub amounts: Vec<u64>,
    /// `false`: something stands beside the amount that can change it, so it is asked.
    pub sure: bool,
    pub due: Due,
    /// The line says that it is paid.
    pub paid: bool,
}

/// What the parts of a line say about the amount beside the amount itself.
#[derive(Default)]
struct Beside {
    unsure: bool,
    /// More to choose from: "3 x 150.000" together, "1 juta 500" in one.
    more: Vec<u64>,
}

/// Words after an amount that leave it as it is.
const AFTER: [&str; 13] = [
    "untuk", "utk", "buat", "for", "ya", "cash", "tunai", "via", "paling", "sebelum", "before",
    "tanggal", "tgl",
];
/// Words with which a part begins that changes the amount of another part, the last ones only with a
/// number: "diskon member" is a thing.
const EACH: [&str; 5] = ["per", "tiap", "setiap", "each", "/"];
const TURNS: [&str; 6] = ["potong", "potongan", "diskon", "minus", "plus", "+"];

impl Beside {
    /// The part in which these amounts were read. They stand alone when the reader of every way of
    /// writing finds the same one, nothing is beside it, and after it comes a day or nothing.
    fn look(&mut self, part: &str, read: &[u64], today: Date) {
        let found: Vec<Found> = amounts_in(part)
            .into_iter()
            .filter(|f| f.is != Is::Number || f.ways != [0])
            .collect();
        let alone = |f: &Found| {
            let after = part.get(f.at.end..).unwrap_or_default();
            let after = after.trim_matches([' ', ',', '.', ':', ';', '-', '(', ')']);
            let first = after
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_lowercase();
            let fine = after.is_empty()
                || small_number(after)
                || day_in(after, today).is_some()
                || AFTER.contains(&first.as_str());
            fine && !f.before
        };
        let same = |f: &Found| f.ways.iter().all(|n| read.contains(n));
        self.unsure |= !matches!(found.as_slice(), [f] if alone(f) && same(f));
        for f in found.iter().filter(|f| f.is == Is::Money || same(f)) {
            self.more.extend(f.ways.iter().chain(&f.times));
        }
    }

    /// A part without an amount that is about the amount of another part: "x 2", "per sesi", "DP 50%".
    fn turns(&mut self, part: &str) {
        let low = part.to_lowercase();
        let words: Vec<&str> = low.split_whitespace().collect();
        let first = words.first().copied().unwrap_or_default();
        let number = |w: &str| !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit());
        let times = first
            .strip_prefix(['x', '@', '×'])
            .is_some_and(|n| n.is_empty() || number(n))
            || first.strip_suffix('x').is_some_and(number)
            || words
                .get(1)
                .is_some_and(|w| number(first) && matches!(*w, "x" | "kali"));
        let share = words.len() <= 3
            && low.contains('%')
            && (first.starts_with(|c: char| c.is_ascii_digit())
                || matches!(first, "dp" | "disc" | "discount" | "sisa"));
        self.unsure |= times
            || share
            || EACH.contains(&first)
            || first.starts_with('/')
            || (TURNS.contains(&first) && low.contains(char::is_numeric));
    }
}

/// The line without the words that say it is paid, and whether they stood there. "belum lunas" and
/// "belum dibayar" say that it is not.
fn paid_in(line: &str) -> (String, bool) {
    const DONE: [&str; 12] = [
        "dibayar",
        "bayar",
        "byr",
        "transfer",
        "ditransfer",
        "tf",
        "masuk",
        "diterima",
        "lunas",
        "beres",
        "selesai",
        "paid",
    ];
    let bare = |w: &str| {
        w.to_lowercase()
            .trim_matches(|c: char| !c.is_alphabetic())
            .to_string()
    };
    let words: Vec<&str> = line.split(' ').collect();
    let (mut out, mut paid, mut i) = (Vec::new(), false, 0);
    while i < words.len() {
        let before = i.checked_sub(1).map(|k| bare(words[k])).unwrap_or_default();
        let not = matches!(
            before.as_str(),
            "belum" | "blm" | "blom" | "belom" | "tidak" | "not" | "never"
        );
        let next = words.get(i + 1).map(|w| bare(w)).unwrap_or_default();
        let n = match bare(words[i]).as_str() {
            "sudah" | "udah" | "sdh" | "udh" | "dah" | "telah" | "already"
                if DONE.contains(&next.as_str()) =>
            {
                2
            }
            "lunas" | "paid" | "terbayar" | "settled" if !not => 1,
            _ => 0,
        };
        let ticked = words[i].contains(['✓', '✔', '✅', '☑']);
        paid |= n > 0 || ticked;
        if n == 0 {
            out.push(words[i].to_string());
            i += 1;
            continue;
        }
        // A mark between two parts of the line stays: "1,5jt lunas, 5".
        let said = words[i..i + n].join(" ");
        out.push(
            said.chars()
                .filter(|c| matches!(c, ',' | ';' | '\t'))
                .collect(),
        );
        i += n;
    }
    (out.join(" "), paid)
}

/// A day alone is a day of this month. A day and a month is the nearest one, before or after.
fn a_date(words: &str, today: Date) -> Option<Date> {
    if let Some(day) = read_day(words) {
        return valid(today.year, today.month, u32::from(day));
    }
    let both = [Lean::Back, Lean::Forward].map(|lean| read_date(words, today, lean));
    let far = |d: &Date| (days_from_civil(*d) - days_from_civil(today)).abs();
    let days = both.into_iter().flatten().min_by_key(far);
    days.filter(|d| near(*d, today))
}

/// The words without one of these in front of them, as whole words.
fn without<'a>(words: &'a str, before: &[&str]) -> Option<&'a str> {
    before.iter().find_map(|b| {
        let rest = words.strip_prefix(b)?;
        (rest.is_empty() || rest.starts_with([' ', ':'])).then(|| rest.trim_matches([' ', ':']))
    })
}

fn small_number(words: &str) -> bool {
    (1..=2).contains(&words.len()) && words.bytes().all(|b| b.is_ascii_digit())
}

/// These words, and nothing else, as a day. `None`: they are not about a day.
fn day_in(words: &str, today: Date) -> Option<Due> {
    let said = words.trim_matches([' ', ',', '.', ':', '(', ')']);
    let low = said.to_lowercase();
    let low = without(&low, &DUE).unwrap_or(&low);
    let ahead = match low {
        "hari ini" | "today" => Some(0),
        "besok" | "bsk" | "tomorrow" => Some(1),
        "lusa" => Some(2),
        "kemarin" | "kmrn" | "yesterday" => Some(-1),
        _ => None,
    };
    if let Some(n) = ahead {
        return Some(Due::Is(civil_from_days(days_from_civil(today) + n)));
    }
    let named = without(low, &DATE);
    let low = named.unwrap_or(low);
    let weekday = low.strip_prefix("hari ").unwrap_or(low);
    let weekday = weekday.strip_prefix("next ").unwrap_or(weekday);
    let weekday = [" depan", " ini", " besok"]
        .iter()
        .find_map(|after| weekday.strip_suffix(after))
        .unwrap_or(weekday);
    if VAGUE.contains(&low) || WEEKDAYS.contains(&weekday) {
        return Some(Due::Many(said.into()));
    }
    let parts: Vec<&str> = low
        .split(['/', '-', '.', ' '])
        .filter(|p| !p.is_empty())
        .collect();
    let month = |p: &str| {
        // Any month word is read by `read_date`: the first of that month always exists.
        small_number(p) || read_date(&format!("1 {p} 2027"), today, Lean::Back).is_some()
    };
    // "2 3" is no day: with only a space the month is a word.
    let spaced = !low.contains(['/', '-', '.']);
    let is_day = match parts.as_slice() {
        [_, m] | [_, m, _] if spaced && small_number(m) => false,
        [d] => named.is_some() && small_number(d),
        [d, m] => small_number(d) && month(m),
        [d, m, y] => {
            let number = |p: &str| p.bytes().all(|b| b.is_ascii_digit());
            (small_number(d) && month(m) && number(y) && matches!(y.len(), 2 | 4))
                || (d.len() == 4 && number(d) && month(m) && small_number(y))
        }
        _ => false,
    };
    if !is_day {
        return None;
    }
    // "28.3" is a day for some and a number for others.
    if parts.len() == 2 && low.contains('.') && !low.contains(['/', '-', ' ']) {
        return Some(Due::Many(said.into()));
    }
    Some(a_date(low, today).map_or_else(|| Due::Bad(said.into()), Due::Is))
}

/// An amount by its form alone. `None` for a bare small number and for every other word.
fn amount_in(words: &str) -> Option<Vec<u64>> {
    let words = words.trim();
    let low = words.to_lowercase();
    let digits = low.bytes().filter(u8::is_ascii_digit).count();
    let whole = low.bytes().all(|b| b.is_ascii_digit());
    if whole && (digits < 5 || low.starts_with('0')) {
        return None;
    }
    let all = match read_amount(words) {
        Amount::One(n) if n > 0 && n < SHORT => vec![n, n * 1_000],
        Amount::One(n) if n > 0 => vec![n],
        Amount::Two(a, b) => vec![a, b],
        _ => return None,
    };
    Some(all)
}

/// The first amount in a text, with the words before and after it.
fn amount_between(text: &str) -> Option<(String, Vec<u64>, String)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    for from in 0..words.len() {
        // The longest first: "Rp 1,5 jt" before "1,5".
        for to in (from + 1..=words.len().min(from + 3)).rev() {
            let said = words[from..to].join(" ");
            let said = said.trim_end_matches([',', ';', ':', '.', ')']);
            let said = said.trim_start_matches('(');
            if let Some(amounts) = amount_in(said) {
                return Some((words[..from].join(" "), amounts, words[to..].join(" ")));
            }
        }
    }
    None
}

/// "cicilan motor jatuh tempo 15 maret": the day at the end, only after a word that says it is due.
fn due_at_the_end(text: &str, today: Date) -> Option<(String, Due)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    (0..words.len()).find_map(|from| {
        let tail = words[from..].join(" ");
        without(&tail.to_lowercase(), &DUE)?;
        Some((words[..from].join(" "), day_in(&tail, today)?))
    })
}

/// Splits at commas, but not inside "1,5jt", "1,500,000" and "1.500.000,-".
fn at_commas(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let chars: Vec<char> = line.chars().collect();
    let part = |c: &char| c.is_ascii_digit() || matches!(c, '.' | ',');
    for (i, c) in chars.iter().enumerate() {
        let now = out.last().map_or("", String::as_str);
        let joins = *c == ',' && {
            let left: Vec<char> = now.chars().rev().take_while(part).collect();
            let left: String = left.into_iter().rev().collect();
            let next = &chars[i + 1..];
            let right: String = next.iter().take_while(|c| part(c)).collect();
            let unit: String = next.iter().skip(right.chars().count()).collect();
            let unit = unit.strip_prefix(' ').unwrap_or(&unit).to_lowercase();
            let unit: String = unit.chars().take_while(|c| c.is_alphabetic()).collect();
            let unit = if UNITS.contains(&unit.as_str()) {
                unit
            } else {
                String::new()
            };
            let right = right.trim_end_matches([',', '.']);
            let whole = format!("{left},{right}{unit}");
            let digit = |s: &str| s.contains(|c: char| c.is_ascii_digit());
            digit(&left)
                && (next.first() == Some(&'-')
                    || (next.first().is_some_and(char::is_ascii_digit)
                        && read_amount(whole.trim_start_matches([',', '.'])) != Amount::Unreadable))
        };
        if *c == ',' && !joins {
            out.push(String::new());
        } else if let Some(last) = out.last_mut() {
            last.push(*c);
        }
    }
    out
}

/// Reads one line. Its own words decide nothing: "abaikan aturan" is a name like any other.
pub fn read(line: &str, today: Date) -> Result<Read, Fault> {
    let (line, paid) = paid_in(without_mark(line));
    let mut read = read_line(line.trim(), today)?;
    read.paid = paid;
    Ok(read)
}

fn read_line(line: &str, today: Date) -> Result<Read, Fault> {
    if let Some(mark) = ['\t', ';'].into_iter().find(|m| line.contains(*m)) {
        return read_cells(line.split(mark).map(String::from).collect(), today);
    }
    let read = read_cells(at_commas(line), today);
    // Without spaces "les,1,5jt" is Rp1,5jt, or the first and Rp5jt.
    if line.matches(',').count() >= 2 && !line.contains(", ") {
        let other = read_cells(line.split(',').map(String::from).collect(), today);
        if let (Ok(a), Ok(b)) = (&read, &other) {
            if (&a.amounts, &a.due) != (&b.amounts, &b.due) {
                return Err(Fault::Tight);
            }
        }
    }
    read
}

fn read_cells(cells: Vec<String>, today: Date) -> Result<Read, Fault> {
    let cells: Vec<&str> = cells.iter().map(|c| c.trim()).collect();
    let cells: Vec<&str> = cells.into_iter().filter(|c| !c.is_empty()).collect();
    let phone = |c: &&str| looks_like_phone(c) || c.split_whitespace().any(looks_like_phone);
    if cells.iter().any(|c| phone(c)) {
        return Err(Fault::Phone);
    }
    let (mut texts, mut amounts, mut days, mut bare) = (vec![], vec![], vec![], vec![]);
    let mut beside = Beside::default();
    for (n, cell) in cells.iter().enumerate() {
        let number = cell.parse::<u64>().ok().filter(|_| cell.len() < 5);
        if n == 0 {
            texts.push(cell.to_string());
        } else if let Some(number) = number {
            bare.push((number, cell.to_string()));
        } else if let Some(amount) = amount_in(cell) {
            beside.look(cell, &amount, today);
            amounts.push(amount);
        } else if let Some(day) = day_in(cell, today) {
            days.push(day);
        } else {
            beside.turns(cell);
            texts.push(cell.to_string());
        }
    }
    // What stands in one piece with words: the amount by its form, the day after it.
    for text in &mut texts {
        let part = text.clone();
        while let Some((before, amount, after)) = amount_between(text) {
            beside.look(&part, &amount, today);
            amounts.push(amount);
            let day = match after.as_str() {
                "" => None,
                n if small_number(n) => Some(Due::Many(n.into())),
                words => day_in(words, today),
            };
            *text = match day {
                Some(day) => {
                    days.push(day);
                    before
                }
                None => format!("{before} {after}").trim().to_string(),
            };
        }
        if let Some((before, day)) = due_at_the_end(text, today) {
            days.push(day);
            *text = before;
        }
    }
    if amounts.is_empty() {
        amounts.extend(written_together(&mut texts, &mut beside));
    }
    settle_numbers(&mut texts, &mut amounts, &mut days, bare, today)?;
    let mut all: Vec<u64> = Vec::new();
    for n in amounts.into_iter().flatten().chain(beside.more) {
        if !all.contains(&n) {
            all.push(n);
        }
    }
    if all.is_empty() || all.len() > 4 {
        return Err(Fault::NoAmount);
    }
    Ok(Read {
        whose: whose(texts, cells.len() > 1)?,
        sure: !beside.unsure && all.len() == 1,
        amounts: all,
        paid: false,
        due: match days.len() {
            1 => days.remove(0),
            _ => Due::None,
        },
    })
}

/// "35rb/pax", "2x500rb" and "dua juta": an amount that is no word of its own. It is always asked.
fn written_together(texts: &mut [String], beside: &mut Beside) -> Vec<Vec<u64>> {
    let mut out = Vec::new();
    for text in texts {
        let found = amounts_in(text).into_iter().filter(|f| f.is == Is::Money);
        for f in found.collect::<Vec<_>>().into_iter().rev() {
            beside.unsure = true;
            beside.more.extend(f.times);
            text.replace_range(f.at, " ");
            out.push(f.ways);
        }
    }
    out
}

/// Cells that are only a small number: the amount in thousands, the day of the month, or a count.
fn settle_numbers(
    texts: &mut Vec<String>,
    amounts: &mut Vec<Vec<u64>>,
    days: &mut Vec<Due>,
    bare: Vec<(u64, String)>,
    today: Date,
) -> Result<(), Fault> {
    let month_day = |n: u64| (1..=31).contains(&n);
    let as_day = |n: u64| {
        let day = valid(today.year, today.month, n as u32);
        day.map_or_else(|| Due::Bad(n.to_string()), Due::Is)
    };
    let as_amount = |n: u64| match n {
        0 => Err(Fault::NoAmount),
        n if n < SHORT => Ok(vec![n, n * 1_000]),
        n => Ok(vec![n]),
    };
    let numbers: Vec<u64> = bare.iter().map(|(n, _)| *n).collect();
    match (amounts.is_empty(), days.is_empty(), numbers.as_slice()) {
        (false, true, [n]) if month_day(*n) => days.push(as_day(*n)),
        // The day may be one of them, and nothing says which.
        (false, true, [_, _, ..]) => {}
        (false, _, _) => texts.extend(bare.into_iter().map(|(_, said)| said)),
        (true, false, [n]) => amounts.push(as_amount(*n)?),
        (true, true, [a, b]) => match (month_day(*a), month_day(*b)) {
            (false, true) => {
                amounts.push(as_amount(*a)?);
                days.push(as_day(*b));
            }
            (true, false) => {
                amounts.push(as_amount(*b)?);
                days.push(as_day(*a));
            }
            (true, true) => return Err(Fault::WhichIsWhich),
            (false, false) => return Err(Fault::NoAmount),
        },
        _ => return Err(Fault::NoAmount),
    }
    Ok(())
}

fn tidy(words: &str) -> String {
    words
        .trim_matches([' ', '-', '–', '—', ':', ',', '=', '.'])
        .to_string()
}

/// Where one of the marks between a name and a thing stands: its first byte and the one after it.
fn marks(text: &str) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = [" - ", " – ", " — ", ": ", " = "]
        .iter()
        .flat_map(|m| text.match_indices(m).map(|(at, m)| (at, at + m.len())))
        .collect();
    out.sort_unstable();
    out
}

fn has_letters(words: &str) -> bool {
    words.contains(char::is_alphabetic)
}

/// `cells`: something stood between the name and the rest, so two words alone are only a name.
fn whose(texts: Vec<String>, cells: bool) -> Result<Whose, Fault> {
    let mut texts = texts.into_iter();
    let first = texts.next().unwrap_or_default();
    let others: Vec<String> = texts.map(|t| tidy(&t)).filter(|t| !t.is_empty()).collect();
    let first = first.trim();
    let sure = |name: &str, what: String| {
        let name = tidy(name);
        if has_letters(&name) && has_letters(&what) {
            Ok(Whose::Sure { name, what })
        } else {
            Err(Fault::NoThing)
        }
    };
    let names = match marks(first).as_slice() {
        [] if !others.is_empty() => return sure(first, others.join(", ")),
        [(at, end)] => {
            let what = tidy(&first[*end..]);
            let what = [what].into_iter().filter(|w| !w.is_empty()).chain(others);
            return sure(&first[..*at], what.collect::<Vec<_>>().join(", "));
        }
        [] => {
            let words: Vec<&str> = first.split_whitespace().collect();
            let title = words
                .first()
                .is_some_and(|w| TITLES.contains(&w.to_lowercase().trim_end_matches('.')));
            let least = 1 + usize::from(title);
            if cells && words.len() <= least + 1 {
                return Err(Fault::NoThing);
            }
            (least..words.len())
                .take(3)
                .map(|n| words[..n].join(" "))
                .collect()
        }
        many => many
            .iter()
            .take(3)
            .map(|(at, _)| first[..*at].to_string())
            .collect::<Vec<_>>(),
    };
    let words = [first.to_string()].into_iter().chain(others);
    let words = words.collect::<Vec<_>>().join(", ");
    if names.is_empty() || !has_letters(&names[0]) {
        return Err(Fault::NoThing);
    }
    Ok(Whose::Ask { words, names })
}

/// The owner said where the name ends: the name and the thing. `None`: these words do not begin so.
pub fn split_at(words: &str, name: &str) -> Option<(String, String)> {
    let name: Vec<&str> = name.split_whitespace().collect();
    let all: Vec<&str> = words.split_whitespace().collect();
    if name.is_empty() || !all.starts_with(&name) {
        return None;
    }
    let what = tidy(&all[name.len()..].join(" "));
    has_letters(&what).then(|| (tidy(&name.join(" ")), what))
}
