//! T-UX-922: bilingual mock connection setup view data and Auditor checks (BP-14.1, BP-10.4,
//! F-UX-09, F-CN-01).
//!
//! Reuses `reeve_connectors::consent`, `reeve_connectors::consent_store`,
//! `reeve_connectors::connection_test`, and `reeve_connectors::vault::SecretRef` mapped to opaque
//! `CredentialRef`. Verifies app choices, narrow consent, skipped consent fail-closed, fake test
//! failure, vault lock/missing fail-closed, and zero leaked secrets or real messages.

use reeve_connectors::connection_test::{Item, MockApp};
use reeve_connectors::consent::{ActionKind, ConsentAction, ConsentRequest};
use reeve_connectors::consent_store::{CredentialRef, FakePermissionStore};
use reeve_connectors::mock_build::{approve_version, build, request_approval, run_suite};
use reeve_connectors::open_standard::Pinned;
use reeve_connectors::vault::{InMemoryVault, SecretRef, SecretValue, SecretVault};
use reeve_control::accessible_view::check as check_accessible;
use reeve_control::connection_setup::{
    accessible_connection_screen, approve_consent_step, build_app_choices_view,
    build_consent_step_view, credential_ref_from_secret_ref, default_mock_catalog,
    pending_connection_view, request_missing_app, run_and_record_mock_connection_test,
    run_mock_connection_test, skipped_consent_view, verify_app_choices_view,
    verify_connection_test_view, verify_consent_step_view, BusinessFit, ConnectionSetupError,
    ConnectionTestInput, ConnectionTestView, MissingAppRequest, StatusTone, TestOutcome,
};
use reeve_control::connector_consent::{block_suspect, revoke_consent};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::role::Role;
use reeve_receipts::{verify as verify_ledger, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::Lang;
use serde_json::json;

const NOW: u64 = 1_800_000_000;
const DATE: &str = "2026-12-21";
const AT: &str = "2026-12-21T20:00:00+07:00";
const READ_TOOL: &str = "mock_shop.list_open_orders";
const WRITE_TOOL: &str = "mock_shop.add_order_note";
const CANARY: &str = "CANARY-SECRET-VALUE-99887766";
const LANGS: [Lang; 2] = [Lang::English, Lang::Indonesian];
const PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-practice-owner-1",
};

fn scanner() -> PiiScanner {
    PiiScanner::new(["Sari Contoh"])
}

fn pinned_mock_shop() -> Pinned {
    let docs = json!({
        "service": "mock_shop",
        "host": "api.mock-shop.example",
        "endpoints": [
            {
                "id": "list_open_orders",
                "method": "GET",
                "path": "/v1/orders",
                "summary": "Lists open orders.",
                "permission": "orders:read"
            },
            {
                "id": "add_order_note",
                "method": "POST",
                "path": "/v1/orders/note",
                "summary": "Adds a note to one order.",
                "permission": "orders:write"
            }
        ]
    });
    let wanted = ["list_open_orders", "add_order_note"];
    let c = build(&docs, &wanted).unwrap();
    let req = request_approval(&c, &run_suite(&c, &docs, &wanted)).unwrap();
    approve_version(&c, &req).unwrap()
}

fn valid_consent_request() -> ConsentRequest {
    ConsentRequest {
        connector_id: "mock_shop".to_string(),
        app_name_en: "Order list".to_string(),
        app_name_id: "Daftar pesanan".to_string(),
        actions: vec![
            ConsentAction {
                id: READ_TOOL.to_string(),
                kind: ActionKind::Read,
                permission: "orders:read".to_string(),
                plain_en: "Read open orders in your practice list".to_string(),
                plain_id: "Baca pesanan terbuka di daftar latihan Anda".to_string(),
                ask_first: false,
            },
            ConsentAction {
                id: WRITE_TOOL.to_string(),
                kind: ActionKind::Write,
                permission: "orders:write".to_string(),
                plain_en: "Add an order note after you approve".to_string(),
                plain_id: "Tambah catatan pesanan setelah Anda setuju".to_string(),
                ask_first: true,
            },
        ],
        cost_en: Some("Free in practice mode.".to_string()),
        cost_id: Some("Gratis dalam mode latihan.".to_string()),
    }
}

fn secret_ref() -> SecretRef {
    SecretRef::new("ws-01", "mock_shop", "cred-1").unwrap()
}

#[test]
fn app_choices_and_missing_app_stopgap_render_bilingually_and_reject_pii() {
    let catalog = default_mock_catalog();
    for lang in LANGS {
        let view = build_app_choices_view(
            &catalog,
            BusinessFit::Orders,
            "",
            &["mock_shop", "whatsapp"],
            &[("whatsapp", true)],
            lang,
        );
        assert!(verify_app_choices_view(&view).is_empty());
        assert_eq!(view.apps[0].connector_id, "mock_shop");
        assert!(view.apps[0].needed_by_automation);
        assert_eq!(view.apps[1].connector_id, "whatsapp");
        assert_eq!(view.apps[1].already_has_app, Some(true));

        let filtered =
            build_app_choices_view(&catalog, BusinessFit::Orders, "email", &[], &[], lang);
        assert_eq!(filtered.apps.len(), 1);
        assert_eq!(filtered.apps[0].connector_id, "email");
        assert!(verify_app_choices_view(&filtered).is_empty());
    }

    let mut demand: Vec<MissingAppRequest> = Vec::new();
    let first = request_missing_app(
        &mut demand,
        &scanner(),
        "Kasir Kita",
        "Check daily sales totals",
        Lang::English,
    )
    .unwrap();
    assert_eq!(first.request.request_count, 1);
    assert!(first.stopgap_card.verify(Lang::English).is_empty());

    let second = request_missing_app(
        &mut demand,
        &scanner(),
        "kasir kita",
        "Export unpaid bills",
        Lang::Indonesian,
    )
    .unwrap();
    assert_eq!(demand.len(), 1);
    assert_eq!(second.request.request_count, 2);
    assert!(second.stopgap_card.verify(Lang::Indonesian).is_empty());

    assert_eq!(
        request_missing_app(
            &mut demand,
            &scanner(),
            "Kasir Kita",
            "Track Sari Contoh orders",
            Lang::English
        )
        .unwrap_err(),
        ConnectionSetupError::PiiDetected
    );
    assert_eq!(
        request_missing_app(
            &mut demand,
            &scanner(),
            "Kasir Kita",
            "Use sk_live_secret123",
            Lang::English
        )
        .unwrap_err(),
        ConnectionSetupError::UnsafeInput
    );
}

#[test]
fn skipped_consent_never_probes_and_fails_closed() {
    let store = FakePermissionStore::new();
    let ledger = Ledger::open(MemoryStore::default()).unwrap();
    let pinned = pinned_mock_shop();
    let app = MockApp::works(Item {
        id: "ord-1".into(),
        text: "Two notebooks".into(),
    });

    for lang in LANGS {
        let skipped = skipped_consent_view("mock_shop", "Order list", lang);
        assert!(!skipped.is_ready);
        assert!(!skipped.can_send);
        assert_eq!(skipped.tone, StatusTone::Red);
        assert_eq!(skipped.outcome, TestOutcome::SkippedConsent);
        assert!(verify_connection_test_view(&skipped).is_empty());

        let (view, maybe_conn) = run_mock_connection_test(
            &ledger,
            ConnectionTestInput {
                store: &store,
                vault: None,
                secret_ref: None,
                pinned: &pinned,
                probe: &app,
                action_id: READ_TOOL,
                tool_id: READ_TOOL,
                workflow_id: "wf-orders",
                app_name: "Order list",
                date: DATE,
                lang,
            },
        );
        assert!(maybe_conn.is_none());
        assert!(!view.is_ready);
        assert!(!view.can_send);
        assert_eq!(view.tone, StatusTone::Red);
        assert_eq!(view.outcome, TestOutcome::SkippedConsent);
        assert!(verify_connection_test_view(&view).is_empty());
    }
    // Critical Auditor assertion: skipped consent never invokes the mock probe.
    assert!(app.calls().is_empty());
}

#[test]
fn fake_test_failure_and_unavailable_stay_red_and_record_held_receipt() {
    let mut store = FakePermissionStore::new();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let req = valid_consent_request();
    let sref = secret_ref();
    approve_consent_step(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        &req,
        &sref,
        &["wf-orders"],
    )
    .unwrap();

    let vault = InMemoryVault::new();
    vault
        .store(&sref, &SecretValue::new(CANARY).unwrap())
        .unwrap();
    let pinned = pinned_mock_shop();

    for (app, expected_why) in [
        (MockApp::failing(), "failed"),
        (MockApp::unavailable(), "unavailable"),
    ] {
        for lang in LANGS {
            let view = run_and_record_mock_connection_test(
                &mut ledger,
                &scanner(),
                ConnectionTestInput {
                    store: &store,
                    vault: Some(&vault),
                    secret_ref: Some(&sref),
                    pinned: &pinned,
                    probe: &app,
                    action_id: READ_TOOL,
                    tool_id: READ_TOOL,
                    workflow_id: "wf-orders",
                    app_name: "Order list",
                    date: DATE,
                    lang,
                },
                AT,
                &format!("op-fail-{expected_why}-{}", lang as u8),
                "hash-1234",
            )
            .unwrap();
            assert!(!view.is_ready);
            assert!(!view.can_send);
            assert_eq!(view.tone, StatusTone::Red);
            assert_eq!(
                view.outcome,
                TestOutcome::Held {
                    why: expected_why.to_string()
                }
            );
            assert!(verify_connection_test_view(&view).is_empty());
            let json = serde_json::to_string(&view).unwrap();
            assert!(!json.contains(CANARY));
        }
    }

    // Secret-looking fake item also fails closed and never leaks CANARY.
    let leaky_app = MockApp::works(Item {
        id: "bad-1".into(),
        text: format!("sk_live_{CANARY}"),
    });
    let (leaky_view, _) = run_mock_connection_test(
        &ledger,
        ConnectionTestInput {
            store: &store,
            vault: Some(&vault),
            secret_ref: Some(&sref),
            pinned: &pinned,
            probe: &leaky_app,
            action_id: READ_TOOL,
            tool_id: READ_TOOL,
            workflow_id: "wf-orders",
            app_name: "Order list",
            date: DATE,
            lang: Lang::English,
        },
    );
    assert!(!leaky_view.is_ready);
    assert_eq!(leaky_view.tone, StatusTone::Red);
    assert!(!serde_json::to_string(&leaky_view).unwrap().contains(CANARY));

    // Locked or missing vault fails closed before calling probe.
    vault.set_locked(true);
    let untouched = MockApp::works(Item {
        id: "ord-2".into(),
        text: "Harmless item".into(),
    });
    let (locked_view, maybe_conn) = run_mock_connection_test(
        &ledger,
        ConnectionTestInput {
            store: &store,
            vault: Some(&vault),
            secret_ref: Some(&sref),
            pinned: &pinned,
            probe: &untouched,
            action_id: READ_TOOL,
            tool_id: READ_TOOL,
            workflow_id: "wf-orders",
            app_name: "Order list",
            date: DATE,
            lang: Lang::English,
        },
    );
    assert!(maybe_conn.is_none());
    assert!(untouched.calls().is_empty());
    assert!(!locked_view.is_ready);
    assert_eq!(locked_view.tone, StatusTone::Red);
    assert!(matches!(locked_view.outcome, TestOutcome::VaultHold { .. }));

    // Verify ledger integrity and exception receipt recorded.
    let entries = ledger.store().entries().unwrap();
    assert!(verify_ledger(&entries).is_ok());
    assert!(entries.iter().any(|e| {
        let f = e.fields();
        f.get("event").and_then(|v| v.as_str()) == Some("exception_raised")
            && f.get("ref")
                .and_then(|v| v.as_str())
                .is_some_and(|r| r.starts_with("connection_held:failed:"))
    }));
}

#[test]
fn narrow_consent_vault_ref_and_working_mock_test_produce_green_bilingual_views() {
    let mut store = FakePermissionStore::new();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let req = valid_consent_request();
    let sref = secret_ref();

    // Consent view bridges SecretRef -> CredentialRef without exposing any secret value.
    let cred_ref = credential_ref_from_secret_ref(&sref).unwrap();
    assert_eq!(
        cred_ref,
        CredentialRef::new("vault-ref:ws-01:mock_shop:cred-1").unwrap()
    );
    for lang in LANGS {
        let cview = build_consent_step_view(&req, &sref, lang).unwrap();
        assert!(verify_consent_step_view(&cview).is_empty());
        assert_eq!(cview.credential_ref, cred_ref.as_str());
        assert_eq!(cview.ask_first_actions.len(), 1);
    }
    let pending_en =
        pending_connection_view("mock_shop", "Order list", &sref, Lang::English).unwrap();
    let pending_id =
        pending_connection_view("mock_shop", "Daftar pesanan", &sref, Lang::Indonesian).unwrap();
    assert_eq!(pending_en.tone, StatusTone::Amber);
    assert!(!pending_en.is_ready && !pending_en.can_send);
    assert!(verify_connection_test_view(&pending_en).is_empty());
    assert!(verify_connection_test_view(&pending_id).is_empty());
    assert!(check_accessible(&[accessible_connection_screen(&pending_en, &pending_id)]).is_empty());

    // Broad consent fails closed.
    let mut broad = req.clone();
    broad.actions[0].permission = "admin:read".to_string();
    assert!(build_consent_step_view(&broad, &sref, Lang::English).is_err());

    approve_consent_step(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        &req,
        &sref,
        &["wf-orders"],
    )
    .unwrap();

    let vault = InMemoryVault::new();
    vault
        .store(&sref, &SecretValue::new(CANARY).unwrap())
        .unwrap();
    let pinned = pinned_mock_shop();
    let app = MockApp::works(Item {
        id: "ord-9".into(),
        text: "Practice order: 3 boxes".into(),
    });

    let en_view = run_and_record_mock_connection_test(
        &mut ledger,
        &scanner(),
        ConnectionTestInput {
            store: &store,
            vault: Some(&vault),
            secret_ref: Some(&sref),
            pinned: &pinned,
            probe: &app,
            action_id: READ_TOOL,
            tool_id: READ_TOOL,
            workflow_id: "wf-orders",
            app_name: "Order list",
            date: DATE,
            lang: Lang::English,
        },
        AT,
        "op-ok-en",
        "hash-ok-1",
    )
    .unwrap();
    let id_view = run_and_record_mock_connection_test(
        &mut ledger,
        &scanner(),
        ConnectionTestInput {
            store: &store,
            vault: Some(&vault),
            secret_ref: Some(&sref),
            pinned: &pinned,
            probe: &app,
            action_id: READ_TOOL,
            tool_id: READ_TOOL,
            workflow_id: "wf-orders",
            app_name: "Daftar pesanan",
            date: DATE,
            lang: Lang::Indonesian,
        },
        AT,
        "op-ok-id",
        "hash-ok-2",
    )
    .unwrap();

    assert!(en_view.is_ready && id_view.is_ready);
    assert!(!en_view.can_send && !id_view.can_send);
    assert_eq!(en_view.tone, StatusTone::Green);
    assert_eq!(id_view.tone, StatusTone::Green);
    assert!(verify_connection_test_view(&en_view).is_empty());
    assert!(verify_connection_test_view(&id_view).is_empty());
    assert!(check_accessible(&[accessible_connection_screen(&en_view, &id_view)]).is_empty());

    // Raw fake item text and vault secret never leak into view JSON.
    let en_json = serde_json::to_string(&en_view).unwrap();
    assert!(!en_json.contains("3 boxes"));
    assert!(!en_json.contains(CANARY));
    let round: ConnectionTestView = serde_json::from_str(&en_json).unwrap();
    assert_eq!(round, en_view);

    // Revoking or suspect-blocking blocks subsequent tests without touching probe.
    revoke_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW + 10),
        Role::Owner,
        "mock_shop",
        &[],
    )
    .unwrap();
    let count_before = app.calls().len();
    let (after_revoke, _) = run_mock_connection_test(
        &ledger,
        ConnectionTestInput {
            store: &store,
            vault: Some(&vault),
            secret_ref: Some(&sref),
            pinned: &pinned,
            probe: &app,
            action_id: READ_TOOL,
            tool_id: READ_TOOL,
            workflow_id: "wf-orders",
            app_name: "Order list",
            date: DATE,
            lang: Lang::English,
        },
    );
    assert_eq!(app.calls().len(), count_before);
    assert!(!after_revoke.is_ready);
    assert_eq!(after_revoke.tone, StatusTone::Red);

    block_suspect(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW + 20),
        Role::Owner,
        "mock_shop",
        "unexpected_error",
        &[],
    )
    .unwrap();
    let (after_suspect, _) = run_mock_connection_test(
        &ledger,
        ConnectionTestInput {
            store: &store,
            vault: Some(&vault),
            secret_ref: Some(&sref),
            pinned: &pinned,
            probe: &app,
            action_id: READ_TOOL,
            tool_id: READ_TOOL,
            workflow_id: "wf-orders",
            app_name: "Order list",
            date: DATE,
            lang: Lang::English,
        },
    );
    assert_eq!(app.calls().len(), count_before);
    assert!(!after_suspect.is_ready);
    assert!(matches!(
        after_suspect.outcome,
        TestOutcome::ConsentBlocked { .. }
    ));
}
