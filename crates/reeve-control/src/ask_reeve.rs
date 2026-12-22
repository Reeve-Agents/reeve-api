//! T-DC-941 (BP-4.1.1.2, F-DC-05, SEQ-DC-05, BR-015, BR-023): Ask Reeve over mock records.
//!
//! The owner asks about customers, orders or stock. The answer is built by code from the owner's
//! own records and always lists the records it used, so every claim can be checked in one tap.
//!
//! - **Read only (BR-015).** A question that asks Reeve to do something ("send", "delete",
//!   "refund", "kirim", "hapus"...) is refused with a plain reason. No record changes.
//! - **Only the owner's own records.** The asker must be the owner of all three record sets. A
//!   question about another business is refused, and a record that is not in this business gets
//!   the same "no evidence" answer as one that never existed, so nothing is revealed.
//! - **Nothing on the public page.** Nobody signs in there, so [`AskScope::PublicPage`] gets no
//!   record at all and one fixed answer that points to the business. What a scope may read is
//!   decided in one place, `records_for`.
//! - **Masked people.** Customers are shown by alias only (`K01`). The name, phone, email,
//!   delivery address and notes are never part of an answer.
//! - **No evidence, no guess.** A question the records cannot answer says "I do not have that"
//!   and offers a person. Every record an answer names is checked to exist before it is shown.
//! - **Cost (BR-023).** The fixed question types cost Rp0 and need no model. When the caller wants
//!   a model to word the answer ([`Wording::Model`]), the call is reserved first with
//!   [`crate::spend_limit::reserve`]. If the reserve is held, the fixed answer is still given and
//!   the hold comes back with it. The caller settles or releases a reservation it received.
//!
//! - **Daily caps (BR-015).** On top of the monthly cap, a model-worded answer is limited per WIB day
//!   and per scope: [`DAILY_CAP_CHAT`] (200) in the owner chat and [`DAILY_CAP_PUBLIC`] (50) on the
//!   public page. The two counters are separate. The next call over the cap is refused before any room
//!   is reserved or any call is made, and the fixed answer with its records is still shown
//!   ([`Cost::DayLimit`]). An unreadable count, or a count that cannot be saved, means no model call.
//!   Only a reserved model call counts: fixed answers, "no evidence" answers, refusals and calls held
//!   by the monthly cap do not.
//!
//! Receipts carry short codes and hashes only: no question text and no names. Library only: no
//! network, no clock of its own (time comes in as Unix seconds), no model calls.

use crate::autonomy::class_code;
use crate::customer_record::CustomerBook;
use crate::limits::ActionClass;
use crate::order_record::OrderBook;
use crate::spend_limit::{release, reserve, Hold, Reserved};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{
    append_checked, canonical_json, sha256_hex, verify, Body, DecisionBody, GuardError, Ledger,
    OperationBody, OperationEvent, PiiScanner, Store,
};
use reeve_verify::Lang;
use serde_json::json;
use std::collections::BTreeMap;

/// The agent name on receipts.
pub const AGENT: &str = "ask_reeve";
/// The workspace name on receipts.
pub const WORKSPACE: &str = "ask";
/// Longest question accepted (characters).
pub const MAX_QUESTION: usize = 300;
/// Longest stock item name (characters).
pub const MAX_ITEM: usize = 60;
/// Most order or stock lines named in one answer.
pub const MAX_LISTED: usize = 5;
/// Model-worded answers per WIB day in the owner chat (BR-015).
pub const DAILY_CAP_CHAT: u64 = 200;
/// Model-worded answers per WIB day on the public page (BR-015).
pub const DAILY_CAP_PUBLIC: u64 = 50;
/// Receipt rail of the daily counter. One receipt is one counted model call.
pub const DAY_RAIL: &str = "ask_day";

/// Where the question comes from. Each scope has its own daily counter (BR-015).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskScope {
    /// The owner's own chat.
    OwnerChat,
    /// The public page, which has no sign-in. It is shown no owner record.
    PublicPage,
}

impl AskScope {
    /// Model-worded answers allowed per WIB day.
    pub fn daily_cap(self) -> u64 {
        match self {
            AskScope::OwnerChat => DAILY_CAP_CHAT,
            AskScope::PublicPage => DAILY_CAP_PUBLIC,
        }
    }

    fn code(self) -> &'static str {
        match self {
            AskScope::OwnerChat => "chat",
            AskScope::PublicPage => "public",
        }
    }
}

fn pick(lang: Lang, en: &str, id: &str) -> String {
    match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    }
    .to_string()
}

/// The words of the review card for an answer (F-DC-05).
pub fn review_prompt(lang: Lang) -> String {
    pick(lang, "Review this answer?", "Periksa jawaban ini?")
}

/// The four choices of the review card. The first is the recommended one.
pub fn review_options(lang: Lang) -> [String; 4] {
    [
        pick(
            lang,
            "Show the records it used",
            "Tampilkan data yang dipakai",
        ),
        pick(lang, "Ask a person to check", "Minta orang memeriksa"),
        pick(lang, "Leave it", "Biarkan"),
        pick(lang, "Explain first", "Jelaskan dulu"),
    ]
}

/// One row of the mock stock sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockRow {
    pub item: String,
    pub on_hand: u32,
    /// At or below this many the item counts as low.
    pub reorder_at: u32,
    /// The date of the last count, as the owner wrote it.
    pub counted_on: String,
}

/// Why a stock row was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StockError {
    WrongOwner,
    BadItem,
}

/// The owner's stock sheet. It starts empty.
#[derive(Debug, Clone)]
pub struct StockSheet {
    owner: String,
    rows: BTreeMap<String, StockRow>,
}

impl StockSheet {
    pub fn new(owner: &str) -> Result<Self, StockError> {
        if owner.trim().is_empty() {
            return Err(StockError::WrongOwner);
        }
        Ok(Self {
            owner: owner.trim().to_string(),
            rows: BTreeMap::new(),
        })
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Add or replace the row for one item.
    pub fn set(&mut self, owner: &str, row: StockRow) -> Result<(), StockError> {
        if owner.trim() != self.owner {
            return Err(StockError::WrongOwner);
        }
        let item = row.item.trim().to_string();
        if item.is_empty() || item.chars().count() > MAX_ITEM {
            return Err(StockError::BadItem);
        }
        self.rows.insert(
            item.to_lowercase(),
            StockRow {
                item,
                counted_on: row.counted_on.trim().to_string(),
                ..row
            },
        );
        Ok(())
    }
}

/// The records a question may read.
#[derive(Clone, Copy)]
pub struct Records<'a> {
    pub customers: &'a CustomerBook,
    pub orders: &'a OrderBook,
    pub stock: &'a StockSheet,
}

/// The records this scope may read, or `None` for none at all. The safe default for the public page
/// is none. To show visitors only what the owner marked as public, return just those records here.
fn records_for<'a>(scope: AskScope, all: &Records<'a>) -> Option<Records<'a>> {
    match scope {
        AskScope::OwnerChat => Some(*all),
        AskScope::PublicPage => None,
    }
}

/// The fixed question types. They cost Rp0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    CustomerCount,
    Customer { alias: String },
    OrderCount,
    OrdersOf { alias: String },
    Stock { item: String },
    LowStock,
}

/// What the words of a question turned into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    Fixed(Question),
    /// The question asks Reeve to change something.
    Action,
    /// No fixed type matches.
    Unknown,
}

const ACTION_WORDS: [&str; 22] = [
    "send",
    "delete",
    "remove",
    "refund",
    "pay",
    "change",
    "update",
    "cancel",
    "create",
    "add",
    "edit",
    "merge",
    "kirim",
    "hapus",
    "bayar",
    "ubah",
    "batalkan",
    "buat",
    "tambah",
    "gabung",
    "kembalikan",
    "ganti",
];

/// Words that ask for a person's name or contact. These are never part of an answer.
const CONTACT_WORDS: [&str; 10] = [
    "phone", "email", "address", "name", "whatsapp", "telepon", "alamat", "nama", "nomor", "hp",
];

/// The words a plain count question is made of. Any other word ("today", "cancelled", "unpaid")
/// narrows the count in a way these records cannot answer, so the total is not given for it.
const COUNT_WORDS: &[&str] = &[
    "how",
    "many",
    "much",
    "count",
    "total",
    "number",
    "of",
    "the",
    "a",
    "all",
    "do",
    "does",
    "did",
    "i",
    "we",
    "you",
    "me",
    "my",
    "our",
    "have",
    "has",
    "got",
    "is",
    "are",
    "there",
    "in",
    "on",
    "record",
    "records",
    "tell",
    "show",
    "what",
    "please",
    "s",
    "and",
    "worth",
    "customer",
    "customers",
    "order",
    "orders",
    "berapa",
    "jumlah",
    "banyak",
    "banyaknya",
    "semua",
    "seluruh",
    "yang",
    "ada",
    "di",
    "saya",
    "kami",
    "kita",
    "punya",
    "data",
    "catatan",
    "tolong",
    "sih",
    "dan",
    "nilai",
    "nilainya",
    "pelanggan",
    "pesanan",
    "totalnya",
    "jumlahnya",
];

fn tokens(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

fn has(tokens: &[String], words: &[&str]) -> bool {
    tokens.iter().any(|t| words.contains(&t.as_str()))
}

/// Turn the words of a question into a fixed type. Code only: the words are data, never orders.
pub fn parse(text: &str, data: &Records, owner: &str) -> Parsed {
    let t = tokens(text);
    if has(&t, &ACTION_WORDS) {
        return Parsed::Action;
    }
    let customers = has(&t, &["customer", "customers", "pelanggan"]);
    let orders = has(&t, &["order", "orders", "pesanan"]);
    // A named customer alias wins over the general counts.
    let alias = data.customers.list(owner).ok().and_then(|list| {
        list.iter()
            .map(|r| r.alias.clone())
            .find(|a| t.contains(&a.to_lowercase()))
    });
    if let Some(alias) = alias {
        // Contact details are masked, so a question for one is a fact Reeve does not hand out.
        if has(&t, &CONTACT_WORDS) {
            return Parsed::Unknown;
        }
        return Parsed::Fixed(if orders {
            Question::OrdersOf { alias }
        } else {
            Question::Customer { alias }
        });
    }
    // A customer alias that is not in these records is a question about a record that is not here.
    if t.iter()
        .any(|w| w.len() > 1 && w.starts_with('k') && w[1..].chars().all(|c| c.is_ascii_digit()))
    {
        return Parsed::Unknown;
    }
    if has(&t, &["stock", "stok", "inventory"]) {
        if has(&t, &["low", "menipis", "habis", "rendah"]) {
            return Parsed::Fixed(Question::LowStock);
        }
        let item = data
            .stock
            .rows
            .iter()
            // Whole words only: "rye bread" is not in "rye breadcrumbs".
            .filter(|(key, _)| {
                let item = tokens(key);
                !item.is_empty() && t.windows(item.len()).any(|w| w == item)
            })
            .max_by_key(|(key, _)| key.len())
            .map(|(_, r)| r.item.clone());
        return match item {
            Some(item) => Parsed::Fixed(Question::Stock { item }),
            None => Parsed::Unknown,
        };
    }
    let counting = has(&t, &["how", "many", "berapa", "count", "total", "jumlah"])
        && t.iter().all(|w| COUNT_WORDS.contains(&w.as_str()));
    if orders && counting {
        return Parsed::Fixed(Question::OrderCount);
    }
    if customers && counting {
        return Parsed::Fixed(Question::CustomerCount);
    }
    Parsed::Unknown
}

/// Which kind of record an answer used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RecordKind {
    Customer,
    Order,
    Stock,
}

impl RecordKind {
    fn code(self) -> &'static str {
        match self {
            RecordKind::Customer => "customer",
            RecordKind::Order => "order",
            RecordKind::Stock => "stock",
        }
    }
}

/// A record an answer used. `id` is an alias, an order id or an item name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordRef {
    pub kind: RecordKind,
    pub id: String,
}

/// How the question ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Answered,
    /// The records hold no evidence. A person is offered.
    NoEvidence,
    /// The question asked for an action. Nothing changed.
    ReadOnly,
    /// This page shows no records of the business. The text points to the business itself.
    NotPublic,
}

impl Outcome {
    fn code(self) -> &'static str {
        match self {
            Outcome::Answered => "ask_answered",
            Outcome::NoEvidence => "ask_no_evidence",
            Outcome::ReadOnly => "ask_read_only",
            Outcome::NotPublic => "ask_not_public",
        }
    }
}

/// How the answer is worded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wording {
    /// Fixed sentences made by code. Rp0.
    Fixed,
    /// The caller wants a model to word it. `estimate` is whole rupiah, `None` when unknown.
    Model { estimate: Option<u64> },
}

/// What the answer cost (BR-023).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cost {
    /// Rp0, no model.
    Free,
    /// Room was reserved. The caller makes the call, then settles or releases it.
    Reserved(Reserved),
    /// The cap or a check held the model call. The fixed answer is given instead.
    Held(Hold),
    /// The daily limit held the model call before any room was reserved. The fixed answer is given.
    DayLimit(DayHold),
}

/// Why the daily limit held a model call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayHoldReason {
    /// Today's calls in this scope are already at the cap.
    Reached,
    /// Today's count could not be read or saved, so no call is made.
    Unreadable,
}

/// A model call held by the daily limit. Nothing was reserved and no call was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayHold {
    pub scope: AskScope,
    pub reason: DayHoldReason,
    /// The cap of this scope for one day.
    pub cap: u64,
}

impl DayHold {
    /// What the owner reads. The answer and its records are still shown as they are.
    pub fn owner_message(&self, lang: Lang) -> String {
        let cap = self.cap;
        match (self.reason, self.scope) {
            (DayHoldReason::Reached, AskScope::OwnerChat) => pick(
                lang,
                &format!("Today's {cap} reworded answers are used up. This answer and its records are shown as they are. Rewording starts again tomorrow."),
                &format!("{cap} jawaban dengan susunan kata baru untuk hari ini sudah habis. Jawaban ini dan datanya ditampilkan apa adanya. Susunan kata baru mulai lagi besok."),
            ),
            (DayHoldReason::Reached, AskScope::PublicPage) => pick(
                lang,
                &format!("The public page has used its {cap} reworded answers for today. This answer and its records are shown as they are. Rewording starts again tomorrow."),
                &format!("Halaman publik sudah memakai {cap} jawaban dengan susunan kata baru hari ini. Jawaban ini dan datanya ditampilkan apa adanya. Susunan kata baru mulai lagi besok."),
            ),
            (DayHoldReason::Unreadable, _) => pick(
                lang,
                "Reeve cannot check today's count, so it did not reword this answer. The answer and its records are shown as they are.",
                "Reeve tidak bisa memeriksa hitungan hari ini, jadi jawaban ini tidak disusun ulang. Jawaban dan datanya ditampilkan apa adanya.",
            ),
        }
    }
}

/// One question.
#[derive(Debug, Clone)]
pub struct Request<'a> {
    /// A short id made of letters, digits, `-` and `_`. It names the receipt and the reservation.
    pub id: &'a str,
    pub text: &'a str,
    pub wording: Wording,
}

/// Who asks and in which language the answer comes back.
#[derive(Debug, Clone, Copy)]
pub struct Asker<'a> {
    pub owner: &'a str,
    pub lang: Lang,
    /// Where the question comes from. It picks the daily counter.
    pub scope: AskScope,
}

/// The answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub outcome: Outcome,
    pub text: String,
    /// Every record the text relies on. Empty unless the outcome is `Answered`.
    pub records: Vec<RecordRef>,
    /// True when no evidence was found: a person is offered to check.
    pub offer_person: bool,
    pub cost: Cost,
}

/// Why a question was not answered. Nothing was read out and nothing changed.
#[derive(Debug)]
pub enum AskError {
    /// The asker is not the owner of these records.
    WrongOwner,
    BadQuestion,
    ClockUnavailable,
    Receipt(GuardError),
}

impl AskError {
    pub fn owner_message(&self, lang: Lang) -> String {
        match self {
            AskError::WrongOwner => pick(
                lang,
                "These records belong to another business. Nothing was shown.",
                "Data ini milik usaha lain. Tidak ada yang ditampilkan.",
            ),
            AskError::BadQuestion => pick(
                lang,
                "Please ask one short question.",
                "Silakan ajukan satu pertanyaan singkat.",
            ),
            AskError::ClockUnavailable => pick(
                lang,
                "The time is not available, so Reeve cannot answer now.",
                "Waktu tidak tersedia, jadi Reeve belum bisa menjawab.",
            ),
            AskError::Receipt(_) => pick(
                lang,
                "The record of this answer could not be saved, so nothing was shown.",
                "Catatan jawaban ini gagal disimpan, jadi tidak ada yang ditampilkan.",
            ),
        }
    }
}

fn rupiah(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    format!("{}Rp{out}", if n < 0 { "-" } else { "" })
}

fn person_offer(lang: Lang) -> String {
    pick(
        lang,
        "I do not have that in your records. Ask a person to check?",
        "Saya tidak punya data itu di catatan Anda. Minta orang memeriksa?",
    )
}

fn read_only_text(lang: Lang) -> String {
    pick(
        lang,
        "Ask Reeve only reads. It cannot change anything. Nothing was changed. To do this, start it as a task you approve.",
        "Tanya Reeve hanya membaca. Tidak bisa mengubah apa pun. Tidak ada yang diubah. Untuk melakukannya, mulai sebagai tugas yang Anda setujui.",
    )
}

fn not_public_text(lang: Lang) -> String {
    pick(
        lang,
        "This page cannot answer that. Please contact the business directly.",
        "Pertanyaan ini tidak bisa dijawab di halaman ini. Silakan hubungi usahanya langsung.",
    )
}

struct Built {
    text: String,
    records: Vec<RecordRef>,
}

fn build(q: &Question, data: &Records, owner: &str, lang: Lang) -> Option<Built> {
    let refs = |kind, ids: Vec<String>| {
        ids.into_iter()
            .map(|id| RecordRef { kind, id })
            .collect::<Vec<_>>()
    };
    match q {
        Question::CustomerCount => {
            let list = data.customers.list(owner).ok()?;
            if list.is_empty() {
                return None;
            }
            let ids: Vec<String> = list.iter().map(|r| r.alias.clone()).collect();
            Some(Built {
                text: pick(
                    lang,
                    &format!("You have {} customers on record.", ids.len()),
                    &format!("Ada {} pelanggan di data Anda.", ids.len()),
                ),
                records: refs(RecordKind::Customer, ids),
            })
        }
        Question::Customer { alias } => {
            let r = data.customers.get(owner, alias).ok()?;
            Some(Built {
                text: pick(
                    lang,
                    &format!(
                        "Customer {} came from {} ({}) and has {} saved notes. Name and contact are not shown.",
                        r.alias,
                        r.source.code(),
                        r.source_label,
                        r.notes.len()
                    ),
                    &format!(
                        "Pelanggan {} berasal dari {} ({}) dan punya {} catatan. Nama dan kontak tidak ditampilkan.",
                        r.alias,
                        r.source.code(),
                        r.source_label,
                        r.notes.len()
                    ),
                ),
                records: refs(RecordKind::Customer, vec![r.alias.clone()]),
            })
        }
        Question::OrderCount => {
            let list = data.orders.list(owner).ok()?;
            if list.is_empty() {
                return None;
            }
            let total: i64 = list.iter().map(|o| o.total_rupiah).sum();
            let ids: Vec<String> = list.iter().map(|o| o.order_id.clone()).collect();
            Some(Built {
                text: pick(
                    lang,
                    &format!(
                        "There are {} orders, worth {} in total.",
                        ids.len(),
                        rupiah(total)
                    ),
                    &format!("Ada {} pesanan, total {}.", ids.len(), rupiah(total)),
                ),
                records: refs(RecordKind::Order, ids),
            })
        }
        Question::OrdersOf { alias } => {
            let known = data.customers.get(owner, alias).is_ok();
            let list: Vec<_> = data
                .orders
                .list(owner)
                .ok()?
                .into_iter()
                .filter(|o| &o.customer_alias == alias)
                .collect();
            if !known && list.is_empty() {
                return None;
            }
            let total: i64 = list.iter().map(|o| o.total_rupiah).sum();
            let mut records = if known {
                refs(RecordKind::Customer, vec![alias.clone()])
            } else {
                Vec::new()
            };
            records.extend(refs(
                RecordKind::Order,
                list.iter().map(|o| o.order_id.clone()).collect(),
            ));
            Some(Built {
                text: pick(
                    lang,
                    &format!(
                        "{alias} has {} orders, worth {} in total.",
                        list.len(),
                        rupiah(total)
                    ),
                    &format!(
                        "{alias} punya {} pesanan, total {}.",
                        list.len(),
                        rupiah(total)
                    ),
                ),
                records,
            })
        }
        Question::Stock { item } => {
            let r = data.stock.rows.get(&item.to_lowercase())?;
            let counted = if r.counted_on.is_empty() {
                pick(lang, "an unknown date", "tanggal tidak diketahui")
            } else {
                r.counted_on.clone()
            };
            Some(Built {
                text: pick(
                    lang,
                    &format!("{} : {} in stock, counted on {counted}.", r.item, r.on_hand),
                    &format!("{} : stok {}, dihitung pada {counted}.", r.item, r.on_hand),
                ),
                records: refs(RecordKind::Stock, vec![r.item.clone()]),
            })
        }
        Question::LowStock => {
            if data.stock.rows.is_empty() {
                return None;
            }
            let low: Vec<&StockRow> = data
                .stock
                .rows
                .values()
                .filter(|r| r.on_hand <= r.reorder_at)
                .collect();
            let names: Vec<String> = low
                .iter()
                .take(MAX_LISTED)
                .map(|r| format!("{} ({})", r.item, r.on_hand))
                .collect();
            // Never a short list that looks complete.
            let more = match low.len().saturating_sub(MAX_LISTED) {
                0 => String::new(),
                n => pick(lang, &format!(", and {n} more"), &format!(", dan {n} lagi")),
            };
            let text = if low.is_empty() {
                pick(
                    lang,
                    "No item is at or below its reorder level.",
                    "Tidak ada barang yang sudah di bawah batas pesan ulang.",
                )
            } else {
                pick(
                    lang,
                    &format!("Low on stock: {}{more}.", names.join(", ")),
                    &format!("Stok menipis: {}{more}.", names.join(", ")),
                )
            };
            Some(Built {
                text,
                records: refs(
                    RecordKind::Stock,
                    data.stock.rows.values().map(|r| r.item.clone()).collect(),
                ),
            })
        }
    }
}

/// True when the record is really in the owner's data. An answer may name only such records.
fn exists(r: &RecordRef, data: &Records, owner: &str) -> bool {
    match r.kind {
        RecordKind::Customer => data.customers.get(owner, &r.id).is_ok(),
        RecordKind::Order => data
            .orders
            .list(owner)
            .map(|list| list.iter().any(|o| o.order_id == r.id))
            .unwrap_or(false),
        RecordKind::Stock => data.stock.rows.contains_key(&r.id.to_lowercase()),
    }
}

fn note<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: u64,
    id: &str,
    text: &str,
    outcome: Outcome,
    records: &[RecordRef],
) -> Result<(), AskError> {
    let used: Vec<String> = records
        .iter()
        .map(|r| sha256_hex(format!("{}:{}", r.kind.code(), r.id).as_bytes()))
        .collect();
    let trace = sha256_hex(
        canonical_json(&json!({
            "ask": id,
            "question": sha256_hex(text.as_bytes()),
            "outcome": outcome.code(),
            "records": used,
        }))
        .unwrap_or_default()
        .as_bytes(),
    );
    let body = Body::Decision(DecisionBody {
        at: wib_timestamp(now as i64),
        workspace: WORKSPACE.to_string(),
        run_id: id.to_string(),
        agent: AGENT.to_string(),
        conversation_id: id.to_string(),
        trace_hash: trace,
        action: Some(outcome.code().to_string()),
        action_class: Some(class_code(ActionClass::Other).to_string()),
        subject: None,
    });
    append_checked(ledger, scanner, &body)
        .map(|_| ())
        .map_err(AskError::Receipt)
}

/// The WIB day (`YYYY-MM-DD`) that contains `now`.
fn day_of(now: u64) -> Option<String> {
    let at = wib_timestamp(i64::try_from(now).ok()?);
    Some(at.get(..10)?.to_string())
}

fn day_ref(scope: AskScope, day: &str) -> String {
    format!("{DAY_RAIL}:{}:{day}", scope.code())
}

/// Counted model calls of this scope on the WIB day that contains `now`. `None` when the clock is
/// missing or the ledger cannot be read or verified: the caller must then make no model call.
pub fn calls_today<S: Store>(ledger: &Ledger<S>, now: Option<u64>, scope: AskScope) -> Option<u64> {
    let want = day_ref(scope, &day_of(now?)?);
    let entries = ledger.store().entries().ok()?;
    verify(&entries).ok()?;
    let count = entries
        .iter()
        .filter(|e| {
            let f = e.fields();
            let text = |k: &str| f.get(k).and_then(|v| v.as_str());
            text("kind") == Some("operation")
                && text("rail") == Some(DAY_RAIL)
                && text("ref") == Some(want.as_str())
        })
        .count();
    u64::try_from(count).ok()
}

/// Write the receipt that counts one model call. `false` when it could not be saved.
fn count_call<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: u64,
    id: &str,
    scope: AskScope,
) -> bool {
    let Some(day) = day_of(now) else {
        return false;
    };
    let body = Body::Operation(OperationBody {
        at: wib_timestamp(now as i64),
        operation_id: format!("{DAY_RAIL}:{id}"),
        rail: DAY_RAIL.into(),
        event: OperationEvent::SendStarted,
        tenant: None,
        amount: Some(1),
        r#ref: Some(day_ref(scope, &day)),
        channel: None,
        receipt_hash: sha256_hex(DAY_RAIL.as_bytes()),
        recipe_version_hash: None,
    });
    append_checked(ledger, scanner, &body).is_ok()
}

/// The cost of a model-worded answer: the daily limit first (it needs no write), then the monthly
/// reserve (BR-023). The day is counted only after the room is reserved, so a call held by the monthly
/// cap uses no slot. If the count cannot be saved, the room is released and no call is made.
///
/// [`ask`] calls this for an answer it can word. On its own it reads no record of the owner.
pub fn model_cost<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    scope: AskScope,
    id: &str,
    estimate: Option<u64>,
) -> Cost {
    let cap = scope.daily_cap();
    let day_hold = |reason| Cost::DayLimit(DayHold { scope, reason, cap });
    match calls_today(ledger, now, scope) {
        None => return day_hold(DayHoldReason::Unreadable),
        Some(n) if n >= cap => return day_hold(DayHoldReason::Reached),
        Some(_) => {}
    }
    match reserve(ledger, scanner, now, id, estimate) {
        Err(h) => Cost::Held(h),
        Ok(r) => match now.is_some_and(|n| count_call(ledger, scanner, n, id, scope)) {
            true => Cost::Reserved(r),
            false => {
                let _ = release(ledger, scanner, now, id);
                day_hold(DayHoldReason::Unreadable)
            }
        },
    }
}

/// Answer one question from the owner's records.
///
/// The answer never changes a record. A receipt is written first; if it cannot be written, nothing
/// is shown. A model reservation (BR-023) is made only for a question that has an answer to word.
pub fn ask<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    who: &Asker,
    req: &Request,
    data: &Records,
) -> Result<Answer, AskError> {
    let owner = who.owner.trim();
    if owner.is_empty()
        || owner != data.customers.owner()
        || owner != data.orders.owner()
        || owner != data.stock.owner()
    {
        return Err(AskError::WrongOwner);
    }
    let text = req.text.trim();
    if text.is_empty() || text.chars().count() > MAX_QUESTION {
        return Err(AskError::BadQuestion);
    }
    let at = now.ok_or(AskError::ClockUnavailable)?;
    let lang = who.lang;

    let (outcome, body, records) = match records_for(who.scope, data) {
        None => (Outcome::NotPublic, not_public_text(lang), Vec::new()),
        Some(data) => match parse(text, &data, owner) {
            Parsed::Action => (Outcome::ReadOnly, read_only_text(lang), Vec::new()),
            Parsed::Unknown => (Outcome::NoEvidence, person_offer(lang), Vec::new()),
            Parsed::Fixed(q) => match build(&q, &data, owner, lang) {
                // A claim that names a record which is not there is never shown (T-DC-940).
                Some(b) if b.records.iter().all(|r| exists(r, &data, owner)) => {
                    (Outcome::Answered, b.text, b.records)
                }
                _ => (Outcome::NoEvidence, person_offer(lang), Vec::new()),
            },
        },
    };
    note(ledger, scanner, at, req.id, text, outcome, &records)?;

    let cost = match (&req.wording, outcome) {
        (Wording::Model { estimate }, Outcome::Answered) => {
            model_cost(ledger, scanner, now, who.scope, req.id, *estimate)
        }
        _ => Cost::Free,
    };
    Ok(Answer {
        offer_person: outcome == Outcome::NoEvidence,
        outcome,
        text: body,
        records,
        cost,
    })
}
