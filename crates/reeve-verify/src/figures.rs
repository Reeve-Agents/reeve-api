//! Is there a figure in this text? (T-WF-953, BR-012). One reader for every place that has to say
//! whether Reeve can check what a text states: an amount in any spelling and in words, a percent, a
//! sum in another currency, a long row of digits (an account or a phone number), and a web address.
//!
//! It reads and says what it found. It decides nothing: the places that ask for it refuse the text,
//! or ask the owner, and a small number that is no price ("kamar 12", "jam 8", "3 hari lagi", "blok
//! B2") is not a figure. Texts of the program are scanned without their places (`{amount}`,
//! `{due_date}`): those are filled in from what the program knows.

use crate::amounts_in_text::{amounts_in, Is};
use regex::Regex;
use std::ops::Range;
use std::sync::OnceLock;

/// What a figure is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An amount of rupiah, by its form or in words.
    Money,
    /// "20%", "20 percent", "20 persen".
    Percent,
    /// Dollars, euros and the rest.
    Currency,
    /// A number of four digits or more that could be a price.
    Number,
    /// Eight digits or more in a row, or a long row with spaces or dashes: an account, a phone.
    Account,
    /// A web address, with or without `http`.
    Link,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Figure {
    /// As the owner wrote it.
    pub said: String,
    pub kind: Kind,
    /// Where it stands, in bytes.
    pub at: Range<usize>,
}

struct Patterns {
    percent: Regex,
    currency: Regex,
    words: Regex,
    slang: Regex,
    link: Regex,
    row: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| {
        let re = |p: &str| Regex::new(p).expect("fixed figure pattern");
        const CODES: &str = "usd|eur|sgd|myr|idr|rm|aud|hkd|gbp|jpy|krw|inr|thb|cny|rmb|php|vnd";
        const ONES: &str = "one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety";
        Patterns {
            percent: re(r"(?i)\d+(?:[.,]\d+)?\s*(?:%|percent\b|persen\b|pct\b)"),
            // Before or after the number: "RM5", "5 ringgit", "S$5", "USD 5", "5 baht".
            currency: re(&format!(
                r"(?i)[$€£¥₩₹฿]\s*\d[\d.,]*|\b\d[\d.,]*\s*(?:{CODES}|dollars?|dolar|euros?|yen|pounds?|ringgit|baht|yuan|won|rupees?)\b|\b(?:{CODES})\s*\d[\d.,]*"
            )),
            // What a price is called on the street: "gocap", "5 jeti", "ceban".
            slang: re(
                r"(?i)\b\d[\d.,]*\s*(?:jeti|jetong|rebu|ceban|goceng|gocap|goban|cepek|seceng|noceng|gopek)\b|\b(?:jeti|sejeti|jetong|ceban|goceng|gocap|goban|cepek|seceng|noceng|gopek|nopek)\b",
            ),
            words: re(&format!(
                r"(?i)\b(?:(?:{ONES}|hundred)(?:[\s-]+(?:and[\s-]+)?))+(?:thousand|million|billion|hundred|dollars?|euros?|rupiah)\b"
            )),
            link: re(
                r"(?i)\bhttps?://\S+|\bwww\.\S+|\b[a-z0-9][a-z0-9-]*(?:\.[a-z0-9-]+)*\.(?:com|id|net|org|co|io|me|ly|xyz|app|shop|store|site|online|info|biz|dev|link|page|my|sg|asia|top|vip|ee|gle|cc|tv|ws|club|live|life|world|tech|cloud|website|space|fun|icu|bio|mobi|pro|uk|au|jp|kr|cn|ru)\b(?:/\S*)?|\b(?:goo\.gl|is\.gd|rb\.gy|youtu\.be|lnkd\.in|t\.co|fb\.me|wa\.me|t\.me|s\.id|shp\.ee|bit\.ly|tinyurl\.com|linktr\.ee|forms\.gle|cutt\.ly|ow\.ly|shorturl\.at)/\S*",
            ),
            row: re(r"\b\d{8,}\b|\b\d{3,}(?:[ -]\d{2,}){2,}\b"),
        }
    })
}

fn digits_of(said: &str) -> usize {
    said.chars().filter(char::is_ascii_digit).count()
}

/// A year, as it stands in a date: 1900 to 2100, four digits and nothing else.
fn is_year(said: &str) -> bool {
    said.len() == 4
        && said
            .parse::<u32>()
            .is_ok_and(|y| (1900..=2100).contains(&y))
}

/// "2027-03-08": a day, and no figure.
fn is_date(said: &str) -> bool {
    let parts: Vec<&str> = said.split('-').collect();
    parts.len() == 3
        && parts[0].len() == 4
        && parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()))
}

/// The text with full-width digits and signs ("１５０００", "％", "．") as the plain ones, and for each
/// byte of the result the byte of the original where it came from (and one more for the end).
fn folded(text: &str) -> (String, Vec<usize>) {
    let mut out = String::with_capacity(text.len());
    let mut from = Vec::with_capacity(text.len() + 1);
    for (at, c) in text.char_indices() {
        let plain = match c {
            '\u{FF10}'..='\u{FF19}' => char::from_u32(c as u32 - 0xFF10 + '0' as u32),
            '\u{FF21}'..='\u{FF3A}' | '\u{FF41}'..='\u{FF5A}' => {
                char::from_u32(c as u32 - 0xFF01 + '!' as u32)
            }
            '\u{FF05}' => Some('%'),
            '\u{FF0E}' | '\u{3002}' => Some('.'),
            '\u{FF0C}' => Some(','),
            '\u{FF04}' => Some('$'),
            '\u{FF0F}' => Some('/'),
            '\u{FF1A}' => Some(':'),
            _ => None,
        }
        .unwrap_or(c);
        for _ in 0..plain.len_utf8() {
            from.push(at);
        }
        out.push(plain);
    }
    from.push(text.len());
    (out, from)
}

/// Every figure of a text, in the order they stand. Two readings of the same place count once.
pub fn figures_in(text: &str) -> Vec<Figure> {
    if text
        .chars()
        .any(|c| ('\u{FF01}'..='\u{FF5E}').contains(&c) || c == '\u{3002}')
    {
        let (plain, from) = folded(text);
        return found_in(&plain)
            .into_iter()
            .map(|f| {
                let at = from[f.at.start]..from[f.at.end];
                Figure {
                    said: text[at.clone()].trim().to_string(),
                    kind: f.kind,
                    at,
                }
            })
            .collect();
    }
    found_in(text)
}

fn found_in(text: &str) -> Vec<Figure> {
    let p = patterns();
    let mut found: Vec<Figure> = Vec::new();
    for f in amounts_in(text) {
        let kind = match f.is {
            Is::Money => Kind::Money,
            Is::Percent => Kind::Percent,
            Is::Number => {
                let digits = digits_of(&f.said);
                if digits >= 8 {
                    Kind::Account
                } else if digits >= 4 && !is_year(&f.said) {
                    Kind::Number
                } else {
                    continue;
                }
            }
        };
        found.push(Figure {
            said: f.said,
            kind,
            at: f.at,
        });
    }
    for (re, kind) in [
        (&p.percent, Kind::Percent),
        (&p.currency, Kind::Currency),
        (&p.slang, Kind::Money),
        (&p.words, Kind::Money),
        (&p.link, Kind::Link),
        (&p.row, Kind::Account),
    ] {
        for m in re.find_iter(text) {
            if is_date(m.as_str()) {
                continue;
            }
            found.push(Figure {
                said: m
                    .as_str()
                    .trim_end_matches(['.', ',', ')', '!', '?'])
                    .to_string(),
                kind,
                at: m.range(),
            });
        }
    }
    found.sort_by_key(|f| (f.at.start, std::cmp::Reverse(f.at.end)));
    let mut out: Vec<Figure> = Vec::new();
    for f in found {
        // What stands inside a figure that was already found is the same figure.
        if out.last().is_some_and(|last| f.at.start < last.at.end) {
            continue;
        }
        out.push(f);
    }
    out
}

/// True when the text states anything that Reeve cannot check.
pub fn has_figure(text: &str) -> bool {
    !figures_in(text).is_empty()
}
