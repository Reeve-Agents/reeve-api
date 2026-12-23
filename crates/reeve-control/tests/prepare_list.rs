//! T-DP-953: pass orders to preparation.
use reeve_control::order_record::{
    CaptureOutcome, OrderBook, OrderInput, OrderLineInput, OrderRecord, OrderSource,
};
use reeve_control::prepare_list::{Added, PrepareError, PrepareLimit, PrepareList, TooLong};
use reeve_control::role::Role;
use reeve_receipts::{Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::Lang;

const NOW: i64 = 1_799_546_400;
const HOUR: i64 = 3600;

struct World {
    orders: OrderBook,
    list: PrepareList,
    limit: PrepareLimit,
    ledger: Ledger<MemoryStore>,
    scanner: PiiScanner,
}

impl World {
    fn new(limit: Option<u32>) -> World {
        let mut set = PrepareLimit::new();
        if let Some(max) = limit {
            set.set(Role::Owner, max).unwrap();
        }
        World {
            orders: OrderBook::new("owner-1").unwrap(),
            list: PrepareList::new(),
            limit: set,
            ledger: Ledger::open(MemoryStore::default()).unwrap(),
            scanner: PiiScanner::new([] as [&str; 0]),
        }
    }

    fn order(&mut self, event: &str, address: Option<&str>) -> OrderRecord {
        let input = OrderInput {
            source: OrderSource::Form,
            source_name: "shop-form".into(),
            source_event_id: event.into(),
            customer_alias: "cust-01".into(),
            items: vec![OrderLineInput {
                item_name: "roti".into(),
                quantity: 2,
                unit_price_rupiah: 15_000,
            }],
            delivery_address: address.map(Into::into),
            note: None,
        };
        let captured = self.orders.capture_order(
            "owner-1",
            input,
            Some(NOW as u64),
            &mut self.ledger,
            &self.scanner,
        );
        match captured.unwrap() {
            CaptureOutcome::Captured { order, .. } => *order,
            other => panic!("{other:?}"),
        }
    }

    fn add(&mut self, order: &OrderRecord, deliver_at: Option<i64>) -> Result<Added, PrepareError> {
        self.list
            .add(order, deliver_at, &self.limit, &mut self.ledger)
    }

    fn done(&mut self, order: &OrderRecord, by: Role) -> Result<(), PrepareError> {
        self.list.done(
            &order.stable_ref(),
            by,
            Some(NOW),
            &mut self.ledger,
            &self.scanner,
        )
    }

    fn cancel(&mut self, order: &OrderRecord) -> Result<(), PrepareError> {
        self.list.cancelled(
            &order.stable_ref(),
            Some(NOW),
            &mut self.ledger,
            &self.scanner,
        )
    }

    fn ids(&self) -> Vec<String> {
        let lines = self.list.lines(Some(NOW)).unwrap();
        lines.iter().map(|l| l.entry.order_id.clone()).collect()
    }

    fn receipts(&self) -> usize {
        self.ledger.store().entries().unwrap().len()
    }
}

fn warning(added: Result<Added, PrepareError>) -> Option<TooLong> {
    match added.unwrap() {
        Added::New { warning } => warning,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_order_that_crosses_the_limit_asks_once() {
    let mut w = World::new(Some(2));
    let orders: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|e| w.order(e, Some("Jalan Mock 1")))
        .collect();
    assert_eq!(warning(w.add(&orders[0], Some(NOW))), None);
    assert_eq!(warning(w.add(&orders[1], Some(NOW))), None);
    let asked = warning(w.add(&orders[2], Some(NOW))).unwrap();
    assert_eq!(
        asked.question(Lang::English),
        "3 orders are waiting and your limit is 2. Slow new orders or call extra help?"
    );
    let choices = asked.choices(Lang::English);
    assert_eq!(choices.iter().filter(|c| c.recommended).count(), 1);
    assert_eq!(w.add(&orders[2], Some(NOW)), Ok(Added::AlreadyListed));
    assert_eq!(warning(w.add(&orders[3], Some(NOW))), None);

    // Back under the limit, the next crossing asks again.
    for order in &orders[..2] {
        w.done(order, Role::Staff).unwrap();
    }
    let next = w.order("e", Some("x"));
    assert!(warning(w.add(&next, None)).is_some());
}

#[test]
fn with_no_limit_set_there_is_no_warning() {
    let mut w = World::new(None);
    for n in 0..30 {
        let order = w.order(&format!("e{n}"), Some("Jalan Mock 1"));
        assert_eq!(warning(w.add(&order, None)), None);
    }
    let mut limit = PrepareLimit::new();
    assert_eq!(limit.set(Role::Staff, 5), Err(PrepareError::NotAllowed));
    assert_eq!(limit.set(Role::Owner, 0), Err(PrepareError::BadLimit));
}

#[test]
fn delivery_time_orders_the_list_and_a_late_order_is_marked() {
    let mut w = World::new(None);
    let later = w.order("a", Some("x"));
    let unknown = w.order("b", Some("x"));
    let late = w.order("c", Some("x"));
    let soon = w.order("d", Some("x"));
    w.add(&later, Some(NOW + 5 * HOUR)).unwrap();
    w.add(&unknown, None).unwrap();
    w.add(&late, Some(NOW - HOUR)).unwrap();
    w.add(&soon, Some(NOW + HOUR)).unwrap();
    let id = |o: &OrderRecord| o.order_id.clone();
    assert_eq!(w.ids(), [id(&late), id(&soon), id(&later), id(&unknown)]);
    let marks: Vec<_> = w
        .list
        .lines(Some(NOW))
        .unwrap()
        .iter()
        .map(|l| l.mark(Lang::English))
        .collect();
    assert_eq!(
        marks,
        [
            Some("Late"),
            None,
            None,
            Some("Delivery time [AWAITING DATA]")
        ]
    );

    // A new time moves the order.
    assert_eq!(w.add(&later, Some(NOW)), Ok(Added::TimeChanged));
    assert_eq!(w.ids()[1], id(&later));
}

#[test]
fn a_finished_or_cancelled_order_stays_off_after_a_restart() {
    let mut w = World::new(Some(5));
    let made = w.order("a", Some("x"));
    let dropped = w.order("b", Some("x"));
    let never_listed = w.order("c", Some("x"));
    w.add(&made, None).unwrap();
    w.add(&dropped, None).unwrap();
    assert_eq!(w.done(&made, Role::Viewer), Err(PrepareError::NotAllowed));
    w.done(&made, Role::Staff).unwrap();
    w.cancel(&dropped).unwrap();
    w.cancel(&never_listed).unwrap();
    let receipts = w.receipts();
    w.done(&made, Role::Staff).unwrap();
    w.cancel(&dropped).unwrap();
    assert_eq!(w.done(&dropped, Role::Staff), Err(PrepareError::Closed));
    assert_eq!(w.receipts(), receipts);

    w.list = PrepareList::new();
    for order in [&made, &dropped, &never_listed] {
        assert_eq!(w.add(order, None), Err(PrepareError::Closed));
    }
    assert!(w.ids().is_empty());
}

#[test]
fn an_unconfirmed_order_and_an_unsaved_tick_change_nothing() {
    let mut w = World::new(None);
    let missing = w.order("a", None);
    assert_eq!(w.add(&missing, None), Err(PrepareError::NotConfirmed));

    let order = w.order("b", Some("x"));
    assert_eq!(w.done(&order, Role::Staff), Err(PrepareError::NotListed));
    w.add(&order, None).unwrap();
    w.ledger.store_mut().fail_writes = true;
    assert_eq!(w.done(&order, Role::Staff), Err(PrepareError::Receipt));
    assert_eq!(w.ids(), std::slice::from_ref(&order.order_id));
    w.ledger.store_mut().fail_writes = false;
    w.ledger.resume().unwrap();
    w.done(&order, Role::Staff).unwrap();
    assert!(w.ids().is_empty());
}

// ---- audit (Worker 7) ----

#[test]
fn a_repeated_order_and_a_limit_crossed_at_a_restart_give_one_line_each() {
    let mut w = World::new(Some(1));
    let a = w.order("a", Some("x"));
    let b = w.order("b", Some("x"));
    assert_eq!(warning(w.add(&a, None)), None);
    assert!(warning(w.add(&b, None)).is_some());
    // After a restart the list is loaded again and the owner is asked once more, not twice.
    w.list = PrepareList::new();
    let mut asked = 0;
    for order in [&a, &b, &a, &b] {
        if let Ok(Added::New { warning: Some(_) }) = w.add(order, None) {
            asked += 1;
        }
    }
    assert_eq!((asked, w.ids().len()), (1, 2));
}

#[test]
fn a_time_that_is_exactly_now_is_not_late_and_one_second_ago_is() {
    let mut w = World::new(None);
    let now = w.order("a", Some("x"));
    let before = w.order("b", Some("x"));
    w.add(&now, Some(NOW)).unwrap();
    w.add(&before, Some(NOW - 1)).unwrap();
    let lines = w.list.lines(Some(NOW)).unwrap();
    let late: Vec<_> = lines.iter().map(|l| l.late).collect();
    assert_eq!(late, [true, false]);
    assert_eq!(lines[0].mark(Lang::Indonesian), Some("Terlambat"));
}
