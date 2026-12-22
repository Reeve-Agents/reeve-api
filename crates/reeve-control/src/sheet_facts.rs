//! From a confirmed sheet to prices and facts the owner can review (T-CN-948, F-CN-04).
//!
//! The sheet connector reads rows ([`crate::sheet_connector::SheetConnector::read_sheet`]). This
//! module turns one page of rows into two previews and nothing more:
//!
//! - [`import_prices`]: a [`PriceList`] for [`crate::first_enquiry::answer_enquiry`];
//! - [`import_facts`]: a [`BusinessMemory`] for [`crate::reply_routing::route_text`].
//!
//! Neither preview is used on its own. The owner reads the count and the left-out rows first
//! ([`PriceImport::owner_text_en`]), and only then does the caller hand the list on. Cell text is
//! data: a cell that tried to give an order (it carries a flag) is never used, and its row is
//! left out and listed by row number. A price is whole rupiah above zero; anything else is left
//! out too. Nothing is guessed: a missing unit, a topic that is not known or a name that is
//! already listed leaves the row out.
//!
//! Mapped business words (set with `confirm_mapping`):
//!
//! | sheet | required | optional |
//! |-------|----------|----------|
//! | prices | `name`, `price` (number), `unit` | `name_en`, `name_id`, `keywords` (comma separated) |
//! | facts | `topic`, `keywords` (comma separated; all must be in the question), `answer` | `not_keywords` |
//!
//! Names in the price sheet (the owner's choice for now, Hans can change it): `name` is always
//! needed. `name_en` and `name_id` are optional, and an empty or missing one falls back to `name`.
//! The same item under any of its names is one item: a row whose `name`, `name_en` or `name_id`
//! matches a name already listed above is left out as a duplicate. When `keywords` is empty the
//! item is found by its names. Stock and orders keep using `name`. A flagged cell in any of the
//! columns leaves the whole row out.

use crate::first_enquiry::{PriceItem, PriceList};
use crate::reply_routing::{words, BusinessMemory, Fact, Topic};
use crate::sheet_connector::{Cell, SheetPage, SheetRow};
use std::collections::BTreeSet;

/// Why a row was not used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftOutReason {
    /// A cell tried to give an order, so the whole row is not trusted.
    SuspectText,
    /// A needed cell is empty, or the price is not a whole number above zero.
    Incomplete,
    /// A number column held text (the connector already skipped the row).
    NotANumber,
    /// The same name or the same keywords were already listed above.
    Duplicate,
    /// The topic is not one Reeve knows how to answer.
    UnknownTopic,
}

impl LeftOutReason {
    /// A fixed code for logs and receipts.
    pub fn code(self) -> &'static str {
        match self {
            LeftOutReason::SuspectText => "suspect_text",
            LeftOutReason::Incomplete => "incomplete",
            LeftOutReason::NotANumber => "not_a_number",
            LeftOutReason::Duplicate => "duplicate",
            LeftOutReason::UnknownTopic => "unknown_topic",
        }
    }
}

/// One row that was not used. Only the number and the reason, never the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeftOut {
    pub row: usize,
    pub reason: LeftOutReason,
}

fn rows_text(left_out: &[LeftOut], en: bool) -> String {
    const SHOWN: usize = 10;
    let mut parts: Vec<String> = left_out
        .iter()
        .take(SHOWN)
        .map(|l| l.row.to_string())
        .collect();
    if left_out.len() > SHOWN {
        let rest = left_out.len() - SHOWN;
        parts.push(if en {
            format!("and {rest} more")
        } else {
            format!("dan {rest} lagi")
        });
    }
    parts.join(", ")
}

fn owner_text(
    found: usize,
    left_out: &[LeftOut],
    unread: usize,
    en: bool,
    noun: (&str, &str),
) -> String {
    let text = found_text(found, left_out, en, noun);
    match (unread, en) {
        (0, _) => text,
        (n, true) => format!("{text} {n} rows are not read yet."),
        (n, false) => format!("{text} {n} baris belum dibaca."),
    }
}

fn found_text(found: usize, left_out: &[LeftOut], en: bool, noun: (&str, &str)) -> String {
    match (en, left_out.is_empty()) {
        (true, true) => format!("I found {found} {} in your sheet. Use them?", noun.0),
        (true, false) => format!(
            "I found {found} {} in your sheet. I left out {} rows ({}) because they were unclear or looked like an order. Use the {found}?",
            noun.0,
            left_out.len(),
            rows_text(left_out, true)
        ),
        (false, true) => format!("Saya menemukan {found} {} di lembar Anda. Pakai?", noun.1),
        (false, false) => format!(
            "Saya menemukan {found} {} di lembar Anda. {} baris saya lewati ({}) karena kurang jelas atau terdengar seperti perintah. Pakai yang {found}?",
            noun.1,
            left_out.len(),
            rows_text(left_out, false)
        ),
    }
}

fn cell<'a>(row: &'a SheetRow, role: &str) -> Option<&'a Cell> {
    row.cells.iter().find(|(r, _)| r == role).map(|(_, c)| c)
}

/// The clean, non-empty text of one role. `Err` when the cell was flagged.
fn clean<'a>(row: &'a SheetRow, role: &str) -> Result<Option<&'a str>, LeftOutReason> {
    match cell(row, role) {
        None => Ok(None),
        Some(c) => match c.clean_text() {
            Some(t) if !t.trim().is_empty() => Ok(Some(t.trim())),
            Some(_) => Ok(None),
            None => Err(LeftOutReason::SuspectText),
        },
    }
}

fn any_flagged(row: &SheetRow) -> bool {
    row.cells.iter().any(|(_, c)| c.is_flagged())
}

fn split_list(t: &str) -> Vec<&str> {
    t.split([',', ';'])
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .collect()
}

fn unread(page: &SheetPage) -> usize {
    page.next_start
        .map_or(0, |next| (page.total_rows + 1).saturating_sub(next))
}

/// The skipped rows of a page (text in a number column) as left-out rows.
fn skipped(page: &SheetPage) -> Vec<LeftOut> {
    page.skipped
        .iter()
        .map(|s| LeftOut {
            row: s.row,
            reason: LeftOutReason::NotANumber,
        })
        .collect()
}

/// Prices read from a sheet, waiting for the owner's yes.
#[derive(Debug, Clone, PartialEq)]
pub struct PriceImport {
    items: Vec<PriceItem>,
    pub left_out: Vec<LeftOut>,
    /// Rows after this page. They are not in this list until they are read.
    pub unread: usize,
}

impl PriceImport {
    pub fn found(&self) -> usize {
        self.items.len()
    }

    /// The price list. Call this only after the owner said yes.
    pub fn into_list(self) -> PriceList {
        PriceList::new(self.items)
    }

    pub fn owner_text_en(&self) -> String {
        owner_text(
            self.found(),
            &self.left_out,
            self.unread,
            true,
            ("prices", "harga"),
        )
    }

    pub fn owner_text_id(&self) -> String {
        owner_text(
            self.found(),
            &self.left_out,
            self.unread,
            false,
            ("prices", "harga"),
        )
    }
}

/// The key that makes two names one: lower case words, one space.
fn name_key(name: &str) -> String {
    words(name).join(" ")
}

/// One item of the price sheet and the keys of all its names.
fn price_row(row: &SheetRow, id: &str) -> Result<(PriceItem, Vec<String>), LeftOutReason> {
    if any_flagged(row) {
        return Err(LeftOutReason::SuspectText);
    }
    let name = clean(row, "name")?.ok_or(LeftOutReason::Incomplete)?;
    let given_en = clean(row, "name_en")?;
    let given_id = clean(row, "name_id")?;
    let (name_en, name_id) = (given_en.unwrap_or(name), given_id.unwrap_or(name));
    let unit = clean(row, "unit")?.ok_or(LeftOutReason::Incomplete)?;
    let price = cell(row, "price")
        .and_then(Cell::number)
        .filter(|n| n.fract() == 0.0 && *n >= 1.0 && *n <= f64::from(u32::MAX))
        .ok_or(LeftOutReason::Incomplete)?;
    let mut keys: Vec<&str> = match clean(row, "keywords")? {
        Some(k) => split_list(k),
        None => vec![name],
    };
    // A name the owner wrote for a language also finds the item.
    for n in [given_en, given_id].into_iter().flatten() {
        if !keys.contains(&n) {
            keys.push(n);
        }
    }
    // The cast is safe: the price was filtered to a whole number from 1 to u32::MAX.
    let item = PriceItem::new(id, &keys, (name_en, name_id), price as u32, (unit, unit));
    let mut names: Vec<String> = [name, name_en, name_id].map(name_key).to_vec();
    names.sort();
    names.dedup();
    Ok((item, names))
}

/// Turn one page of a prices sheet into a price list preview.
pub fn import_prices(page: &SheetPage) -> PriceImport {
    let mut items = Vec::new();
    let mut left_out = skipped(page);
    let mut seen = BTreeSet::new();
    for row in &page.rows {
        match price_row(row, &format!("row-{}", row.row)) {
            Ok((item, names)) if names.iter().all(|n| !seen.contains(n)) => {
                seen.extend(names);
                items.push(item);
            }
            Ok(_) => left_out.push(LeftOut {
                row: row.row,
                reason: LeftOutReason::Duplicate,
            }),
            Err(reason) => left_out.push(LeftOut {
                row: row.row,
                reason,
            }),
        }
    }
    left_out.sort_by_key(|l| l.row);
    PriceImport {
        items,
        left_out,
        unread: unread(page),
    }
}

/// Facts read from a sheet, waiting for the owner's yes.
#[derive(Debug, Clone, PartialEq)]
pub struct FactImport {
    facts: Vec<Fact>,
    pub left_out: Vec<LeftOut>,
    /// Rows after this page. They are not in this list until they are read.
    pub unread: usize,
}

impl FactImport {
    pub fn found(&self) -> usize {
        self.facts.len()
    }

    /// The facts as business memory. Call this only after the owner said yes.
    pub fn into_memory(self) -> BusinessMemory {
        BusinessMemory::new(self.facts)
    }

    pub fn owner_text_en(&self) -> String {
        owner_text(
            self.found(),
            &self.left_out,
            self.unread,
            true,
            ("facts", "fakta"),
        )
    }

    pub fn owner_text_id(&self) -> String {
        owner_text(
            self.found(),
            &self.left_out,
            self.unread,
            false,
            ("facts", "fakta"),
        )
    }
}

fn topic_of(t: &str) -> Option<Topic> {
    match words(t).join(" ").as_str() {
        "price" | "harga" => Some(Topic::Price),
        "facilities" | "fasilitas" => Some(Topic::Facilities),
        "location" | "lokasi" => Some(Topic::Location),
        "availability" | "ketersediaan" => Some(Topic::Availability),
        "schedule" | "hours" | "jadwal" | "jam" => Some(Topic::Schedule),
        "bill status" | "bill" | "tagihan" => Some(Topic::BillStatus),
        _ => None,
    }
}

fn fact_row(row: &SheetRow, id: &str) -> Result<(Fact, String), LeftOutReason> {
    if any_flagged(row) {
        return Err(LeftOutReason::SuspectText);
    }
    let topic = clean(row, "topic")?.ok_or(LeftOutReason::Incomplete)?;
    let must = clean(row, "keywords")?.ok_or(LeftOutReason::Incomplete)?;
    let answer = clean(row, "answer")?.ok_or(LeftOutReason::Incomplete)?;
    let topic = topic_of(topic).ok_or(LeftOutReason::UnknownTopic)?;
    let must = split_list(must);
    let must_not = clean(row, "not_keywords")?
        .map(split_list)
        .unwrap_or_default();
    let key = format!(
        "{}|{}",
        topic.code(),
        must.iter()
            .map(|k| words(k).join(" "))
            .collect::<Vec<_>>()
            .join("+")
    );
    Ok((Fact::new(id, topic, &must, &must_not, answer), key))
}

/// Turn one page of a facts sheet into a business memory preview.
pub fn import_facts(page: &SheetPage) -> FactImport {
    let mut facts = Vec::new();
    let mut left_out = skipped(page);
    let mut seen = BTreeSet::new();
    for row in &page.rows {
        match fact_row(row, &format!("row-{}", row.row)) {
            Ok((fact, key)) if seen.insert(key.clone()) => facts.push(fact),
            Ok(_) => left_out.push(LeftOut {
                row: row.row,
                reason: LeftOutReason::Duplicate,
            }),
            Err(reason) => left_out.push(LeftOut {
                row: row.row,
                reason,
            }),
        }
    }
    left_out.sort_by_key(|l| l.row);
    FactImport {
        facts,
        left_out,
        unread: unread(page),
    }
}
