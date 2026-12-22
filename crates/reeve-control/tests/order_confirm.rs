//! T-DP-952: confirm an order and reserve stock.
//! Includes the Auditor checks: cancel after reserve, and order more than stock.

mod common;

use reeve_control::autonomy::{record_run, RunOutcome};
use reeve_control::cost_card::rupiah;
use reeve_control::dispatch::MockConnector;
use reeve_control::limits::{ActionClass, Level};
use reeve_control::memory_facts::ReceiptBook;
use reeve_control::order_confirm::{
    ConfirmBook, ConfirmError, Confirmed, Desks, MessageFate, Run, ShortAnswer, ShortOutcome,
};
use reeve_control::order_record::{
    CaptureOutcome, OrderBook, OrderInput, OrderLineInput, OrderRecord, OrderSource,
};
use reeve_control::outbox::{ItemStatus, Outbox};
use reeve_control::outbox_gate::{Answer, Answered, AskDesk, Submitted};
use reeve_control::role::Role;
use reeve_control::stock_rules::{Cancellation, OrderState, StockBook};
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::ledger_bridge::{append_audit, append_decision, AuditResult, DecisionRecord};
use reeve_verify::{Lang, OwnerDecision};

const NOW: u64 = 1_800_000_000;
const OWNER: &str = "owner-bakery-synth";
const VERSION: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const SUITE: &str = "suite-1";

struct World {
    stock: StockBook,
    outbox: Outbox,
    ask: AskDesk,
    ledger: Ledger<MemoryStore>,
    scanner: PiiScanner,
    orders: OrderBook,
    book: ConfirmBook,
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
            ledger: Ledger::open(MemoryStore::default()).unwrap(),
            scanner: scanner(),
            orders: OrderBook::new(OWNER).unwrap(),
            book: ConfirmBook::new(),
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
            now: Some(NOW),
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
            .capture_order(OWNER, input, Some(NOW), &mut self.ledger, &self.scanner)
            .unwrap()
        {
            CaptureOutcome::Captured { order, .. } => *order,
            other => panic!("expected a captured order, got {other:?}"),
        }
    }

    fn parts(&mut self) -> (&mut ConfirmBook, Desks<'_, MemoryStore>) {
        (
            &mut self.book,
            Desks {
                stock: &mut self.stock,
                outbox: &mut self.outbox,
                ask: &mut self.ask,
                ledger: &mut self.ledger,
                scanner: &self.scanner,
                now: Some(NOW),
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
                Some(NOW),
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
            Some(NOW + 601),
            SUITE,
            mock,
        )
        .unwrap();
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
fn t_dp_952_a_second_order_the_same_day_is_not_dropped_in_silence() {
    let mut w = World::new(&[("Sourdough", 5)]);
    let first = w.order("e1", "K01", &[("Sourdough", 1, 45_000)]);
    let second = w.order("e2", "K01", &[("Sourdough", 1, 45_000)]);
    w.confirm(&first).unwrap();
    let err = w.confirm(&second).unwrap_err();
    assert!(matches!(err, ConfirmError::SecondToday));
    assert!(err.owner_message(Lang::English).contains("tell them"));
    assert_eq!(w.ask.pending().len(), 1);
    assert_eq!(w.stock.state(&second.order_id), Some(OrderState::Reserved));
}
