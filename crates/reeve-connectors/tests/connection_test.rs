//! T-CN-922: test a mock connection with one harmless fake item. No account, no send.

use reeve_connectors::{
    approve_version, build, request_approval, run_suite, test_connection, Connection, Held, Item,
    MockApp,
};
use reeve_receipts::body::{Body, OperationEvent};
use reeve_workflow::copy::Locale;
use serde_json::json;

const READ: &str = "mock_shop.list_open_orders";
const WRITE: &str = "mock_shop.add_order_note";
const DATE: &str = "2026-12-21";

fn pinned() -> reeve_connectors::open_standard::Pinned {
    let docs = json!({
        "service": "mock_shop",
        "host": "api.mock-shop.example",
        "endpoints": [
            { "id": "list_open_orders", "method": "GET", "path": "/v1/orders",
              "summary": "Lists open orders.", "permission": "orders:read" },
            { "id": "add_order_note", "method": "POST", "path": "/v1/orders/note",
              "summary": "Adds a note to one order.", "permission": "orders:write" }
        ]
    });
    let wanted = ["list_open_orders", "add_order_note"];
    let c = build(&docs, &wanted).unwrap();
    let req = request_approval(&c, &run_suite(&c, &docs, &wanted)).unwrap();
    approve_version(&c, &req).unwrap()
}

fn fake_item() -> Item {
    Item {
        id: "order-1".into(),
        text: "Fake order for a test: 2 notebooks".into(),
    }
}

#[test]
fn a_working_read_connects_and_records_a_hash_not_the_item() {
    let app = MockApp::works(fake_item());
    let result = test_connection(&pinned(), &app, READ, DATE);
    assert!(result.is_ready());
    match &result {
        Connection::Connected {
            app: name,
            date,
            may_do,
            digest,
        } => {
            assert_eq!((name.as_str(), date.as_str()), ("mock_shop", DATE));
            assert_eq!((may_do.looks, may_do.changes), (1, 1));
            assert_eq!(digest.len(), 64);
            assert!(!digest.contains("notebooks"));
        }
        other => panic!("expected connected, got {other:?}"),
    }
    // Exactly one harmless read, nothing else.
    assert_eq!(app.calls(), [READ]);
    let en = result.owner_message(Locale::En);
    assert!(en.contains("Connected to mock_shop on 2026-12-21") && en.contains("asks you first"));
    assert!(!en.contains("notebooks") && !en.contains("mock_shop."));
    assert!(result
        .owner_message(Locale::Id)
        .contains("Terhubung ke mock_shop"));
}

#[test]
fn a_failed_read_holds_the_connection_with_a_plain_message() {
    let app = MockApp::failing();
    let result = test_connection(&pinned(), &app, READ, DATE);
    assert!(!result.is_ready());
    assert!(matches!(
        result,
        Connection::Held {
            why: Held::Failed,
            ..
        }
    ));
    assert!(result.owner_message(Locale::En).contains("did not work"));
    assert!(result.owner_message(Locale::En).contains("on hold"));
    assert!(result.owner_message(Locale::Id).contains("tidak berhasil"));
}

#[test]
fn an_unreachable_app_holds_the_connection() {
    let app = MockApp::unavailable();
    let result = test_connection(&pinned(), &app, READ, DATE);
    assert!(!result.is_ready());
    assert!(matches!(
        result,
        Connection::Held {
            why: Held::Unavailable,
            ..
        }
    ));
    assert!(result
        .owner_message(Locale::En)
        .contains("could not be reached"));
    assert!(result
        .owner_message(Locale::Id)
        .contains("tidak bisa dihubungi"));
}

#[test]
fn a_write_action_or_an_unapproved_action_is_never_called() {
    for tool in [WRITE, "mock_shop.delete_all_orders", "other.list"] {
        let app = MockApp::works(fake_item());
        let result = test_connection(&pinned(), &app, tool, DATE);
        assert!(matches!(
            result,
            Connection::Held {
                why: Held::NotTestable,
                ..
            }
        ));
        assert!(app.calls().is_empty(), "{tool} must not be called");
        assert!(result
            .owner_message(Locale::En)
            .contains("Nothing was read or sent"));
    }
}

#[test]
fn a_bad_date_or_a_bad_item_fails_closed() {
    let app = MockApp::works(fake_item());
    let bad_date = test_connection(&pinned(), &app, READ, "yesterday");
    assert!(matches!(
        bad_date,
        Connection::Held {
            why: Held::NotTestable,
            ..
        }
    ));
    assert!(app.calls().is_empty());

    // Empty, too long, or secret-looking items are not recorded.
    let secret = format!("token {}{}", "sk_test_", "A1b2C3d4E5f6G7h8I9j0K1l2");
    for text in [String::new(), "   ".to_string(), "x".repeat(501), secret] {
        let app = MockApp::works(Item {
            id: "o".into(),
            text,
        });
        let result = test_connection(&pinned(), &app, READ, DATE);
        assert!(matches!(
            result,
            Connection::Held {
                why: Held::Failed,
                ..
            }
        ));
    }
}

#[test]
fn the_receipt_holds_the_result_but_never_the_item() {
    let app = MockApp::works(fake_item());
    let ok = test_connection(&pinned(), &app, READ, DATE);
    let Body::Operation(op) = ok.receipt(READ, "2026-12-21T09:00:00Z", "op-1", "h1") else {
        panic!("operation body expected");
    };
    assert_eq!(op.event, OperationEvent::MessageLogged);
    assert_eq!(op.rail, "mock_connector");
    assert!(op.amount.is_none() && op.channel.is_none() && op.tenant.is_none());
    let r = op.r#ref.unwrap();
    assert!(r.starts_with("connection_ok:mock_shop.list_open_orders:"));
    assert!(!r.contains("notebooks"));

    let held = test_connection(&pinned(), &MockApp::failing(), READ, DATE);
    let Body::Operation(op) = held.receipt(READ, "2026-12-21T09:00:00Z", "op-2", "h2") else {
        panic!("operation body expected");
    };
    assert_eq!(op.event, OperationEvent::ExceptionRaised);
    assert_eq!(
        op.r#ref.as_deref(),
        Some("connection_held:failed:mock_shop.list_open_orders")
    );
}
