//! T-DP-755 (BP-5.8.1.1): rows into money lines. One form for a shop, a web shop, a service, a trip,
//! content and rent: what a column means is data of the card ([`Form`]), and this is the only code.
//!
//! A row comes with the names of its columns, without buyers (T-CN-757). It is read whole or the file
//! is refused with the name of the column and the cell. Nothing is guessed: a column, a word or a way
//! of writing that the card does not know is said, not skipped. The one thing that is counted without
//! being known is a deduction with a new name: it keeps its name ([`Line::name`]), so that the sum is
//! right and the owner sees what it is called.

use super::line::{Day, Head, Kind, Line, Once, Origin, Way, FORMAT};
use crate::schedule::Date;
use reeve_connectors::forms::sheet::CellKind;
use reeve_verify::Lang;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One cell with the name of its column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// The heading, as the file writes it.
    pub column: String,
    /// `Sales!B7`, from `Cell::reference`.
    pub at: String,
    pub text: String,
    pub kind: CellKind,
    /// The sheet writes this number in a way that Reeve does not know: it may be a day or a percent
    /// (`Cell::unsure`). It never becomes money, a day or an order number. When the owner has said what
    /// the column is, the reader sets it to `false`.
    pub unsure: bool,
}

pub type Row = Vec<Named>;

/// How a card says what its columns are. A part of the card of a place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Form {
    /// The id and the version of the card.
    pub source: String,
    pub version: u32,
    pub once: Once,
    /// A statement of an account ([`super::once`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bank: bool,
    pub place: Place,
    /// Every column of the form. One that is not in here is new, and the file is refused.
    pub columns: BTreeMap<String, Use>,
    /// How a day is written when the cell is text. `None`: only real days, or `2026-12-03`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days: Option<DaysAs>,
    /// The sign between thousands when an amount is text: `.` or `,`. `None`: the owner is asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thousands: Option<char>,
    /// The columns of money that are in thousands of rupiah: `13` is Rp13.000. Named by the card and
    /// never guessed. Left out: whole rupiah.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub in_thousands: BTreeSet<String>,
    /// Every sale in this file is one piece: a job, a seat, a room for a month. Left out, and without a
    /// column of pieces, the number is not known.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub one_each: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Place {
    Fixed(String),
    /// A column says it: `{"column": {"name": "Channel", "words": {"Tokopedia": "tokopedia"}}}`.
    Column {
        name: String,
        words: BTreeMap<String, String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DaysAs {
    /// 3/12/2026 is 3 December.
    DayFirst,
    /// 12/3/2026 is 3 December.
    MonthFirst,
}

/// The sign a figure has in the file when it goes its usual way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sign {
    Plus,
    Minus,
}

/// What a column is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Use {
    Order,
    /// The number of a row that is a sum of many orders: a statement of a place. It makes the row
    /// count once, and is never an order (BR-034).
    Sum,
    Thing,
    /// Colour, size, day of a trip: the thing is "Totebag, Merah" then.
    Variant,
    /// How many pieces the row is about: a whole number.
    Pieces,
    /// The price of one piece, in whole rupiah. With the pieces it proves what a sale of the row is
    /// for: pieces times this is the sale, or the file is refused ([`Why::Unit`]); nothing is
    /// guessed from the likeness of two numbers.
    Unit,
    /// The day it counts.
    Day,
    /// The day it was paid out. Empty: not yet.
    PaidOut,
    /// Read by [`Place::Column`].
    Place,
    /// What became of the order. A word that is not in here refuses the file.
    Status(BTreeMap<String, Became>),
    /// An amount of one kind, the same in each row.
    Money {
        kind: Kind,
        sign: Sign,
    },
    /// The word that says which kind the row is, for a form with one amount in each row.
    What(BTreeMap<String, Kind>),
    /// The amount that belongs to [`Use::What`]. `signed`: what goes out is written with a minus.
    Amount {
        signed: bool,
    },
    /// What was paid out for this row: the judge over its amounts ([`super::payout`]).
    Paid,
    /// Known, and not needed.
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Became {
    Counts,
    /// No money came of it.
    CalledOff,
}

/// Why the rows do not become money lines. None of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Why {
    /// A column that the card does not know.
    NewColumn,
    /// A column that the card needs is not in the row.
    NoColumn,
    /// A row that is a sum of orders has no number.
    NoNumber,
    /// The day is missing or is not a day.
    Day,
    /// Not an amount.
    Amount,
    /// Not a whole number of pieces.
    Pieces,
    /// The sale of the row is not the price of one piece times the number of pieces: it may be for
    /// one piece, or for the whole row, and nobody can tell which.
    Unit,
    /// Not whole rupiah.
    Parts,
    /// The amount is text with dots or commas, and the card does not say which are thousands.
    Thousands,
    /// The formula has no result in the file, or the cell is an error of the sheet.
    NoResult,
    /// More than 15 digits kept as a number: the last ones are lost.
    LongNumber,
    /// The sheet writes the cell in a way that Reeve does not know: a number, a day or a percent.
    Unsure,
    /// A day, a time, a percent or yes/no where an order number or a thing belongs.
    Name,
    /// A status, a place or a kind of row that the card does not know.
    NewWord,
}

/// The column by its name and the cell. What is in the cell is not in here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub why: Why,
    pub column: String,
    pub at: String,
}

impl Fault {
    pub fn words(&self, lang: Lang) -> String {
        let (c, at) = (&self.column, &self.at);
        let (en, id) = match self.why {
            Why::NewColumn => (
                format!("This file has a new column \"{c}\"."),
                format!("File ini punya kolom baru \"{c}\"."),
            ),
            Why::NoColumn => (
                format!("The column \"{c}\" is missing."),
                format!("Kolom \"{c}\" tidak ada."),
            ),
            Why::NoNumber => (
                format!("The row of cell {at} has nothing in \"{c}\", so Reeve cannot tell this payout from another."),
                format!("Baris sel {at} tidak punya isi di \"{c}\", jadi Reeve tidak bisa membedakan pencairan ini dari yang lain."),
            ),
            Why::Day => (
                format!("Cell {at} (\"{c}\") is not a day that Reeve can read."),
                format!("Sel {at} (\"{c}\") bukan tanggal yang bisa dibaca Reeve."),
            ),
            Why::Amount => (
                format!("Cell {at} (\"{c}\") is not an amount that Reeve can read."),
                format!("Sel {at} (\"{c}\") bukan jumlah uang yang bisa dibaca Reeve."),
            ),
            Why::Pieces => (
                format!("Cell {at} (\"{c}\") is not a whole number of pieces."),
                format!("Sel {at} (\"{c}\") bukan jumlah barang yang bulat."),
            ),
            Why::Unit => (
                format!("Cell {at} (\"{c}\") is not the price of one piece times the number of pieces. Is it for one piece or for all of them?"),
                format!("Sel {at} (\"{c}\") bukan harga satu barang dikali jumlah barang. Apakah ini untuk satu barang atau untuk semuanya?"),
            ),
            Why::Parts => (
                format!("Cell {at} (\"{c}\") is not in whole rupiah."),
                format!("Sel {at} (\"{c}\") bukan rupiah penuh."),
            ),
            Why::Thousands => (
                format!("In cell {at} (\"{c}\") the amount has dots or commas. Is 1.500 one thousand five hundred, or one and a half?"),
                format!("Di sel {at} (\"{c}\") jumlahnya memakai titik atau koma. Apakah 1.500 itu seribu lima ratus, atau satu setengah?"),
            ),
            Why::NoResult => (
                format!("Cell {at} (\"{c}\") has a formula without a result. Open the file in your sheet program, save it, and try again."),
                format!("Sel {at} (\"{c}\") berisi rumus tanpa hasil. Buka file di program lembar kerja, simpan, lalu coba lagi."),
            ),
            Why::LongNumber => (
                format!("Cell {at} (\"{c}\") lost its last digits, because the sheet kept a long number as an amount. Export the file again."),
                format!("Sel {at} (\"{c}\") kehilangan angka terakhirnya, karena nomor panjang disimpan sebagai angka biasa. Ekspor lagi filenya."),
            ),
            Why::Unsure => (
                format!("Cell {at} (\"{c}\") is written in a way that Reeve does not know. Is this column an amount, a day or a percent?"),
                format!("Sel {at} (\"{c}\") ditulis dengan cara yang belum dikenal Reeve. Apakah kolom ini jumlah uang, tanggal, atau persen?"),
            ),
            Why::Name => (
                format!("Cell {at} (\"{c}\") holds a day or a percent where a number or a name belongs. A sheet turns \"3-4\" into a day by itself. Export the file again, or make the column text."),
                format!("Sel {at} (\"{c}\") berisi tanggal atau persen, padahal seharusnya nomor atau nama. Lembar kerja mengubah \"3-4\" menjadi tanggal dengan sendirinya. Ekspor lagi filenya, atau jadikan kolomnya teks."),
            ),
            Why::NewWord => (
                format!("Cell {at} (\"{c}\") has a word that Reeve does not know."),
                format!("Sel {at} (\"{c}\") berisi kata yang belum dikenal Reeve."),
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

/// The lines of one row, and what the file says was paid out for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub lines: Vec<Line>,
    pub paid: Option<Paid>,
}

/// An amount that was paid out, with its cell and its day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paid {
    pub amount: i64,
    pub at: String,
    pub day: Day,
    pub order: Option<String>,
    pub sum: Option<String>,
    pub place: String,
}

impl Form {
    /// The head of the import for these lines.
    pub fn head(&self, file: &str, as_of: Day, lines: usize) -> Head {
        Head {
            format: FORMAT,
            file: file.into(),
            source: self.source.clone(),
            version: self.version,
            once: self.once,
            bank: self.bank,
            as_of,
            lines: u32::try_from(lines).unwrap_or(u32::MAX),
        }
    }

    /// What is wrong with the form itself, before any file is read: for the check of a card. Empty: it
    /// can be used. English, for the one who writes a card.
    pub fn faults(&self) -> Vec<String> {
        let mut out = Vec::new();
        let with = |what: fn(&Use) -> bool| -> Vec<&str> {
            let all = self.columns.iter().filter(|(_, u)| what(u));
            all.map(|(name, _)| name.as_str()).collect()
        };
        for (what, columns) in [
            ("the order", with(|u| *u == Use::Order)),
            ("the sum of orders", with(|u| *u == Use::Sum)),
            ("the thing", with(|u| *u == Use::Thing)),
            ("the variant", with(|u| *u == Use::Variant)),
            ("how many pieces", with(|u| *u == Use::Pieces)),
            ("the price of one piece", with(|u| *u == Use::Unit)),
            ("the day", with(|u| *u == Use::Day)),
            ("the day it was paid out", with(|u| *u == Use::PaidOut)),
            (
                "what became of the order",
                with(|u| matches!(u, Use::Status(_))),
            ),
            ("which kind the row is", with(|u| matches!(u, Use::What(_)))),
            (
                "the amount of the row",
                with(|u| matches!(u, Use::Amount { .. })),
            ),
            ("what was paid out", with(|u| *u == Use::Paid)),
        ] {
            if columns.len() > 1 {
                out.push(format!("two columns say {what}: {}", columns.join(", ")));
            }
        }
        if with(|u| matches!(u, Use::Day | Use::PaidOut)).is_empty() {
            out.push("no column says the day".into());
        }
        let (amount, what) = (
            with(|u| matches!(u, Use::Amount { .. })),
            with(|u| matches!(u, Use::What(_))),
        );
        if amount.is_empty() != what.is_empty() {
            out.push("an amount and the column that says its kind belong together".into());
        }
        let money = with(|u| matches!(u, Use::Money { .. } | Use::Amount { .. } | Use::Paid));
        if with(|u| matches!(u, Use::Money { .. } | Use::Amount { .. })).is_empty() {
            out.push("no column is money".into());
        }
        for column in &self.in_thousands {
            if !money.contains(&column.as_str()) {
                out.push(format!(
                    "in_thousands names \"{column}\", which is no column of money"
                ));
            }
        }
        if self.once == Once::Orders && with(|u| *u == Use::Order).is_empty() {
            out.push("a file of orders needs the column of the order".into());
        }
        // A row is an order or a sum of many. A sum names no order and no thing.
        let of_one = |u: &Use| {
            use Use::{Order, Pieces, Status, Thing, Variant};
            matches!(u, Order | Thing | Variant | Pieces | Status(_))
        };
        let sum = !with(|u| *u == Use::Sum).is_empty();
        if sum && (self.once == Once::Orders || self.bank || self.one_each) {
            out.push("a row that is a sum of orders counts by rows, and is no statement of an account and no single piece".into());
        }
        if sum && !with(of_one).is_empty() {
            let columns = with(of_one).join(", ");
            out.push(format!(
                "a sum of orders has no order and no thing of its own: {columns}"
            ));
        }
        if self.one_each && !with(|u| *u == Use::Pieces).is_empty() {
            out.push("a column says how many pieces, so not every row is one".into());
        }
        if with(|u| *u == Use::Pieces).is_empty() && !with(|u| *u == Use::Unit).is_empty() {
            out.push("a price of one piece needs the column of the pieces".into());
        }
        if with(|u| *u == Use::Thing).is_empty() && !with(|u| *u == Use::Variant).is_empty() {
            out.push("a variant needs the column of the thing".into());
        }
        let places = with(|u| *u == Use::Place);
        match &self.place {
            Place::Column { name, words } => {
                if places != [name.as_str()] {
                    out.push(format!(
                        "the column of the place is \"{name}\", and it alone has the use \"place\""
                    ));
                }
                if words.is_empty() {
                    out.push("no word of the place is known".into());
                }
            }
            Place::Fixed(_) if !places.is_empty() => {
                out.push("the place is fixed, and a column says it too".into());
            }
            Place::Fixed(_) => {}
        }
        if self
            .thousands
            .is_some_and(|sign| sign != '.' && sign != ',')
        {
            out.push("the sign between thousands is . or ,".into());
        }
        out
    }

    /// One row. `Ok` with no line: there was no money in it.
    pub fn row(&self, row: &[Named]) -> Result<Read, Fault> {
        if let Some(new) = row.iter().find(|c| !self.columns.contains_key(&c.column)) {
            return Err(fault(new, Why::NewColumn));
        }
        // A cell without words is an empty cell. `-` is how many forms write "nothing".
        let full = |c: &&Named| !matches!(c.text.trim(), "" | "-");
        let of = |what: fn(&Use) -> bool| {
            let mut cells = row.iter().filter(full);
            cells.find(|c| what(&self.columns[&c.column]))
        };
        let words = |c: &Named| -> Result<String, Fault> {
            match can_be_read(c)?.kind {
                CellKind::Text | CellKind::Number => Ok(c.text.trim().to_string()),
                _ => Err(fault(c, Why::Name)),
            }
        };
        // What became of an order, or which kind a row is, may be a yes or a no.
        let known_word = |c: &Named| match can_be_read(c)?.kind {
            CellKind::YesNo(_) => Ok(c.text.trim().to_string()),
            _ => words(c),
        };
        let day = |c: &Named| self.day(can_be_read(c)?).ok_or_else(|| fault(c, Why::Day));
        let paid_out = of(|u| *u == Use::PaidOut).map(day).transpose()?;
        let counts = match of(|u| *u == Use::Day) {
            Some(c) => Some(day(c)?),
            None => paid_out,
        };
        let order = of(|u| *u == Use::Order).map(words).transpose()?;
        let sum = of(|u| *u == Use::Sum).map(words).transpose()?;
        let thing = of(|u| *u == Use::Thing).map(words).transpose()?;
        let variant = of(|u| *u == Use::Variant).map(words).transpose()?;
        let thing = match (thing, variant) {
            (Some(thing), Some(variant)) => Some(format!("{thing}, {variant}")),
            (thing, variant) => thing.or(variant),
        };
        let pieces = match of(|u| *u == Use::Pieces) {
            Some(c) => Some(pieces(can_be_read(c)?).ok_or_else(|| fault(c, Why::Pieces))?),
            None => self.one_each.then_some(1),
        };
        let mut called_off = false;
        if let Some(c) = of(|u| matches!(u, Use::Status(_))) {
            let Use::Status(known) = &self.columns[&c.column] else {
                unreachable!("found by its use");
            };
            let became = known
                .get(&known_word(c)?)
                .ok_or_else(|| fault(c, Why::NewWord))?;
            called_off = *became == Became::CalledOff;
        }

        // The amounts: a column of one kind each, or one amount with a word beside it.
        let mut money: Vec<(Kind, u64, Option<String>, &Named)> = Vec::new();
        for c in row.iter().filter(full) {
            match &self.columns[&c.column] {
                Use::Money { kind, sign } => {
                    let n = self.amount(c)?;
                    let usual = if *sign == Sign::Plus { n } else { -n };
                    let (kind, name) = turned(*kind, usual, &c.column);
                    money.push((kind, n.unsigned_abs(), name, c));
                }
                Use::Amount { signed } => {
                    let what = of(|u| matches!(u, Use::What(_)));
                    let what = what.ok_or_else(|| fault(c, Why::NoColumn))?;
                    let Use::What(known) = &self.columns[&what.column] else {
                        unreachable!("found by its use");
                    };
                    let (word, n) = (known_word(what)?, self.amount(c)?);
                    let (kind, name) = match (known.get(&word), signed) {
                        // With a sign the amount says its way itself.
                        (Some(kind), true) => {
                            let usual = if kind.way() == Way::In { n } else { -n };
                            turned(*kind, usual, &word)
                        }
                        (Some(kind), false) => turned(*kind, n, &word),
                        (None, true) if n > 0 => (Kind::OtherIn, Some(word)),
                        (None, true) => (Kind::OtherOut, Some(word)),
                        (None, false) => return Err(fault(what, Why::NewWord)),
                    };
                    money.push((kind, n.unsigned_abs(), name, c));
                }
                _ => {}
            }
        }
        // With the price of one piece the file proves what a sale is for: the pieces times it.
        if let (Some(unit), Some(n)) = (of(|u| *u == Use::Unit), pieces) {
            let each = self.amount(unit)?;
            let sales = money.iter().filter(|(kind, ..)| *kind == Kind::Sale);
            for (.., c) in sales {
                if self.amount(c)?.checked_abs() != each.checked_mul(i64::from(n)) {
                    return Err(fault(c, Why::Unit));
                }
            }
        }
        let paid = of(|u| *u == Use::Paid);
        let paid = paid.map(|c| Ok((self.amount(c)?, c))).transpose()?;
        if money.is_empty() && paid.is_none() {
            return Ok(Read {
                lines: Vec::new(),
                paid: None,
            });
        }

        // A sum without its number could be counted twice, or be taken for a sale.
        let needs = self.columns.iter().find(|(_, u)| **u == Use::Sum);
        if let (Some((column, _)), None) = (needs, &sum) {
            return Err(Fault {
                why: Why::NoNumber,
                column: column.clone(),
                at: row.first().map_or(String::new(), |c| c.at.clone()),
            });
        }
        let place = self.place(row, words)?;
        let missing = || {
            let is_day = |(_, u): &(&String, &Use)| **u == Use::Day || **u == Use::PaidOut;
            let column = self.columns.iter().find(is_day);
            let at = row.first().map_or(String::new(), |c| c.at.clone());
            Fault {
                why: Why::Day,
                column: column.map_or(String::new(), |(name, _)| name.clone()),
                at,
            }
        };
        let counts = counts.ok_or_else(missing)?;
        let line = |kind, amount, name, at: &str| Line {
            kind,
            amount,
            day: counts,
            paid_out,
            order: order.clone(),
            sum: sum.clone(),
            thing: thing.clone(),
            name,
            pieces: pieces.filter(|_| kind == Kind::Sale),
            place: place.clone(),
            origin: Origin::Cell(at.into()),
        };
        // An order that was called off says so with a sale of Rp0, for the file that was read before.
        let shown = self.once == Once::Orders && order.is_some();
        if called_off {
            let first = money.iter().find(|(kind, ..)| *kind == Kind::Sale);
            let lines = first
                .filter(|_| shown)
                .map(|(.., c)| line(Kind::Sale, 0, None, &c.at));
            return Ok(Read {
                lines: lines.into_iter().collect(),
                paid: None,
            });
        }
        let counted = money
            .into_iter()
            .filter(|(kind, amount, ..)| *amount > 0 || (shown && *kind == Kind::Sale));
        Ok(Read {
            lines: counted
                .map(|(kind, amount, name, c)| line(kind, amount, name, &c.at))
                .collect(),
            paid: paid.map(|(amount, c)| Paid {
                amount,
                at: c.at.clone(),
                day: paid_out.unwrap_or(counts),
                order: order.clone(),
                sum: sum.clone(),
                place: place.clone(),
            }),
        })
    }

    fn place(
        &self,
        row: &[Named],
        words: impl Fn(&Named) -> Result<String, Fault>,
    ) -> Result<String, Fault> {
        match &self.place {
            Place::Fixed(place) => Ok(place.clone()),
            Place::Column { name, words: known } => {
                let c = row.iter().find(|c| c.column == *name).ok_or(Fault {
                    why: Why::NoColumn,
                    column: name.clone(),
                    at: row.first().map_or(String::new(), |c| c.at.clone()),
                })?;
                let place = known.get(&words(c)?);
                place.cloned().ok_or_else(|| fault(c, Why::NewWord))
            }
        }
    }

    fn day(&self, c: &Named) -> Option<Day> {
        let text = match &c.kind {
            CellKind::Day(day) => day,
            CellKind::DayTime(at) => at.get(..10)?,
            CellKind::Text => c.text.trim(),
            _ => return None,
        };
        // The time after a day is not needed.
        let text = text.split([' ', 'T']).next()?;
        if let Ok(day) = Day::try_from(text.to_string()) {
            return Some(day);
        }
        let mut parts = text.split(['/', '-', '.']).map(|p| {
            let short = (1..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
            short.then(|| p.parse::<u32>().ok()).flatten()
        });
        let (a, b, year) = (parts.next()??, parts.next()??, parts.next()??);
        if parts.next().is_some() {
            return None;
        }
        let (day, month) = match self.days? {
            DaysAs::DayFirst => (a, b),
            DaysAs::MonthFirst => (b, a),
        };
        // "03/12/26" is this century.
        let year = i64::from(if year < 100 { 2000 + year } else { year });
        Day::new(Date { year, month, day })
    }

    /// Whole rupiah, with the sign of the file.
    fn amount(&self, c: &Named) -> Result<i64, Fault> {
        let zeros = if self.in_thousands.contains(&c.column) {
            3
        } else {
            0
        };
        match can_be_read(c)?.kind {
            CellKind::Number => number(&c.text, zeros),
            CellKind::Text => written(&c.text, self.thousands, zeros),
            _ => Err(Why::Amount),
        }
        .map_err(|why| fault(c, why))
    }
}

/// Nothing is taken from a cell that has lost what was in it, or that nobody can tell apart.
fn can_be_read(c: &Named) -> Result<&Named, Fault> {
    match c.kind {
        CellKind::Formula | CellKind::SheetError => Err(fault(c, Why::NoResult)),
        CellKind::LongNumber => Err(fault(c, Why::LongNumber)),
        _ if c.unsure => Err(fault(c, Why::Unsure)),
        _ => Ok(c),
    }
}

fn fault(c: &Named, why: Why) -> Fault {
    Fault {
        why,
        column: c.column.clone(),
        at: c.at.clone(),
    }
}

/// An amount that goes against the way of its kind (a fee that was given back) is not that kind: it
/// is other money, and keeps the name the file gives it. So does every "other" amount.
fn turned(kind: Kind, usual: i64, called: &str) -> (Kind, Option<String>) {
    let name = Some(called.to_string());
    match (kind, usual < 0) {
        (Kind::OtherIn | Kind::OtherOut, false) => (kind, name),
        (_, false) => (kind, None),
        (_, true) if kind.way() == Way::In => (Kind::OtherOut, name),
        (_, true) => (Kind::OtherIn, name),
    }
}

/// `3`, `3.0`. Nothing is half a piece, and an empty cell says nothing (it is not here).
fn pieces(c: &Named) -> Option<u32> {
    let whole = matches!(c.kind, CellKind::Number | CellKind::Text);
    let n = number(&c.text, 0).ok().filter(|n| whole && *n >= 0);
    n.and_then(|n| u32::try_from(n).ok())
}

/// A number as a sheet keeps it: `13000`, `-13000.0`, `1.3E4`. `zeros`: 3 for thousands of rupiah.
fn number(text: &str, zeros: usize) -> Result<i64, Why> {
    let text = text.trim();
    let (minus, text) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (mantissa, power) = match text.split_once(['e', 'E']) {
        Some((m, p)) => (m, p.parse::<i32>().map_err(|_| Why::Amount)?),
        None => (text, 0),
    };
    let (whole, part) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(part) || !(-20..=20).contains(&power) {
        return Err(Why::Amount);
    }
    // The point moves by the power; what is left behind it has to be nothing.
    let all = format!("{whole}{part}");
    let point = whole.len() as i32 + power + zeros as i32;
    let (front, back) = if point <= 0 {
        (String::new(), all)
    } else if point as usize >= all.len() {
        (
            format!("{all:0<width$}", width = point as usize),
            String::new(),
        )
    } else {
        let (front, back) = all.split_at(point as usize);
        (front.to_string(), back.to_string())
    };
    if back.bytes().any(|b| b != b'0') {
        return Err(Why::Parts);
    }
    let front = front.trim_start_matches('0');
    let n = if front.is_empty() {
        0
    } else {
        front.parse::<i64>().map_err(|_| Why::Amount)?
    };
    Ok(if minus { -n } else { n })
}

/// An amount as people write it: `Rp13.000`, `-1,250`, `(1.250)`, `13.000,00`. `zeros`: 3 for
/// thousands of rupiah.
fn written(text: &str, thousands: Option<char>, zeros: usize) -> Result<i64, Why> {
    let mut text = text.trim();
    let mut minus = false;
    if let Some(inside) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        (minus, text) = (true, inside.trim());
    }
    // The minus may stand before or after "Rp".
    for _ in 0..2 {
        if let Some(rest) = text.strip_prefix('-') {
            if minus {
                return Err(Why::Amount);
            }
            (minus, text) = (true, rest.trim_start());
        }
        let bare = text.strip_prefix("Rp").or_else(|| text.strip_prefix("IDR"));
        text = bare.map_or(text, |t| t.trim_start_matches('.').trim_start());
    }
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let mut behind = 0i64;
    let n = if digits(text) {
        text.parse::<i64>().map_err(|_| Why::Amount)?
    } else {
        if !text.chars().all(|c| c.is_ascii_digit() || ".,".contains(c)) || text.is_empty() {
            return Err(Why::Amount);
        }
        let mark = thousands.ok_or(Why::Thousands)?;
        let point = if mark == '.' { ',' } else { '.' };
        let (whole, part) = text.split_once(point).unwrap_or((text, "0"));
        let mut groups = whole.split(mark);
        let first = groups.next().unwrap_or_default();
        let right = (1..=3).contains(&first.len()) || !whole.contains(mark);
        // Three digits after the other sign may be thousands too: "1.250,000" is nobody's amount.
        let cents = digits(part) && part.len() <= 2;
        if !digits(first) || !right || !groups.all(|g| g.len() == 3 && digits(g)) || !cents {
            return Err(Why::Amount);
        }
        let part = part.trim_end_matches('0');
        if part.len() > zeros {
            return Err(Why::Parts);
        }
        // "12,5" in thousands is Rp12.500.
        behind = format!("{part:0<zeros$}").parse().unwrap_or(0);
        whole
            .replace(mark, "")
            .parse::<i64>()
            .map_err(|_| Why::Amount)?
    };
    let n = n.checked_mul(10i64.pow(zeros as u32)).ok_or(Why::Amount)? + behind;
    Ok(if minus { -n } else { n })
}
