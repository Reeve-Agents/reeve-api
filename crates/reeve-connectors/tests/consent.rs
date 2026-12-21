//! T-CN-920 & T-CN-921 (storage): narrow consent description, rejection of broader or missing
//! permissions, opaque credential references, and fail-closed fake permission storage.

use reeve_connectors::{
    consent_hash, describe_narrow_consent, narrow_request_from_tools, ActionKind, ActionOutcome,
    ActionRecord, ConsentAction, ConsentError, ConsentRequest, CredentialError, CredentialRef,
    FakePermissionStore, Mode, StoredPermission, ToolSpec,
};
use reeve_workflow::copy::Locale;
use serde_json::json;
use std::collections::BTreeSet;

fn sample_tools() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            id: "whatsapp.read_replies".into(),
            description: "Read customer replies.".into(),
            mode: Mode::Read,
            scope: "whatsapp:read".into(),
            input_schema: json!({"type": "object", "properties": {}, "additionalProperties": false}),
        },
        ToolSpec {
            id: "whatsapp.send_reminder".into(),
            description: "Send one reminder.".into(),
            mode: Mode::Write,
            scope: "whatsapp:send".into(),
            input_schema: json!({"type": "object", "properties": {}, "additionalProperties": false}),
        },
        ToolSpec {
            id: "whatsapp.delete_history".into(),
            description: "Delete chat history.".into(),
            mode: Mode::Write,
            scope: "whatsapp:delete".into(),
            input_schema: json!({"type": "object", "properties": {}, "additionalProperties": false}),
        },
    ]
}

fn sample_request() -> ConsentRequest {
    narrow_request_from_tools(
        "whatsapp",
        "WhatsApp (practice)",
        "WhatsApp (latihan)",
        &sample_tools(),
        &[
            (
                "whatsapp.read_replies",
                ActionKind::Read,
                "Read customer replies",
                "Melihat balasan pelanggan",
                false,
            ),
            (
                "whatsapp.send_reminder",
                ActionKind::Send,
                "Send one payment reminder",
                "Mengirim satu pengingat pembayaran",
                true,
            ),
        ],
    )
    .expect("valid narrow request")
}

#[test]
fn t_cn_920_describes_only_permitted_and_ask_first_actions_in_both_languages() {
    let req = sample_request();
    let desc = describe_narrow_consent(&req).expect("description builds");
    assert!(desc.verify_plain(&req.actions).is_empty());

    let en = desc.for_locale(Locale::En);
    assert_eq!(en.permitted_actions.len(), 2);
    assert_eq!(en.ask_first_actions.len(), 1);
    assert_eq!(en.ask_first_actions[0].id, "whatsapp.send_reminder");
    assert_eq!(
        en.ask_first_actions[0].ask_first_label.as_deref(),
        Some("Asks you first")
    );
    assert_eq!(
        en.summary_lines,
        vec![
            "May do: Read customer replies",
            "Asks you first: Send one payment reminder",
        ]
    );
    // Unpermitted app tool (delete_history) never appears anywhere.
    let serialized = serde_json::to_string(&desc).unwrap();
    assert!(!serialized.contains("delete_history"));
    assert!(!serialized.contains("Delete chat history"));

    let id = desc.for_locale(Locale::Id);
    assert_eq!(id.permitted_actions.len(), 2);
    assert_eq!(id.ask_first_actions.len(), 1);
    assert_eq!(
        id.ask_first_actions[0].ask_first_label.as_deref(),
        Some("Tanya Anda dulu")
    );
    assert_eq!(
        id.summary_lines,
        vec![
            "Boleh dilakukan: Melihat balasan pelanggan",
            "Tanya Anda dulu: Mengirim satu pengingat pembayaran",
        ]
    );
}

#[test]
fn t_cn_920_auditor_rejects_broader_or_missing_permissions() {
    // 1. Missing permissions (empty action list)
    let mut empty = sample_request();
    empty.actions.clear();
    assert_eq!(
        describe_narrow_consent(&empty),
        Err(ConsentError::MissingPermissions)
    );

    // 2. Missing permission on one action
    let mut missing_perm = sample_request();
    missing_perm.actions[0].permission = "   ".into();
    assert!(matches!(
        describe_narrow_consent(&missing_perm),
        Err(ConsentError::MissingPermission(_))
    ));

    // 3. Planted broad or wildcard permissions
    let broad_cases = [
        "*",
        "whatsapp:*",
        "whatsapp:read*",
        "whatsapp:?",
        "admin:read",
        "all:read",
        "any:read",
        "root:read",
        "full:read",
        "whatsapp:all",
        "whatsapp:read_write",
        "whatsapp:read whatsapp:send",
        "whatsapp:read,whatsapp:send",
        "whatsapp",
    ];
    for perm in broad_cases {
        let mut req = sample_request();
        req.actions[0].permission = perm.into();
        assert!(
            matches!(
                describe_narrow_consent(&req),
                Err(ConsentError::BroadPermission { .. })
            ),
            "expected broad permission error for '{perm}'"
        );
    }

    // 4. Mode mismatch: read requesting write, or send requesting read
    let mut read_with_send = sample_request();
    read_with_send.actions[0].permission = "whatsapp:send".into();
    assert!(matches!(
        describe_narrow_consent(&read_with_send),
        Err(ConsentError::WrongMode { .. })
    ));

    let mut send_with_read = sample_request();
    send_with_read.actions[1].permission = "whatsapp:read".into();
    assert!(matches!(
        describe_narrow_consent(&send_with_read),
        Err(ConsentError::WrongMode { .. })
    ));

    // 5. Send / Pay / Delete / Write without ask_first must be rejected
    for kind in [
        ActionKind::Send,
        ActionKind::Pay,
        ActionKind::Delete,
        ActionKind::Write,
    ] {
        let req = ConsentRequest {
            connector_id: "whatsapp".into(),
            app_name_en: "WhatsApp (practice)".into(),
            app_name_id: "WhatsApp (latihan)".into(),
            actions: vec![ConsentAction {
                id: "act_one".into(),
                kind,
                permission: format!("whatsapp:{}", kind.code()),
                plain_en: "Do one action".into(),
                plain_id: "Lakukan satu tindakan".into(),
                ask_first: false,
            }],
            cost_en: None,
            cost_id: None,
        };
        assert!(
            matches!(
                describe_narrow_consent(&req),
                Err(ConsentError::MustAskFirst(_))
            ),
            "{kind:?} without ask_first must be rejected"
        );
    }

    // 6. Jargon or raw identifier leaking into plain business text
    let mut jargon_req = sample_request();
    jargon_req.actions[0].plain_en = "Call the webhook endpoint".into();
    assert!(matches!(
        describe_narrow_consent(&jargon_req),
        Err(ConsentError::BadPlainText { .. })
    ));

    let mut raw_id_req = sample_request();
    raw_id_req.actions[0].plain_en = "Run whatsapp.read_replies now".into();
    assert!(matches!(
        describe_narrow_consent(&raw_id_req),
        Err(ConsentError::BadPlainText { .. })
    ));
}

#[test]
fn t_cn_921_credential_ref_rejects_raw_secrets_and_store_persists_fail_closed() {
    assert!(CredentialRef::new("vault-ref:wa-1").is_ok());
    let fake_live = format!("{}{}", "sk_live_", "Zq9".repeat(6));
    let fake_whsec = format!("{}{}", "whsec_", "1234".repeat(6));
    let fake_ghp = format!("{}{}", "ghp_", "Ab12".repeat(8));
    for bad in [
        "",
        "  ",
        fake_live.as_str(),
        fake_whsec.as_str(),
        fake_ghp.as_str(),
        "AKIAIOSFODNN7EXAMPLE",
        "Bearer abcdef12345",
        "password12345",
        "token=mysecretvalue",
    ] {
        assert!(
            matches!(
                CredentialRef::new(bad),
                Err(CredentialError::Empty
                    | CredentialError::InvalidFormat
                    | CredentialError::LooksLikeSecret)
            ),
            "expected rejection for '{bad}'"
        );
    }

    let req = sample_request();
    let hash = consent_hash(&req.connector_id, &req.actions);
    let mut store = FakePermissionStore::new();
    let mut workflows = BTreeSet::new();
    workflows.insert("rent-reminders".to_string());
    store
        .store_permission(StoredPermission {
            connector_id: "whatsapp".into(),
            credential_ref: CredentialRef::new("vault-ref:wa-1").unwrap(),
            actions: req.actions.clone(),
            workflows,
            consent_hash: hash,
            granted_at: 1_800_000_000,
        })
        .unwrap();
    store.record_action(
        "whatsapp",
        ActionRecord {
            at: 1_800_000_010,
            workflow_id: "rent-reminders".into(),
            action_label_en: "Sent one reminder".into(),
            action_label_id: "Mengirim satu pengingat".into(),
            outcome: ActionOutcome::Allowed,
        },
    );

    let saved = store.save_text();
    let restored = FakePermissionStore::restore(&saved).expect("clean restore");
    assert_eq!(restored, store);
    assert_eq!(
        restored.recent_actions_plain("whatsapp", Locale::En),
        vec!["Allowed: Sent one reminder"]
    );

    // Tampered hash fails closed on restore.
    let tampered = saved.replacen(
        &store.permission("whatsapp").unwrap().consent_hash,
        &"f".repeat(64),
        1,
    );
    assert!(FakePermissionStore::restore(&tampered).is_err());
    // Corrupt JSON fails closed on restore.
    assert!(FakePermissionStore::restore("{not-json").is_err());
}
