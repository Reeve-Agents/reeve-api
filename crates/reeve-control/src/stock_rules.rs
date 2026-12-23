//! T-DP-942: stock reservation rules (BP-3.1.2.1, BP-3.1.2.3, BP-3.2.1.1; F-DP-05, SEQ-DP-05,
//! BR-020, KEP-21).
//!
//! Plain code, whole units. The book starts empty (KEP-17): an item with no count is refused, never
//! guessed. An order reserves all of its items once or nothing at all. A cancel puts the stock back
//! once. A sale or delivery changes the count once per event id and item, also after a restart.
//! Short stock holds the order and asks the owner "wait, split or refund?". Nothing here moves
//! money: a refund stays on the ask list (KEP-21). Every change writes its receipt first. No sends.

use crate::memory_facts::{ReceiptBook, ReceiptError};
use crate::p2_defs::Choice;
use crate::role::Role;
use reeve_receipts::Store;
use reeve_verify::Lang;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

pub const WORKSPACE: &str = "stock";

/// One item and how many. Item keys are the business's own item codes.
pub type Lines = BTreeMap<String, u32>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderState {
    /// Waiting for stock. Nothing is set aside.
    Held,
    Reserved,
    /// The goods left. A return is its own flow.
    Shipped,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StockOrder {
    lines: Lines,
    state: OrderState,
}

/// One item an order cannot get yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    pub item: String,
    pub wanted: u32,
    pub available: u32,
}

/// An order held for stock, with the one question for the owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortStock {
    pub order_id: String,
    pub missing: Vec<Missing>,
}

impl ShortStock {
    pub fn question(&self, lang: Lang) -> String {
        let id = &self.order_id;
        match lang {
            Lang::English => {
                format!("Not enough stock for order {id}. Wait, split or refund?")
            }
            Lang::Indonesian => {
                format!("Stok tidak cukup untuk pesanan {id}. Tunggu, bagi, atau kembalikan uang?")
            }
        }
    }

    /// Three answers, one recommended. Waiting moves no money.
    pub fn choices(&self, lang: Lang) -> [Choice; 3] {
        let labels = match lang {
            Lang::English => ["Wait", "Split", "Refund"],
            Lang::Indonesian => ["Tunggu", "Bagi", "Kembalikan uang"],
        };
        let mut recommended = true;
        labels.map(|label| Choice {
            label: label.to_string(),
            recommended: std::mem::take(&mut recommended),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reservation {
    Reserved,
    /// This order already holds its stock. Nothing changed.
    AlreadyReserved,
    Short(ShortStock),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cancellation {
    /// The reserved stock is available again.
    Returned,
    /// The order held nothing, so there was nothing to put back.
    NothingHeld,
    AlreadyCancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counted {
    Changed,
    /// This event was counted before. Nothing changed.
    AlreadyCounted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StockRefusal {
    NotAllowed,
    /// No items, or a quantity of zero.
    BadOrder,
    /// No count was ever entered for this item.
    UnknownItem(String),
    UnknownOrder,
    /// The same order id came back with different items.
    OrderChanged,
    /// The order is cancelled or shipped.
    OrderClosed,
    /// The order holds no stock, so it cannot ship.
    NotReserved,
    /// The count and what happened disagree.
    CheckShelf(String),
    /// A discount must be from 1 to 99 percent.
    BadPercent,
    NoReceipt(ReceiptError),
}

impl From<ReceiptError> for StockRefusal {
    fn from(e: ReceiptError) -> Self {
        StockRefusal::NoReceipt(e)
    }
}

impl StockRefusal {
    pub fn owner_message(&self, lang: Lang) -> String {
        let en = matches!(lang, Lang::English);
        let (a, b) = match self {
            StockRefusal::NotAllowed => (
                "Only the owner or a manager can change the stock count.",
                "Hanya pemilik atau manajer yang bisa mengubah jumlah stok.",
            ),
            StockRefusal::BadOrder => (
                "The order has no items to count.",
                "Pesanan tidak punya barang untuk dihitung.",
            ),
            StockRefusal::UnknownItem(_) => (
                "There is no stock count for one item yet. Enter it first.",
                "Satu barang belum punya jumlah stok. Isi dulu.",
            ),
            StockRefusal::UnknownOrder => ("I cannot find that order.", "Pesanan itu tidak ada."),
            StockRefusal::OrderChanged => (
                "That order changed after its stock was set aside. Check it first.",
                "Pesanan berubah setelah stoknya disisihkan. Periksa dulu.",
            ),
            StockRefusal::OrderClosed => (
                "That order is already closed.",
                "Pesanan itu sudah ditutup.",
            ),
            StockRefusal::NotReserved => (
                "That order has no stock set aside yet.",
                "Pesanan itu belum punya stok yang disisihkan.",
            ),
            StockRefusal::CheckShelf(_) => (
                "The count does not match. Please check the shelf.",
                "Jumlahnya tidak cocok. Tolong periksa rak.",
            ),
            StockRefusal::BadPercent => (
                "Choose a discount from 1 to 99 percent.",
                "Pilih diskon dari 1 sampai 99 persen.",
            ),
            StockRefusal::NoReceipt(_) => (
                "Reeve could not record this, so the stock was not changed.",
                "Reeve tidak bisa mencatatnya, jadi stok tidak diubah.",
            ),
        };
        if en { a } else { b }.to_string()
    }
}

/// Counts, orders and the events already counted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StockBook {
    on_hand: BTreeMap<String, u32>,
    orders: BTreeMap<String, StockOrder>,
    /// What was counted: the kind of event, its id, and the item or order it changed.
    events: BTreeSet<(&'static str, String, String)>,
    /// Where in the record an item was last counted or corrected. See [`StockBook::counted_at`].
    counted: BTreeMap<String, i64>,
}

fn event_key(code: &'static str, event_id: &str, about: &str) -> (&'static str, String, String) {
    (code, event_id.to_string(), about.to_string())
}

impl StockBook {
    pub fn new() -> Self {
        Self::default()
    }

    /// Physical count, or `None` when nobody entered one.
    pub fn on_hand(&self, item: &str) -> Option<u32> {
        self.on_hand.get(item).copied()
    }

    /// Which count of this item the book stands on. A comparison with an older one is out of date.
    /// It is a place in the record, so it is never the same again after a restart.
    pub(crate) fn counted_at(&self, item: &str) -> Option<i64> {
        self.counted.get(item).copied()
    }

    /// Count minus what reserved orders hold.
    pub fn available(&self, item: &str) -> Option<u32> {
        let held: u64 = self
            .orders
            .values()
            .filter(|o| o.state == OrderState::Reserved)
            .filter_map(|o| o.lines.get(item))
            .map(|q| u64::from(*q))
            .sum();
        self.on_hand(item)
            .map(|n| u64::from(n).saturating_sub(held) as u32)
    }

    /// What an order asks for.
    pub fn lines(&self, order_id: &str) -> Option<&Lines> {
        self.orders.get(order_id).map(|o| &o.lines)
    }

    pub fn state(&self, order_id: &str) -> Option<OrderState> {
        self.orders.get(order_id).map(|o| o.state)
    }

    /// The owner's own count of an item.
    pub fn set_count<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        by: Role,
        item: &str,
        count: u32,
    ) -> Result<(), StockRefusal> {
        if !by.may_decide() {
            return Err(StockRefusal::NotAllowed);
        }
        let at = book.write_at(
            WORKSPACE,
            "stock_counted",
            &json!({"item": item, "count": count}),
        )?;
        self.on_hand.insert(item.to_string(), count);
        self.counted.insert(item.to_string(), at);
        Ok(())
    }

    /// Sets aside every item of an order, or none of them. A held order can be tried again after a
    /// delivery.
    pub fn reserve<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        order_id: &str,
        lines: &[(&str, u32)],
    ) -> Result<Reservation, StockRefusal> {
        let mut wanted = Lines::new();
        for (item, quantity) in lines {
            let total = wanted.entry((*item).to_string()).or_insert(0);
            *total = total.checked_add(*quantity).ok_or(StockRefusal::BadOrder)?;
            if *quantity == 0 {
                return Err(StockRefusal::BadOrder);
            }
        }
        if wanted.is_empty() || order_id.trim().is_empty() {
            return Err(StockRefusal::BadOrder);
        }
        match self.orders.get(order_id) {
            Some(o) if matches!(o.state, OrderState::Shipped | OrderState::Cancelled) => {
                return Err(StockRefusal::OrderClosed);
            }
            Some(o) if o.lines != wanted => return Err(StockRefusal::OrderChanged),
            Some(o) if o.state == OrderState::Reserved => return Ok(Reservation::AlreadyReserved),
            _ => {}
        }
        let mut missing = Vec::new();
        for (item, quantity) in &wanted {
            let available = self
                .available(item)
                .ok_or_else(|| StockRefusal::UnknownItem(item.clone()))?;
            if *quantity > available {
                missing.push(Missing {
                    item: item.clone(),
                    wanted: *quantity,
                    available,
                });
            }
        }
        let (state, code) = if missing.is_empty() {
            (OrderState::Reserved, "stock_reserved")
        } else {
            (OrderState::Held, "stock_short_held")
        };
        book.write(
            WORKSPACE,
            code,
            &json!({"order": order_id, "lines": wanted}),
        )?;
        self.orders.insert(
            order_id.to_string(),
            StockOrder {
                lines: wanted,
                state,
            },
        );
        Ok(if missing.is_empty() {
            Reservation::Reserved
        } else {
            Reservation::Short(ShortStock {
                order_id: order_id.to_string(),
                missing,
            })
        })
    }

    /// Replaces a held order with two: `now` reserved and `rest` held. One receipt covers all of
    /// it, so when it cannot be written nothing changes and the split can be asked again.
    pub(crate) fn split<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        order_id: &str,
        (now_id, now): (&str, Lines),
        (rest_id, rest): (&str, Lines),
    ) -> Result<(), StockRefusal> {
        if self.state(order_id) != Some(OrderState::Held) {
            return Err(StockRefusal::UnknownOrder);
        }
        for (item, quantity) in &now {
            if self.available(item).is_none_or(|have| *quantity > have) {
                return Err(StockRefusal::CheckShelf(item.clone()));
            }
        }
        book.write(
            WORKSPACE,
            "stock_split",
            &json!({"order": order_id, "now": now, "rest": rest}),
        )?;
        if let Some(order) = self.orders.get_mut(order_id) {
            order.state = OrderState::Cancelled;
        }
        for (id, lines, state) in [
            (now_id, now, OrderState::Reserved),
            (rest_id, rest, OrderState::Held),
        ] {
            self.orders
                .insert(id.to_string(), StockOrder { lines, state });
        }
        Ok(())
    }

    /// Cancels an order. Its reserved stock becomes available once.
    pub fn cancel<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        order_id: &str,
    ) -> Result<Cancellation, StockRefusal> {
        let outcome = match self.state(order_id) {
            None => return Err(StockRefusal::UnknownOrder),
            Some(OrderState::Shipped) => return Err(StockRefusal::OrderClosed),
            Some(OrderState::Cancelled) => return Ok(Cancellation::AlreadyCancelled),
            Some(OrderState::Held) => Cancellation::NothingHeld,
            Some(OrderState::Reserved) => Cancellation::Returned,
        };
        book.write(WORKSPACE, "stock_cancelled", &json!({"order": order_id}))?;
        if let Some(order) = self.orders.get_mut(order_id) {
            order.state = OrderState::Cancelled;
        }
        Ok(outcome)
    }

    /// Goods arrived.
    pub fn delivered<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        event_id: &str,
        item: &str,
        quantity: u32,
    ) -> Result<Counted, StockRefusal> {
        let key = event_key("stock_delivered", event_id, item);
        // The number is not part of it: a repeat with another number is still a repeat.
        let about = json!({"event": event_id, "item": item});
        // After a restart the ledger remembers an event this book no longer does.
        if self.events.contains(&key) || book.written(WORKSPACE, "stock_delivered", &about)? {
            return Ok(Counted::AlreadyCounted);
        }
        let now = self
            .on_hand(item)
            .ok_or_else(|| StockRefusal::UnknownItem(item.to_string()))?;
        let total = now
            .checked_add(quantity)
            .ok_or_else(|| StockRefusal::CheckShelf(item.to_string()))?;
        book.write(WORKSPACE, "stock_delivered", &about)?;
        self.on_hand.insert(item.to_string(), total);
        self.events.insert(key);
        Ok(Counted::Changed)
    }

    /// A sale with no order, over the counter. It may not eat stock reserved for an order.
    pub fn sold<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        event_id: &str,
        item: &str,
        quantity: u32,
    ) -> Result<Counted, StockRefusal> {
        let key = event_key("stock_sold", event_id, item);
        // The number is not part of it: a repeat with another number is still a repeat.
        let about = json!({"event": event_id, "item": item});
        // After a restart the ledger remembers an event this book no longer does.
        if self.events.contains(&key) || book.written(WORKSPACE, "stock_sold", &about)? {
            return Ok(Counted::AlreadyCounted);
        }
        let (Some(on_hand), Some(available)) = (self.on_hand(item), self.available(item)) else {
            return Err(StockRefusal::UnknownItem(item.to_string()));
        };
        if quantity > available {
            return Err(StockRefusal::CheckShelf(item.to_string()));
        }
        book.write(WORKSPACE, "stock_sold", &about)?;
        self.on_hand.insert(item.to_string(), on_hand - quantity);
        self.events.insert(key);
        Ok(Counted::Changed)
    }

    /// Puts right one item from a physical count the owner accepted. `by_units` is what the count
    /// found above or below the book at the time, so sales made since then stay counted. Once per
    /// count and item, also after a restart. Refused when the item was counted again since
    /// `compared_at`: the newer count already holds this difference.
    pub(crate) fn correct<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        count_id: &str,
        item: &str,
        by_units: i64,
        compared_at: Option<i64>,
    ) -> Result<Counted, StockRefusal> {
        let about = json!({"count": count_id, "item": item});
        if book.written(WORKSPACE, "stock_corrected", &about)? {
            return Ok(Counted::AlreadyCounted);
        }
        let now = self
            .on_hand(item)
            .ok_or_else(|| StockRefusal::UnknownItem(item.to_string()))?;
        if self.counted_at(item) != compared_at {
            return Err(StockRefusal::CheckShelf(item.to_string()));
        }
        let right = u32::try_from(i64::from(now).saturating_add(by_units))
            .map_err(|_| StockRefusal::CheckShelf(item.to_string()))?;
        let at = book.write_at(WORKSPACE, "stock_corrected", &about)?;
        self.on_hand.insert(item.to_string(), right);
        self.counted.insert(item.to_string(), at);
        Ok(Counted::Changed)
    }

    /// A reserved order leaves the shop.
    pub fn shipped<S: Store>(
        &mut self,
        book: &mut ReceiptBook<'_, S>,
        event_id: &str,
        order_id: &str,
    ) -> Result<Counted, StockRefusal> {
        let key = event_key("stock_shipped", event_id, order_id);
        let about = json!({"event": event_id, "order": order_id});
        // After a restart the ledger remembers it, and a reloaded order must not keep its hold.
        if self.events.contains(&key) || book.written(WORKSPACE, "stock_shipped", &about)? {
            if let Some(order) = self.orders.get_mut(order_id) {
                order.state = OrderState::Shipped;
            }
            return Ok(Counted::AlreadyCounted);
        }
        let order = self
            .orders
            .get(order_id)
            .ok_or(StockRefusal::UnknownOrder)?;
        if order.state != OrderState::Reserved {
            return Err(StockRefusal::NotReserved);
        }
        let mut counts = Vec::new();
        for (item, quantity) in &order.lines {
            let left = self
                .on_hand(item)
                .and_then(|n| n.checked_sub(*quantity))
                .ok_or_else(|| StockRefusal::CheckShelf(item.clone()))?;
            counts.push((item.clone(), left));
        }
        book.write(WORKSPACE, "stock_shipped", &about)?;
        self.on_hand.extend(counts);
        if let Some(order) = self.orders.get_mut(order_id) {
            order.state = OrderState::Shipped;
        }
        self.events.insert(key);
        Ok(Counted::Changed)
    }
}
