//! Independent audit of direct connector access. No network calls.
use reeve_connectors::http_wire::{HttpResponse, ScriptedHttp};
use reeve_connectors::vault::{InMemoryVault, SecretValue, SecretVault};
use reeve_connectors::{
    secret_ref_for, ActionKind, ConsentAction, ConsentRequest, CredentialRef, FakePermissionStore,
};
use reeve_control::chat_adapter::ChatAdapter;
use reeve_control::connector_consent::grant_consent;
use reeve_control::dispatch::{Connector, Outgoing};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::role::Role;
use reeve_control::whatsapp_cloud::{WhatsAppCloudConfig, WhatsAppCloudConnector};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};

#[test]
fn direct_connector_call_must_not_bypass_scoped_dispatch() {
    let reference = CredentialRef::new("vault-ref:practice").unwrap();
    let app_ref = CredentialRef::new("vault-ref:app").unwrap();
    let vault = InMemoryVault::new();
    let slot = secret_ref_for("practice", "whatsapp", &reference).unwrap();
    vault
        .store(&slot, &SecretValue::new("practice-value").unwrap())
        .unwrap();
    let request = ConsentRequest {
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
    };
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let mut permissions = FakePermissionStore::new();
    grant_consent(
        &mut permissions,
        &mut ledger,
        &PiiScanner::new(["Example"]),
        Some(1800000000),
        Role::Owner,
        Some(PasskeyRecord {
            credential_id: "practice",
        }),
        &request,
        reference.clone(),
        &["practice-flow"],
    )
    .unwrap();
    let adapter = ChatAdapter::whatsapp_cloud(
        "whatsapp",
        "whatsapp",
        "practice",
        "reminder",
        &["reminder"],
        reference,
        &["case-a"],
        &["outbound_message"],
    )
    .unwrap();
    let config = WhatsAppCloudConfig {
        api_base: "http://127.0.0.1:1".into(),
        api_version: "v-test".into(),
        language_code: "en".into(),
        workspace: "practice".into(),
        app_secret_ref: app_ref,
    };
    let transport = ScriptedHttp::new(vec![Ok(HttpResponse {
        status: 200,
        body: r#"{"messages":[{"id":"practice"}]}"#.into(),
    })]);
    let mut connector = WhatsAppCloudConnector::new(
        adapter,
        config,
        &vault,
        transport,
        &[("case-a", "+620000000001")],
    )
    .unwrap();
    connector.sync_consent(&permissions, "whatsapp.send");
    let message = Outgoing {
        idempotency_key: "practice",
        tenant_alias: "case-a",
        action_class: "outbound_message",
        text: "Reminder",
    };
    let _ = connector.send(&message);
    assert_eq!(
        connector.transport().requests().len(),
        0,
        "unscoped direct call reached the transport"
    );
}
