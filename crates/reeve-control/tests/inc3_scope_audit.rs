//! BR-031 regression: no outbound send reaches a transport except through the scoped dispatch.
//!
//! The first test comes from the independent audit T-VF-920 part B. It found that the public
//! `Connector::send` of the WhatsApp and owner email connectors could be called directly, with
//! consent but without an approved scope, and the transport still got the request. A real
//! connector now refuses `send` and does its work only in `send_scoped`, which needs a
//! `ScopeProof`. Only `ScopeBook::prove_message` makes one, and the scoped sweep calls it.
//! No network calls: the WhatsApp transport is a script and the mail server is a loopback fake.
//! Every value is invented.

mod common;
use common::proof_for;
use reeve_connectors::fake_smtp::{FakeSmtpServer, SmtpBehavior};
use reeve_connectors::http_wire::{HttpResponse, ScriptedHttp};
use reeve_connectors::smtp_wire::LoopbackSmtp;
use reeve_connectors::vault::{InMemoryVault, SecretValue, SecretVault};
use reeve_connectors::{
    secret_ref_for, ActionKind, ConsentAction, ConsentRequest, CredentialRef, FakePermissionStore,
};
use reeve_control::chat_adapter::{ChatAdapter, EmailTransport};
use reeve_control::connector_consent::grant_consent;
use reeve_control::dispatch::{Connector, Outgoing, SendFailure, SCOPE_MISMATCH, SCOPE_REQUIRED};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::owner_email::{OwnerEmailConfig, OwnerEmailConnector};
use reeve_control::role::Role;
use reeve_control::whatsapp_cloud::{WhatsAppCloudConfig, WhatsAppCloudConnector};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use std::time::Duration;

fn message<'a>(key: &'a str, to: &'a str) -> Outgoing<'a> {
    Outgoing {
        idempotency_key: key,
        tenant_alias: to,
        action_class: "outbound_message",
        text: "Reminder",
    }
}

fn request(connector: &str, action: &str) -> ConsentRequest {
    ConsentRequest {
        connector_id: connector.into(),
        app_name_en: "Practice".into(),
        app_name_id: "Latihan".into(),
        actions: vec![ConsentAction {
            id: action.into(),
            kind: ActionKind::Send,
            permission: format!("{connector}:send"),
            plain_en: "Send one reminder".into(),
            plain_id: "Mengirim satu pengingat".into(),
            ask_first: true,
        }],
        cost_en: None,
        cost_id: None,
    }
}

fn granted(connector: &str, action: &str, reference: &CredentialRef) -> FakePermissionStore {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let mut store = FakePermissionStore::new();
    grant_consent(
        &mut store,
        &mut ledger,
        &PiiScanner::new(["Example"]),
        Some(1_800_000_000),
        Role::Owner,
        Some(PasskeyRecord {
            credential_id: "practice",
        }),
        &request(connector, action),
        reference.clone(),
        &["practice-flow"],
    )
    .unwrap();
    store
}

fn whatsapp_parts() -> (
    InMemoryVault,
    ChatAdapter,
    WhatsAppCloudConfig,
    FakePermissionStore,
) {
    let reference = CredentialRef::new("vault-ref:practice").unwrap();
    let app_ref = CredentialRef::new("vault-ref:app").unwrap();
    let vault = InMemoryVault::new();
    let slot = secret_ref_for("practice", "whatsapp", &reference).unwrap();
    vault
        .store(&slot, &SecretValue::new("practice-value").unwrap())
        .unwrap();
    let permissions = granted("whatsapp", "whatsapp.send", &reference);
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
    (vault, adapter, config, permissions)
}

fn ok_script() -> ScriptedHttp {
    ScriptedHttp::new(vec![Ok(HttpResponse {
        status: 200,
        body: r#"{"messages":[{"id":"practice"}]}"#.into(),
    })])
}

/// The audit test from T-VF-920 part B, as found.
#[test]
fn direct_connector_call_must_not_bypass_scoped_dispatch() {
    let (vault, adapter, config, permissions) = whatsapp_parts();
    let mut connector = WhatsAppCloudConnector::new(
        adapter,
        config,
        &vault,
        ok_script(),
        &[("case-a", "+62 812-0000-0001")],
    )
    .unwrap();
    connector.sync_consent(&permissions, "whatsapp.send");
    let message = message("practice", "case-a");
    let _ = connector.send(&message);
    assert_eq!(
        connector.transport().requests().len(),
        0,
        "unscoped direct call reached the transport"
    );
}

#[test]
fn whatsapp_direct_call_answers_scope_required_and_a_covering_proof_still_sends() {
    let (vault, adapter, config, permissions) = whatsapp_parts();
    let mut c = WhatsAppCloudConnector::new(
        adapter,
        config,
        &vault,
        ok_script(),
        &[("case-a", "+62 812-0000-0001")],
    )
    .unwrap();
    c.sync_consent(&permissions, "whatsapp.send");
    let m = message("practice", "case-a");
    assert_eq!(
        c.send(&m),
        Err(SendFailure::NotDelivered(SCOPE_REQUIRED.into()))
    );
    assert_eq!(c.transport().requests().len(), 0);

    // A proof for another message is refused too.
    let other = message("someone-else", "case-a");
    let wrong = proof_for(&other, "whatsapp");
    assert_eq!(
        c.send_scoped(&m, &wrong),
        Err(SendFailure::NotDelivered(SCOPE_MISMATCH.into()))
    );
    assert_eq!(c.transport().requests().len(), 0);

    // The proof that covers this very message works, once.
    let proof = proof_for(&m, "whatsapp");
    assert_eq!(c.send_scoped(&m, &proof), Ok(()));
    assert_eq!(c.transport().requests().len(), 1);
}

#[test]
fn email_direct_call_never_reaches_the_mail_server() {
    let server = FakeSmtpServer::start(vec![SmtpBehavior::Accept]).unwrap();
    let reference = CredentialRef::new("vault-ref:mail-practice").unwrap();
    let vault = InMemoryVault::new();
    let slot = secret_ref_for("practice", "email", &reference).unwrap();
    vault
        .store(&slot, &SecretValue::new("practice-value").unwrap())
        .unwrap();
    let permissions = granted("email", "email.send", &reference);
    let adapter = ChatAdapter::email(
        "email",
        "email",
        EmailTransport::OwnerSmtp,
        "mailbox-practice",
        "[Practice]",
        reference,
        &["case-a"],
        &["outbound_message"],
    )
    .unwrap();
    let config = OwnerEmailConfig {
        smtp_server: server.url(),
        workspace: "practice".into(),
        from_address: "owner@example.test".into(),
        username: "owner@example.test".into(),
    };
    let mut c = OwnerEmailConnector::new(
        adapter,
        config,
        &vault,
        LoopbackSmtp,
        &[("case-a", "ani@example.test")],
    )
    .unwrap();
    c.sync_consent(&permissions, "email.send");
    let m = message("practice", "case-a");
    let draft = c.stage_draft(&m).unwrap();
    c.approve_draft(&draft.draft_id).unwrap();

    // Consent is active and the draft is approved, but there is no scope proof.
    assert_eq!(
        c.send(&m),
        Err(SendFailure::NotDelivered(SCOPE_REQUIRED.into()))
    );
    // A proof for another recipient is refused.
    let other = message("practice", "case-b");
    let wrong = proof_for(&other, "email");
    assert_eq!(
        c.send_scoped(&m, &wrong),
        Err(SendFailure::NotDelivered(SCOPE_MISMATCH.into()))
    );
    std::thread::sleep(Duration::from_millis(100));
    assert!(
        server.sessions().is_empty(),
        "unscoped call reached the mail server"
    );

    // The proof that covers this very message sends it.
    let proof = proof_for(&m, "email");
    assert_eq!(c.send_scoped(&m, &proof), Ok(()));
}
