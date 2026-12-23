//! T-DP-954: count stock, low stock and expiry.
use reeve_control::memory_facts::ReceiptBook;
use reeve_control::role::Role;
use reeve_control::stock_rules::{Counted, StockBook, StockRefusal};
use reeve_control::stock_watch::{
    accept, check_expiry, compare, low_stock, Dated, Expiry, LowStock, WatchRules,
};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::Lang;

struct World {
    stock: StockBook,
    ledger: Ledger<MemoryStore>,
    scanner: PiiScanner,
}

impl World {
    fn new(counts: &[(&str, u32)]) -> World {
        let mut world = World {
            stock: StockBook::new(),
            ledger: Ledger::open(MemoryStore::default()).unwrap(),
            scanner: PiiScanner::new([] as [&str; 0]),
        };
        world.enter(counts);
        world
    }

    fn parts(&mut self) -> (&mut StockBook, ReceiptBook<'_, MemoryStore>) {
        let book = ReceiptBook {
            ledger: &mut self.ledger,
            scanner: &self.scanner,
            now: Some(1_799_546_400),
        };
        (&mut self.stock, book)
    }

    fn enter(&mut self, counts: &[(&str, u32)]) {
        for (item, count) in counts {
            let (stock, mut book) = self.parts();
            stock
                .set_count(&mut book, Role::Owner, item, *count)
                .unwrap();
        }
    }

    /// The process starts again: the ledger survives and the owner enters the counts.
    fn restart(&mut self, counts: &[(&str, u32)]) {
        self.stock = StockBook::new();
        self.enter(counts);
    }

    fn sell(&mut self, event: &str, item: &str, units: u32) -> Counted {
        let (stock, mut book) = self.parts();
        stock.sold(&mut book, event, item, units).unwrap()
    }

    fn receipts(&self) -> usize {
        self.ledger.store().entries().unwrap().len()
    }
}

#[test]
fn a_replayed_sale_counts_once_also_after_a_restart() {
    let mut w = World::new(&[("milk", 10)]);
    assert_eq!(w.sell("sale-1", "milk", 3), Counted::Changed);
    assert_eq!(w.sell("sale-1", "milk", 3), Counted::AlreadyCounted);
    assert_eq!(w.stock.on_hand("milk"), Some(7));
    w.restart(&[("milk", 7)]);
    assert_eq!(w.sell("sale-1", "milk", 3), Counted::AlreadyCounted);
    assert_eq!(w.stock.on_hand("milk"), Some(7));
}

#[test]
fn a_replayed_shipment_counts_once_also_after_a_restart() {
    let mut w = World::new(&[("milk", 10)]);
    let ship = |w: &mut World| {
        let (stock, mut book) = w.parts();
        stock.reserve(&mut book, "order-1", &[("milk", 3)]).unwrap();
        stock.shipped(&mut book, "ship-1", "order-1").unwrap()
    };
    assert_eq!(ship(&mut w), Counted::Changed);
    w.restart(&[("milk", 7)]);
    // The order is loaded again and the same shipping event arrives again.
    assert_eq!(ship(&mut w), Counted::AlreadyCounted);
    assert_eq!(w.stock.on_hand("milk"), Some(7));
    assert_eq!(w.stock.available("milk"), Some(7));
}

#[test]
fn a_count_changes_nothing_until_accepted_and_is_applied_once() {
    let mut w = World::new(&[("milk", 10), ("rice", 5), ("salt", 4)]);
    let mut rules = WatchRules::new();
    rules.set_large_gap(Role::Owner, 2).unwrap();
    let report = compare(
        &w.stock,
        &rules,
        "count-1",
        &[("milk", 6), ("rice", 6), ("salt", 4)],
    )
    .unwrap();
    assert_eq!(
        report.question(Lang::English),
        Some("Accept these stock corrections?")
    );
    let rows: Vec<_> = report
        .differences
        .iter()
        .map(|d| (d.item.as_str(), d.expected, d.counted, d.large))
        .collect();
    assert_eq!(rows, [("milk", 10, 6, true), ("rice", 5, 6, false)]);
    let reasons = report.differences[0].likely_reasons(Lang::English);
    assert!(reasons.len() > 1);
    assert!(!reasons.iter().any(|r| r.to_lowercase().contains("theft")));
    assert!(report.differences[1]
        .likely_reasons(Lang::English)
        .is_empty());
    let advised: Vec<_> = report
        .choices(Lang::English)
        .into_iter()
        .filter(|c| c.recommended)
        .map(|c| c.label)
        .collect();
    assert_eq!(advised, ["Count again"]);
    assert_eq!(w.stock.on_hand("milk"), Some(10));

    // A sale made between the count and the answer stays counted.
    w.sell("sale-1", "milk", 1);
    let (stock, mut book) = w.parts();
    assert_eq!(
        accept(&report, Role::Staff, stock, &mut book),
        Err(StockRefusal::NotAllowed)
    );
    assert_eq!(accept(&report, Role::Owner, stock, &mut book), Ok(2));
    assert_eq!(stock.on_hand("milk"), Some(5));
    assert_eq!(stock.on_hand("rice"), Some(6));
    let receipts = w.receipts();
    let (stock, mut book) = w.parts();
    assert_eq!(accept(&report, Role::Owner, stock, &mut book), Ok(0));
    assert_eq!(w.receipts(), receipts);

    w.restart(&[("milk", 5), ("rice", 6), ("salt", 4)]);
    let (stock, mut book) = w.parts();
    assert_eq!(accept(&report, Role::Owner, stock, &mut book), Ok(0));
    assert_eq!(stock.on_hand("milk"), Some(5));
}

#[test]
fn a_correction_that_cannot_be_saved_or_makes_no_sense_changes_nothing() {
    let mut w = World::new(&[("milk", 10)]);
    let rules = WatchRules::new();
    let report = compare(&w.stock, &rules, "count-1", &[("milk", 2)]).unwrap();
    assert!(!report.differences[0].large);
    w.ledger.store_mut().fail_writes = true;
    let (stock, mut book) = w.parts();
    assert!(accept(&report, Role::Owner, stock, &mut book).is_err());
    assert_eq!(w.stock.on_hand("milk"), Some(10));
    w.ledger.store_mut().fail_writes = false;
    w.ledger.resume().unwrap();

    w.sell("sale-1", "milk", 9);
    let (stock, mut book) = w.parts();
    assert_eq!(
        accept(&report, Role::Owner, stock, &mut book),
        Err(StockRefusal::CheckShelf("milk".into()))
    );
    assert_eq!(w.stock.on_hand("milk"), Some(1));

    assert_eq!(
        compare(&w.stock, &rules, "count-2", &[("eggs", 1)]),
        Err(StockRefusal::UnknownItem("eggs".into()))
    );
    assert_eq!(
        compare(&w.stock, &rules, "count-2", &[("milk", 1), ("milk", 2)]),
        Err(StockRefusal::CheckShelf("milk".into()))
    );
}

#[test]
fn only_items_below_the_owners_reorder_level_are_flagged() {
    let w = World::new(&[("milk", 4), ("rice", 5), ("salt", 0)]);
    let mut rules = WatchRules::new();
    assert!(low_stock(&w.stock, &rules).is_empty());
    assert_eq!(
        rules.set_reorder_level(Role::Staff, "milk", 5),
        Err(StockRefusal::NotAllowed)
    );
    for item in ["milk", "rice", "eggs"] {
        rules.set_reorder_level(Role::Owner, item, 5).unwrap();
    }
    let low = |item: &str, free| LowStock {
        item: item.into(),
        free,
        level: 5,
    };
    assert_eq!(
        low_stock(&w.stock, &rules),
        [low("eggs", None), low("milk", Some(4))]
    );
}

#[test]
fn a_discount_is_only_proposed_and_never_below_cost() {
    let item = |expires, price, cost| Dated {
        item: "yogurt",
        expires,
        price_rupiah: price,
        cost_rupiah: cost,
    };
    let near = item("2027-01-13", Some(12_000), Some(8_000));
    let mut rules = WatchRules::new();
    let today = "2027-01-10";
    assert_eq!(check_expiry(&rules, today, &near), Expiry::NoRule);
    rules.set_discount(Role::Owner, 7, 90).unwrap();

    // Ninety percent off would be Rp1,200: the price stops at cost.
    let Expiry::Propose(discount) = check_expiry(&rules, today, &near) else {
        panic!("no proposal");
    };
    assert_eq!(
        (discount.price_rupiah, discount.at_cost, discount.days_left),
        (8_000, true, 3)
    );
    assert_eq!(
        discount.question("yogurt", Lang::English),
        "Discount yogurt from Rp12,000 to Rp8,000 before they expire? Days left: 3."
    );

    rules.set_discount(Role::Owner, 7, 25).unwrap();
    let Expiry::Propose(discount) = check_expiry(&rules, today, &near) else {
        panic!("no proposal");
    };
    assert_eq!((discount.price_rupiah, discount.at_cost), (9_000, false));

    for (dated, says) in [
        (item("2027-01-13", Some(12_000), None), Expiry::Unknown),
        (item("2027-01-13", None, Some(8_000)), Expiry::Unknown),
        (item("soon", Some(12_000), Some(8_000)), Expiry::Unknown),
        (item("2027-01-13", Some(8_000), Some(8_000)), Expiry::NoRoom),
        (item("2027-01-09", Some(12_000), Some(8_000)), Expiry::Past),
        (item("2027-02-10", Some(12_000), Some(8_000)), Expiry::Fine),
    ] {
        assert_eq!(check_expiry(&rules, today, &dated), says, "{dated:?}");
    }
    for percent in [0, 100] {
        let refused = rules.set_discount(Role::Owner, 7, percent);
        assert_eq!(refused, Err(StockRefusal::BadPercent));
    }
}

// ---- audit (Worker 7) ----

#[test]
fn an_older_count_accepted_after_a_newer_one_does_not_take_the_same_units_off_twice() {
    let mut w = World::new(&[("milk", 10)]);
    let rules = WatchRules::new();
    // Ten in the book, six on the shelf. The owner counts again, as advised, and accepts that one.
    let first = compare(&w.stock, &rules, "count-1", &[("milk", 6)]).unwrap();
    let again = compare(&w.stock, &rules, "count-2", &[("milk", 6)]).unwrap();
    let (stock, mut book) = w.parts();
    assert_eq!(accept(&again, Role::Owner, stock, &mut book), Ok(1));
    assert_eq!(stock.on_hand("milk"), Some(6));
    // The first card is still open and is answered late.
    assert_eq!(
        accept(&first, Role::Owner, stock, &mut book),
        Err(StockRefusal::CheckShelf("milk".into()))
    );
    assert_eq!(w.stock.on_hand("milk"), Some(6));

    // The same when the owner entered a count by hand meanwhile, also after a restart.
    for restart in [false, true] {
        let mut w = World::new(&[("milk", 10)]);
        let old = compare(&w.stock, &rules, "count-1", &[("milk", 6)]).unwrap();
        if restart {
            w.restart(&[("milk", 6)]);
        } else {
            w.enter(&[("milk", 6)]);
        }
        let (stock, mut book) = w.parts();
        assert!(accept(&old, Role::Owner, stock, &mut book).is_err());
        assert_eq!(w.stock.on_hand("milk"), Some(6), "restart: {restart}");
    }
}

#[test]
fn an_event_replayed_with_another_number_counts_once_also_after_a_restart() {
    for restart in [false, true] {
        let mut w = World::new(&[("milk", 10)]);
        assert_eq!(w.sell("sale-1", "milk", 3), Counted::Changed);
        let (stock, mut book) = w.parts();
        let came = stock.delivered(&mut book, "truck-1", "milk", 5).unwrap();
        assert_eq!(came, Counted::Changed);
        if restart {
            w.restart(&[("milk", 12)]);
        }
        assert_eq!(w.sell("sale-1", "milk", 4), Counted::AlreadyCounted);
        let (stock, mut book) = w.parts();
        let came = stock.delivered(&mut book, "truck-1", "milk", 6).unwrap();
        assert_eq!(came, Counted::AlreadyCounted);
        assert_eq!(w.stock.on_hand("milk"), Some(12), "restart: {restart}");
    }
}
