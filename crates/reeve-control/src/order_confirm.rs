//! T-DP-952: confirm an order and reserve its stock (BP-3.1.2; F-DP-05, SEQ-DP-05, BR-020,
//! BR-031, KEP-21).
//!
//! An order reserves each item once, then its confirmation goes through the same way out as every
//! message: the Validator, the ask-or-countdown gate, the outbox and scoped dispatch. It runs by
//! itself only after [`MESSAGE_CLEAN_RUNS`] clean runs, otherwise the owner is asked. Short stock
//! holds the order with "wait, split or refund?". A cancel puts the stock back once and stops a
//! confirmation that has not left. Nothing here moves money: "refund" only asks again, with the
//! amount (KEP-21). The message states no price, because price replies are the owner's.
//!
//! One confirmation per order: the outbox key is built from [`OrderRecord::stable_ref`], so two
//! orders from one customer on one day each get theirs, and the same order never gets a second
//! one, also after a restart or on a later day.

use crate::autonomy::{clean_runs, MESSAGE_CLEAN_RUNS};
use crate::cost_card::rupiah;
use crate::limits::{ActionClass, Level};
use crate::memory_facts::ReceiptBook;
use crate::order_record::{OrderLine, OrderRecord, OrderStatus};
use crate::outbox::{
    asked_in_ledger, cancelled_in_ledger, declined_in_ledger, record_asked, record_cancelled,
    staged_in_ledger, IdempotencyKey, ItemStatus, KeyParts, Outbox, OutboxError, Queued,
};
use crate::outbox_gate::{Answer, AskDesk, Submit, Submitted};
use crate::p2_defs::Choice;
use crate::stock_rules::{
    Cancellation, Lines, OrderState, Reservation, ShortStock, StockBook, StockRefusal,
    WORKSPACE as STOCK_WORKSPACE,
};
use reeve_api::requests::wib_timestamp;
use reeve_receipts::{Ledger, PiiScanner, Store};
use reeve_verify::validator::{Facts, AI_LABEL, AI_LABEL_EN};
use reeve_verify::{Gate, GateError, Lang};
use serde_json::json;
use std::collections::BTreeMap;

pub const WORKFLOW: &str = "order_confirmation";
const MAX_TEXT: usize = 500;

/// Everything a confirmation touches.
pub struct Desks<'a, S: Store> {
    pub stock: &'a mut StockBook,
    pub outbox: &'a mut Outbox,
    pub ask: &'a mut AskDesk,
    pub ledger: &'a mut Ledger<S>,
    pub scanner: &'a PiiScanner,
    pub now: Option<u64>,
}

impl<S: Store> Desks<'_, S> {
    fn receipts(&mut self) -> (&mut StockBook, ReceiptBook<'_, S>) {
        (
            self.stock,
            ReceiptBook {
                ledger: self.ledger,
                scanner: self.scanner,
                now: self.now,
            },
        )
    }
}

/// The run that sends a confirmation.
#[derive(Debug, Clone, Copy)]
pub struct Run<'a> {
    pub run_id: &'a str,
    /// The approved version of the confirmation workflow (64 hex).
    pub version_hash: &'a str,
    /// The level the owner's policy gives messages now.
    pub level: Level,
    /// The customer's language.
    pub lang: Lang,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirmed {
    /// Reserved. The confirmation waits for the owner, or runs out its undo window.
    Queued(Submitted),
    /// This order already has its confirmation. Nothing was added.
    Already,
    /// Not enough stock. The order is held and the owner has one question.
    Held(ShortStock),
}

/// The owner's answer to "wait, split or refund?".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortAnswer {
    Wait,
    Split,
    Refund,
}

/// The second question a "refund" answer raises. It moves no money.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefundAsk {
    pub order_id: String,
    pub total_rupiah: i64,
    /// Always [`ActionClass::AlwaysAsk`]: no run count ever lets a refund go alone.
    pub class: ActionClass,
}

impl RefundAsk {
    pub fn question(&self, lang: Lang) -> String {
        let amount = rupiah(u64::try_from(self.total_rupiah).unwrap_or(0), lang);
        let id = &self.order_id;
        match lang {
            Lang::English => {
                format!("Refund {amount} for order {id}? Only if they already paid.")
            }
            Lang::Indonesian => {
                format!(
                    "Kembalikan {amount} untuk pesanan {id}? Hanya jika pelanggan sudah membayar."
                )
            }
        }
    }

    /// "Not yet" is recommended: it moves nothing.
    pub fn choices(&self, lang: Lang) -> [Choice; 2] {
        let labels = match lang {
            Lang::English => ["Not yet", "Refund"],
            Lang::Indonesian => ["Belum", "Kembalikan uang"],
        };
        let mut recommended = true;
        labels.map(|label| Choice {
            label: label.to_string(),
            recommended: std::mem::take(&mut recommended),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShortOutcome {
    /// Still held. Confirm it again when stock arrives.
    Waiting,
    /// The part in stock is reserved and its confirmation is with the owner. The rest is held.
    Split(Submitted),
    RefundAsked(RefundAsk),
}

/// What happened to the confirmation when its order was cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageFate {
    NoneWaiting,
    Stopped,
    /// It left, or is leaving. The owner has to tell the customer.
    MayBeOut,
}

impl MessageFate {
    pub fn owner_message(self, lang: Lang) -> Option<&'static str> {
        match (self, lang) {
            (MessageFate::MayBeOut, Lang::English) => {
                Some("The customer may already have the confirmation. Please tell them.")
            }
            (MessageFate::MayBeOut, Lang::Indonesian) => {
                Some("Pelanggan mungkin sudah menerima konfirmasi. Tolong beri tahu mereka.")
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled {
    pub stock: Cancellation,
    pub message: MessageFate,
}

#[derive(Debug)]
pub enum ConfirmError {
    /// A detail is still missing from the order.
    OrderNotReady,
    ClockUnavailable,
    /// Only a held order can be split or refunded for short stock.
    NotHeld,
    /// The order was split once. Its rest can wait or be refunded.
    AlreadySplit,
    /// Stock is enough now, so confirm the whole order instead.
    NotShort,
    /// Nothing is in stock, so there is nothing to split.
    NothingToSplit,
    Stock(StockRefusal),
    Validator(GateError),
    Outbox(OutboxError),
}

impl From<StockRefusal> for ConfirmError {
    fn from(e: StockRefusal) -> Self {
        ConfirmError::Stock(e)
    }
}

impl ConfirmError {
    pub fn owner_message(&self, lang: Lang) -> String {
        let en = matches!(lang, Lang::English);
        let (a, b) = match self {
            ConfirmError::OrderNotReady => (
                "The order is missing a detail. Nothing was sent.",
                "Pesanan belum lengkap. Tidak ada yang dikirim.",
            ),
            ConfirmError::NotHeld => (
                "That order is not waiting for stock.",
                "Pesanan itu tidak sedang menunggu stok.",
            ),
            ConfirmError::AlreadySplit => (
                "This order was already split. Wait for stock or refund the rest.",
                "Pesanan ini sudah dibagi. Tunggu stok atau kembalikan uang untuk sisanya.",
            ),
            ConfirmError::NotShort => (
                "There is enough stock now. Confirm the whole order.",
                "Stok sekarang cukup. Konfirmasi seluruh pesanan.",
            ),
            ConfirmError::NothingToSplit => (
                "Nothing is in stock yet, so there is nothing to split.",
                "Belum ada stok sama sekali, jadi tidak bisa dibagi.",
            ),
            ConfirmError::Stock(e) => return e.owner_message(lang),
            ConfirmError::Outbox(OutboxError::Declined) => (
                "You said not to send this confirmation, so nothing was sent.",
                "Konfirmasi ini sudah diputuskan untuk tidak dikirim, jadi tidak ada yang dikirim.",
            ),
            ConfirmError::ClockUnavailable
            | ConfirmError::Validator(_)
            | ConfirmError::Outbox(_) => (
                "Reeve could not prepare the confirmation. Nothing was sent.",
                "Reeve tidak bisa menyiapkan konfirmasi. Tidak ada yang dikirim.",
            ),
        };
        if en { a } else { b }.to_string()
    }
}

const FIRST_PART_UNSENT_EN: &str = "The customer was not told about the first part of this \
     order, because you chose not to send that message.";
const FIRST_PART_UNSENT_ID: &str = "Pelanggan belum diberi tahu soal bagian pertama pesanan \
     ini, karena Anda memilih tidak mengirim pesan itu.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Whole,
    Now,
    Rest,
}

fn now_id(order_id: &str) -> String {
    format!("{order_id}-A")
}

fn rest_id(order_id: &str) -> String {
    format!("{order_id}-B")
}

/// The order record keeps item names quoted as outside data; stock is counted under the plain
/// name. Only a name the owner has counted ever reaches a message.
fn item_of(line: &OrderLine) -> String {
    line.item_name
        .lines()
        .map(|l| l.strip_prefix("> ").unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The price of the part of an order that was not delivered. Later lines of an item are the
/// ones left over.
fn value_of(order: &OrderRecord, rest: &Lines) -> i64 {
    let mut left = rest.clone();
    let mut total = 0i64;
    for line in order.items.iter().rev() {
        if let Some(quantity) = left.get_mut(&item_of(line)) {
            let take = line.quantity.min(*quantity);
            *quantity -= take;
            total = total.saturating_add(i64::from(take).saturating_mul(line.unit_price_rupiah));
        }
    }
    total
}

fn text_for(lang: Lang, order_id: &str, part: Part, lines: &Lines) -> String {
    let items = lines
        .iter()
        .map(|(item, quantity)| format!("{quantity} x {item}"))
        .collect::<Vec<_>>()
        .join(", ");
    match (lang, part) {
        (Lang::English, Part::Whole) => {
            format!("Your order {order_id} is confirmed: {items}. {AI_LABEL_EN}")
        }
        (Lang::English, Part::Now) => format!(
            "Part of your order {order_id} is confirmed: {items}. The rest is not in stock yet. \
             {AI_LABEL_EN}"
        ),
        (Lang::English, Part::Rest) => {
            format!("The rest of your order {order_id} is confirmed: {items}. {AI_LABEL_EN}")
        }
        (Lang::Indonesian, Part::Whole) => {
            format!("Pesanan {order_id} sudah dikonfirmasi: {items}. {AI_LABEL}")
        }
        (Lang::Indonesian, Part::Now) => format!(
            "Sebagian pesanan {order_id} sudah dikonfirmasi: {items}. Sisanya belum ada stok. \
             {AI_LABEL}"
        ),
        (Lang::Indonesian, Part::Rest) => {
            format!("Sisa pesanan {order_id} sudah dikonfirmasi: {items}. {AI_LABEL}")
        }
    }
}

/// Which stock orders have a confirmation, and which orders were split.
#[derive(Debug, Default)]
pub struct ConfirmBook {
    keys: BTreeMap<String, IdempotencyKey>,
    split: Vec<String>,
    /// The key of each order's whole confirmation. A cancel is written down under it.
    whole: BTreeMap<String, IdempotencyKey>,
}

fn key_parts(order: &OrderRecord, run: &Run<'_>, at: u64) -> KeyParts {
    KeyParts {
        workflow_id: WORKFLOW.to_string(),
        version_hash: run.version_hash.to_string(),
        tenant_alias: order.customer_alias.clone(),
        action_class: ActionClass::OutboundMessage,
        due_slot: wib_timestamp(at as i64).chars().take(10).collect(),
    }
}

impl ConfirmBook {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn key(&self, stock_order_id: &str) -> Option<&IdempotencyKey> {
        self.keys.get(stock_order_id)
    }

    /// Reserves the order's stock once and queues its confirmation. For a split order this
    /// confirms the rest, once its stock is there.
    pub fn confirm<S: Store>(
        &mut self,
        desks: &mut Desks<'_, S>,
        order: &OrderRecord,
        run: &Run<'_>,
    ) -> Result<Confirmed, ConfirmError> {
        if order.status != OrderStatus::Captured {
            return Err(ConfirmError::OrderNotReady);
        }
        let at = desks.now.ok_or(ConfirmError::ClockUnavailable)?;
        let whole =
            IdempotencyKey::derive_for_order(&key_parts(order, run, at), &order.stable_ref())
                .map_err(ConfirmError::Outbox)?;
        if cancelled_in_ledger(desks.ledger, &whole).map_err(ConfirmError::Outbox)? {
            return Err(StockRefusal::OrderClosed.into());
        }
        self.whole.insert(order.order_id.clone(), whole);
        let (id, part, lines): (String, Part, Vec<(String, u32)>) =
            if self.split.contains(&order.order_id) {
                let id = rest_id(&order.order_id);
                let lines = desks
                    .stock
                    .lines(&id)
                    .ok_or(StockRefusal::UnknownOrder)?
                    .clone();
                (id, Part::Rest, lines.into_iter().collect())
            } else {
                let lines = order
                    .items
                    .iter()
                    .map(|l| (item_of(l), l.quantity))
                    .collect();
                (order.order_id.clone(), Part::Whole, lines)
            };
        let wanted: Vec<(&str, u32)> = lines.iter().map(|(i, q)| (i.as_str(), *q)).collect();
        let (stock, mut receipts) = desks.receipts();
        if let Reservation::Short(short) = stock.reserve(&mut receipts, &id, &wanted)? {
            return Ok(Confirmed::Held(short));
        }
        if self.keys.contains_key(&id) {
            return Ok(Confirmed::Already);
        }
        Ok(match self.queue(desks, order, &id, part, run)? {
            // Staged before a restart: the ledger remembers it.
            Submitted::Countdown(Queued::Duplicate(_)) => Confirmed::Already,
            submitted => Confirmed::Queued(submitted),
        })
    }

    fn queue<S: Store>(
        &mut self,
        desks: &mut Desks<'_, S>,
        order: &OrderRecord,
        stock_id: &str,
        part: Part,
        run: &Run<'_>,
    ) -> Result<Submitted, ConfirmError> {
        let at = desks.now.ok_or(ConfirmError::ClockUnavailable)?;
        let stamp = wib_timestamp(at as i64);
        let parts = key_parts(order, run, at);
        // A restart forgets that an order was split, so the ledger is asked about the other shape
        // of this order's confirmation too.
        let mut part_asked = false;
        let other = match part {
            Part::Whole => Some(format!("{}-A", order.stable_ref())),
            Part::Now => Some(order.stable_ref()),
            Part::Rest => None,
        };
        if let Some(other) = other {
            let key =
                IdempotencyKey::derive_for_order(&parts, &other).map_err(ConfirmError::Outbox)?;
            if staged_in_ledger(desks.ledger, &key).map_err(ConfirmError::Outbox)? {
                self.keys.insert(stock_id.to_string(), key.clone());
                return Ok(Submitted::Countdown(Queued::Duplicate(key)));
            }
            // "Don't send" to a part delivery also holds back the whole confirmation.
            if part == Part::Whole
                && declined_in_ledger(desks.ledger, &key).map_err(ConfirmError::Outbox)?
            {
                return Err(ConfirmError::Outbox(OutboxError::Declined));
            }
            // An unanswered part delivery also keeps the whole confirmation with the owner.
            part_asked = part == Part::Whole
                && asked_in_ledger(desks.ledger, &key).map_err(ConfirmError::Outbox)?;
        }
        // A split order has two messages, so each part has its own reference.
        let part_of = stock_id.strip_prefix(&order.order_id).unwrap_or_default();
        let order_ref = format!("{}{part_of}", order.stable_ref());
        let key =
            IdempotencyKey::derive_for_order(&parts, &order_ref).map_err(ConfirmError::Outbox)?;
        let lines = desks
            .stock
            .lines(stock_id)
            .ok_or(StockRefusal::UnknownOrder)?;
        let text = text_for(run.lang, &order.order_id, part, lines);
        let facts = Facts {
            max_length: MAX_TEXT,
            ..Facts::default()
        };
        Gate::new(&facts)
            .check(desks.ledger, desks.scanner, &stamp, run.run_id, &text)
            .map_err(ConfirmError::Validator)?;
        let entries = desks
            .ledger
            .store()
            .entries()
            .map_err(|_| ConfirmError::Outbox(OutboxError::LedgerUntrusted))?;
        let earned = clean_runs(&entries, run.version_hash, ActionClass::OutboundMessage)
            >= MESSAGE_CLEAN_RUNS;
        // A split order is unlike past clean runs, so both its parts ask (KEP-22, D-61).
        let level = if earned && part == Part::Whole && !part_asked {
            run.level
        } else {
            Level::Ask
        };
        let subject = match run.lang {
            Lang::English => "the order confirmation",
            Lang::Indonesian => "konfirmasi pesanan",
        };
        // The card for the rest says so if the customer never heard about the first part.
        let first = if part == Part::Rest {
            let part_ref = now_id(&order.stable_ref());
            let key = IdempotencyKey::derive_for_order(&parts, &part_ref)
                .map_err(ConfirmError::Outbox)?;
            let declined = declined_in_ledger(desks.ledger, &key).map_err(ConfirmError::Outbox)?;
            Some((key, declined))
        } else {
            None
        };
        let submitted = desks
            .ask
            .submit_for_order(
                desks.outbox,
                desks.ledger,
                desks.scanner,
                Some(at),
                &Submit {
                    run_id: run.run_id,
                    parts,
                    text: &text,
                    supplied_key: None,
                    level,
                    unusual: false,
                    lang: run.lang,
                    subject,
                    recipient: &order.customer_alias,
                },
                &order_ref,
            )
            .map_err(ConfirmError::Outbox)?;
        if let Some((first, declined)) = first {
            let note = match run.lang {
                Lang::English => FIRST_PART_UNSENT_EN,
                Lang::Indonesian => FIRST_PART_UNSENT_ID,
            };
            desks.ask.follow_up(&key, first, note, declined);
        }
        self.keys.insert(stock_id.to_string(), key);
        Ok(submitted)
    }

    /// Applies the owner's answer for a held order.
    pub fn answer_short<S: Store>(
        &mut self,
        desks: &mut Desks<'_, S>,
        order: &OrderRecord,
        answer: ShortAnswer,
        run: &Run<'_>,
    ) -> Result<ShortOutcome, ConfirmError> {
        let split = self.split.contains(&order.order_id);
        // A split whose first confirmation could not be queued is finished by "split" again.
        let first = now_id(&order.order_id);
        if split
            && answer == ShortAnswer::Split
            && !self.keys.contains_key(&first)
            && desks.stock.state(&first) == Some(OrderState::Reserved)
        {
            return self
                .queue(desks, order, &first, Part::Now, run)
                .map(ShortOutcome::Split);
        }
        let held = if split {
            rest_id(&order.order_id)
        } else {
            order.order_id.clone()
        };
        if desks.stock.state(&held) != Some(OrderState::Held) {
            return Err(ConfirmError::NotHeld);
        }
        let id = held.as_str();
        match answer {
            ShortAnswer::Wait => Ok(ShortOutcome::Waiting),
            ShortAnswer::Refund => {
                let (_, mut receipts) = desks.receipts();
                receipts
                    .write(STOCK_WORKSPACE, "refund_asked", &json!({"order": id}))
                    .map_err(StockRefusal::from)?;
                // Until the refund is settled, stock arriving must not confirm the order alone.
                if let Some(whole) = self.whole.get(&order.order_id) {
                    if !asked_in_ledger(desks.ledger, whole).map_err(ConfirmError::Outbox)? {
                        record_asked(desks.ledger, desks.scanner, desks.now, whole)
                            .map_err(ConfirmError::Outbox)?;
                    }
                }
                let total_rupiah = match desks.stock.lines(id) {
                    Some(rest) if split => value_of(order, rest),
                    _ => order.total_rupiah,
                };
                Ok(ShortOutcome::RefundAsked(RefundAsk {
                    order_id: order.order_id.clone(),
                    total_rupiah,
                    class: ActionClass::AlwaysAsk,
                }))
            }
            ShortAnswer::Split if split => Err(ConfirmError::AlreadySplit),
            ShortAnswer::Split => self.split(desks, order, run).map(ShortOutcome::Split),
        }
    }

    fn split<S: Store>(
        &mut self,
        desks: &mut Desks<'_, S>,
        order: &OrderRecord,
        run: &Run<'_>,
    ) -> Result<Submitted, ConfirmError> {
        let id = order.order_id.as_str();
        let wanted = desks
            .stock
            .lines(id)
            .ok_or(StockRefusal::UnknownOrder)?
            .clone();
        let (mut now, mut rest) = (Lines::new(), Lines::new());
        for (item, quantity) in &wanted {
            let have = desks
                .stock
                .available(item)
                .ok_or_else(|| StockRefusal::UnknownItem(item.clone()))?
                .min(*quantity);
            if have > 0 {
                now.insert(item.clone(), have);
            }
            if have < *quantity {
                rest.insert(item.clone(), quantity - have);
            }
        }
        if rest.is_empty() {
            return Err(ConfirmError::NotShort);
        }
        if now.is_empty() {
            return Err(ConfirmError::NothingToSplit);
        }
        let (stock, mut receipts) = desks.receipts();
        stock.split(&mut receipts, id, (&now_id(id), now), (&rest_id(id), rest))?;
        self.split.push(id.to_string());
        self.queue(desks, order, &now_id(id), Part::Now, run)
    }

    /// Cancels an order: stops a confirmation that has not left, then puts the stock back once.
    /// Of a split order, a part that shipped stays shipped and the other part is cancelled. The
    /// cancel is written down first, so it holds after a restart.
    pub fn cancel<S: Store>(
        &mut self,
        desks: &mut Desks<'_, S>,
        order_id: &str,
    ) -> Result<Cancelled, ConfirmError> {
        let ids = if self.split.iter().any(|s| s == order_id) {
            vec![now_id(order_id), rest_id(order_id)]
        } else {
            vec![order_id.to_string()]
        };
        let mut open = Vec::new();
        for id in ids {
            match desks.stock.state(&id) {
                None => return Err(StockRefusal::UnknownOrder.into()),
                Some(OrderState::Shipped) => {}
                _ => open.push(id),
            }
        }
        if open.is_empty() {
            return Err(StockRefusal::OrderClosed.into());
        }
        if let Some(whole) = self.whole.get(order_id) {
            if !cancelled_in_ledger(desks.ledger, whole).map_err(ConfirmError::Outbox)? {
                record_cancelled(desks.ledger, desks.scanner, desks.now, whole)
                    .map_err(ConfirmError::Outbox)?;
            }
        }
        let mut message = MessageFate::NoneWaiting;
        let mut outcome = Cancellation::AlreadyCancelled;
        for id in &open {
            let fate = self.stop_message(desks, id);
            if fate == MessageFate::MayBeOut || message == MessageFate::NoneWaiting {
                message = fate;
            }
            let (stock, mut receipts) = desks.receipts();
            let one = stock.cancel(&mut receipts, id)?;
            if one == Cancellation::Returned || outcome == Cancellation::AlreadyCancelled {
                outcome = one;
            }
        }
        Ok(Cancelled {
            stock: outcome,
            message,
        })
    }

    fn stop_message<S: Store>(&self, desks: &mut Desks<'_, S>, stock_id: &str) -> MessageFate {
        let Some(key) = self.keys.get(stock_id) else {
            return MessageFate::NoneWaiting;
        };
        if desks.ask.pending().iter().any(|p| &p.key == key) {
            let closed = desks.ask.answer(
                desks.outbox,
                desks.ledger,
                desks.scanner,
                desks.now,
                key,
                Answer::DontSend,
            );
            return match closed {
                Ok(_) => MessageFate::Stopped,
                Err(_) => MessageFate::MayBeOut,
            };
        }
        // The owner may have asked to send an unsure one again: that one must not leave either.
        let mut sends = vec![key.clone()];
        let mut again = Vec::new();
        for item in desks.outbox.items() {
            if item.resend_of.as_ref().is_some_and(|k| sends.contains(k)) {
                sends.push(item.key.clone());
                if item.status == ItemStatus::Staged {
                    again.push(item.key.clone());
                }
            }
        }
        for key in &again {
            stop_staged(desks, key);
        }
        match desks.outbox.get(key).map(|i| i.status) {
            // Not in this outbox but staged once, or the ledger cannot say: tell the customer.
            None if staged_in_ledger(desks.ledger, key).unwrap_or(true) => MessageFate::MayBeOut,
            None | Some(ItemStatus::Undone) => MessageFate::NoneWaiting,
            Some(ItemStatus::Staged) => stop_staged(desks, key),
            Some(_) => MessageFate::MayBeOut,
        }
    }
}

fn stop_staged<S: Store>(desks: &mut Desks<'_, S>, key: &IdempotencyKey) -> MessageFate {
    match desks
        .outbox
        .undo(desks.ledger, desks.scanner, desks.now, key, Level::Do)
    {
        Ok(_) => MessageFate::Stopped,
        Err(_) => MessageFate::MayBeOut,
    }
}
