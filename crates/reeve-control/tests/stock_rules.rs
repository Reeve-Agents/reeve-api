//! T-DP-942: stock reservation rules (F-DP-05, SEQ-DP-05, BR-020, KEP-21).
//! Auditor check: reserve twice, cancel twice and sell the last item from two orders.

use reeve_control::memory_facts::{ReceiptBook, ReceiptError};
use reeve_control::role::Role;
use reeve_control::stock_rules::{
    Cancellation, Counted, Missing, OrderState, Reservation, StockBook, StockRefusal,
};
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::Lang;

const NOW: u64 = 1_800_000_000;

struct Rig {
    ledger: Ledger<MemoryStore>,
    scanner: PiiScanner,
}

impl Rig {
    fn book(&mut self) -> ReceiptBook<'_, MemoryStore> {
        ReceiptBook {
            ledger: &mut self.ledger,
            scanner: &self.scanner,
            now: Some(NOW),
        }
    }

    fn entries(&self) -> usize {
        self.ledger.store().entries().unwrap().len()
    }
}

fn rig(count: u32) -> (Rig, StockBook) {
    let mut r = Rig {
        ledger: Ledger::open(MemoryStore::default()).unwrap(),
        scanner: PiiScanner::new(["Ani Contoh"]),
    };
    let mut stock = StockBook::new();
    stock
        .set_count(&mut r.book(), Role::Owner, "item-a", count)
        .unwrap();
    (r, stock)
}

#[test]
fn reserving_twice_takes_stock_once() {
    let (mut r, mut stock) = rig(3);
    let lines = [("item-a", 2)];
    assert_eq!(
        stock.reserve(&mut r.book(), "ORD-1", &lines),
        Ok(Reservation::Reserved)
    );
    let receipts = r.entries();
    assert_eq!(
        stock.reserve(&mut r.book(), "ORD-1", &lines),
        Ok(Reservation::AlreadyReserved)
    );
    assert_eq!(stock.available("item-a"), Some(1));
    assert_eq!(stock.on_hand("item-a"), Some(3));
    assert_eq!(r.entries(), receipts);
    assert_eq!(
        stock.reserve(&mut r.book(), "ORD-1", &[("item-a", 1)]),
        Err(StockRefusal::OrderChanged)
    );
}

#[test]
fn cancelling_twice_puts_stock_back_once() {
    let (mut r, mut stock) = rig(3);
    stock
        .reserve(&mut r.book(), "ORD-1", &[("item-a", 2)])
        .unwrap();
    assert_eq!(
        stock.cancel(&mut r.book(), "ORD-1"),
        Ok(Cancellation::Returned)
    );
    assert_eq!(
        stock.cancel(&mut r.book(), "ORD-1"),
        Ok(Cancellation::AlreadyCancelled)
    );
    assert_eq!(stock.available("item-a"), Some(3));
    assert_eq!(
        stock.reserve(&mut r.book(), "ORD-1", &[("item-a", 2)]),
        Err(StockRefusal::OrderClosed)
    );
    assert_eq!(
        stock.cancel(&mut r.book(), "ORD-9"),
        Err(StockRefusal::UnknownOrder)
    );
}

#[test]
fn the_last_item_goes_to_one_order_and_the_other_is_held() {
    let (mut r, mut stock) = rig(1);
    let lines = [("item-a", 1)];
    assert_eq!(
        stock.reserve(&mut r.book(), "ORD-1", &lines),
        Ok(Reservation::Reserved)
    );
    let Ok(Reservation::Short(short)) = stock.reserve(&mut r.book(), "ORD-2", &lines) else {
        panic!("the second order must be short");
    };
    assert_eq!(stock.state("ORD-2"), Some(OrderState::Held));
    assert_eq!(
        short.missing,
        vec![Missing {
            item: "item-a".into(),
            wanted: 1,
            available: 0
        }]
    );
    assert_eq!(
        short.question(Lang::English),
        "Not enough stock for order ORD-2. Wait, split or refund?"
    );
    for lang in [Lang::English, Lang::Indonesian] {
        let choices = short.choices(lang);
        assert_eq!(choices.iter().filter(|c| c.recommended).count(), 1);
        assert!(choices[0].recommended);
    }
    assert_eq!(
        stock.shipped(&mut r.book(), "sale-2", "ORD-2"),
        Err(StockRefusal::NotReserved)
    );

    // A delivery counts once, then the held order can take its stock.
    for want in [Counted::Changed, Counted::AlreadyCounted] {
        assert_eq!(
            stock.delivered(&mut r.book(), "delivery-1", "item-a", 1),
            Ok(want)
        );
    }
    assert_eq!(stock.on_hand("item-a"), Some(2));
    assert_eq!(
        stock.reserve(&mut r.book(), "ORD-2", &lines),
        Ok(Reservation::Reserved)
    );
}

#[test]
fn each_sale_changes_the_count_once() {
    let (mut r, mut stock) = rig(5);
    stock
        .reserve(&mut r.book(), "ORD-1", &[("item-a", 1), ("item-a", 1)])
        .unwrap();
    for want in [Counted::Changed, Counted::AlreadyCounted] {
        assert_eq!(stock.shipped(&mut r.book(), "sale-1", "ORD-1"), Ok(want));
    }
    assert_eq!(stock.on_hand("item-a"), Some(3));
    for want in [Counted::Changed, Counted::AlreadyCounted] {
        assert_eq!(stock.sold(&mut r.book(), "sale-2", "item-a", 1), Ok(want));
    }
    assert_eq!(stock.on_hand("item-a"), Some(2));
    assert_eq!(
        stock.cancel(&mut r.book(), "ORD-1"),
        Err(StockRefusal::OrderClosed)
    );

    // A counter sale may not take what an order holds.
    stock
        .reserve(&mut r.book(), "ORD-2", &[("item-a", 2)])
        .unwrap();
    assert_eq!(
        stock.sold(&mut r.book(), "sale-3", "item-a", 1),
        Err(StockRefusal::CheckShelf("item-a".into()))
    );
    assert!(verify(&r.ledger.store().entries().unwrap()).is_ok());
}

#[test]
fn nothing_is_guessed_and_nothing_changes_without_a_receipt() {
    let (mut r, mut stock) = rig(2);
    assert_eq!(
        stock.reserve(&mut r.book(), "ORD-1", &[("item-a", 1), ("item-b", 1)]),
        Err(StockRefusal::UnknownItem("item-b".into()))
    );
    assert_eq!(
        stock.reserve(&mut r.book(), "ORD-1", &[("item-a", 0)]),
        Err(StockRefusal::BadOrder)
    );
    assert_eq!(
        stock.set_count(&mut r.book(), Role::Staff, "item-a", 9),
        Err(StockRefusal::NotAllowed)
    );
    let mut no_clock = r.book();
    no_clock.now = None;
    assert_eq!(
        stock.reserve(&mut no_clock, "ORD-1", &[("item-a", 1)]),
        Err(StockRefusal::NoReceipt(ReceiptError::ClockUnavailable))
    );
    assert_eq!(stock.available("item-a"), Some(2));
    assert_eq!(stock.state("ORD-1"), None);
}

#[test]
fn one_event_with_two_items_counts_both() {
    let (mut r, mut stock) = rig(1);
    stock
        .set_count(&mut r.book(), Role::Owner, "item-b", 1)
        .unwrap();
    for want in [Counted::Changed, Counted::AlreadyCounted] {
        for item in ["item-a", "item-b"] {
            assert_eq!(stock.delivered(&mut r.book(), "van-1", item, 4), Ok(want));
        }
    }
    // A sale that happens to carry the delivery's id is still a sale.
    assert_eq!(
        stock.sold(&mut r.book(), "van-1", "item-a", 1),
        Ok(Counted::Changed)
    );
    assert_eq!(stock.on_hand("item-a"), Some(4));
    assert_eq!(stock.on_hand("item-b"), Some(5));
}

#[test]
fn a_repeated_event_is_not_counted_again_after_a_restart() {
    let (mut r, mut stock) = rig(5);
    stock.sold(&mut r.book(), "sale-1", "item-a", 1).unwrap();
    stock
        .delivered(&mut r.book(), "van-1", "item-a", 3)
        .unwrap();

    // The book is gone. The owner counts the shelf again, then both events arrive again.
    let mut stock = StockBook::new();
    stock
        .set_count(&mut r.book(), Role::Owner, "item-a", 7)
        .unwrap();
    assert_eq!(
        stock.sold(&mut r.book(), "sale-1", "item-a", 1),
        Ok(Counted::AlreadyCounted)
    );
    assert_eq!(
        stock.delivered(&mut r.book(), "van-1", "item-a", 3),
        Ok(Counted::AlreadyCounted)
    );
    assert_eq!(stock.on_hand("item-a"), Some(7));
    // A new sale still counts.
    assert_eq!(
        stock.sold(&mut r.book(), "sale-2", "item-a", 1),
        Ok(Counted::Changed)
    );
}
