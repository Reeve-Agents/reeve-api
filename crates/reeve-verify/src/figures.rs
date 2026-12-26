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
    link: Regex,
    row: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| {
        let re = |p: &str| Regex::new(p).expect("fixed figure pattern");
        const ONES: &str = "one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety";
        Patterns {
            percent: re(r"(?i)\d+(?:[.,]\d+)?\s*(?:%|percent\b|persen\b|pct\b)"),
            currency: re(
                r"(?i)[$€£¥]\s*\d[\d.,]*|\b\d[\d.,]*\s*(?:dollars?|usd|eur|euros?|sgd|myr|idr|yen|pounds?)\b|\b(?:usd|eur|sgd|myr|idr)\s*\d[\d.,]*",
            ),
            words: re(&format!(
                r"(?i)\b(?:(?:{ONES}|hundred)(?:[\s-]+(?:and[\s-]+)?))+(?:thousand|million|billion|hundred|dollars?|euros?|rupiah)\b"
            )),
            link: re(
                r"(?i)\bhttps?://\S+|\bwww\.\S+|\b[a-z0-9][a-z0-9-]*(?:\.[a-z0-9-]+)*\.(?:com|id|net|org|co|io|me|ly|xyz|app|shop|store|site|online|info|biz|dev|link|page|my|sg)\b(?:/\S*)?",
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

/// Every figure of a text, in the order they stand. Two readings of the same place count once.
pub fn figures_in(text: &str) -> Vec<Figure> {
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
