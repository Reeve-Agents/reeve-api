//! T-DP-955: keep many sales places in step (F-DP-05, SEQ-DP-05, BR-019).
//! Auditor check: fail one place, then retry; sell the last item twice.

mod common;
use common::restart::{check_restarts, RestartWorld};
use reeve_control::memory_facts::{ReceiptBook, ReceiptError};
use reeve_control::place_sync::{MockPlace, PlaceSync, SyncRefusal, MAX_FAILURES, WORKSPACE};
use reeve_control::role::Role;
use reeve_control::stock_rules::{Counted, StockBook};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::Lang;

const NOW: u64 = 1_800_000_000;

struct Rig {
    ledger: Ledger<MemoryStore>,
    scanner: PiiScanner,
    now: Option<u64>,
}

impl Rig {
    fn book(&mut self) -> ReceiptBook<'_, MemoryStore> {
        ReceiptBook {
            ledger: &mut self.ledger,
            scanner: &self.scanner,
            now: self.now,
        }
    }

    fn entries(&self) -> usize {
        self.ledger.store().entries().unwrap().len()
    }
}

struct World {
    r: Rig,
    stock: StockBook,
    sync: PlaceSync,
    shop: MockPlace,
    web: MockPlace,
    market: MockPlace,
}

/// Three connected places and `count` units of one item.
fn world(count: u32) -> World {
    let mut r = Rig {
        ledger: Ledger::open(MemoryStore::default()).unwrap(),
        scanner: PiiScanner::new(["Ani Contoh"]),
        now: Some(NOW),
    };
    let mut stock = StockBook::new();
    stock
        .set_count(&mut r.book(), Role::Owner, "item-a", count)
        .unwrap();
    let mut sync = PlaceSync::new();
    let (shop, web, market) = (MockPlace::new(), MockPlace::new(), MockPlace::new());
    for (n, p) in [("shop", &shop), ("web", &web), ("market", &market)] {
        sync.add_place(n, Box::new(p.clone())).unwrap();
        sync.connect(&mut r.book(), Role::Owner, n).unwrap();
    }
    World {
        r,
        stock,
        sync,
        shop,
        web,
        market,
    }
}

#[test]
fn a_stock_change_reaches_each_place_once() {
    let mut w = world(5);
    let first = w
        .sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap();
    assert_eq!(first.pushed.len(), 3);
    assert!(first.all_in_step());
    let again = w
        .sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap();
    assert!(again.pushed.is_empty());
    assert_eq!(again.already.len(), 3);
    for p in [&w.shop, &w.web, &w.market] {
        assert_eq!(p.calls(), 1);
        assert_eq!(p.shows("item-a"), Some((5, false)));
    }
}

#[test]
fn a_place_that_fails_does_not_stop_the_others_and_a_retry_only_reaches_it() {
    let mut w = world(5);
    w.web.fail_next(1);
    let first = w
        .sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap();
    assert_eq!(first.failed, vec!["web".to_string()]);
    assert_eq!(first.pushed.len(), 2);
    assert!(!first.all_in_step());
    assert!(first.summary(Lang::English).contains("web"));
    assert!(first.summary(Lang::Indonesian).contains("web"));
    assert_eq!(w.web.shows("item-a"), None);
    assert_eq!(w.shop.shows("item-a"), Some((5, false)));

    let retry = w
        .sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap();
    assert_eq!(retry.pushed, vec!["web".to_string()]);
    assert_eq!(retry.already.len(), 2);
    assert!(retry.all_in_step());
    assert_eq!(w.web.shows("item-a"), Some((5, false)));
    // The places that were fine were not pushed a second time.
    assert_eq!(w.shop.calls(), 1);
    assert_eq!(w.market.calls(), 1);
    assert_eq!(w.web.calls(), 2);
    assert_eq!(w.sync.failures("web"), Some(0));
}

#[test]
fn a_new_number_is_a_new_change_for_every_place() {
    let mut w = world(5);
    w.sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap();
    w.sync
        .sell(&mut w.r.book(), &mut w.stock, "shop", "ev-1", "item-a", 2)
        .unwrap();
    for p in [&w.shop, &w.web, &w.market] {
        assert_eq!(p.shows("item-a"), Some((3, false)));
        assert_eq!(p.calls(), 2);
    }
}

#[test]
fn the_last_item_sold_twice_counts_once_and_the_second_sale_is_refused() {
    let mut w = world(1);
    let first = w
        .sync
        .sell(
            &mut w.r.book(),
            &mut w.stock,
            "shop",
            "ev-shop",
            "item-a",
            1,
        )
        .unwrap();
    assert_eq!(first.counted, Counted::Changed);
    let second = w
        .sync
        .sell(&mut w.r.book(), &mut w.stock, "shop", "ev-web", "item-a", 1)
        .unwrap_err();
    assert_eq!(second, SyncRefusal::SoldOut("item-a".to_string()));
    assert_eq!(w.stock.on_hand("item-a"), Some(0));
    assert!(second.owner_message(Lang::English).contains("sold out"));
    assert!(second.owner_message(Lang::Indonesian).contains("habis"));
}

#[test]
fn the_same_sale_event_arriving_twice_counts_once() {
    let mut w = world(3);
    w.sync
        .sell(&mut w.r.book(), &mut w.stock, "shop", "ev-1", "item-a", 1)
        .unwrap();
    let again = w
        .sync
        .sell(&mut w.r.book(), &mut w.stock, "shop", "ev-1", "item-a", 1)
        .unwrap();
    assert_eq!(again.counted, Counted::AlreadyCounted);
    assert_eq!(w.stock.on_hand("item-a"), Some(2));
    assert!(again.push.pushed.is_empty());
}

#[test]
fn zero_stock_marks_the_item_sold_out_everywhere_and_asks_one_question() {
    let mut w = world(2);
    let sale = w
        .sync
        .sell(&mut w.r.book(), &mut w.stock, "shop", "ev-1", "item-a", 2)
        .unwrap();
    assert!(sale.push.sold_out_everywhere());
    for p in [&w.shop, &w.web, &w.market] {
        assert_eq!(p.shows("item-a"), Some((0, true)));
    }
    let q = sale.push.hide_question.expect("a question at zero");
    assert!(q
        .question(Lang::English)
        .contains("Hide it until restocked?"));
    assert!(q.question(Lang::Indonesian).contains("Sembunyikan"));
    let choices = q.choices(Lang::English);
    assert_eq!(choices.iter().filter(|c| c.recommended).count(), 1);
}

#[test]
fn zero_is_not_called_done_while_one_place_still_sells() {
    let mut w = world(1);
    w.market.fail_next(1);
    let sale = w
        .sync
        .sell(&mut w.r.book(), &mut w.stock, "shop", "ev-1", "item-a", 1)
        .unwrap();
    assert!(sale.push.sold_out);
    assert!(!sale.push.sold_out_everywhere());
    assert_eq!(w.market.shows("item-a"), None);
    let retry = w
        .sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap();
    assert!(retry.sold_out_everywhere());
    assert_eq!(w.market.shows("item-a"), Some((0, true)));
}

#[test]
fn restocking_lifts_the_sold_out_mark_everywhere() {
    let mut w = world(1);
    w.sync
        .sell(&mut w.r.book(), &mut w.stock, "shop", "ev-1", "item-a", 1)
        .unwrap();
    w.stock
        .set_count(&mut w.r.book(), Role::Owner, "item-a", 4)
        .unwrap();
    let r = w
        .sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap();
    assert!(r.hide_question.is_none());
    for p in [&w.shop, &w.web, &w.market] {
        assert_eq!(p.shows("item-a"), Some((4, false)));
    }
}

#[test]
fn three_failures_in_a_row_pause_a_place_until_the_owner_resumes_it() {
    let mut w = world(9);
    w.web.fail_next(10);
    let mut last = None;
    for i in 0..MAX_FAILURES {
        w.stock
            .set_count(&mut w.r.book(), Role::Owner, "item-a", 9 + i)
            .unwrap();
        last = Some(
            w.sync
                .push_item(&mut w.r.book(), &w.stock, "item-a")
                .unwrap(),
        );
    }
    let last = last.unwrap();
    assert!(w.sync.is_paused("web"));
    assert_eq!(last.newly_paused.len(), 1);
    let q = &last.newly_paused[0];
    assert!(q.question(Lang::English).contains("3 times in a row"));
    assert!(q.question(Lang::Indonesian).contains("3 kali"));
    assert_eq!(
        q.choices(Lang::English)
            .iter()
            .filter(|c| c.recommended)
            .count(),
        1
    );

    // A paused place is not called until someone allows it.
    let calls = w.web.calls();
    let next = w
        .sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap();
    assert_eq!(next.not_reached, vec!["web".to_string()]);
    assert_eq!(w.web.calls(), calls);

    assert_eq!(
        w.sync.resume(&mut w.r.book(), Role::Staff, "web"),
        Err(SyncRefusal::NotAllowed)
    );
    assert!(w.sync.is_paused("web"));
    w.web.fail_next(0);
    w.sync
        .resume(&mut w.r.book(), Role::Manager, "web")
        .unwrap();
    assert_eq!(w.sync.failures("web"), Some(0));
    let back = w
        .sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap();
    assert!(back.all_in_step());
    assert_eq!(w.web.shows("item-a"), Some((11, false)));
}

#[test]
fn a_success_between_failures_starts_the_count_over() {
    let mut w = world(9);
    for round in 0..4u32 {
        w.web.fail_next(1);
        w.stock
            .set_count(&mut w.r.book(), Role::Owner, "item-a", 9 + round)
            .unwrap();
        w.sync
            .push_item(&mut w.r.book(), &w.stock, "item-a")
            .unwrap();
        // The retry succeeds, so failures never reach the limit.
        w.sync
            .push_item(&mut w.r.book(), &w.stock, "item-a")
            .unwrap();
    }
    assert!(!w.sync.is_paused("web"));
}

#[test]
fn a_new_place_is_silent_until_the_owner_connects_it() {
    let mut w = world(5);
    let extra = MockPlace::new();
    w.sync.add_place("kiosk", Box::new(extra.clone())).unwrap();
    assert!(!w.sync.is_connected("kiosk"));
    let r = w
        .sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap();
    assert_eq!(r.not_reached, vec!["kiosk".to_string()]);
    assert!(!r.all_in_step());
    assert_eq!(extra.calls(), 0);
    assert_eq!(
        w.sync.connect(&mut w.r.book(), Role::Viewer, "kiosk"),
        Err(SyncRefusal::NotAllowed)
    );
    w.sync
        .connect(&mut w.r.book(), Role::Manager, "kiosk")
        .unwrap();
    let r = w
        .sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap();
    assert_eq!(r.pushed, vec!["kiosk".to_string()]);
    assert_eq!(extra.shows("item-a"), Some((5, false)));
}

#[test]
fn places_and_items_are_checked() {
    let mut w = world(5);
    assert_eq!(
        w.sync.add_place("shop", Box::new(MockPlace::new())),
        Err(SyncRefusal::DuplicatePlace)
    );
    assert_eq!(
        w.sync.add_place("  ", Box::new(MockPlace::new())),
        Err(SyncRefusal::BadName)
    );
    assert_eq!(
        w.sync.connect(&mut w.r.book(), Role::Owner, "nowhere"),
        Err(SyncRefusal::UnknownPlace)
    );
    assert_eq!(
        w.sync
            .push_item(&mut w.r.book(), &w.stock, "nothing")
            .unwrap_err(),
        SyncRefusal::UnknownItem("nothing".to_string())
    );
    assert_eq!(w.sync.names().len(), 3);
}

#[test]
fn every_push_writes_its_receipt_and_no_clock_means_no_push() {
    let mut w = world(5);
    let before = w.r.entries();
    w.sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap();
    // Per place: one receipt before the push and one after.
    assert_eq!(w.r.entries(), before + 6);

    w.stock
        .set_count(&mut w.r.book(), Role::Owner, "item-a", 7)
        .unwrap();
    w.r.now = None;
    let entries = w.r.entries();
    let err = w
        .sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap_err();
    assert_eq!(err, SyncRefusal::NoReceipt(ReceiptError::ClockUnavailable));
    assert_eq!(w.r.entries(), entries);
    assert_eq!(w.shop.shows("item-a"), Some((5, false)));
    assert_eq!(WORKSPACE, "places");
}

#[test]
fn receipts_carry_no_personal_data() {
    let mut w = world(5);
    w.sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap();
    let text = format!("{:?}", w.r.ledger.store().entries().unwrap());
    assert!(!text.contains("Ani Contoh"));
}

#[test]
fn after_a_restart_a_new_change_is_never_ignored_by_a_place_that_remembers_keys() {
    let mut w = world(3);
    w.sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap();
    assert_eq!(w.shop.shows("item-a"), Some((3, false)));

    // Restart: a new PlaceSync, the same places, the same ledger, nothing kept in memory.
    let mut sync = PlaceSync::new();
    for (n, p) in [("shop", &w.shop), ("web", &w.web), ("market", &w.market)] {
        sync.add_place(n, Box::new(p.clone())).unwrap();
        sync.connect(&mut w.r.book(), Role::Owner, n).unwrap();
    }
    w.stock
        .set_count(&mut w.r.book(), Role::Owner, "item-a", 0)
        .unwrap();
    let report = sync.push_item(&mut w.r.book(), &w.stock, "item-a").unwrap();
    assert!(report.sold_out);
    assert_eq!(report.pushed.len(), 3);
    for p in [&w.shop, &w.web, &w.market] {
        assert_eq!(p.shows("item-a"), Some((0, true)));
    }
}

#[test]
fn a_retry_of_the_same_change_after_a_failure_still_shows_it_once() {
    let mut w = world(3);
    w.web.fail_next(1);
    let first = w
        .sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap();
    assert_eq!(first.failed, vec!["web".to_string()]);
    let again = w
        .sync
        .push_item(&mut w.r.book(), &w.stock, "item-a")
        .unwrap();
    assert_eq!(again.pushed, vec!["web".to_string()]);
    assert_eq!(w.web.shows("item-a"), Some((3, false)));
    assert_eq!(w.shop.calls(), 1);
}

// ---- audit (Worker 7) ----

#[test]
fn two_places_that_number_their_sales_the_same_way_both_count() {
    let mut w = world(2);
    for place in ["shop", "web"] {
        let sale = w
            .sync
            .sell(&mut w.r.book(), &mut w.stock, place, "sale-1", "item-a", 1)
            .unwrap();
        assert_eq!(sale.counted, Counted::Changed, "{place}");
    }
    assert_eq!(w.market.shows("item-a"), Some((0, true)));
    let unknown = w.sync.sell(
        &mut w.r.book(),
        &mut w.stock,
        "elsewhere",
        "sale-2",
        "item-a",
        1,
    );
    assert_eq!(unknown, Err(SyncRefusal::UnknownPlace));
}

#[derive(Debug)]
enum Step {
    Sell(&'static str, &'static str, u32),
    Push,
    /// The shop floor count, entered by the owner.
    Count(u32),
    /// The next calls to this place fail.
    Fail(&'static str, u32),
}

/// Saved: the ledger, what each place shows, and the number the owner last had in the book.
struct Shops(World);

impl RestartWorld for Shops {
    type Step = Step;

    fn new() -> Self {
        Shops(world(5))
    }

    fn restarted(self) -> Self {
        let mut w = self.0;
        let count = w.stock.on_hand("item-a").unwrap();
        w.stock = StockBook::new();
        w.stock
            .set_count(&mut w.r.book(), Role::Owner, "item-a", count)
            .unwrap();
        w.sync = PlaceSync::new();
        for (n, p) in [("shop", &w.shop), ("web", &w.web), ("market", &w.market)] {
            w.sync.add_place(n, Box::new(p.clone())).unwrap();
            w.sync.connect(&mut w.r.book(), Role::Owner, n).unwrap();
        }
        Shops(w)
    }

    fn step(&mut self, step: &Step) -> Vec<String> {
        let w = &mut self.0;
        let shows =
            |w: &World| [&w.shop, &w.web, &w.market].map(|p| format!("{:?}", p.shows("item-a")));
        match step {
            Step::Sell(place, event, n) => {
                let sold = w
                    .sync
                    .sell(&mut w.r.book(), &mut w.stock, place, event, "item-a", *n);
                let mut out = vec![match sold {
                    Ok(done) => format!("{:?}", done.counted),
                    Err(why) => why.owner_message(Lang::English),
                }];
                out.extend(shows(w));
                out
            }
            Step::Push => {
                w.sync
                    .push_item(&mut w.r.book(), &w.stock, "item-a")
                    .unwrap();
                shows(w).to_vec()
            }
            Step::Count(n) => {
                w.stock
                    .set_count(&mut w.r.book(), Role::Owner, "item-a", *n)
                    .unwrap();
                vec![]
            }
            Step::Fail(place, n) => {
                if *place == "web" {
                    w.web.fail_next(*n);
                }
                vec![]
            }
        }
    }

    fn open(&self) -> Vec<String> {
        vec![]
    }
}

#[test]
fn sales_places_show_the_same_with_a_restart_at_any_point() {
    use Step::{Count, Fail, Push, Sell};
    let steps = [
        Push,
        Sell("shop", "1", 2),
        Fail("web", 1),
        Sell("web", "1", 1),
        Push,
        Sell("web", "1", 1),
        Sell("market", "1", 2),
        Sell("shop", "2", 1),
        Push,
        Count(3),
        Push,
        Sell("shop", "1", 2),
        Sell("shop", "3", 3),
        Sell("market", "2", 1),
    ];
    check_restarts::<Shops>(&steps, &[]);
    let mut w = Shops::new();
    let seen: Vec<_> = steps.iter().map(|s| w.step(s)).collect();
    assert!(seen[13][0].contains("sold out"), "{seen:#?}");
    assert!(seen[13][1..].iter().all(|s| s == "Some((0, true))"));
}
