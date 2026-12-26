//! T-CN-757 (BP-14.9.1.1, BP-14.9.2.1): the file of a place, read as its card says. A sheet from
//! `reeve_connectors::forms::sheet` goes in; named rows without buyers go through the one form
//! ([`Form`], `lines.rs`) and money lines come out, or the file is refused with the name of the
//! column and the cell.
//!
//! What this part adds to the form, and nothing else:
//!
//! - **The heading row is found**, not assumed: the first row of the first 30 that names the columns
//!   the card knows. A row later in the sheet that names known columns only is another heading row
//!   (a heading repeated on each page, a second table): the columns are taken from it from there on.
//! - **A column of a buyer is cut before anything exists.** The fields of `drop` of the card never
//!   become a [`Named`] cell; only how many cells were cut is counted.
//! - **A heading that nobody knows is named and asked about**, even when all its cells are empty. A
//!   role that the form needs and no heading has is named too. Nothing is guessed from a position
//!   or a likeness.
//! - **`150.000` in a csv file is words, not 150.** The reader of csv calls a number with one dot a
//!   number; in a money column of a csv file a dot and exactly three digits is how Indonesia writes
//!   thousands, so the cell is read as text, and the form says what the dot is (or the owner is
//!   asked). A real number cell of a workbook is a number.
//! - **A cell that is unsure** (its style could not be read) is passed on as such: the form refuses
//!   it as an amount, a day or an order number, with its own sentence, until the owner has said what
//!   the column is ([`Reader::with_sure_columns`]). A formula without a result, a sheet error and a
//!   long number are refused by the form too.
//! - **Which card fits a file** is decided by the headings alone ([`recognise`]).

use super::buyers::{holds_buyer, leave_out, LeftOut};
use super::line::{self, Line};
use super::lines::{Fault, Form, Named, Use, Why};
use super::payout;
use reeve_connectors::cards::check::{looks_like_a_person, Refusal};
use reeve_connectors::cards::{Card, Counting};
use reeve_connectors::forms::sheet::{
    Book, Cell, CellKind, Kind as FileKind, Row, Sheet, SheetKind,
};
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// How many rows from the top may hold the headings.
const WINDOW: usize = 30;

/// A card, ready to read the files of one of its things.
#[derive(Debug, Clone)]
pub struct Reader {
    /// The id and the version of the card.
    pub id: String,
    pub version: u32,
    pub thing: String,
    pub form: Form,
    drop: BTreeSet<String>,
    /// Another way to write a heading, by the heading of the form that it is.
    aliases: BTreeMap<String, String>,
    /// Columns of which the owner said what they are: their cells are not unsure any more.
    sure: BTreeSet<String>,
    skip_sheets: BTreeSet<String>,
    rows_after_heading: usize,
    /// A plain sheet (`plain_sheet.rs`): the owner chose the columns, so a cell under no heading is
    /// cut like the others, and a chosen text column that holds a person is refused.
    plain: Option<Plain>,
    /// Of the text of a line of a statement (`Form::bank`), what stays. Left alone: nothing.
    keep: Keep,
}

/// Which part of the text of a bank line stays (T-CN-758). The rest is cut before any cell exists:
/// a bank writes the name of whoever paid into that text. Whatever is chosen, a word with six
/// digits or more (an account, a phone) and an address of mail never stays.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Keep {
    /// No text at all: the line says how much and when.
    #[default]
    Nothing,
    /// The first words, as many as 1 to 8: `TRSF E-BANKING CR`.
    First(u8),
    /// Only these words, wherever they stand, in any case: `TRSF`, `QRIS`, `BIAYA`.
    Words(BTreeSet<String>),
}

/// The most words that `Keep::First` may keep.
const MOST_WORDS: u8 = 8;
/// The longest text a line keeps.
const LONGEST_TEXT: usize = 60;

/// The words of a text of a bank line, in order, without what is never kept.
pub fn words_of_text(text: &str) -> Vec<&str> {
    let digits = |w: &str| w.chars().filter(char::is_ascii_digit).count();
    text.split(|c: char| c.is_whitespace() || "/,;:|*".contains(c))
        .filter(|w| !w.is_empty() && !w.contains('@') && digits(w) < 6)
        .collect()
}

impl Keep {
    /// Whether the choice can be used.
    pub fn fits(&self) -> bool {
        match self {
            Keep::Nothing => true,
            Keep::First(n) => (1..=MOST_WORDS).contains(n),
            Keep::Words(w) => !w.is_empty() && w.len() <= 40 && w.iter().all(|x| !x.trim().is_empty()),
        }
    }

    /// The part of the text that stays, possibly nothing.
    pub fn cut(&self, text: &str) -> String {
        let words = words_of_text(text);
        let kept: Vec<&str> = match self {
            Keep::Nothing => Vec::new(),
            Keep::First(n) => words.into_iter().take(usize::from(*n)).collect(),
            Keep::Words(chosen) => {
                let chosen: BTreeSet<String> = chosen.iter().map(|w| w.trim().to_uppercase()).collect();
                words.into_iter().filter(|w| chosen.contains(&w.to_uppercase())).collect()
            }
        };
        let mut out = kept.join(" ");
        if out.len() > LONGEST_TEXT {
            let mut end = LONGEST_TEXT;
            while !out.is_char_boundary(end) {
                end -= 1;
            }
            out.truncate(end);
        }
        out
    }
}

/// What a reader of a plain sheet adds.
#[derive(Debug, Clone)]
struct Plain {
    /// One column holds money in and out in one: a minus (or brackets) is out. The heading of the
    /// money in, and the key of the form for the money out.
    signed: Option<(String, String)>,
}

/// What a file gave.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Imported {
    pub lines: Vec<Line>,
    /// Rows that say what was paid out and do not add up: a line `difference` was written for each
    /// ([`payout`]); the file is the judge.
    pub differences: u32,
    /// Rows that held data.
    pub rows: usize,
    /// Cells of the columns of `drop`, cut before they were read. Counted, never kept.
    pub cut: usize,
    /// Heading rows after the first one.
    pub more_headings: usize,
    pub sheets: usize,
    pub left_out: LeftOut,
}

/// Why a file is read in no part. Nothing of a cell is in it: only the name of a column, and where
/// it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// A sheet that holds cells and no row that names the columns of the card.
    NoHeading { sheet: String },
    /// The form does not know a heading, or needs one that the file does not have, or cannot read
    /// a cell.
    Form(Fault),
    /// The same heading twice in one row.
    Twice { column: String, at: String },
    /// A cell under no heading.
    Unnamed { at: String },
    /// A column that the owner chose holds phone numbers, emails or addresses.
    Person { column: String, at: String },
    /// No row with data in the whole file.
    Nothing,
    /// What the order numbers look like ([`leave_out`]).
    Buyer(line::Fault),
}

impl Refused {
    /// What the owner reads. Nothing was kept.
    pub fn words(&self, lang: Lang) -> String {
        let (en, id) = match self {
            Refused::Form(f) => return f.words(lang),
            Refused::Buyer(f) => return f.words(lang).to_string(),
            Refused::NoHeading { sheet } => (
                format!("Reeve cannot find the row with the names of the columns in the sheet \"{sheet}\"."),
                format!("Reeve tidak menemukan baris dengan nama kolom di lembar \"{sheet}\"."),
            ),
            Refused::Twice { column, at } => (
                format!("The column \"{column}\" is there twice (cell {at})."),
                format!("Kolom \"{column}\" ada dua kali (sel {at})."),
            ),
            Refused::Unnamed { at } => (
                format!("Cell {at} is under no column name."),
                format!("Sel {at} tidak punya nama kolom."),
            ),
            Refused::Person { column, at } => (
                format!("The column \"{column}\" holds what looks like a phone number, an email or an address (cell {at}). Reeve keeps nothing about people, so choose another column."),
                format!("Kolom \"{column}\" berisi yang tampak seperti nomor telepon, email, atau alamat (sel {at}). Reeve tidak menyimpan apa pun tentang orang, jadi pilih kolom lain."),
            ),
            Refused::Nothing => (
                "There is no row with data in this file.".into(),
                "Tidak ada baris berisi data di file ini.".into(),
            ),
        };
        let (en, id) = (
            format!("{en} Nothing was read."),
            format!("{id} Tidak ada yang dibaca."),
        );
        match lang {
            Lang::English => en,
            Lang::Indonesian => id,
        }
    }
}

/// The columns that a row names, by the column of the sheet.
type Heads = BTreeMap<u32, String>;

impl Reader {
    /// The reader of one thing of a card: the form from the card, with the id, the version and
    /// `count.by` of the card in it.
    pub fn from_card(card: &Card, thing: &str) -> Result<Reader, String> {
        let read = card
            .read
            .iter()
            .find(|r| r.thing == thing)
            .ok_or_else(|| format!("`{thing}` is not read by this card"))?;
        let file = read
            .file
            .as_ref()
            .ok_or_else(|| format!("`{thing}` has no `file`"))?;
        let mut form = file.form.clone();
        let Some(object) = form.as_object_mut() else {
            return Err("`form` is one object".into());
        };
        let once = match card.count.by {
            Counting::Rows => "rows",
            Counting::Orders => "orders",
        };
        object.insert("source".into(), card.id.clone().into());
        object.insert("version".into(), card.version.into());
        object.insert("once".into(), once.into());
        let form: Form = serde_json::from_value(form).map_err(|e| e.to_string())?;
        Ok(Reader {
            id: card.id.clone(),
            version: card.version,
            thing: thing.into(),
            form,
            drop: read.drop.iter().cloned().collect(),
            aliases: file.aliases.clone(),
            sure: BTreeSet::new(),
            skip_sheets: file.skip_sheets.iter().cloned().collect(),
            rows_after_heading: file.rows_after_heading as usize,
            plain: None,
            keep: Keep::Nothing,
        })
    }

    /// A reader for a plain sheet: the form that the owner's choice made, and every other heading
    /// cut. `signed`: the heading of a column with money in and out, and the key of its money out.
    pub fn plain(form: Form, drop: BTreeSet<String>, signed: Option<(String, String)>) -> Reader {
        Reader {
            id: form.source.clone(),
            version: form.version,
            thing: "sheet".into(),
            form,
            drop,
            aliases: BTreeMap::new(),
            sure: BTreeSet::new(),
            skip_sheets: BTreeSet::new(),
            rows_after_heading: 0,
            plain: Some(Plain { signed }),
            keep: Keep::Nothing,
        }
    }

    /// The part of the text of a line of a statement that stays (only for `Form::bank`).
    pub fn with_keep(mut self, keep: Keep) -> Reader {
        self.keep = keep;
        self
    }

    fn known(&self, heading: &str) -> bool {
        self.form.columns.contains_key(heading)
            || self.drop.contains(heading)
            || self.aliases.contains_key(heading)
    }

    /// Whether a heading is one that this reader knows: a column, a dropped one or an alias.
    pub fn knows(&self, heading: &str) -> bool {
        self.known(heading)
    }

    /// How many headings this reader knows.
    pub fn heading_count(&self) -> usize {
        self.form.columns.len() + self.drop.len() + self.aliases.len()
    }

    /// The heading of the form that a heading of the file is.
    fn canon(&self, heading: &str) -> String {
        self.aliases
            .get(heading)
            .map_or(heading, String::as_str)
            .to_string()
    }

    /// The columns of which the owner said what they are: a cell of them that is unsure is taken as
    /// the form says (`Named::unsure`).
    pub fn with_sure_columns(mut self, columns: impl IntoIterator<Item = String>) -> Reader {
        self.sure = columns.into_iter().collect();
        self
    }

    /// The text of the cells of a row, when every cell is words.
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

    /// The first row of the first 30 that names the columns of the card: at least two known
    /// headings, and half of its cells. It is the first one and not the best one, so that rows above a
    /// later heading row are never skipped, and a new column in the first one is seen.
    fn find(&self, sheet: &Sheet) -> Option<(usize, Heads)> {
        for (i, row) in sheet.rows.iter().enumerate().take(WINDOW) {
            let Some(words) = Reader::words_of(row) else {
                continue;
            };
            let matches = words.iter().filter(|(_, t)| self.known(t)).count();
            if matches >= 2 && matches * 2 >= words.len() {
                return Some((i, words.iter().map(|(c, t)| (*c, self.canon(t))).collect()));
            }
        }
        None
    }

    /// A later row that is a row of headings: all its cells are words that the card knows.
    fn heading_row(&self, row: &Row) -> Option<Heads> {
        let words = Reader::words_of(row)?;
        let all = words.len() >= 2 && words.iter().all(|(_, t)| self.known(t));
        all.then(|| words.iter().map(|(c, t)| (*c, self.canon(t))).collect())
    }

    /// The headings that the card does not know, by the cell they stand in.
    fn new_headings(&self, sheet: &Sheet, row: &Row, heads: &Heads) -> Vec<(String, String)> {
        let at = |c: &Cell| c.reference(&sheet.name, row.number);
        let cells = row.cells.iter();
        let cells = cells.filter(|c| heads.get(&c.column).is_some_and(|h| !self.known(h)));
        cells.map(|c| (heads[&c.column].clone(), at(c))).collect()
    }

    /// The roles that the form needs, and no heading has: the first heading of each.
    fn missing(&self, heads: &Heads) -> Vec<String> {
        let present: BTreeSet<&str> = heads.values().map(String::as_str).collect();
        let mut roles: Vec<&Use> = Vec::new();
        let mut missing = Vec::new();
        // The money out of a signed column is the same column, so no heading holds it.
        let out_key = self.plain.as_ref().and_then(|p| p.signed.as_ref()).map(|(_, k)| k);
        for (heading, role) in &self.form.columns {
            if *role == Use::Nothing || roles.contains(&role) || Some(heading) == out_key {
                continue;
            }
            roles.push(role);
            let all = self.form.columns.iter().filter(|(_, r)| *r == role);
            if !all.into_iter().any(|(h, _)| present.contains(h.as_str())) {
                missing.push(heading.clone());
            }
        }
        missing
    }

    /// The headings of a sheet fit the card, or the first one that does not is named.
    fn check_heads(&self, sheet: &Sheet, row: &Row, heads: &Heads) -> Result<(), Refused> {
        if let Some((column, at)) = self.new_headings(sheet, row, heads).into_iter().next() {
            return Err(Refused::Form(Fault {
                why: Why::NewColumn,
                column,
                at,
            }));
        }
        let mut seen = BTreeSet::new();
        for c in &row.cells {
            if let Some(h) = heads.get(&c.column).filter(|h| !seen.insert(h.as_str())) {
                let at = c.reference(&sheet.name, row.number);
                return Err(Refused::Twice {
                    column: h.clone(),
                    at,
                });
            }
        }
        match self.missing(heads).into_iter().next() {
            Some(column) => Err(Refused::Form(Fault {
                why: Why::NoColumn,
                column,
                at: sheet.name.clone(),
            })),
            None => Ok(()),
        }
    }

    /// Whether the column holds an amount.
    fn is_money(&self, heading: &str) -> bool {
        matches!(
            self.form.columns.get(heading),
            Some(Use::Money { .. } | Use::Amount { .. } | Use::Paid)
        )
    }

    /// Reads a file. `are_orders` is the owner's answer to [`Refused::Buyer`] with `Why::Ask`.
    pub fn read(&self, book: &Book, are_orders: Option<bool>) -> Result<Imported, Refused> {
        let mut out = Imported::default();
        let mut rows: Vec<Vec<Named>> = Vec::new();
        for sheet in &book.sheets {
            let skipped = self.skip_sheets.contains(&sheet.name);
            if sheet.kind != SheetKind::Cells || skipped || sheet.rows.is_empty() {
                continue;
            }
            let Some((first, mut heads)) = self.find(sheet) else {
                let sheet = sheet.name.clone();
                return Err(Refused::NoHeading { sheet });
            };
            self.check_heads(sheet, &sheet.rows[first], &heads)?;
            out.sheets += 1;
            let mut skip = self.rows_after_heading;
            for row in &sheet.rows[first + 1..] {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                if let Some(next) = self.heading_row(row) {
                    self.check_heads(sheet, row, &next)?;
                    (heads, skip) = (next, self.rows_after_heading);
                    out.more_headings += 1;
                    continue;
                }
                self.row(
                    sheet,
                    row,
                    &heads,
                    book.kind == FileKind::Csv,
                    &mut out,
                    &mut rows,
                )?;
            }
        }
        if out.rows == 0 {
            return Err(Refused::Nothing);
        }
        // The rows go through the form together, so that what the file says was paid out judges the
        // lines of each row (`payout.rs`).
        let made = payout::made(&self.form, &rows).map_err(Refused::Form)?;
        (out.lines, out.differences) = (made.lines, made.differences);
        if self.form.bank {
            // The text of a line is shown by the name of the line; what tells two lines of one day
            // apart (a reference, the balance after it) is not an order number of anybody, and no
            // buyer is in it: it stays out of the judging of order numbers.
            let mut orders: Vec<Option<String>> = Vec::with_capacity(out.lines.len());
            for l in &mut out.lines {
                l.name = l.thing.take();
                orders.push(l.order.take());
            }
            out.left_out = leave_out(&mut out.lines, are_orders).map_err(Refused::Buyer)?;
            for (l, order) in out.lines.iter_mut().zip(orders) {
                l.order = order;
            }
            return Ok(out);
        }
        out.left_out = leave_out(&mut out.lines, are_orders).map_err(Refused::Buyer)?;
        Ok(out)
    }

    fn row(
        &self,
        sheet: &Sheet,
        row: &Row,
        heads: &Heads,
        csv: bool,
        out: &mut Imported,
        rows: &mut Vec<Vec<Named>>,
    ) -> Result<(), Refused> {
        let mut named: Vec<Named> = Vec::new();
        for c in &row.cells {
            let empty = c.text.trim().is_empty();
            let at = c.reference(&sheet.name, row.number);
            let Some(heading) = heads.get(&c.column) else {
                if empty {
                    continue;
                }
                // Under no heading: a plain sheet cuts it, a card refuses it.
                if self.plain.is_some() {
                    out.cut += 1;
                    continue;
                }
                return Err(Refused::Unnamed { at });
            };
            if self.drop.contains(heading) {
                out.cut += usize::from(!empty);
                continue;
            }
            if empty {
                continue;
            }
            // The text of a line of a statement: only the part that the owner chose is read.
            let text = if self.form.bank && self.form.columns.get(heading) == Some(&Use::Thing) {
                let kept = self.keep.cut(&c.text);
                out.cut += usize::from(kept != c.text.trim());
                if kept.is_empty() {
                    continue;
                }
                kept
            } else {
                c.text.clone()
            };
            // What the owner chose as words must not hold a person.
            let words_column = matches!(
                self.form.columns.get(heading),
                Some(Use::Thing | Use::Order | Use::Status(_))
            );
            let person = if self.form.bank && self.form.columns.get(heading) == Some(&Use::Order) {
                text.contains('@')
            } else {
                looks_like_person_data(&text)
            };
            if self.plain.is_some() && words_column && person {
                let column = heading.clone();
                return Err(Refused::Person { column, at });
            }
            let column = match self.plain.as_ref().and_then(|p| p.signed.as_ref()) {
                Some((h, out_key)) if h == heading && is_out(&c.text) => out_key.clone(),
                _ => heading.clone(),
            };
            let dotted = csv && self.is_money(&column) && thousands_like(&c.text);
            named.push(Named {
                column,
                at,
                text,
                unsure: c.unsure && !self.sure.contains(heading),
                kind: if dotted {
                    CellKind::Text
                } else {
                    c.kind.clone()
                },
            });
        }
        if named.is_empty() {
            return Ok(());
        }
        out.rows += 1;
        rows.push(named);
        Ok(())
    }
}

/// A minus before the number, or brackets round it: money out in a column with both.
fn is_out(text: &str) -> bool {
    let t = text.trim();
    let t = t
        .strip_prefix("Rp")
        .or_else(|| t.strip_prefix("IDR"))
        .map_or(t, str::trim_start);
    t.starts_with('-') || t.starts_with('(')
}

/// Words that say that a text is an address.
const ADDRESS_WORDS: [&str; 17] = [
    "jalan", "jl", "jln", "gang", "gg", "kecamatan", "kec", "kelurahan", "kel", "desa", "kabupaten",
    "kab", "kodepos", "street", "avenue", "road", "blok",
];

/// Whether a text looks like a phone number, an email or an address: an address has a word of
/// the street or the district and a number, or two of those words.
pub fn looks_like_person_data(text: &str) -> bool {
    if holds_buyer(text) {
        return true;
    }
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let mut address = words.iter().filter(|w| ADDRESS_WORDS.contains(w)).count();
    // "RT 03", "RW 02".
    address += words
        .windows(2)
        .filter(|p| matches!(p[0], "rt" | "rw") && p[1].bytes().all(|b| b.is_ascii_digit()))
        .count();
    let digit = text.chars().any(|c| c.is_ascii_digit());
    address >= 2 || (address == 1 && digit)
}

/// `150.000`, `-1.250`: one to three digits, a dot and exactly three digits.
fn thousands_like(text: &str) -> bool {
    let t = text.trim().trim_start_matches('-');
    let Some((whole, part)) = t.split_once('.') else {
        return false;
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    (1..=3).contains(&whole.len()) && part.len() == 3 && digits(whole) && digits(part)
}

/// Headings that a card does not know, each with the cell it stands in.
pub type Headings = Vec<(String, String)>;

/// What the headings of a file say about the cards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recognised {
    /// This card, by its place in the list: every heading is known and nothing is missing.
    One(usize),
    /// More than one card fits the same headings: the owner says which.
    Several(Vec<usize>),
    /// No card fits. The card that is nearest, and the headings of the file that it does not know,
    /// each by the cell, so that the owner is asked about them by name.
    Unknown {
        closest: Option<usize>,
        new: Headings,
    },
}

/// Which of the readers a file is for, by its headings and nothing else.
pub fn recognise(readers: &[Reader], book: &Book) -> Recognised {
    let mut fits = Vec::new();
    let mut nearest: Option<(usize, usize, Headings)> = None;
    for (n, reader) in readers.iter().enumerate() {
        let sheets = book.sheets.iter().filter(|s| s.kind == SheetKind::Cells);
        let sheets = sheets.filter(|s| !reader.skip_sheets.contains(&s.name) && !s.rows.is_empty());
        let Some(sheet) = sheets.into_iter().next() else {
            continue;
        };
        let Some((at, heads)) = reader.find(sheet) else {
            continue;
        };
        let row = &sheet.rows[at];
        let new = reader.new_headings(sheet, row, &heads);
        let matches = heads.values().filter(|h| reader.known(h)).count();
        if new.is_empty() && reader.missing(&heads).is_empty() {
            fits.push(n);
        }
        if nearest.as_ref().is_none_or(|(_, m, _)| matches > *m) {
            nearest = Some((n, matches, new));
        }
    }
    match fits.len() {
        1 => Recognised::One(fits[0]),
        0 => {
            let (closest, new) = match nearest {
                Some((n, _, new)) => (Some(n), new),
                None => (None, Vec::new()),
            };
            // Never more than a few, and never a long one: a name of a column is short.
            let new = new.into_iter().filter(|(h, _)| h.chars().count() <= 60);
            Recognised::Unknown {
                closest,
                new: new.take(5).collect(),
            }
        }
        _ => Recognised::Several(fits),
    }
}

/// The rules of a card that only this crate can judge: the form of each file must be one that
/// [`Form`] reads, its places and its words must be there, and a column that can hold a person is
/// never in the form, whatever it is used for: it is in `drop`.
pub fn check_form(card: &Card) -> Vec<Refusal> {
    let mut out = Vec::new();
    let mut no = |thing: &str, why: String| {
        out.push(Refusal {
            part: "read",
            why: format!("`{thing}`: {why}"),
        });
    };
    for read in card.read.iter().filter(|r| r.file.is_some()) {
        let thing = read.thing.as_str();
        let reader = match Reader::from_card(card, thing) {
            Ok(reader) => reader,
            Err(why) => {
                no(
                    thing,
                    format!("`form` is not one that the reader knows: {why}"),
                );
                continue;
            }
        };
        let form = &reader.form;
        for heading in form.columns.keys().filter(|h| looks_like_a_person(h)) {
            no(
                thing,
                format!(
                    "the column `{heading}` can hold a person: it goes in `drop`, not in the form"
                ),
            );
        }
        // What is wrong with the form in itself, said by the form.
        for why in form.faults() {
            no(thing, format!("the form: {why}"));
        }
        // The unit of the card and the columns in thousands are one statement.
        let money: Vec<&String> = form
            .columns
            .iter()
            .filter(|(_, u)| matches!(u, Use::Money { .. } | Use::Amount { .. } | Use::Paid))
            .map(|(h, _)| h)
            .collect();
        let thousand = card
            .money
            .as_ref()
            .is_some_and(|m| m.unit == reeve_connectors::cards::Unit::ThousandRupiah);
        let all_in = money.iter().all(|h| form.in_thousands.contains(*h));
        let none_in = money.iter().all(|h| !form.in_thousands.contains(*h));
        if (thousand && !all_in) || (!thousand && !none_in) {
            no(
                thing,
                "`money.unit` and `in_thousands` of the form say different things: thousands of rupiah in all money columns, or in none".into(),
            );
        }
        for (heading, role) in &form.columns {
            match role {
                Use::Status(words) if words.is_empty() => {
                    no(thing, format!("`{heading}` is a status with no words"));
                }
                Use::What(words) if words.is_empty() => {
                    no(
                        thing,
                        format!("`{heading}` says the kind of a row with no words"),
                    );
                }
                _ => {}
            }
        }
    }
    out
}
