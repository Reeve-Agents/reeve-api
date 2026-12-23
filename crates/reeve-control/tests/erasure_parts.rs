//! T-DP-945: the real order, message, form and booking parts of an erasure.

use reeve_connectors::{CredentialRef, FakePermissionStore};
use reeve_control::booking_reminder::{Booking, BookingStatus, Consent};
use reeve_control::booking_slot::{BookingBook, Slot, TimeZone};
use reeve_control::booking_take::{Desks, Run, Taken};
use reeve_control::calendar_boundary::{consent_request, ApprovedHours, MockCalendar};
use reeve_control::connector_consent::grant_consent;
use reeve_control::erasure::Holder;
use reeve_control::erasure_holders::{Bookings, Forms, Messages, Orders};
use reeve_control::form_booking::{FormBooking, FormOutcome, FormSettings, KIND};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::inbound_gate::{sign, InboundEvent, InboundGate, RateLimit};
use reeve_control::limits::{ActionClass, Level};
use reeve_control::memory_facts::ReceiptBook;
use reeve_control::order_record::{OrderBook, OrderInput, OrderLineInput, OrderSource};
use reeve_control::outbox::{KeyParts, Origin, Outbox, StageRequest};
use reeve_control::outbox_gate::{Answer, AskDesk, Submit};
use reeve_control::role::Role;
use reeve_control::stock_rules::StockBook;
use reeve_receipts::{Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::validator::{Facts, AI_LABEL_EN};
use reeve_verify::{Gate, Lang};

const NOW: u64 = 1_800_000_000;
const OWNER: &str = "owner-bakery-synth";
const VERSION: &str = "1111111111111111111111111111111111111111111111111111111111111111";

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).unwrap()
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Sari Contoh"])
}

fn erase<H: Holder<MemoryStore>>(part: &mut H, ledger: &mut Ledger<MemoryStore>, alias: &str) {
    part.erase(alias, ledger, &scanner(), NOW).unwrap();
}

#[test]
fn an_order_is_open_until_shipped_or_cancelled_and_loses_address_and_note() {
    let (mut ledger, sc) = (ledger(), scanner());
    let mut orders = OrderBook::new(OWNER).unwrap();
    let input = OrderInput {
        source: OrderSource::Marketplace,
        source_name: "mock-shop".into(),
        source_event_id: "event-1".into(),
        customer_alias: "cust-01".into(),
        items: vec![OrderLineInput {
            item_name: "Bread".into(),
            quantity: 1,
            unit_price_rupiah: 15_000,
        }],
        delivery_address: Some("Jl. Contoh 12".into()),
        note: Some("Ring the blue bell".into()),
    };
    orders
        .capture_order(OWNER, input, Some(NOW), &mut ledger, &sc)
        .unwrap();
    let id = orders.list(OWNER).unwrap()[0].order_id.clone();
    let mut stock = StockBook::new();
    {
        let mut receipts = ReceiptBook {
            ledger: &mut ledger,
            scanner: &sc,
            now: Some(NOW),
        };
        stock
            .set_count(&mut receipts, Role::Owner, "bread", 5)
            .unwrap();
        stock.reserve(&mut receipts, &id, &[("bread", 1)]).unwrap();
    }
    let part = Orders {
        book: &mut orders,
        stock: &stock,
    };
    assert!(Holder::<MemoryStore>::open_business(&part, "cust-01", NOW));
    assert!(Holder::<MemoryStore>::holds(&part, "cust-01"));
    {
        let mut receipts = ReceiptBook {
            ledger: &mut ledger,
            scanner: &sc,
            now: Some(NOW),
        };
        stock.cancel(&mut receipts, &id).unwrap();
    }
    let mut part = Orders {
        book: &mut orders,
        stock: &stock,
    };
    assert!(!Holder::<MemoryStore>::open_business(&part, "cust-01", NOW));
    erase(&mut part, &mut ledger, "cust-01");
    assert!(!Holder::<MemoryStore>::holds(&part, "cust-01"));
    let kept = &orders.list(OWNER).unwrap()[0];
    assert_eq!(kept.total_rupiah, 15_000, "the sale stays");
    let left = format!("{orders:?}{:?}", ledger.store().entries().unwrap());
    assert!(
        !left.contains("Contoh 12") && !left.contains("blue bell"),
        "{left}"
    );
}

fn message(
    outbox: &mut Outbox,
    ask: &mut AskDesk,
    ledger: &mut Ledger<MemoryStore>,
    alias: &str,
    n: u32,
) {
    let sc = scanner();
    let text = format!("Order {n} for Kak Sari is ready. {AI_LABEL_EN}");
    let run = format!("run-{n}");
    Gate::new(&Facts {
        max_length: 400,
        ..Facts::default()
    })
    .check(ledger, &sc, "2027-01-15T15:00:00+07:00", &run, &text)
    .unwrap();
    ask.submit(
        outbox,
        ledger,
        &sc,
        Some(NOW),
        &Submit {
            run_id: &run,
            parts: KeyParts {
                workflow_id: "order-ready".into(),
                version_hash: VERSION.into(),
                tenant_alias: alias.into(),
                action_class: ActionClass::OutboundMessage,
                due_slot: format!("2027-01-{:02}", 10 + n),
            },
            text: &text,
            supplied_key: None,
            level: Level::Ask,
            unusual: false,
            lang: Lang::English,
            subject: "the message",
            recipient: alias,
        },
    )
    .unwrap();
}

#[test]
fn waiting_messages_are_cancelled_and_their_text_removed_for_that_customer_only() {
    let (mut ledger, sc) = (ledger(), scanner());
    let (mut outbox, mut ask) = (Outbox::default(), AskDesk::new());
    message(&mut outbox, &mut ask, &mut ledger, "cust-01", 1);
    let key = ask.pending()[0].key.clone();
    ask.answer(
        &mut outbox,
        &mut ledger,
        &sc,
        Some(NOW),
        &key,
        Answer::SendIt,
    )
    .unwrap();
    message(&mut outbox, &mut ask, &mut ledger, "cust-01", 2);
    message(&mut outbox, &mut ask, &mut ledger, "cust-02", 3);

    let mut part = Messages {
        outbox: &mut outbox,
        ask: &mut ask,
    };
    assert!(Holder::<MemoryStore>::holds(&part, "cust-01"));
    erase(&mut part, &mut ledger, "cust-01");
    erase(&mut part, &mut ledger, "cust-01");
    assert!(!Holder::<MemoryStore>::holds(&part, "cust-01"));
    assert!(outbox.due(NOW + 601).is_empty(), "nothing waits to be sent");
    assert_eq!(ask.pending().len(), 1, "the other customer's card stays");
    let left = format!("{outbox:?}{ask:?}");
    assert!(
        !left.contains("Order 1 for") && !left.contains("Order 2 for"),
        "{left}"
    );
    assert!(left.contains("Order 3 for"));
}

#[test]
fn a_booking_to_come_makes_it_wait_and_the_form_forgets_the_contact() {
    let (mut ledger, sc) = (ledger(), scanner());
    let book = BookingBook::default();
    let slot = Slot {
        owner: "room".into(),
        start_utc: NOW as i64 + 86_400,
        length_minutes: 60,
        timezone: TimeZone::Wib,
    };
    let date = slot.display().unwrap()[..10].to_string();
    let booking = Booking {
        alias: "cust-01".into(),
        date,
        status: BookingStatus::Booked,
        consent: Consent::Given,
        lang: Lang::English,
    };
    book.book(
        "b-1",
        booking,
        slot,
        &[],
        Some(NOW as i64),
        &mut ledger,
        &sc,
    );
    let part = Bookings(&book);
    assert!(Holder::<MemoryStore>::open_business(&part, "cust-01", NOW));
    assert!(!Holder::<MemoryStore>::open_business(&part, "cust-02", NOW));
    assert!(!Holder::<MemoryStore>::open_business(
        &part,
        "cust-01",
        NOW + 2 * 86_400
    ));

    // A form entry that books: the form remembers who asked for that time.
    let mut form = FormBooking::new(
        OWNER,
        FormSettings {
            resource: "room".into(),
            length_minutes: 60,
            lang: Lang::English,
        },
    )
    .unwrap();
    let mut gate = InboundGate::new();
    let key = b"mock-form-signing-key-32-bytes!!";
    gate.register("mock-form", key, &[KIND], RateLimit::new(5, 60))
        .unwrap();
    let mut event = InboundEvent {
        source: "mock-form".into(),
        event_id: "f-1".into(),
        kind: KIND.into(),
        sender: "form-visitor-1".into(),
        at: NOW,
        body: format!(
            r#"{{"display_name":"Sari Contoh","phone":"081299990000","start_utc":{},"zone":"WIB"}}"#,
            // Another day than the booking above, which the ledger keeps taken.
            NOW + 2 * 86_400
        ),
        signature: String::new(),
    };
    event.signature = sign(key, &event);
    let mut permissions = FakePermissionStore::default();
    grant_consent(
        &mut permissions,
        &mut ledger,
        &sc,
        Some(NOW),
        Role::Owner,
        Some(PasskeyRecord {
            credential_id: "cred-fake-owner-1",
        }),
        &consent_request(),
        CredentialRef::new("vault-ref:calendar-fake-1").unwrap(),
        &["booking-confirmation"],
    )
    .unwrap();
    let mut hours = ApprovedHours::new();
    hours.set(Role::Owner, 0, 24 * 60).unwrap();
    {
        let mut desks = Desks {
            bookings: &BookingBook::default(),
            calendar: &mut MockCalendar::new(),
            hours: &hours,
            permissions: &permissions,
            business_zone: TimeZone::Wib,
            outbox: &mut Outbox::default(),
            ask: &mut AskDesk::new(),
            ledger: &mut ledger,
            scanner: &sc,
            now: Some(NOW),
        };
        let run = Run {
            run_id: "run-form",
            version_hash: VERSION,
            level: Level::Ask,
        };
        let out = form.submit(&mut desks, &mut gate, &event, &[], &run);
        assert!(
            matches!(
                out,
                Ok(FormOutcome::Booked {
                    taken: Taken::NotTold(_),
                    ..
                })
            ),
            "{out:?}"
        );
    }
    assert!(format!("{form:?}").contains("6281299990000"));
    let alias = form.leads().customers().list(OWNER).unwrap()[0]
        .alias
        .clone();
    let mut part = Forms(&mut form);
    assert!(Holder::<MemoryStore>::holds(&part, &alias));
    erase(&mut part, &mut ledger, &alias);
    assert!(!Holder::<MemoryStore>::holds(&part, &alias));
    let left = format!("{form:?}{:?}", ledger.store().entries().unwrap());
    assert!(
        !left.contains("Sari") && !left.contains("99990000"),
        "{left}"
    );
}

/// A pause, or a sender that is down, keeps a message past its ten minutes. It never left, so the
/// owner's yes cancels it like any waiting one.
#[test]
fn a_message_held_past_its_time_is_cancelled_by_the_erasure_and_never_sent() {
    let (mut ledger, sc) = (ledger(), scanner());
    let (mut outbox, mut ask) = (Outbox::new(), AskDesk::new());
    let text = format!("Order 9 is ready. {AI_LABEL_EN}");
    Gate::new(&Facts {
        max_length: 400,
        ..Facts::default()
    })
    .check(
        &mut ledger,
        &sc,
        "2027-01-15T15:00:00+07:00",
        "run-9",
        &text,
    )
    .unwrap();
    let request = StageRequest {
        run_id: "run-9",
        parts: KeyParts {
            workflow_id: "order-ready".into(),
            version_hash: VERSION.into(),
            tenant_alias: "cust-01".into(),
            action_class: ActionClass::OutboundMessage,
            due_slot: "2027-01-15".into(),
        },
        text: &text,
        supplied_key: None,
        origin: Origin::Auto(Level::Do),
    };
    outbox
        .stage(&mut ledger, &sc, Some(NOW - 90_000), &request)
        .unwrap();
    let mut part = Messages {
        outbox: &mut outbox,
        ask: &mut ask,
    };
    erase(&mut part, &mut ledger, "cust-01");
    assert!(!Holder::<MemoryStore>::holds(&part, "cust-01"));
    assert!(outbox.due(NOW).is_empty());
    assert!(outbox.items()[0].text.is_empty());
}
