//! T-CN-758 (BP-14.9.1.1), the plain sheet: a file that fits no card is no dead end. The reader
//! gives back its headings, nothing else; the owner says which column is the day, the amount, the
//! thing, the order number, and whether money comes in or goes out; and the file is read by that
//! choice alone.
//!
//! - **Only the columns that the owner chose are read.** Every other column is cut before any cell
//!   exists ([`super::shop_file::Reader::plain`]), so a buyer's name or phone is never kept by
//!   accident. A chosen column of words whose cells look like phones, emails or addresses is
//!   refused with its heading.
//! - **A day and an amount are never guessed.** What the file itself proves is used (`13/04/2026`
//!   can only be day first; `1.250.000` has points for thousands); what it does not is asked once,
//!   with two examples from the file ([`Question`]).
//! - **The choice is remembered for a file with exactly the same headings.** One heading more, less
//!   or renamed asks again, and names it ([`recall`]).
//! - **A file close to a card that we have says so** ([`near`]), and is still read only by the
//!   owner's choice.
//!
//! Money in is a sale, money out is a cost, a fee is a platform fee: the lines keep the name of the
//! column.
//!
//! **A statement of an account** is a plain sheet with `bank: Some(keep)` (T-CN-758, second PR): the
//! money is other money in and out, the column of the thing is the text of the line and only the
//! part that `keep` says stays (a bank writes the name of whoever paid into it), and the line
//! confirms money and adds none (BR-034). See [`common_words`] for what the owner picks from.

use super::lines::{DaysAs, Form};
use super::shop_file::{words_of_text, Imported, Keep, Reader, Refused};
use reeve_connectors::forms::sheet::{Book, CellKind, Row, Sheet, SheetKind};
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// How many rows from the top may hold the headings.
const WINDOW: usize = 30;
/// The most different words that a column of statuses may have.
pub const STATUS_WORDS: usize = 12;

/// The names of the columns of a file, and where they are. Nothing of a cell is in here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Columns {
    pub sheet: String,
    /// The row of the headings, from 1.
    pub row: u32,
    /// In the order of the file.
    pub names: Vec<String>,
}

/// Why a file has no headings that Reeve can offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoColumns {
    /// No sheet with a row of words that could name columns.
    NoHeading,
    /// The same name twice: the owner cannot choose between them.
    Twice(String),
}

fn words_of(row: &Row) -> Option<Vec<(u32, &str)>> {
    let mut out = Vec::new();
    for c in &row.cells {
        let text = c.text.trim();
        if text.is_empty() {
            continue;
        }
        if !matches!(c.kind, CellKind::Text) {
            return None;
        }
        out.push((c.column, text));
    }
    Some(out)
}

fn cells_with_data(sheet: &Sheet) -> bool {
    sheet.kind == SheetKind::Cells && !sheet.rows.is_empty()
}

/// The headings of a file: the first row of the first 30 of the first sheet with cells that is made
/// only of words, has at least two of them and is about as wide as the widest row. The names, in
/// order, and nothing of any cell below them.
pub fn columns(book: &Book) -> Result<Columns, NoColumns> {
    let sheet = book
        .sheets
        .iter()
        .find(|s| cells_with_data(s))
        .ok_or(NoColumns::NoHeading)?;
    let widest = sheet
        .rows
        .iter()
        .take(WINDOW)
        .map(|r| r.cells.iter().filter(|c| !c.text.trim().is_empty()).count())
        .max()
        .unwrap_or(0);
    for row in sheet.rows.iter().take(WINDOW) {
        let Some(words) = words_of(row) else {
            continue;
        };
        if words.len() >= 2 && words.len() * 10 >= widest * 6 {
            let mut seen = BTreeSet::new();
            let names: Vec<String> = words.iter().map(|(_, t)| t.to_string()).collect();
            if let Some(twice) = names.iter().find(|n| !seen.insert(n.as_str())) {
                return Err(NoColumns::Twice(twice.clone()));
            }
            return Ok(Columns {
                sheet: sheet.name.clone(),
                row: row.number,
                names,
            });
        }
    }
    Err(NoColumns::NoHeading)
}

/// What the owner chose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    /// The column with the day.
    pub day: String,
    /// The column with the amount, and which way the money goes.
    pub money: Money,
    /// The column with the number of the order, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<String>,
    /// The column with the name of the thing that was sold or bought.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thing: Option<String>,
    /// The column with how many pieces: a whole number, or the owner is asked what it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pieces: Option<String>,
    /// A column with a fee that the place kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fee: Option<String>,
    /// A column that says what became of the row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// Where it was sold or paid, in the owner's word: `toko`, `warung`. Small letters, digits and
    /// dashes.
    pub place: String,
    /// The answer to "03/04/2026: 3 April or 4 March?", when the file does not prove it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days: Option<DaysAs>,
    /// The answer to "1.500: one thousand five hundred or one and a half?": the sign between
    /// thousands, `.` or `,`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thousands: Option<char>,
    /// A statement of an account: the column of the thing is the text of the line, and this is the
    /// part of it that stays. No fee, status or pieces then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bank: Option<Keep>,
}

/// Which way the money goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Money {
    /// Everything in this column came in.
    In(String),
    /// Everything in this column went out.
    Out(String),
    /// One column: what goes out has a minus or is in brackets.
    Signed(String),
    /// A column for what came in and a column for what went out.
    Both { came_in: String, went_out: String },
}

/// What became of a row, by the words of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Status {
    pub column: String,
    /// Words that count.
    pub counts: BTreeSet<String>,
    /// Words of an order that was called off: no money came of it.
    pub called_off: BTreeSet<String>,
}

/// What is wrong with a choice, before any file is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mistake {
    /// A name that is no column of the file.
    NoSuchColumn(String),
    /// One column for two things.
    Twice(String),
    /// `place` is not small letters, digits and dashes.
    Place,
    /// A status with no words, or the same word on both sides.
    Words(String),
    /// A statement of an account with a fee, a status or pieces, or a part of the text to keep that
    /// cannot be used.
    Bank(String),
}

/// A question that the file cannot answer itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    /// `03/04/2026`: the day first or the month first? Two examples from the file where it is
    /// not clear (one, when there is only one).
    DayOrder { column: String, examples: Vec<String> },
    /// `1.500`: thousands or a point? Two examples.
    Thousands { column: String, examples: Vec<String> },
    /// An ad report with the spend twice, with and without tax: which column is what was really
    /// paid? `column` is the one chosen, `other` the one that differs only by a word of tax.
    Tax { column: String, other: String },
}

const MONTHS_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const MONTHS_ID: [&str; 12] = [
    "Januari",
    "Februari",
    "Maret",
    "April",
    "Mei",
    "Juni",
    "Juli",
    "Agustus",
    "September",
    "Oktober",
    "November",
    "Desember",
];

impl Question {
    /// The question as the owner reads it, with the examples of the file.
    pub fn words(&self, lang: Lang) -> String {
        let (en, id) = match self {
            Question::DayOrder { column, examples } => {
                let both = |e: &str| -> Option<(String, String)> {
                    let (a, b) = parts(e)?;
                    let (en, id) = (
                        format!("{e}: {a} {} or {b} {}?", MONTHS_EN[(b - 1) as usize], MONTHS_EN[(a - 1) as usize]),
                        format!("{e}: {a} {} atau {b} {}?", MONTHS_ID[(b - 1) as usize], MONTHS_ID[(a - 1) as usize]),
                    );
                    Some((en, id))
                };
                let asked: Vec<(String, String)> = examples.iter().filter_map(|e| both(e)).collect();
                (
                    format!(
                        "In the column \"{column}\", which comes first, the day or the month? {}",
                        asked.iter().map(|a| a.0.clone()).collect::<Vec<_>>().join(" ")
                    ),
                    format!(
                        "Di kolom \"{column}\", mana yang lebih dulu, tanggal atau bulan? {}",
                        asked.iter().map(|a| a.1.clone()).collect::<Vec<_>>().join(" ")
                    ),
                )
            }
            Question::Thousands { column, examples } => (
                format!(
                    "In the column \"{column}\", what is the point? {}",
                    examples
                        .iter()
                        .map(|e| format!("{e}: one thousand five hundred, or one and a half?"))
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
                format!(
                    "Di kolom \"{column}\", titik itu artinya apa? {}",
                    examples
                        .iter()
                        .map(|e| format!("{e}: seribu lima ratus, atau satu setengah?"))
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
            ),
            Question::Tax { column, other } => (
                format!("The report has \"{column}\" and \"{other}\": which of them is what was really paid, tax included?"),
                format!("Laporan punya \"{column}\" dan \"{other}\": mana yang benar-benar dibayar, termasuk pajak?"),
            ),
        };
        match lang {
            Lang::English => en,
            Lang::Indonesian => id,
        }
    }
}

/// `03/04/2026` as the two numbers in front, when both are 1 to 12 and differ.
fn parts(day: &str) -> Option<(u32, u32)> {
    let mut it = day.split(['/', '-', '.']);
    let (a, b) = (it.next()?.trim().parse::<u32>().ok()?, it.next()?.trim().parse::<u32>().ok()?);
    ((1..=12).contains(&a) && (1..=12).contains(&b) && a != b).then_some((a, b))
}

/// The numbers in front of a day as text, when it is written as numbers with a sign between.
fn leading_pair(text: &str) -> Option<(u32, u32)> {
    let text = text.trim().split([' ', 'T']).next()?;
    let mut it = text.split(['/', '-', '.']);
    let (a, b, c) = (it.next()?, it.next()?, it.next()?);
    if it.next().is_some() || a.len() > 2 || b.len() > 2 || c.is_empty() {
        return None;
    }
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// What the cells of a column of days prove about the order of day and month.
enum Proof {
    /// All unambiguous, or no day in this form at all.
    Settled(Option<DaysAs>),
    /// Cells of both kinds: day first in one, month first in another.
    Mixed,
    Ask(Vec<String>),
}

fn day_proof(cells: &[&str]) -> Proof {
    let (mut first, mut month_first) = (false, false);
    let mut unclear: Vec<String> = Vec::new();
    for text in cells {
        let Some((a, b)) = leading_pair(text) else {
            continue;
        };
        if a > 12 && b <= 12 {
            first = true;
        } else if b > 12 && a <= 12 {
            month_first = true;
        } else if a != b && a <= 12 && b <= 12 && !unclear.iter().any(|u| u == text.trim()) {
            unclear.push(text.trim().to_string());
        }
    }
    match (first, month_first) {
        (true, true) => Proof::Mixed,
        (true, false) => Proof::Settled(Some(DaysAs::DayFirst)),
        (false, true) => Proof::Settled(Some(DaysAs::MonthFirst)),
        (false, false) if unclear.is_empty() => Proof::Settled(None),
        (false, false) => Proof::Ask(unclear.into_iter().take(2).collect()),
    }
}

/// The digits and signs of an amount as people write it, without `Rp`, a minus or brackets.
fn bare(text: &str) -> String {
    let t = text.trim().trim_matches(['(', ')']).trim();
    let t = t.strip_prefix('-').unwrap_or(t).trim();
    let t = t
        .strip_prefix("Rp")
        .or_else(|| t.strip_prefix("IDR"))
        .map_or(t, str::trim_start);
    t.trim_start_matches(['-', '.', ' ']).trim().to_string()
}

enum Sign {
    Settled(Option<char>),
    Mixed,
    Ask(Vec<String>),
}

fn thousands_proof(cells: &[&str]) -> Sign {
    let mut proven: BTreeSet<char> = BTreeSet::new();
    let mut unclear: Vec<String> = Vec::new();
    for text in cells {
        let t = bare(text);
        if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
            continue;
        }
        let (dots, commas) = (t.matches('.').count(), t.matches(',').count());
        match (dots, commas) {
            (0, 0) => {}
            (d, 0) if d >= 2 => {
                proven.insert('.');
            }
            (0, c) if c >= 2 => {
                proven.insert(',');
            }
            (d, c) if d >= 1 && c >= 1 => {
                // The last one is the point of a part, the other one is thousands.
                let last = t.rfind(['.', ',']).and_then(|i| t[i..].chars().next());
                proven.insert(if last == Some(',') { '.' } else { ',' });
            }
            (1, 0) | (0, 1) => {
                let mark = if dots == 1 { '.' } else { ',' };
                let (before, after) = t.split_once(mark).unwrap_or((&t, ""));
                if after.len() == 3 && (1..=3).contains(&before.len()) {
                    if !unclear.iter().any(|u| u == text.trim()) {
                        unclear.push(text.trim().to_string());
                    }
                } else {
                    // `12.50`: the point is a point, so the other sign is thousands.
                    proven.insert(if mark == '.' { ',' } else { '.' });
                }
            }
            _ => {}
        }
    }
    if proven.len() > 1 {
        return Sign::Mixed;
    }
    match (proven.into_iter().next(), unclear.is_empty()) {
        (Some(c), _) => Sign::Settled(Some(c)),
        (None, true) => Sign::Settled(None),
        (None, false) => Sign::Ask(unclear.into_iter().take(2).collect()),
    }
}

/// The column of a sheet by its heading: its cells, as text.
pub(crate) fn cells_of<'a>(book: &'a Book, columns: &Columns, heading: &str) -> Vec<&'a str> {
    let Some(sheet) = book.sheets.iter().find(|s| s.name == columns.sheet) else {
        return Vec::new();
    };
    let Some(head) = sheet.rows.iter().find(|r| r.number == columns.row) else {
        return Vec::new();
    };
    let Some(at) = head.cells.iter().find(|c| c.text.trim() == heading).map(|c| c.column) else {
        return Vec::new();
    };
    let below = sheet.rows.iter().filter(|r| r.number > columns.row);
    below
        .filter_map(|r| r.cells.iter().find(|c| c.column == at))
        .filter(|c| !matches!(c.kind, CellKind::Day(_) | CellKind::DayTime(_)))
        .map(|c| c.text.trim())
        .filter(|t| !t.is_empty())
        .collect()
}

/// A word of the owner for a place: small letters, digits and dashes.
pub(crate) fn place_is_fine(place: &str) -> bool {
    !place.is_empty()
        && place.len() <= 30
        && place.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn money_columns(m: &Money) -> Vec<&str> {
    match m {
        Money::In(c) | Money::Out(c) | Money::Signed(c) => vec![c],
        Money::Both { came_in, went_out } => vec![came_in, went_out],
    }
}

impl Choice {
    /// Every column that the owner chose, in the order of the choice.
    fn chosen(&self) -> Vec<&str> {
        let mut all = vec![self.day.as_str()];
        all.extend(money_columns(&self.money));
        all.extend(self.order.as_deref());
        all.extend(self.thing.as_deref());
        all.extend(self.pieces.as_deref());
        all.extend(self.fee.as_deref());
        all.extend(self.status.as_ref().map(|s| s.column.as_str()));
        all
    }

    /// The choice fits the file, and nobody is chosen twice.
    pub fn check(&self, columns: &Columns) -> Result<(), Mistake> {
        if let Some(keep) = &self.bank {
            let wrong = [("fee", self.fee.is_some()), ("status", self.status.is_some()), ("pieces", self.pieces.is_some())];
            if let Some((what, _)) = wrong.iter().find(|(_, set)| *set) {
                return Err(Mistake::Bank((*what).into()));
            }
            if !keep.fits() {
                return Err(Mistake::Bank("keep".into()));
            }
        }
        let mut seen = BTreeSet::new();
        for name in self.chosen() {
            if !columns.names.iter().any(|n| n == name) {
                return Err(Mistake::NoSuchColumn(name.to_string()));
            }
            if !seen.insert(name) {
                return Err(Mistake::Twice(name.to_string()));
            }
        }
        if !place_is_fine(&self.place) {
            return Err(Mistake::Place);
        }
        if let Some(s) = &self.status {
            let both = s.counts.intersection(&s.called_off).next();
            if s.counts.is_empty() || both.is_some() {
                return Err(Mistake::Words(s.column.clone()));
            }
        }
        Ok(())
    }

    /// The form of the choice, and the key of the money out of a signed column.
    fn form(&self, days: Option<DaysAs>, thousands: Option<char>) -> Result<(Form, Option<(String, String)>), String> {
        let mut columns = serde_json::Map::new();
        let mut signed = None;
        let bank = self.bank.is_some();
        let money = |kind: &str, sign: &str| json!({"money": {"kind": kind, "sign": sign}});
        // A statement has no sales and no costs, it has money in and out.
        let (is_in, is_out) = if bank { ("other_in", "other_out") } else { ("sale", "cost") };
        columns.insert(self.day.clone(), json!("day"));
        match &self.money {
            Money::In(c) => {
                columns.insert(c.clone(), money(is_in, "plus"));
            }
            Money::Out(c) => {
                columns.insert(c.clone(), money(is_out, "plus"));
            }
            Money::Signed(c) => {
                let out = format!("{c} (out)");
                columns.insert(c.clone(), money(is_in, "plus"));
                columns.insert(out.clone(), money(is_out, "minus"));
                signed = Some((c.clone(), out));
            }
            Money::Both { came_in, went_out } => {
                columns.insert(came_in.clone(), money(is_in, "plus"));
                columns.insert(went_out.clone(), money(is_out, "plus"));
            }
        }
        if let Some(c) = &self.order {
            columns.insert(c.clone(), json!("order"));
        }
        if let Some(c) = &self.thing {
            columns.insert(c.clone(), json!("thing"));
        }
        if let Some(c) = &self.pieces {
            columns.insert(c.clone(), json!("pieces"));
        }
        if let Some(c) = &self.fee {
            columns.insert(c.clone(), money("platform_fee", "plus"));
        }
        if let Some(s) = &self.status {
            let mut words = serde_json::Map::new();
            for w in &s.counts {
                words.insert(w.clone(), json!("counts"));
            }
            for w in &s.called_off {
                words.insert(w.clone(), json!("called_off"));
            }
            columns.insert(s.column.clone(), json!({ "status": words }));
        }
        let mut form = json!({
            "source": "plain-sheet", "version": 1, "once": "rows",
            "place": {"fixed": self.place}, "columns": columns,
        });
        let object = form.as_object_mut().expect("an object");
        if bank {
            object.insert("bank".into(), Value::Bool(true));
        }
        if let Some(d) = days {
            object.insert("days".into(), serde_json::to_value(d).map_err(|e| e.to_string())?);
        }
        if let Some(t) = thousands {
            object.insert("thousands".into(), Value::String(t.to_string()));
        }
        let form: Form = serde_json::from_value(form).map_err(|e| e.to_string())?;
        Ok((form, signed))
    }
}

/// What a file says about itself that the owner did not: the order of day and month, and the sign
/// between thousands. The answer of the owner stands where the file proves nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Settled {
    pub(crate) days: Option<DaysAs>,
    pub(crate) thousands: Option<char>,
}

/// Why the choice cannot be read yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// The headings of the file, or the choice, are wrong.
    Choice(Mistake),
    /// The file is not what the answers say: day first in one cell and month first in another, or two
    /// signs for thousands.
    Mixed(String),
    /// What the file cannot say and the owner has not answered.
    Ask(Vec<Question>),
    /// The file is refused in the way a card refuses it, by the cell or the column.
    Refused(Refused),
}

fn settle(book: &Book, columns: &Columns, choice: &Choice) -> Result<(Settled, Vec<Question>), Stop> {
    let money: Vec<&str> = money_columns(&choice.money).into_iter().chain(choice.fee.as_deref()).collect();
    settle_columns(book, columns, &[&choice.day], &money, (choice.days, choice.thousands))
}

/// What the file proves or the owner answered about the days of these columns and the amounts of
/// those. The questions are asked once for all of them. `answers`: the owner's (days, thousands).
pub(crate) fn settle_columns(
    book: &Book,
    columns: &Columns,
    day_columns: &[&str],
    money: &[&str],
    answers: (Option<DaysAs>, Option<char>),
) -> Result<(Settled, Vec<Question>), Stop> {
    let (answered_days, answered_thousands) = answers;
    let mut asks = Vec::new();
    let first = day_columns.first().copied().unwrap_or_default().to_string();
    let days_cells: Vec<&str> = day_columns.iter().flat_map(|c| cells_of(book, columns, c)).collect();
    let days = match day_proof(&days_cells) {
        Proof::Mixed => return Err(Stop::Mixed(first)),
        Proof::Settled(proved) => match (proved, answered_days) {
            (Some(p), Some(o)) if p != o => return Err(Stop::Mixed(first)),
            (p, o) => o.or(p),
        },
        Proof::Ask(examples) => {
            if answered_days.is_none() {
                asks.push(Question::DayOrder { column: first, examples });
            }
            answered_days
        }
    };
    let mut thousands: Option<char> = None;
    let mut sign_asks: Vec<Question> = Vec::new();
    for name in money.iter().copied() {
        let cells = cells_of(book, columns, name);
        match thousands_proof(&cells) {
            Sign::Mixed => return Err(Stop::Mixed(name.to_string())),
            Sign::Settled(Some(c)) => {
                if thousands.is_some_and(|t| t != c) || answered_thousands.is_some_and(|t| t != c) {
                    return Err(Stop::Mixed(name.to_string()));
                }
                thousands = Some(c);
            }
            Sign::Settled(None) => {}
            Sign::Ask(examples) => sign_asks.push(Question::Thousands { column: name.to_string(), examples }),
        }
    }
    let thousands = thousands.or(answered_thousands);
    if thousands.is_none() {
        // Asked once for the whole sheet, with the examples of the first column that needs it.
        asks.extend(sign_asks.into_iter().take(1));
    }
    Ok((Settled { days, thousands }, asks))
}

/// The questions that the file and the choice leave open. Empty: it can be read.
pub fn questions(book: &Book, columns: &Columns, choice: &Choice) -> Result<Vec<Question>, Stop> {
    choice.check(columns).map_err(Stop::Choice)?;
    settle(book, columns, choice).map(|(_, asks)| asks)
}

/// Reads the file by the choice and by nothing else. Every other column is cut before it is read.
pub fn read(book: &Book, columns: &Columns, choice: &Choice) -> Result<Imported, Stop> {
    choice.check(columns).map_err(Stop::Choice)?;
    let (settled, asks) = settle(book, columns, choice)?;
    if !asks.is_empty() {
        return Err(Stop::Ask(asks));
    }
    let (form, signed) = choice
        .form(settled.days, settled.thousands)
        .map_err(|e| Stop::Choice(Mistake::Words(e)))?;
    let chosen: BTreeSet<&str> = choice.chosen().into_iter().collect();
    let drop: BTreeSet<String> = columns
        .names
        .iter()
        .filter(|n| !chosen.contains(n.as_str()))
        .cloned()
        .collect();
    let reader = Reader::plain(form, drop, signed).with_keep(choice.bank.clone().unwrap_or_default());
    reader.read(book, None).map_err(Stop::Refused)
}

/// The choice of an earlier file, for a file with exactly the same headings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Remembered {
    pub headings: BTreeSet<String>,
    pub choice: Choice,
}

/// What is remembered about the headings of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recall<'a> {
    /// Exactly the same headings: the choice stands.
    Same(&'a Choice),
    /// A file like one before, with a heading more, less or renamed (more and less together): the
    /// owner is asked again, and the headings are named.
    Changed { more: Vec<String>, less: Vec<String> },
    /// Nothing like it before.
    New,
}

/// Looks for the choice of an earlier file with exactly these headings. A file that has most of the
/// headings of an earlier one is "changed", and says which headings are new and which are gone.
pub fn recall<'a>(saved: &'a [Remembered], columns: &Columns) -> Recall<'a> {
    let now: BTreeSet<&str> = columns.names.iter().map(String::as_str).collect();
    let mut closest: Option<(usize, &Remembered)> = None;
    for r in saved {
        let before: BTreeSet<&str> = r.headings.iter().map(String::as_str).collect();
        if before == now {
            return Recall::Same(&r.choice);
        }
        let shared = before.intersection(&now).count();
        if shared * 2 >= before.len().max(now.len()) && closest.is_none_or(|(n, _)| shared > n) {
            closest = Some((shared, r));
        }
    }
    match closest {
        Some((_, r)) => {
            let before: BTreeSet<&str> = r.headings.iter().map(String::as_str).collect();
            Recall::Changed {
                more: now.difference(&before).map(|s| s.to_string()).collect(),
                less: before.difference(&now).map(|s| s.to_string()).collect(),
            }
        }
        None => Recall::New,
    }
}

impl Remembered {
    /// What to keep after a file was read by this choice.
    pub fn of(columns: &Columns, choice: Choice) -> Remembered {
        Remembered {
            headings: columns.names.iter().cloned().collect(),
            choice,
        }
    }
}

/// A card that a file is close to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Near {
    /// The place of the reader in the list.
    pub reader: usize,
    /// Headings of the file that the card knows.
    pub shared: usize,
    /// Headings of the file that the card does not know, by name.
    pub new: Vec<String>,
}

/// A file that has at least half of its headings, or half of those of a card, in common with a
/// card: "this looks like the file of X". It is not read by that card; the owner chooses.
pub fn near(readers: &[Reader], columns: &Columns) -> Option<Near> {
    let mut best: Option<Near> = None;
    for (n, reader) in readers.iter().enumerate() {
        let known = |h: &str| reader.knows(h);
        let shared = columns.names.iter().filter(|h| known(h)).count();
        let of_card = reader.heading_count();
        let close = shared * 2 >= columns.names.len() || shared * 2 >= of_card;
        if shared >= 2 && close && best.as_ref().is_none_or(|b| shared > b.shared) {
            let new = columns.names.iter().filter(|h| !known(h)).cloned();
            best = Some(Near { reader: n, shared, new: new.take(8).collect() });
        }
    }
    best
}

/// How the lines map to the choice, for a screen: `(heading, what it was chosen as)`.
pub fn roles(choice: &Choice) -> BTreeMap<String, &'static str> {
    let mut out = BTreeMap::new();
    out.insert(choice.day.clone(), "day");
    for (name, role) in match &choice.money {
        Money::In(c) => vec![(c, "money_in")],
        Money::Out(c) => vec![(c, "money_out")],
        Money::Signed(c) => vec![(c, "money_signed")],
        Money::Both { came_in, went_out } => vec![(came_in, "money_in"), (went_out, "money_out")],
    } {
        out.insert(name.clone(), role);
    }
    if let Some(c) = &choice.order {
        out.insert(c.clone(), "order");
    }
    if let Some(c) = &choice.thing {
        out.insert(c.clone(), "thing");
    }
    if let Some(c) = &choice.pieces {
        out.insert(c.clone(), "pieces");
    }
    if let Some(c) = &choice.fee {
        out.insert(c.clone(), "fee");
    }
    if let Some(s) = &choice.status {
        out.insert(s.column.clone(), "status");
    }
    out
}

/// The words of a column that could be a status: at most [`STATUS_WORDS`] different ones, so that the
/// owner can say what each means. `None`: too many, it is no status.
pub fn status_words(book: &Book, columns: &Columns, heading: &str) -> Option<BTreeSet<String>> {
    let words: BTreeSet<String> = cells_of(book, columns, heading).into_iter().map(String::from).collect();
    (words.len() <= STATUS_WORDS).then_some(words)
}


/// The words that come again and again in the text of a column, with how often: what a bank writes
/// for a kind of transfer (`TRSF`, `QRIS`, `BIAYA`). A word seen once is more likely a name, so only
/// words seen at least twice are given, the most common first, at most 30. The owner picks from them
/// what `Keep::Words` keeps. Words with digits in them (an account, a phone) are never in the list.
pub fn common_words(book: &Book, columns: &Columns, heading: &str) -> Vec<(String, usize)> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for text in cells_of(book, columns, heading) {
        for word in words_of_text(text) {
            if word.chars().any(|c| c.is_ascii_digit()) || !word.chars().any(char::is_alphabetic) {
                continue;
            }
            *seen.entry(word.to_uppercase()).or_default() += 1;
        }
    }
    let mut all: Vec<(String, usize)> = seen.into_iter().filter(|(_, n)| *n >= 2).collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    all.truncate(30);
    all
}
