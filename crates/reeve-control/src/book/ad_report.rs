//! T-CN-758 (BP-5.8.3), third PR: the report of the ads of a place, read for the ads of
//! `ads.rs` (T-DP-757). The owner chooses the columns as for a plain sheet ([`super::plain_sheet`]);
//! what comes out is what was spent, for which place and period, and nothing of the campaigns.
//!
//! - **What a report says is `AdReport`**: `spent` is one [`AdSpend`] for each row with money, in
//!   whole rupiah; `covers` is the period the report itself states, and `None` when it states none.
//!   A day without a row is Rp0 only when the report says it covers that day, so a report of one row
//!   a day has no `covers`, and a report with a first day and a last day in each row has the span of
//!   its rows. (A row with Rp0 makes no `AdSpend`, so a period at its edges with no spend is a
//!   shorter `covers`; that is the safe way round: fewer days covered, more months "before ads".)
//! - **A period total is one row.** One over two months stays one row, with its first and last day;
//!   it is not split here, and `ads.rs` asks the owner.
//! - **Never a campaign.** Only the columns that the owner chose are read, every other one is cut
//!   before any cell exists; the optional column of products is cleaned of buyers like `Line.thing`.
//! - **Tax.** A report with the spend twice, with and without tax, is asked (`Question::Tax`) until
//!   the owner says which column is what was really paid (`AdChoice.confirmed`).
//! - **Days and amounts** are asked once with two examples of the file, never guessed, as for a plain
//!   sheet.
//!
//! No line of the book is made: this is not `Kind::Ad`, which means "taken from the payout".

use super::line::{Day, Kind, Origin};
use super::lines::{DaysAs, Fault, Form, Why};
use super::plain_sheet::{
    place_is_fine, settle_columns, Columns, Mistake, Question, Stop,
};
use super::shop_file::{Reader, Refused};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use reeve_connectors::forms::sheet::Book;

/// What the owner chose in a report of ads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdChoice {
    /// The column with the day, or the first day of the period of a row.
    pub from: String,
    /// The column with the last day of the period of a row, when each row is a period.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// The column with what was spent.
    pub spent: String,
    /// A column of products, when the report has one. Never a campaign.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thing: Option<String>,
    /// The place the ads were for, in the owner's word: `shopee`, `tiktok-shop`.
    pub place: String,
    /// The owner said that `spent` is what was really paid.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days: Option<DaysAs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thousands: Option<char>,
}

/// What was spent on the ads of a place in a period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdSpend {
    pub place: String,
    pub from: Day,
    pub to: Day,
    /// Whole rupiah, above zero.
    pub amount: u64,
    pub thing: Option<String>,
    pub origin: Origin,
}

/// The ads of a report.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AdReport {
    /// The period that the report itself states, if it states one.
    pub covers: Option<(Day, Day)>,
    pub spent: Vec<AdSpend>,
    /// Rows that were read, and cells that were cut.
    pub rows: usize,
    pub cut: usize,
}

/// Words that say that a column is with or without tax.
const TAX_WORDS: [&str; 17] = [
    "tax", "pajak", "ppn", "vat", "incl", "excl", "including", "excluding", "inc", "exc", "dengan",
    "tanpa", "sebelum", "setelah", "before", "after", "with",
];

/// The name of a column without the words of tax.
fn untaxed(heading: &str) -> String {
    let lower = heading.to_lowercase();
    let words = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    words.filter(|w| !TAX_WORDS.contains(w) && *w != "without").collect::<Vec<_>>().join(" ")
}

/// The column of the report that is the same spend with another tax, if there is one.
fn other_with_tax<'a>(columns: &'a Columns, chosen: &str) -> Option<&'a str> {
    let like = untaxed(chosen);
    columns
        .names
        .iter()
        .find(|n| n.as_str() != chosen && untaxed(n) == like && !like.is_empty())
        .map(String::as_str)
}

impl AdChoice {
    fn chosen(&self) -> Vec<&str> {
        let mut all = vec![self.from.as_str()];
        all.extend(self.to.as_deref());
        all.push(&self.spent);
        all.extend(self.thing.as_deref());
        all
    }

    /// The choice fits the file, and no column is chosen twice.
    pub fn check(&self, columns: &Columns) -> Result<(), Mistake> {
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
        Ok(())
    }

    fn form(&self, days: Option<DaysAs>, thousands: Option<char>) -> Result<Form, String> {
        let mut columns = serde_json::Map::new();
        columns.insert(self.from.clone(), json!("day"));
        if let Some(to) = &self.to {
            columns.insert(to.clone(), json!("paid_out"));
        }
        columns.insert(self.spent.clone(), json!({"money": {"kind": "ad", "sign": "plus"}}));
        if let Some(t) = &self.thing {
            columns.insert(t.clone(), json!("thing"));
        }
        let mut form = json!({
            "source": "ad-report", "version": 1, "once": "rows",
            "place": {"fixed": self.place}, "columns": columns,
        });
        let object = form.as_object_mut().expect("an object");
        if let Some(d) = days {
            object.insert("days".into(), serde_json::to_value(d).map_err(|e| e.to_string())?);
        }
        if let Some(t) = thousands {
            object.insert("thousands".into(), Value::String(t.to_string()));
        }
        serde_json::from_value(form).map_err(|e| e.to_string())
    }
}

/// The questions that the file and the choice leave open. Empty: it can be read.
pub fn questions(book: &Book, columns: &Columns, choice: &AdChoice) -> Result<Vec<Question>, Stop> {
    choice.check(columns).map_err(Stop::Choice)?;
    let days: Vec<&str> = std::iter::once(choice.from.as_str()).chain(choice.to.as_deref()).collect();
    let (_, mut asks) = settle_columns(
        book,
        columns,
        &days,
        &[choice.spent.as_str()],
        (choice.days, choice.thousands),
    )?;
    if !choice.confirmed {
        if let Some(other) = other_with_tax(columns, &choice.spent) {
            asks.push(Question::Tax { column: choice.spent.clone(), other: other.to_string() });
        }
    }
    Ok(asks)
}

/// Reads the report by the choice and by nothing else.
pub fn read(book: &Book, columns: &Columns, choice: &AdChoice) -> Result<AdReport, Stop> {
    let asks = questions(book, columns, choice)?;
    if !asks.is_empty() {
        return Err(Stop::Ask(asks));
    }
    let days: Vec<&str> = std::iter::once(choice.from.as_str()).chain(choice.to.as_deref()).collect();
    let (settled, _) = settle_columns(
        book,
        columns,
        &days,
        &[choice.spent.as_str()],
        (choice.days, choice.thousands),
    )?;
    let form = choice
        .form(settled.days, settled.thousands)
        .map_err(|e| Stop::Choice(Mistake::Words(e)))?;
    let chosen: BTreeSet<&str> = choice.chosen().into_iter().collect();
    let drop: BTreeSet<String> = columns
        .names
        .iter()
        .filter(|n| !chosen.contains(n.as_str()))
        .cloned()
        .collect();
    let got = Reader::plain(form, drop, None).read(book, None).map_err(Stop::Refused)?;
    let mut spent = Vec::new();
    for l in got.lines.into_iter().filter(|l| l.kind == Kind::Ad && l.amount > 0) {
        let to = l.paid_out.unwrap_or(l.day);
        if to < l.day {
            // A period that ends before it starts is no period.
            let at = match &l.origin {
                Origin::Cell(c) => c.clone(),
                Origin::Rule { .. } => String::new(),
            };
            let column = choice.to.clone().unwrap_or_default();
            return Err(Stop::Refused(Refused::Form(Fault { why: Why::Day, column, at })));
        }
        spent.push(AdSpend { place: l.place, from: l.day, to, amount: l.amount, thing: l.thing, origin: l.origin });
    }
    // Only a report whose rows are periods states a period: the span of them.
    let covers = choice.to.as_ref().and_then(|_| {
        let first = spent.iter().map(|s| s.from).min()?;
        let last = spent.iter().map(|s| s.to).max()?;
        Some((first, last))
    });
    Ok(AdReport { covers, spent, rows: got.rows, cut: got.cut })
}
