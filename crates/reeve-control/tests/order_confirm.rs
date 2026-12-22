//! T-DP-952: confirm an order and reserve stock.
//! Includes the Auditor checks: cancel after reserve, and order more than stock.

mod common;

use reeve_control::autonomy::{record_run, RunOutcome};
use reeve_control::cost_card::rupiah;
use reeve_control::dispatch::{Behavior, MockConnector};
use reeve_control::limits::{ActionClass, Level};
use reeve_control::memory_facts::ReceiptBook;
use reeve_control::order_confirm::{
    Cancelled, ConfirmBook, ConfirmError, Confirmed, Desks, MessageFate, Run, ShortAnswer,
    ShortOutcome,
};
use reeve_control::order_record::{
    CaptureOutcome, OrderBook, OrderInput, OrderLineInput, OrderRecord, OrderSource,
};
use reeve_control::outbox::{
    IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox, OutboxError, StageRequest,
};
use reeve_control::outbox_gate::{check_approve_card, Answer, Answered, AskDesk, Submitted};
use reeve_control::place_sync::{MockPlace, PlaceSync, SyncRefusal};
use reeve_control::role::Role;
use reeve_control::stock_rules::{Cancellation, OrderState, StockBook, StockRefusal};
use reeve_control::unknown_answer::{
    Answered as Resent, Raised, Reply, UnknownAnswer, UnknownDesk,
};
use reeve_receipts::{verify, Entry, Ledger, MemoryStore, PiiScanner, Store, StoreError};
use reeve_verify::ledger_bridge::{append_audit, append_decision, AuditResult, DecisionRecord};
use reeve_verify::{Lang, OwnerDecision};

const NOW: u64 = 1_800_000_000;
const OWNER: &str = "owner-bakery-synth";
const VERSION: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const SUITE: &str = "suite-1";

/// A memory store that refuses one write: the one after `fail_after` more have been stored.
#[derive(Debug, Default)]
struct FlakyStore {
    inner: MemoryStore,
    fail_after: Option<u32>,
}

impl Store for FlakyStore {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        self.inner.entries()
    }

    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        if self.fail_after == Some(0) {
            self.fail_after = None;
            return Err(StoreError::Io("write refused (test)".into()));
        }
        self.fail_after = self.fail_after.map(|left| left - 1);
        self.inner.write(entry)
    }
}

struct World {
    stock: StockBook,
    outbox: Outbox,
    ask: AskDesk,
    ledger: Ledger<FlakyStore>,
    scanner: PiiScanner,
    orders: OrderBook,
    book: ConfirmBook,
    now: u64,
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Sari Contoh"])
}

impl World {
    fn new(counts: &[(&str, u32)]) -> Self {
        let mut w = World {
            stock: StockBook::new(),
            outbox: Outbox::default(),
            ask: AskDesk::new(),
            ledger: Ledger::open(FlakyStore::default()).unwrap(),
            scanner: scanner(),
            orders: OrderBook::new(OWNER).unwrap(),
            book: ConfirmBook::new(),
            now: NOW,
        };
        append_audit(
            &mut w.ledger,
            &w.scanner,
            &AuditResult {
                at: "2027-01-01T09:00:00.000Z",
                run_id: "audit-order",
                version_hash: VERSION,
                passed: true,
                score: 100,
                counts: Some((1, 1)),
                suite_version: Some(SUITE),
            },
        )
        .unwrap();
        for (item, count) in counts {
            w.count(item, *count);
        }
        w
    }

    fn count(&mut self, item: &str, count: u32) {
        let mut receipts = ReceiptBook {
            ledger: &mut self.ledger,
            scanner: &self.scanner,
            now: Some(self.now),
        };
        self.stock
            .set_count(&mut receipts, Role::Owner, item, count)
            .unwrap();
    }

    fn order(&mut self, event: &str, customer: &str, lines: &[(&str, i64, i64)]) -> OrderRecord {
        let input = OrderInput {
            source: OrderSource::Marketplace,
            source_name: "mock-shop".into(),
            source_event_id: event.into(),
            customer_alias: customer.into(),
            items: lines
                .iter()
                .map(|(item, quantity, price)| OrderLineInput {
                    item_name: (*item).into(),
                    quantity: *quantity,
                    unit_price_rupiah: *price,
                })
                .collect(),
            delivery_address: Some("Jl. Contoh 1".into()),
            note: None,
        };
        match self
            .orders
            .capture_order(
                OWNER,
                input,
                Some(self.now),
                &mut self.ledger,
                &self.scanner,
            )
            .unwrap()
        {
            CaptureOutcome::Captured { order, .. } => *order,
            other => panic!("expected a captured order, got {other:?}"),
        }
    }

    fn parts(&mut self) -> (&mut ConfirmBook, Desks<'_, FlakyStore>) {
        (
            &mut self.book,
            Desks {
                stock: &mut self.stock,
                outbox: &mut self.outbox,
                ask: &mut self.ask,
                ledger: &mut self.ledger,
                scanner: &self.scanner,
                now: Some(self.now),
            },
        )
    }

    fn confirm(&mut self, order: &OrderRecord) -> Result<Confirmed, ConfirmError> {
        let (book, mut desks) = self.parts();
        book.confirm(&mut desks, order, &run())
    }

    /// The owner taps "send it" on the only waiting card, then dispatch runs.
    fn send_waiting(&mut self) -> MockConnector {
        let key = self.ask.pending()[0].key.clone();
        let answered = self
            .ask
            .answer(
                &mut self.outbox,
                &mut self.ledger,
                &self.scanner,
                Some(self.now),
                &key,
                Answer::SendIt,
            )
            .unwrap();
        assert!(matches!(answered, Answered::Staged(_)));
        let mut mock = MockConnector::new();
        self.dispatch(&mut mock);
        mock
    }

    fn dispatch(&mut self, mock: &mut MockConnector) {
        common::sweep_in_covering_scope(
            &mut self.outbox,
            &mut self.ledger,
            &self.scanner,
            Some(self.now + 601),
            SUITE,
            mock,
        )
        .unwrap();
    }

    /// Everything held in memory is gone; the ledger stays. The owner counts stock again.
    fn restart(&mut self, counts: &[(&str, u32)]) {
        self.stock = StockBook::new();
        self.outbox = Outbox::default();
        self.ask = AskDesk::new();
        self.orders = OrderBook::new(OWNER).unwrap();
        self.book = ConfirmBook::new();
        for (item, count) in counts {
            self.count(item, *count);
        }
    }

    fn receipts_ok(&self) {
        assert!(verify(&self.ledger.store().entries().unwrap()).is_ok());
    }
}

fn run() -> Run<'static> {
    Run {
        run_id: "run-order-1",
        version_hash: VERSION,
        level: Level::Do,
        lang: Lang::English,
    }
}

#[test]
fn t_dp_952_reserves_once_and_sends_one_confirmation_through_dispatch() {
    let mut w = World::new(&[("Sourdough", 5)]);
    let order = w.order("e1", "K01", &[("Sourdough", 2, 45_000)]);

    // No clean runs yet, so the owner is asked even though the level says "do".
    assert!(matches!(
        w.confirm(&order).unwrap(),
        Confirmed::Queued(Submitted::Asked(_))
    ));
    assert_eq!(w.stock.available("Sourdough"), Some(3));
    assert_eq!(w.confirm(&order).unwrap(), Confirmed::Already);
    assert_eq!(w.stock.available("Sourdough"), Some(3));
    assert_eq!(w.ask.pending().len(), 1);
    assert!(w.outbox.items().is_empty());

    let mut mock = w.send_waiting();
    w.dispatch(&mut mock);
    assert_eq!(mock.calls().len(), 1);
    assert_eq!(mock.calls()[0].tenant_alias, "K01");
    let text = &mock.calls()[0].text;
    assert!(text.contains("ORD-0001") && text.contains("2 x Sourdough"));
    assert!(!text.contains("45"), "a confirmation states no price");
    w.receipts_ok();
}

#[test]
fn t_dp_952_runs_on_its_own_only_after_20_clean_runs() {
    let mut w = World::new(&[("Sourdough", 5)]);
    append_decision(
        &mut w.ledger,
        &w.scanner,
        &DecisionRecord {
            at: "2027-01-01T09:01:00.000Z",
            rulebook_id: "order_confirmation",
            version_hash: VERSION,
            credential_id: "cred-fake-1",
            decision: OwnerDecision::Approved,
        },
    )
    .unwrap();
    for n in 0..20 {
        record_run(
            &mut w.ledger,
            &w.scanner,
            Some(NOW + n),
            SUITE,
            "order_confirmation",
            VERSION,
            &format!("clean-{n}"),
            ActionClass::OutboundMessage,
            RunOutcome::Clean,
        )
        .unwrap();
    }
    let order = w.order("e1", "K01", &[("Sourdough", 1, 45_000)]);
    assert!(matches!(
        w.confirm(&order).unwrap(),
        Confirmed::Queued(Submitted::Countdown(_))
    ));
    assert!(w.ask.pending().is_empty());
    assert_eq!(w.outbox.items()[0].status, ItemStatus::Staged);
}

#[test]
fn t_dp_952_cancel_after_reserve_returns_stock_once_and_stops_the_message() {
    let mut w = World::new(&[("Sourdough", 5)]);
    let order = w.order("e1", "K01", &[("Sourdough", 2, 45_000)]);
    w.confirm(&order).unwrap();

    let (book, mut desks) = w.parts();
    let cancelled = book.cancel(&mut desks, &order.order_id).unwrap();
    assert_eq!(cancelled.stock, Cancellation::Returned);
    assert_eq!(cancelled.message, MessageFate::Stopped);
    assert_eq!(w.stock.available("Sourdough"), Some(5));
    assert!(w.ask.pending().is_empty());
    assert!(w.outbox.items().is_empty());

    let (book, mut desks) = w.parts();
    let again = book.cancel(&mut desks, &order.order_id).unwrap();
    assert_eq!(again.stock, Cancellation::AlreadyCancelled);
    assert_eq!(w.stock.available("Sourdough"), Some(5));
    w.receipts_ok();
}

#[test]
fn t_dp_952_cancel_stops_a_staged_message_and_reports_a_sent_one() {
    let mut w = World::new(&[("Sourdough", 5)]);
    let first = w.order("e1", "K01", &[("Sourdough", 1, 45_000)]);
    w.confirm(&first).unwrap();
    let key = w.ask.pending()[0].key.clone();
    w.ask
        .answer(
            &mut w.outbox,
            &mut w.ledger,
            &w.scanner,
            Some(NOW),
            &key,
            Answer::SendIt,
        )
        .unwrap();
    let (book, mut desks) = w.parts();
    let cancelled = book.cancel(&mut desks, &first.order_id).unwrap();
    assert_eq!(cancelled.message, MessageFate::Stopped);
    assert_eq!(w.outbox.get(&key).unwrap().status, ItemStatus::Undone);

    let second = w.order("e2", "K02", &[("Sourdough", 1, 45_000)]);
    w.confirm(&second).unwrap();
    assert_eq!(w.send_waiting().calls().len(), 1);
    let (book, mut desks) = w.parts();
    let cancelled = book.cancel(&mut desks, &second.order_id).unwrap();
    assert_eq!(cancelled.message, MessageFate::MayBeOut);
    assert!(cancelled.message.owner_message(Lang::English).is_some());
    assert_eq!(w.stock.available("Sourdough"), Some(5));
}

#[test]
fn t_dp_952_order_more_than_stock_is_held_with_three_choices_and_nothing_sent() {
    let mut w = World::new(&[("Sourdough", 3)]);
    let order = w.order("e1", "K01", &[("Sourdough", 5, 45_000)]);

    let Confirmed::Held(short) = w.confirm(&order).unwrap() else {
        panic!("expected a held order");
    };
    assert_eq!(
        short.question(Lang::English),
        "Not enough stock for order ORD-0001. Wait, split or refund?"
    );
    let choices = short.choices(Lang::English);
    assert_eq!(choices.len(), 3);
    assert_eq!(choices.iter().filter(|c| c.recommended).count(), 1);
    assert_eq!(w.stock.state(&order.order_id), Some(OrderState::Held));
    assert_eq!(w.stock.available("Sourdough"), Some(3));
    assert!(w.ask.pending().is_empty() && w.outbox.items().is_empty());

    let (book, mut desks) = w.parts();
    assert_eq!(
        book.answer_short(&mut desks, &order, ShortAnswer::Wait, &run())
            .unwrap(),
        ShortOutcome::Waiting
    );

    // Stock arrives, and the same order confirms in full.
    w.count("Sourdough", 8);
    assert!(matches!(w.confirm(&order).unwrap(), Confirmed::Queued(_)));
    assert_eq!(w.stock.available("Sourdough"), Some(3));
}

#[test]
fn t_dp_952_refund_only_asks_again_with_the_amount() {
    let mut w = World::new(&[("Sourdough", 1)]);
    let order = w.order("e1", "K01", &[("Sourdough", 5, 45_000)]);
    w.confirm(&order).unwrap();

    let (book, mut desks) = w.parts();
    let ShortOutcome::RefundAsked(ask) = book
        .answer_short(&mut desks, &order, ShortAnswer::Refund, &run())
        .unwrap()
    else {
        panic!("expected a refund question");
    };
    assert_eq!(ask.class, ActionClass::AlwaysAsk);
    assert_eq!(ask.total_rupiah, 225_000);
    assert!(ask
        .question(Lang::English)
        .contains(&rupiah(225_000, Lang::English)));
    let choices = ask.choices(Lang::Indonesian);
    assert!(choices[0].recommended && !choices[1].recommended);
    assert!(w.outbox.items().is_empty() && w.ask.pending().is_empty());
    assert_eq!(w.stock.state(&order.order_id), Some(OrderState::Held));
    w.receipts_ok();
}

#[test]
fn t_dp_952_split_sends_what_is_in_stock_and_holds_the_rest() {
    let mut w = World::new(&[("Sourdough", 3), ("Croissant", 0)]);
    let order = w.order(
        "e1",
        "K01",
        &[("Sourdough", 5, 45_000), ("Croissant", 2, 20_000)],
    );
    w.confirm(&order).unwrap();

    let (book, mut desks) = w.parts();
    let outcome = book
        .answer_short(&mut desks, &order, ShortAnswer::Split, &run())
        .unwrap();
    assert!(matches!(outcome, ShortOutcome::Split(Submitted::Asked(_))));
    assert_eq!(w.stock.available("Sourdough"), Some(0));
    assert_eq!(w.stock.state("ORD-0001-B"), Some(OrderState::Held));

    let mock = w.send_waiting();
    let text = &mock.calls()[0].text;
    assert!(text.contains("3 x Sourdough") && text.contains("not in stock yet"));
    assert!(!text.contains("Croissant"));

    let (book, mut desks) = w.parts();
    let ShortOutcome::RefundAsked(ask) = book
        .answer_short(&mut desks, &order, ShortAnswer::Refund, &run())
        .unwrap()
    else {
        panic!("expected a refund question");
    };
    // Two loaves and two croissants were not delivered.
    assert_eq!(ask.total_rupiah, 130_000);
    let (book, mut desks) = w.parts();
    assert!(matches!(
        book.answer_short(&mut desks, &order, ShortAnswer::Split, &run()),
        Err(ConfirmError::AlreadySplit)
    ));

    let (book, mut desks) = w.parts();
    let cancelled = book.cancel(&mut desks, &order.order_id).unwrap();
    assert_eq!(cancelled.message, MessageFate::MayBeOut);
    assert_eq!(w.stock.available("Sourdough"), Some(3));
    w.receipts_ok();
}

#[test]
fn t_dp_952_split_finishes_when_the_owner_answers_again_after_any_receipt_fails() {
    let mut stuck = Vec::new();
    // Fail each receipt a split writes, one at a time, until it needs no more.
    for step in 0.. {
        let mut w = World::new(&[("Sourdough", 3), ("Croissant", 0)]);
        let order = w.order(
            "e1",
            "K01",
            &[("Sourdough", 5, 45_000), ("Croissant", 2, 20_000)],
        );
        w.confirm(&order).unwrap();

        w.ledger.store_mut().fail_after = Some(step);
        let (book, mut desks) = w.parts();
        if book
            .answer_short(&mut desks, &order, ShortAnswer::Split, &run())
            .is_ok()
        {
            assert!(step >= 2, "a split writes at least two receipts");
            break;
        }
        assert!(w.ask.pending().is_empty() && w.outbox.items().is_empty());
        w.ledger.resume().unwrap();

        let (book, mut desks) = w.parts();
        let again = book.answer_short(&mut desks, &order, ShortAnswer::Split, &run());
        if !matches!(again, Ok(ShortOutcome::Split(Submitted::Asked(_)))) {
            stuck.push(format!("receipt {step}: {again:?}"));
            continue;
        }
        assert_eq!(w.stock.available("Sourdough"), Some(0));
        assert_eq!(w.stock.state("ORD-0001-A"), Some(OrderState::Reserved));
        assert_eq!(w.stock.state("ORD-0001-B"), Some(OrderState::Held));
        assert_eq!(w.ask.pending().len(), 1);
        let (book, mut desks) = w.parts();
        assert!(matches!(
            book.answer_short(&mut desks, &order, ShortAnswer::Split, &run()),
            Err(ConfirmError::AlreadySplit)
        ));

        let mock = w.send_waiting();
        assert_eq!(mock.calls().len(), 1);
        assert!(mock.calls()[0].text.contains("3 x Sourdough"));
        let (book, mut desks) = w.parts();
        book.cancel(&mut desks, &order.order_id).unwrap();
        assert_eq!(w.stock.available("Sourdough"), Some(3));
        w.receipts_ok();
    }
    assert!(stuck.is_empty(), "the order stays stuck: {stuck:#?}");
}

const ONE: &[(&str, i64, i64)] = &[("Sourdough", 1, 45_000)];

#[test]
fn t_dp_952_two_orders_from_one_customer_on_one_day_get_one_confirmation_each() {
    let mut w = World::new(&[("Sourdough", 5)]);
    let first = w.order("e1", "K01", ONE);
    let second = w.order("e2", "K01", ONE);
    for order in [&first, &second] {
        assert!(matches!(
            w.confirm(order).unwrap(),
            Confirmed::Queued(Submitted::Asked(_))
        ));
    }
    assert_eq!(w.ask.pending().len(), 2);

    let one = w.send_waiting();
    let two = w.send_waiting();
    assert_eq!((one.calls().len(), two.calls().len()), (1, 1));
    assert!(one.calls()[0].text.contains("ORD-0001"));
    assert!(two.calls()[0].text.contains("ORD-0002"));

    for order in [&first, &second] {
        assert_eq!(w.confirm(order).unwrap(), Confirmed::Already);
    }
    assert!(w.ask.pending().is_empty());
    assert_eq!(w.outbox.items().len(), 2);
    let mut again = MockConnector::new();
    w.dispatch(&mut again);
    assert!(again.calls().is_empty());
    assert_eq!(w.stock.available("Sourdough"), Some(3));
    w.receipts_ok();
}

#[test]
fn t_dp_952_the_same_order_gets_none_after_a_restart_on_the_next_day() {
    let mut w = World::new(&[("Sourdough", 5)]);
    let order = w.order("e1", "K01", ONE);
    w.confirm(&order).unwrap();
    assert_eq!(w.send_waiting().calls().len(), 1);

    w.restart(&[("Sourdough", 5)]);
    w.now = NOW + 86_400;
    // Order numbers start over: another order now has the number the first one had.
    let other = w.order("e9", "K01", ONE);
    let again = w.order("e1", "K01", ONE);
    assert_eq!(other.order_id, order.order_id);
    assert_ne!(again.order_id, order.order_id);

    assert_eq!(w.confirm(&again).unwrap(), Confirmed::Already);
    assert!(w.ask.pending().is_empty() && w.outbox.items().is_empty());
    assert!(matches!(
        w.confirm(&other).unwrap(),
        Confirmed::Queued(Submitted::Asked(_))
    ));
    // Cancelling the repeated order says the customer may already have heard.
    let (book, mut desks) = w.parts();
    let cancelled = book.cancel(&mut desks, &again.order_id).unwrap();
    assert_eq!(cancelled.message, MessageFate::MayBeOut);
    assert_eq!(w.ask.pending().len(), 1);
    w.receipts_ok();
}

#[test]
fn t_dp_952_a_split_order_is_not_confirmed_again_after_a_restart() {
    let mut w = World::new(&[("Sourdough", 3)]);
    let order = w.order("e1", "K01", &[("Sourdough", 5, 45_000)]);
    w.confirm(&order).unwrap();
    let (book, mut desks) = w.parts();
    book.answer_short(&mut desks, &order, ShortAnswer::Split, &run())
        .unwrap();
    assert_eq!(w.send_waiting().calls().len(), 1);

    w.restart(&[("Sourdough", 8)]);
    let again = w.order("e1", "K01", &[("Sourdough", 5, 45_000)]);
    assert_eq!(w.confirm(&again).unwrap(), Confirmed::Already);
    assert!(w.ask.pending().is_empty() && w.outbox.items().is_empty());
}

#[test]
fn t_dp_952_cancelling_one_order_leaves_the_other_confirmation_alone() {
    let mut w = World::new(&[("Sourdough", 9)]);
    // Still on the owner's card.
    let a = w.order("e1", "K01", ONE);
    let b = w.order("e2", "K01", ONE);
    w.confirm(&a).unwrap();
    w.confirm(&b).unwrap();
    let (book, mut desks) = w.parts();
    let cancelled = book.cancel(&mut desks, &a.order_id).unwrap();
    assert_eq!(cancelled.message, MessageFate::Stopped);
    assert_eq!(w.ask.pending().len(), 1);
    let sent = w.send_waiting();
    assert!(sent.calls()[0].text.contains(&b.order_id));

    // In the undo window.
    let c = w.order("e3", "K02", ONE);
    let d = w.order("e4", "K02", ONE);
    w.confirm(&c).unwrap();
    w.confirm(&d).unwrap();
    while let Some(key) = w.ask.pending().first().map(|p| p.key.clone()) {
        w.ask
            .answer(
                &mut w.outbox,
                &mut w.ledger,
                &w.scanner,
                Some(NOW),
                &key,
                Answer::SendIt,
            )
            .unwrap();
    }
    let (book, mut desks) = w.parts();
    let cancelled = book.cancel(&mut desks, &c.order_id).unwrap();
    assert_eq!(cancelled.message, MessageFate::Stopped);
    let mut mock = MockConnector::new();
    w.dispatch(&mut mock);
    assert_eq!(mock.calls().len(), 1);
    assert!(mock.calls()[0].text.contains(&d.order_id));
    w.receipts_ok();
}

#[test]
fn t_dp_952_send_again_works_for_a_confirmation_with_a_reference() {
    let mut w = World::new(&[("Sourdough", 5)]);
    let order = w.order("e1", "K01", ONE);
    w.confirm(&order).unwrap();
    let key = w.ask.pending()[0].key.clone();
    w.ask
        .answer(
            &mut w.outbox,
            &mut w.ledger,
            &w.scanner,
            Some(NOW),
            &key,
            Answer::SendIt,
        )
        .unwrap();
    let mut unsure = MockConnector::new().then(Behavior::Unknown);
    w.dispatch(&mut unsure);

    let mut desk = UnknownDesk::new();
    assert_eq!(
        desk.raise(&w.outbox, &w.ledger, &key).unwrap(),
        Raised::Opened
    );
    w.now = NOW + 4_000;
    let done = desk
        .answer(
            &mut w.outbox,
            &mut w.ledger,
            &w.scanner,
            Some(w.now),
            Reply {
                key: &key,
                role: Role::Owner,
                answer: UnknownAnswer::SendItAgain,
            },
        )
        .unwrap();
    let Resent::SendAgain { new_key, .. } = done else {
        panic!("expected a new send");
    };
    let mut mock = MockConnector::new();
    w.dispatch(&mut mock);
    assert_eq!(mock.calls_for(new_key.as_str()), 1);
    assert_eq!(mock.calls()[0].text, unsure.calls()[0].text);
    assert_eq!(w.confirm(&order).unwrap(), Confirmed::Already);
    w.receipts_ok();
}

fn key_parts() -> KeyParts {
    KeyParts {
        workflow_id: "rent-reminders".into(),
        version_hash: "0000000000000000000000000000000000000000000000000000000000000001".into(),
        tenant_alias: "t-01".into(),
        action_class: ActionClass::OutboundMessage,
        due_slot: "2027-01".into(),
    }
}

#[test]
fn t_dp_952_a_key_without_a_reference_has_not_changed() {
    assert_eq!(
        IdempotencyKey::derive(&key_parts()).unwrap().as_str(),
        "idem_40078b46ed6be28846bd58348ae10f4c"
    );
}

#[test]
fn t_dp_952_a_badly_shaped_reference_and_a_wrong_key_are_refused() {
    let parts = key_parts();
    let long = "a".repeat(65);
    for bad in ["", "a b", "a@b.example", "ord\n1", long.as_str()] {
        assert!(
            matches!(
                IdempotencyKey::derive_for_order(&parts, bad),
                Err(OutboxError::BadField("order_ref"))
            ),
            "{bad:?}"
        );
    }
    // The day and the version do not change an order's key; the customer does.
    let key = IdempotencyKey::derive_for_order(&parts, "ord-1").unwrap();
    let mut later = key_parts();
    later.due_slot = "2027-02".into();
    later.version_hash = VERSION.into();
    assert_eq!(
        IdempotencyKey::derive_for_order(&later, "ord-1").unwrap(),
        key
    );
    later.tenant_alias = "t-02".into();
    assert_ne!(
        IdempotencyKey::derive_for_order(&later, "ord-1").unwrap(),
        key
    );

    // The key without the reference is not this order's key.
    let mut w = World::new(&[]);
    let wrong = IdempotencyKey::derive(&parts).unwrap();
    let request = StageRequest {
        run_id: "run-order-1",
        parts,
        text: "synthetic",
        supplied_key: Some(wrong.as_str()),
        origin: Origin::Auto(Level::Do),
    };
    assert!(matches!(
        w.outbox
            .stage_for_order(&mut w.ledger, &w.scanner, Some(NOW), &request, "ord-1"),
        Err(OutboxError::KeyNotDeclared)
    ));
    assert!(w.outbox.items().is_empty());
}

/// The owner taps "Don't send" on the only waiting card.
fn decline_waiting(w: &mut World) {
    let key = w.ask.pending()[0].key.clone();
    let answered = w.ask.answer(
        &mut w.outbox,
        &mut w.ledger,
        &w.scanner,
        Some(w.now),
        &key,
        Answer::DontSend,
    );
    assert!(matches!(answered, Ok(Answered::NotSent)));
}

#[test]
fn t_dp_952_a_declined_confirmation_stays_declined_after_a_restart() {
    let counts = [("roti", 10)];
    let mut w = World::new(&counts);
    let order = w.order("event-1", "cust-01", &[("roti", 2, 15_000)]);
    w.confirm(&order).unwrap();
    decline_waiting(&mut w);
    assert!(matches!(w.confirm(&order), Ok(Confirmed::Already)));

    w.restart(&counts);
    let order = w.order("event-1", "cust-01", &[("roti", 2, 15_000)]);
    let again = w.confirm(&order);
    assert!(
        matches!(again, Err(ConfirmError::Outbox(OutboxError::Declined))),
        "{again:?}"
    );
    assert!(w.ask.pending().is_empty());
    assert!(w.outbox.items().is_empty());
    w.receipts_ok();
}

#[test]
fn t_dp_952_a_declined_part_holds_back_the_whole_confirmation_after_a_restart() {
    let mut w = World::new(&[("roti", 3)]);
    let order = w.order("event-1", "cust-01", &[("roti", 5, 15_000)]);
    assert!(matches!(w.confirm(&order), Ok(Confirmed::Held(_))));
    let (book, mut desks) = w.parts();
    book.answer_short(&mut desks, &order, ShortAnswer::Split, &run())
        .unwrap();
    decline_waiting(&mut w);

    let counts = [("roti", 10)];
    w.restart(&counts);
    let order = w.order("event-1", "cust-01", &[("roti", 5, 15_000)]);
    let again = w.confirm(&order);
    assert!(
        matches!(again, Err(ConfirmError::Outbox(OutboxError::Declined))),
        "{again:?}"
    );
    assert!(w.ask.pending().is_empty());
    assert!(w.outbox.items().is_empty());
}

#[test]
fn t_dp_952_a_split_whose_first_part_was_declined_stays_declined() {
    let counts = [("roti", 3)];
    let mut w = World::new(&counts);
    let order = w.order("event-1", "cust-01", &[("roti", 5, 15_000)]);
    assert!(matches!(w.confirm(&order), Ok(Confirmed::Held(_))));
    let (book, mut desks) = w.parts();
    book.answer_short(&mut desks, &order, ShortAnswer::Split, &run())
        .unwrap();
    decline_waiting(&mut w);

    // Answering "split" again does not bring the declined message back.
    let (book, mut desks) = w.parts();
    let again = book.answer_short(&mut desks, &order, ShortAnswer::Split, &run());
    assert!(
        matches!(again, Err(ConfirmError::AlreadySplit)),
        "{again:?}"
    );
    assert!(w.ask.pending().is_empty() && w.outbox.items().is_empty());

    // Nor after a restart, when the order is short again and the owner splits it again.
    w.restart(&counts);
    let order = w.order("event-1", "cust-01", &[("roti", 5, 15_000)]);
    assert!(matches!(w.confirm(&order), Ok(Confirmed::Held(_))));
    for _ in 0..2 {
        let (book, mut desks) = w.parts();
        let again = book.answer_short(&mut desks, &order, ShortAnswer::Split, &run());
        assert!(
            matches!(again, Err(ConfirmError::Outbox(OutboxError::Declined))),
            "{again:?}"
        );
        assert!(w.ask.pending().is_empty() && w.outbox.items().is_empty());
    }
    w.receipts_ok();
}

/// An approved version with 20 clean message runs, so it may send alone.
fn earn_trust(w: &mut World) {
    append_decision(
        &mut w.ledger,
        &w.scanner,
        &DecisionRecord {
            at: "2027-01-01T09:01:00.000Z",
            rulebook_id: "order_confirmation",
            version_hash: VERSION,
            credential_id: "cred-fake-1",
            decision: OwnerDecision::Approved,
        },
    )
    .unwrap();
    for n in 0..20 {
        record_run(
            &mut w.ledger,
            &w.scanner,
            Some(NOW + n),
            SUITE,
            "order_confirmation",
            VERSION,
            &format!("clean-{n}"),
            ActionClass::OutboundMessage,
            RunOutcome::Clean,
        )
        .unwrap();
    }
}

fn split_order(w: &mut World, order: &OrderRecord, lang: Lang) {
    assert!(matches!(w.confirm(order), Ok(Confirmed::Held(_))));
    let (book, mut desks) = w.parts();
    let run = Run { lang, ..run() };
    let split = book.answer_short(&mut desks, order, ShortAnswer::Split, &run);
    assert!(
        matches!(split, Ok(ShortOutcome::Split(Submitted::Asked(_)))),
        "{split:?}"
    );
}

#[test]
fn t_dp_952_an_unanswered_question_is_asked_again_after_a_restart() {
    let counts = [("roti", 10)];
    let mut w = World::new(&counts);
    let order = w.order("event-1", "cust-01", &[("roti", 2, 15_000)]);
    w.confirm(&order).unwrap();

    // The card is lost with the restart, and the version earns its trust meanwhile.
    w.restart(&counts);
    earn_trust(&mut w);
    let order = w.order("event-1", "cust-01", &[("roti", 2, 15_000)]);
    let again = w.confirm(&order);
    assert!(
        matches!(again, Ok(Confirmed::Queued(Submitted::Asked(_)))),
        "{again:?}"
    );
    assert!(w.outbox.items().is_empty());

    assert_eq!(w.send_waiting().calls().len(), 1);
    w.receipts_ok();
}

#[test]
fn t_dp_952_an_unanswered_part_keeps_the_whole_confirmation_asking_after_a_restart() {
    let mut w = World::new(&[("roti", 3)]);
    let order = w.order("event-1", "cust-01", &[("roti", 5, 15_000)]);
    split_order(&mut w, &order, Lang::English);

    let counts = [("roti", 10)];
    w.restart(&counts);
    earn_trust(&mut w);
    let order = w.order("event-1", "cust-01", &[("roti", 5, 15_000)]);
    let again = w.confirm(&order);
    assert!(
        matches!(again, Ok(Confirmed::Queued(Submitted::Asked(_)))),
        "{again:?}"
    );
    assert!(w.outbox.items().is_empty());
}

#[test]
fn t_dp_952_both_parts_of_a_split_ask_even_after_trust_is_earned() {
    let mut w = World::new(&[("roti", 3)]);
    earn_trust(&mut w);
    let order = w.order("event-1", "cust-01", &[("roti", 5, 15_000)]);
    split_order(&mut w, &order, Lang::English);
    w.send_waiting();

    w.count("roti", 10);
    let rest = w.confirm(&order);
    assert!(
        matches!(rest, Ok(Confirmed::Queued(Submitted::Asked(_)))),
        "{rest:?}"
    );
    let reason = &w.ask.pending()[0].card.template.reason;
    assert!(!reason.contains("first part"), "{reason}");
}

#[test]
fn t_dp_952_the_rest_card_says_the_customer_was_not_told_about_the_first_part() {
    let notes = [
        (
            Lang::English,
            "The customer was not told about the first part of this order",
        ),
        (
            Lang::Indonesian,
            "Pelanggan belum diberi tahu soal bagian pertama pesanan ini",
        ),
    ];
    for (lang, note) in notes {
        // The first part is declined before the rest is asked about, or after.
        for declined_first in [true, false] {
            let mut w = World::new(&[("roti", 3)]);
            let order = w.order("event-1", "cust-01", &[("roti", 5, 15_000)]);
            split_order(&mut w, &order, lang);
            let first = w.ask.pending()[0].key.clone();
            if declined_first {
                decline_waiting(&mut w);
            }
            w.count("roti", 10);
            let (book, mut desks) = w.parts();
            let run = Run { lang, ..run() };
            book.confirm(&mut desks, &order, &run).unwrap();
            if !declined_first {
                assert!(!w.ask.pending()[1].card.template.reason.contains(note));
                let answered = w.ask.answer(
                    &mut w.outbox,
                    &mut w.ledger,
                    &w.scanner,
                    Some(w.now),
                    &first,
                    Answer::DontSend,
                );
                assert!(matches!(answered, Ok(Answered::NotSent)));
            }
            assert_eq!(w.ask.pending().len(), 1);
            let card = &w.ask.pending()[0].card;
            assert!(card.template.reason.starts_with(note), "{card:?}");
            assert_eq!(card.template.reason.matches(note).count(), 1);
            assert!(check_approve_card(card).is_empty());
        }
    }
}

fn cancel(w: &mut World, order: &OrderRecord) -> Result<Cancelled, ConfirmError> {
    let (book, mut desks) = w.parts();
    book.cancel(&mut desks, &order.order_id)
}

const FIVE: &[(&str, i64, i64)] = &[("roti", 5, 15_000)];

#[test]
fn t_dp_952_a_cancelled_order_stays_cancelled_after_a_restart() {
    // Cancelled while held for stock, with its card open, in the undo window, or after a split.
    for stage in ["held", "asked", "staged", "split"] {
        let short = matches!(stage, "held" | "split");
        let mut w = World::new(&[("roti", if short { 3 } else { 10 })]);
        let order = w.order("event-1", "cust-01", FIVE);
        if stage == "split" {
            split_order(&mut w, &order, Lang::English);
        } else {
            w.confirm(&order).unwrap();
        }
        if stage == "staged" {
            let key = w.ask.pending()[0].key.clone();
            let (outbox, ledger) = (&mut w.outbox, &mut w.ledger);
            w.ask
                .answer(outbox, ledger, &w.scanner, Some(NOW), &key, Answer::SendIt)
                .unwrap();
        }
        cancel(&mut w, &order).unwrap();

        // The shop's event arrives again, with stock on the shelf and trust earned.
        w.restart(&[("roti", 10)]);
        earn_trust(&mut w);
        let order = w.order("event-1", "cust-01", FIVE);
        let again = w.confirm(&order);
        assert!(
            matches!(again, Err(ConfirmError::Stock(StockRefusal::OrderClosed))),
            "{stage}: {again:?}"
        );
        assert_eq!(w.stock.available("roti"), Some(10), "{stage}");
        assert!(w.ask.pending().is_empty() && w.outbox.items().is_empty());
        w.receipts_ok();
    }
}

#[test]
fn t_dp_952_the_rest_can_be_cancelled_after_the_first_part_shipped() {
    let mut w = World::new(&[("roti", 3)]);
    let order = w.order("event-1", "cust-01", FIVE);
    split_order(&mut w, &order, Lang::English);
    w.send_waiting();
    let mut receipts = ReceiptBook {
        ledger: &mut w.ledger,
        scanner: &w.scanner,
        now: Some(NOW),
    };
    w.stock
        .shipped(&mut receipts, "ship-1", "ORD-0001-A")
        .unwrap();
    w.count("roti", 10);
    w.confirm(&order).unwrap();
    assert_eq!(w.stock.available("roti"), Some(8));

    let cancelled = cancel(&mut w, &order).unwrap();
    assert_eq!(cancelled.stock, Cancellation::Returned);
    assert_eq!(cancelled.message, MessageFate::Stopped);
    assert!(w.ask.pending().is_empty());
    assert_eq!(w.stock.available("roti"), Some(10));
    assert_eq!(w.stock.state("ORD-0001-A"), Some(OrderState::Shipped));
}

#[test]
fn t_dp_952_cancel_also_stops_a_confirmation_queued_again() {
    let mut w = World::new(&[("roti", 10)]);
    let order = w.order("event-1", "cust-01", FIVE);
    w.confirm(&order).unwrap();
    let key = w.ask.pending()[0].key.clone();
    let (outbox, ledger) = (&mut w.outbox, &mut w.ledger);
    w.ask
        .answer(outbox, ledger, &w.scanner, Some(NOW), &key, Answer::SendIt)
        .unwrap();
    // Twice unsure, and the owner asks to send it again each time.
    let mut key = key;
    for _ in 0..2 {
        let mut unsure = MockConnector::new().then(Behavior::Unknown);
        w.dispatch(&mut unsure);
        assert_eq!(unsure.calls().len(), 1);
        let mut desk = UnknownDesk::new();
        desk.raise(&w.outbox, &w.ledger, &key).unwrap();
        w.now += 4_000;
        let reply = Reply {
            key: &key,
            role: Role::Owner,
            answer: UnknownAnswer::SendItAgain,
        };
        let (outbox, ledger) = (&mut w.outbox, &mut w.ledger);
        let done = desk
            .answer(outbox, ledger, &w.scanner, Some(w.now), reply)
            .unwrap();
        let Resent::SendAgain { new_key, .. } = done else {
            panic!("expected a new send");
        };
        key = new_key;
    }

    let cancelled = cancel(&mut w, &order).unwrap();
    // The first one may have arrived; the second must not leave.
    assert_eq!(cancelled.message, MessageFate::MayBeOut);
    let mut mock = MockConnector::new();
    w.dispatch(&mut mock);
    assert!(mock.calls().is_empty(), "{:?}", mock.calls());
}

#[test]
fn t_dp_952_cancel_finishes_when_repeated_after_any_receipt_fails() {
    for split in [false, true] {
        for step in 0.. {
            let mut w = World::new(&[("roti", if split { 3 } else { 10 })]);
            let order = w.order("event-1", "cust-01", FIVE);
            if split {
                split_order(&mut w, &order, Lang::English);
            } else {
                w.confirm(&order).unwrap();
            }
            w.ledger.store_mut().fail_after = Some(step);
            if cancel(&mut w, &order).is_ok() {
                assert!(step >= 2, "a cancel writes at least two receipts");
                break;
            }
            w.ledger.resume().unwrap();
            cancel(&mut w, &order).unwrap();
            assert!(w.ask.pending().is_empty(), "split {split}, receipt {step}");
            let all = if split { 3 } else { 10 };
            assert_eq!(w.stock.available("roti"), Some(all));
            w.receipts_ok();
        }
    }
}

#[test]
fn t_dp_952_an_open_refund_question_keeps_the_confirmation_asking() {
    for restarted in [false, true] {
        let mut w = World::new(&[("roti", 3)]);
        earn_trust(&mut w);
        let mut order = w.order("event-1", "cust-01", FIVE);
        w.confirm(&order).unwrap();
        for _ in 0..2 {
            let (book, mut desks) = w.parts();
            book.answer_short(&mut desks, &order, ShortAnswer::Refund, &run())
                .unwrap();
        }
        if restarted {
            w.restart(&[]);
            order = w.order("event-1", "cust-01", FIVE);
        }
        w.count("roti", 10);
        let again = w.confirm(&order);
        assert!(
            matches!(again, Ok(Confirmed::Queued(Submitted::Asked(_)))),
            "{again:?}"
        );
    }
}

// ---- audit (Worker 7): a split order on two sales places ----

#[test]
fn a_split_order_shows_the_same_free_stock_on_two_places_until_the_rest_comes() {
    let mut w = World::new(&[("Sourdough", 3)]);
    let (stall, web) = (MockPlace::new(), MockPlace::new());
    let mut sync = PlaceSync::new();
    macro_rules! receipts {
        () => {
            &mut ReceiptBook {
                ledger: &mut w.ledger,
                scanner: &w.scanner,
                now: Some(w.now),
            }
        };
    }
    for (name, place) in [("stall", &stall), ("web", &web)] {
        sync.add_place(name, Box::new(place.clone())).unwrap();
        sync.connect(receipts!(), Role::Owner, name).unwrap();
    }
    let both = |n: u32| {
        for place in [&stall, &web] {
            assert_eq!(place.shows("Sourdough"), Some((n, n == 0)));
        }
    };
    sync.push_item(receipts!(), &w.stock, "Sourdough").unwrap();
    both(3);

    let order = w.order("e1", "K01", &[("Sourdough", 5, 45_000)]);
    w.confirm(&order).unwrap();
    let (book, mut desks) = w.parts();
    book.answer_short(&mut desks, &order, ShortAnswer::Split, &run())
        .unwrap();
    // The three loaves are the customer's now, so neither place may sell them.
    sync.push_item(receipts!(), &w.stock, "Sourdough").unwrap();
    both(0);
    let sale = sync.sell(receipts!(), &mut w.stock, "web", "w-1", "Sourdough", 1);
    assert!(matches!(sale, Err(SyncRefusal::SoldOut(_))));

    // Six more arrive, twice in the messages. The two that were missing go first.
    for _ in 0..2 {
        w.stock
            .delivered(receipts!(), "truck-1", "Sourdough", 6)
            .unwrap();
    }
    w.confirm(&order).unwrap();
    assert_eq!(w.stock.state("ORD-0001-B"), Some(OrderState::Reserved));
    sync.push_item(receipts!(), &w.stock, "Sourdough").unwrap();
    both(4);

    // A cancel gives every loaf back once.
    for _ in 0..2 {
        let (book, mut desks) = w.parts();
        book.cancel(&mut desks, &order.order_id).unwrap();
    }
    sync.push_item(receipts!(), &w.stock, "Sourdough").unwrap();
    both(9);
}
