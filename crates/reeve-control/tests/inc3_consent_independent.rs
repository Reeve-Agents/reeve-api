//! Consent regression from the independent consent audit of INC-3. A chat adapter that was never
//! synchronised with the permission store must not deliver: consent starts inactive (fail closed)
//! and turns on only after a successful `sync_consent`. A synced revoke stops delivery again.
//! No network calls; every value is invented.

use reeve_connectors::{
    ActionKind, ConsentAction, ConsentRequest, CredentialRef, FakePermissionStore,
};
use reeve_control::chat_adapter::ChatAdapter;
use reeve_control::connector_consent::{grant_consent, revoke_consent};
use reeve_control::dispatch::Outgoing;
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::role::Role;
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};

fn adapter() -> ChatAdapter {
    ChatAdapter::whatsapp_cloud(
        "whatsapp",
        "whatsapp",
        "practice",
        "reminder",
        &["reminder"],
        CredentialRef::new("vault-ref:practice").unwrap(),
        &["case-a"],
        &["outbound_message"],
    )
    .unwrap()
}

fn message() -> Outgoing<'static> {
    Outgoing {
        idempotency_key: "practice",
        tenant_alias: "case-a",
        action_class: "outbound_message",
        text: "Reminder",
    }
}

fn request() -> ConsentRequest {
    ConsentRequest {
        connector_id: "whatsapp".into(),
        app_name_en: "Practice".into(),
        app_name_id: "Latihan".into(),
        actions: vec![ConsentAction {
            id: "whatsapp.send".into(),
            kind: ActionKind::Send,
            permission: "whatsapp:send".into(),
            plain_en: "Send one reminder".into(),
            plain_id: "Mengirim satu pengingat".into(),
            ask_first: true,
        }],
        cost_en: None,
        cost_id: None,
    }
}

#[test]
fn missing_and_revoked_consent_never_deliver() {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let scanner = PiiScanner::new(["Example"]);
    let mut store = FakePermissionStore::new();
    let mut c = adapter();
    c.sync_consent(&store, "whatsapp.send");
    assert!(c.send_on_channel("whatsapp", &message()).is_err());
    assert!(c.deliveries().is_empty());

    grant_consent(
        &mut store,
        &mut ledger,
        &scanner,
        Some(1_800_000_000),
        Role::Owner,
        Some(PasskeyRecord {
            credential_id: "practice",
        }),
        &request(),
        CredentialRef::new("vault-ref:practice").unwrap(),
        &["practice-flow"],
    )
    .unwrap();
    c.sync_consent(&store, "whatsapp.send");
    assert!(c.send_on_channel("whatsapp", &message()).is_ok());
    assert_eq!(c.deliveries().len(), 1);

    revoke_consent(
        &mut store,
        &mut ledger,
        &scanner,
        Some(1_800_000_001),
        Role::Owner,
        "whatsapp",
        &[],
    )
    .unwrap();
    c.sync_consent(&store, "whatsapp.send");
    assert!(c.send_on_channel("whatsapp", &message()).is_err());
    assert_eq!(c.deliveries().len(), 1);
}

#[test]
fn unsynchronised_adapter_must_not_send() {
    let mut c = adapter();
    let _ = c.send_on_channel("whatsapp", &message());
    assert_eq!(
        c.deliveries().len(),
        0,
        "fresh adapter delivered without consent"
    );
}
