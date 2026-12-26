//! A money line, and the file of one import: the head on the first line, then one line for each
//! money line, all of it plain JSON that opens without Reeve.
//!
//! **No buyer.** No field is for a person. A name, a phone number, an address, an email or a note is
//! dropped by the reader (T-CN-757). What still looks like a phone number, an identity number or an
//! email is left out by [`super::buyers`] before anything is written, and a file whose order numbers
//! are of buyers is refused.

use super::buyers::holds_buyer;
use crate::schedule::{days_in_month, Date};
use reeve_connectors::forms::sheet::parse_reference;
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt;

/// The form of the file. A newer one is not read.
pub const FORMAT: u32 = 1;
/// 100,000 rows of a file, each with a sale and a handful of fees.
pub const MAX_LINES: usize = 600_000;
/// The largest amount, as for the lists.
pub const MAX_AMOUNT: u64 = 100_000_000_000;
const MAX_CODE: usize = 40;
const MAX_ORDER: usize = 80;
const MAX_THING: usize = 200;
const MAX_CELL: usize = 120;
const MAX_CELLS: usize = 200;

/// What a line is. The kind says the direction: an amount is never negative.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Sale,
    /// Paid before the work was done. It becomes a sale only when the work was done.
    Deposit,
    Refund,
    PlatformFee,
    Shipping,
    Voucher,
    /// Read from the file, never computed.
    TaxWithheld,
    Ad,
    Cost,
    OtherIn,
    OtherOut,
    /// Less was paid out than the lines of the payout say.
    Difference,
    /// More was paid out than the lines of the payout say.
    DifferenceMore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    In,
    Out,
}

impl Kind {
    pub const ALL: [Kind; 13] = [
        Kind::Sale,
        Kind::Deposit,
        Kind::Refund,
        Kind::PlatformFee,
        Kind::Shipping,
        Kind::Voucher,
        Kind::TaxWithheld,
        Kind::Ad,
        Kind::Cost,
        Kind::OtherIn,
        Kind::OtherOut,
        Kind::Difference,
        Kind::DifferenceMore,
    ];

    pub fn way(self) -> Way {
        match self {
            Kind::Sale | Kind::Deposit | Kind::OtherIn | Kind::DifferenceMore => Way::In,
            _ => Way::Out,
        }
    }
}

/// A day that exists, written `2026-12-03`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Day {
    year: u16,
    month: u8,
    day: u8,
}

impl Day {
    /// `None` for a day that is not on the calendar, or outside 2000 to 2100.
    pub fn new(d: Date) -> Option<Day> {
        let real = (2000..=2100).contains(&d.year)
            && (1..=12).contains(&d.month)
            && (1..=days_in_month(d.year, d.month)).contains(&d.day);
        real.then_some(Day {
            year: d.year as u16,
            month: d.month as u8,
            day: d.day as u8,
        })
    }

    pub fn date(self) -> Date {
        Date {
            year: self.year.into(),
            month: self.month.into(),
            day: self.day.into(),
        }
    }
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.date().fmt(f)
    }
}

impl From<Day> for String {
    fn from(d: Day) -> String {
        d.to_string()
    }
}

impl TryFrom<String> for Day {
    type Error = &'static str;

    fn try_from(s: String) -> Result<Day, &'static str> {
        let mut parts = s.splitn(3, '-').map(|p| p.parse::<u32>().ok());
        let mut next = || parts.next().flatten();
        let read = (|| {
            Day::new(Date {
                year: next()?.into(),
                month: next()?,
                day: next()?,
            })
        })();
        read.filter(|d| d.to_string() == s).ok_or("not a day")
    }
}

/// Where a line came from: a cell of the owner's file, or a rule with the cells it used. The file
/// itself is named once, in the head.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Origin {
    /// `Sales!B7`, or `B7` in a file with one sheet without a name.
    Cell(String),
    /// Computed by Reeve, never read: `{"name":"payout_check","cells":["Payout!H2","Payout!H9"]}`.
    Rule { name: String, cells: Vec<String> },
}

/// One money line. It has no number of its own: it is the n-th line of its import, counted from 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub kind: Kind,
    /// Whole rupiah. Rp0 is allowed: an order that was called off after it was read once is a sale of
    /// Rp0 in the newer file, so that the newer file has something to say about it.
    pub amount: u64,
    /// The day it counts.
    pub day: Day,
    /// The day it was paid out to the owner. `None`: not paid out yet, or not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid_out: Option<Day>,
    /// The number the place gives: of the order, of the payout, or of the line of a bank statement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<String>,
    /// The number of a sum of many orders: a statement of a place. It names none of them, so it is
    /// never an order, and such a line has no thing (BR-034).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sum: Option<String>,
    /// What was sold, as the place writes it. Two names for one thing are joined later, by the owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thing: Option<String>,
    /// What the file calls it, for money of the kinds "other": a deduction with a name that nobody
    /// knows is counted, and shown by this name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// How many pieces were sold, for what they cost. `None`: the file does not say, and then nobody
    /// knows; it is not one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pieces: Option<u32>,
    /// Where it was sold or paid: `tokopedia`, `shopee`, `bank-1`. Not the same as the source: an
    /// order of Tokopedia arrives in a file of TikTok Shop.
    pub place: String,
    pub origin: Origin,
}

/// How the rows of a file are counted when another file tells about them too. The card of the form
/// says which one it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Once {
    /// Each row is something that happened and does not change: a payout, a bank statement.
    Rows,
    /// Each order is shown as it is now: a later file of the same source says all of it again, and
    /// the newest one is right.
    Orders,
}

/// The first line of the file of an import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Head {
    pub format: u32,
    /// The SHA-256 of the owner's file. The file itself stays where it is and is not copied.
    pub file: String,
    /// The id of the card that recognised the form, and its version: `tiktok-order-file`, 1.
    pub source: String,
    pub version: u32,
    pub once: Once,
    /// A statement of an account: it confirms money that is known and adds none (BR-034).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bank: bool,
    /// The day the file was made; if nobody knows, the last day in it. The newest one is right.
    pub as_of: Day,
    /// How many money lines follow.
    pub lines: u32,
}

/// Why an import is refused as a whole. Nothing of the text is in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Why {
    /// No money line.
    Nothing,
    TooMany,
    /// Above [`MAX_AMOUNT`].
    Amount,
    /// A code or a text that is empty, too long, or has signs that do not belong there.
    Text,
    /// The order numbers are phone numbers, identity numbers, emails or names; or a name of a thing
    /// still holds one.
    Person,
    /// The few order numbers there are look like phone or identity numbers. The owner says if they
    /// are order numbers.
    Ask,
    /// It does not say from which cell it came.
    Origin,
    /// The head does not fit the lines, or is of another form.
    Head,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fault {
    pub why: Why,
    /// The money line it is about, from 1.
    pub line: Option<u32>,
}

impl Fault {
    /// What the owner reads. Nothing was kept.
    pub fn words(self, lang: Lang) -> &'static str {
        let (en, id) = match self.why {
            Why::Nothing => (
                "There is no money in this file that Reeve can count. Nothing was kept.",
                "Tidak ada uang di file ini yang bisa dihitung Reeve. Tidak ada yang disimpan.",
            ),
            Why::TooMany => (
                "This file has too many rows for one time. Take a shorter period and export it again.",
                "Baris di file ini terlalu banyak untuk sekali baca. Ambil periode yang lebih pendek lalu ekspor lagi.",
            ),
            Why::Amount => (
                "An amount in this file is larger than Rp100,000,000,000. Nothing was kept.",
                "Ada jumlah di file ini yang lebih besar dari Rp100.000.000.000. Tidak ada yang disimpan.",
            ),
            Why::Person => (
                "Where the order numbers belong, this file has phone numbers, identity numbers, emails or names. Reeve keeps nothing about buyers, so nothing was kept.",
                "Di tempat nomor pesanan, file ini berisi nomor telepon, nomor KTP, email, atau nama. Reeve tidak menyimpan apa pun tentang pembeli, jadi tidak ada yang disimpan.",
            ),
            Why::Ask => (
                "The order numbers in this file look like phone numbers or identity numbers. Are they really order numbers? If not, Reeve reads the file without them. Nothing was kept yet.",
                "Nomor pesanan di file ini mirip nomor telepon atau nomor KTP. Apakah itu memang nomor pesanan? Kalau bukan, Reeve membaca file ini tanpa nomor itu. Belum ada yang disimpan.",
            ),
            Why::Text | Why::Origin | Why::Head => (
                "Reeve read this file in a way that does not fit its own rules, so nothing was kept.",
                "Reeve membaca file ini dengan cara yang tidak cocok dengan aturannya sendiri, jadi tidak ada yang disimpan.",
            ),
        };
        match lang {
            Lang::English => en,
            Lang::Indonesian => id,
        }
    }
}

fn is_code(s: &str) -> bool {
    let fine = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_';
    (1..=MAX_CODE).contains(&s.len()) && s.chars().all(fine)
}

fn is_order(s: &str) -> bool {
    let fine = |c: char| !c.is_whitespace() && !c.is_control() && c != '@';
    let number = s.chars().any(|c| c.is_ascii_digit());
    (1..=MAX_ORDER).contains(&s.chars().count()) && s.chars().all(fine) && number
}

fn is_text(s: &str, most: usize) -> bool {
    (1..=most).contains(&s.chars().count()) && s.trim() == s && !s.chars().any(char::is_control)
}

fn is_cell(s: &str) -> bool {
    let cell = s.rsplit_once('!').map_or(s, |(_, cell)| cell);
    is_text(s, MAX_CELL) && parse_reference(cell).is_some()
}

pub fn is_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Everything an import has to be before it is written. All of it is right, or none of it is kept.
pub fn check(head: &Head, lines: &[Line]) -> Result<(), Fault> {
    let all = |why| Fault { why, line: None };
    if lines.is_empty() {
        return Err(all(Why::Nothing));
    }
    if lines.len() > MAX_LINES {
        return Err(all(Why::TooMany));
    }
    if head.format != FORMAT
        || !is_sha256(&head.file)
        || !is_code(&head.source)
        || head.version == 0
        || head.lines as usize != lines.len()
    {
        return Err(all(Why::Head));
    }
    // A thing is sold many times: each text is looked at once.
    let mut clean: HashSet<&str> = HashSet::new();
    for (n, l) in lines.iter().enumerate() {
        let line = u32::try_from(n + 1).ok();
        let no = |why| Err(Fault { why, line });
        if l.amount > MAX_AMOUNT {
            return no(Why::Amount);
        }
        let thing = l.thing.as_deref();
        let named = l.order.as_deref().is_none_or(is_order)
            && l.sum.as_deref().is_none_or(is_order)
            && !(l.sum.is_some() && (l.order.is_some() || thing.is_some()))
            && thing.is_none_or(|x| is_text(x, MAX_THING))
            && l.name.as_deref().is_none_or(|x| is_text(x, MAX_THING))
            && is_code(&l.place);
        if !named {
            return no(Why::Text);
        }
        let cells: &[String] = match &l.origin {
            Origin::Cell(cell) => std::slice::from_ref(cell),
            Origin::Rule { name, cells } if is_code(name) => cells,
            Origin::Rule { .. } => &[],
        };
        let some = (1..=MAX_CELLS).contains(&cells.len());
        if !some || !cells.iter().all(|c| is_cell(c)) {
            return no(Why::Origin);
        }
        let sheets = cells.iter().filter_map(|c| Some(c.rsplit_once('!')?.0));
        for text in thing.into_iter().chain(l.name.as_deref()).chain(sheets) {
            if clean.insert(text) && holds_buyer(text) {
                return no(Why::Person);
            }
        }
    }
    Ok(())
}

/// The bytes of the file. The same import gives the same bytes.
pub fn to_bytes(head: &Head, lines: &[Line]) -> Result<Vec<u8>, serde_json::Error> {
    let mut out = serde_json::to_vec(head)?;
    out.push(b'\n');
    for l in lines {
        serde_json::to_writer(&mut out, l)?;
        out.push(b'\n');
    }
    Ok(out)
}

/// Reads the bytes back. `None` when anything is not as [`to_bytes`] writes it: a file that is cut,
/// changed or of a newer form is never read in part.
pub fn from_bytes(bytes: &[u8]) -> Option<(Head, Vec<Line>)> {
    let text = std::str::from_utf8(bytes).ok()?.strip_suffix('\n')?;
    let mut rows = text.split('\n');
    let head: Head = serde_json::from_str(rows.next()?).ok()?;
    let lines: Vec<Line> = rows
        .map(|l| serde_json::from_str(l).ok())
        .collect::<Option<_>>()?;
    check(&head, &lines).ok()?;
    Some((head, lines))
}

/// What an import comes to, for its receipt and for the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sums {
    pub lines: u32,
    pub first: Day,
    pub last: Day,
    pub money_in: u64,
    pub money_out: u64,
}

/// `None` for no lines. Six hundred thousand lines of the largest amount stay far inside a u64.
pub fn sums<'a>(lines: impl IntoIterator<Item = &'a Line>) -> Option<Sums> {
    let mut out: Option<Sums> = None;
    for l in lines {
        let s = out.get_or_insert(Sums {
            lines: 0,
            first: l.day,
            last: l.day,
            money_in: 0,
            money_out: 0,
        });
        s.lines += 1;
        s.first = s.first.min(l.day);
        s.last = s.last.max(l.day);
        match l.kind.way() {
            Way::In => s.money_in += l.amount,
            Way::Out => s.money_out += l.amount,
        }
    }
    out
}
