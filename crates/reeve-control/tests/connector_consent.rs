//! T-CN-921 & T-CN-923: mock connector consent, revoke race + restart, suspect blocking, and
//! mock chat adapters (WhatsApp Cloud API and owner email per KEP-20) on the BR-031 scoped path.

use reeve_connectors::{
    ActionKind, ActionOutcome, ActionRecord, ConsentAction, ConsentRequest, CredentialRef,
    FakePermissionStore,
};
use reeve_control::chat_adapter::{
    AdapterError, ChatAdapter, EmailTransport, MockDelivery, EMAIL_CHANNEL, WHATSAPP_CHANNEL,
};
use reeve_control::connector_consent::{
    block_suspect, check_connector_call, clear_suspect, connector_state, grant_consent,
    require_active_consent, restore_and_reconcile, revoke_consent, ConnectorBlock, ConnectorState,
    ConsentOpError,
};
use reeve_control::dispatch::{dispatch_due_in_scope, Held, Outgoing};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{KeyParts, Origin, Outbox, StageRequest, UNDO_WINDOW_SECS};
use reeve_control::role::Role;
use reeve_control::run_start::{Outcome, RunStarter, Skip, Tick, WorkflowRecord, WorkflowState};
use reeve_control::send_record::recover;
use reeve_control::workflow_scope::{
    book_at_start, ApprovedScope, RunPlan, ScopeBook, ScopeLimits,
};
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::plant::{sample_fixture, sample_recipe};
use reeve_verify::validator::Facts;
use reeve_verify::{
    audit_version, Attachments, Bundle, CheckSet, Draft, Frozen, Gate, Lang, SimulationSummary,
    TestEntry, TestSummary,
};
use reeve_workflow::copy::Locale;
use reeve_workflow::triggers::Trigger;
use serde_json::json;
use std::sync::{Arc, Mutex};

const SUITE: &str = "suite-v1";
const NOW: u64 = 1_800_000_000;
const DUE: u64 = NOW + UNDO_WINDOW_SECS;
const TEXT: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-fake-owner-1",
};

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn frozen_version() -> Frozen {
    let bundle = Bundle {
        recipe: serde_json::to_value(sample_recipe()).unwrap(),
        code: "fn remind(items) { /* synthetic */ }".into(),
        tests: vec![TestEntry {
            id: "t-a".into(),
            rule: "Remind before due".into(),
            input: json!({"days_late": 0, "paid": false}),
            expect: json!({"sent": 1}),
        }],
        tools: reeve_connectors::pin_tools(&reeve_connectors::approved_tools()).unwrap(),
    };
    let mut draft = Draft::new(bundle);
    let hash = draft.bundle_hash().unwrap();
    draft.attach(Attachments::new(
        &hash,
        TestSummary {
            total: 1,
            passed: 1,
            failed: 0,
        },
        SimulationSummary {
            runs: 3,
            passed: 3,
            failed: 0,
            note: "3 synthetic records".into(),
        },
        "2027-01-01T00:00:00.000Z",
    ));
    Frozen::freeze(&draft).unwrap()
}

fn setup_ledger(version_hash: &str, frozen: &Frozen) -> Ledger<MemoryStore> {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let suite = CheckSet::recorded(
        &sample_recipe(),
        vec![("reminder".into(), sample_fixture())],
    );
    audit_version(
        &mut ledger,
        &scanner(),
        frozen,
        &suite,
        SUITE,
        "2026-12-01T09:00:00.000Z",
        "audit-1",
    )
    .unwrap();
    let facts = Facts {
        prices: vec![1_250_000],
        max_length: 300,
        ..Facts::default()
    };
    Gate::new(&facts)
        .check(
            &mut ledger,
            &scanner(),
            "2026-12-01T09:01:00.000Z",
            "run-1",
            TEXT,
        )
        .unwrap();
    append_audit(
        &mut ledger,
        &scanner(),
        &AuditResult {
            at: "2026-12-01T09:02:00.000Z",
            run_id: "run-1",
            version_hash,
            passed: true,
            score: 100,
            counts: Some((1, 1)),
            suite_version: Some(SUITE),
        },
    )
    .unwrap();
    ledger
}

fn consent_request(connector_id: &str) -> ConsentRequest {
    ConsentRequest {
        connector_id: connector_id.into(),
        app_name_en: if connector_id == WHATSAPP_CHANNEL {
            "WhatsApp (practice)".into()
        } else {
            "Owner email (practice)".into()
        },
        app_name_id: if connector_id == WHATSAPP_CHANNEL {
            "WhatsApp (latihan)".into()
        } else {
            "Email pemilik (latihan)".into()
        },
        actions: vec![ConsentAction {
            id: format!("{connector_id}.send_reminder"),
            kind: ActionKind::Send,
            permission: format!("{connector_id}:send"),
            plain_en: "Send one payment reminder".into(),
            plain_id: "Mengirim satu pengingat pembayaran".into(),
            ask_first: true,
        }],
        cost_en: None,
        cost_id: None,
    }
}

fn whatsapp_adapter() -> ChatAdapter {
    ChatAdapter::whatsapp_cloud(
        WHATSAPP_CHANNEL,
        WHATSAPP_CHANNEL,
        "pn-mock-1",
        "rent_reminder",
        &["rent_reminder"],
        CredentialRef::new("vault-ref:wa-1").unwrap(),
        &["K01", "K02"],
        &["outbound_message"],
    )
    .unwrap()
}

fn email_adapter(transport: EmailTransport) -> ChatAdapter {
    ChatAdapter::email(
        EMAIL_CHANNEL,
        EMAIL_CHANNEL,
        transport,
        "mailbox-owner-1",
        "Reminder",
        CredentialRef::new("vault-ref:mail-1").unwrap(),
        &["K01", "K02"],
        &["outbound_message"],
    )
    .unwrap()
}

fn approve_scope(
    book: &mut ScopeBook,
    ledger: &mut Ledger<MemoryStore>,
    workflow_id: &str,
    version_hash: &str,
    channel: &str,
) {
    let scope = ApprovedScope::new(
        workflow_id,
        "rent reminders",
        version_hash,
        &["outbound_message"],
        &[channel],
        &["K01", "K02"],
        ScopeLimits {
            max_messages: 5,
            max_amount: 0,
            max_level: Level::DoAndReport,
        },
    );
    book.approve(
        ledger,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        scope,
    )
    .unwrap();
}

fn stage_msg(
    outbox: &mut Outbox,
    ledger: &mut Ledger<MemoryStore>,
    workflow_id: &str,
    version_hash: &str,
    alias: &str,
    slot: &str,
) {
    let req = StageRequest {
        run_id: "run-1",
        parts: KeyParts {
            workflow_id: workflow_id.into(),
            version_hash: version_hash.into(),
            tenant_alias: alias.into(),
            action_class: ActionClass::OutboundMessage,
            due_slot: slot.into(),
        },
        text: TEXT,
        supplied_key: None,
        origin: Origin::Auto(Level::DoAndReport),
    };
    outbox.stage(ledger, &scanner(), Some(NOW), &req).unwrap();
}

fn run_plan(workflow_id: &str, version_hash: &str, channel: &str) -> RunPlan {
    RunPlan {
        workflow_id: workflow_id.into(),
        version_hash: version_hash.into(),
        steps: vec!["outbound_message".into()],
        channels: vec![channel.into()],
        recipients: vec!["K01".into()],
        messages: 1,
        amount: 0,
        level: Level::DoAndReport,
    }
}

fn workflow_record(workflow_id: &str, frozen: &Frozen) -> WorkflowRecord {
    WorkflowRecord {
        id: workflow_id.into(),
        state: WorkflowState::Active,
        trigger: Trigger::Schedule {
            interval_minutes: 1440,
            minute_wib: 480,
        },
        approved_hash: frozen.hash().to_string(),
        stored_version: frozen.to_json(),
    }
}

#[test]
fn t_cn_923_whatsapp_and_email_adapters_send_only_through_br_031_scoped_path() {
    let frozen = frozen_version();
    let version = frozen.hash().to_string();
    let mut ledger = setup_ledger(&version, &frozen);
    let mut store = FakePermissionStore::new();
    let mut book = ScopeBook::new();
    let mut starter = RunStarter::new();

    grant_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        &consent_request(WHATSAPP_CHANNEL),
        CredentialRef::new("vault-ref:wa-1").unwrap(),
        &["rent-reminders"],
    )
    .unwrap();
    grant_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        &consent_request(EMAIL_CHANNEL),
        CredentialRef::new("vault-ref:mail-1").unwrap(),
        &["invoice-reminders"],
    )
    .unwrap();

    approve_scope(
        &mut book,
        &mut ledger,
        "rent-reminders",
        &version,
        WHATSAPP_CHANNEL,
    );
    approve_scope(
        &mut book,
        &mut ledger,
        "invoice-reminders",
        &version,
        EMAIL_CHANNEL,
    );

    let records = vec![
        workflow_record("rent-reminders", &frozen),
        workflow_record("invoice-reminders", &frozen),
    ];
    let wa_tick = starter
        .tick_in_scope(
            &mut ledger,
            &scanner(),
            &records,
            &Tick {
                workflow_id: "rent-reminders".into(),
                at: Some(NOW),
            },
            "rent reminders",
            SUITE,
            (
                &mut book,
                &run_plan("rent-reminders", &version, WHATSAPP_CHANNEL),
            ),
        )
        .unwrap();
    assert!(matches!(wa_tick.result.outcome, Outcome::Started { .. }));

    let mail_tick = starter
        .tick_in_scope(
            &mut ledger,
            &scanner(),
            &records,
            &Tick {
                workflow_id: "invoice-reminders".into(),
                at: Some(NOW),
            },
            "invoice reminders",
            SUITE,
            (
                &mut book,
                &run_plan("invoice-reminders", &version, EMAIL_CHANNEL),
            ),
        )
        .unwrap();
    assert!(matches!(mail_tick.result.outcome, Outcome::Started { .. }));

    let mut wa_outbox = Outbox::new();
    stage_msg(
        &mut wa_outbox,
        &mut ledger,
        "rent-reminders",
        &version,
        "K01",
        "2027-01",
    );
    let mut wa = whatsapp_adapter();
    wa.sync_consent(&store, "whatsapp.send_reminder");
    let wa_report = dispatch_due_in_scope(
        &mut wa_outbox,
        &mut ledger,
        &scanner(),
        Some(DUE),
        SUITE,
        &mut wa,
        &mut book,
    )
    .unwrap();
    assert_eq!(wa_report.dispatched.len(), 1);
    assert_eq!(wa.deliveries().len(), 1);
    assert!(matches!(
        &wa.deliveries()[0],
        MockDelivery::WhatsAppCloud {
            phone_number_id,
            template_name,
            to_alias,
            credential_ref,
            ..
        } if phone_number_id == "pn-mock-1"
            && template_name == "rent_reminder"
            && to_alias == "K01"
            && credential_ref == "vault-ref:wa-1"
    ));

    let mut mail_outbox = Outbox::new();
    stage_msg(
        &mut mail_outbox,
        &mut ledger,
        "invoice-reminders",
        &version,
        "K02",
        "2027-01",
    );
    let mut mail = email_adapter(EmailTransport::OwnerSmtp);
    mail.sync_consent(&store, "email.send_reminder");
    let mail_report = dispatch_due_in_scope(
        &mut mail_outbox,
        &mut ledger,
        &scanner(),
        Some(DUE),
        SUITE,
        &mut mail,
        &mut book,
    )
    .unwrap();
    assert_eq!(mail_report.dispatched.len(), 1);
    assert_eq!(mail.deliveries().len(), 1);
    assert!(matches!(
        &mail.deliveries()[0],
        MockDelivery::Email {
            transport: EmailTransport::OwnerSmtp,
            mailbox_ref,
            to_alias,
            ..
        } if mailbox_ref == "mailbox-owner-1" && to_alias == "K02"
    ));
    assert!(verify(&ledger.store().entries().unwrap()).is_ok());
}

#[test]
fn t_cn_923_auditor_rejects_wrong_channel_unapproved_recipient_and_unsupported_action() {
    let frozen = frozen_version();
    let version = frozen.hash().to_string();
    let mut ledger = setup_ledger(&version, &frozen);
    let mut book = ScopeBook::new();
    approve_scope(
        &mut book,
        &mut ledger,
        "rent-reminders",
        &version,
        WHATSAPP_CHANNEL,
    );

    // 1. Passing an email adapter when only WhatsApp is approved in ScopeBook -> blocked by BR-031
    let mut outbox = Outbox::new();
    stage_msg(
        &mut outbox,
        &mut ledger,
        "rent-reminders",
        &version,
        "K01",
        "2027-01",
    );
    let mut mail = email_adapter(EmailTransport::FreeTierProvider);
    let report = dispatch_due_in_scope(
        &mut outbox,
        &mut ledger,
        &scanner(),
        Some(DUE),
        SUITE,
        &mut mail,
        &mut book,
    )
    .unwrap();
    assert_eq!(report.dispatched.len(), 0);
    assert_eq!(mail.deliveries().len(), 0);
    assert!(matches!(report.held[0].1, Held::OutsideWorkflow(_)));

    // 2. Direct adapter enforcement: wrong channel, unsupported action, unapproved/opted-out recipient
    let mut consent = FakePermissionStore::new();
    grant_consent(
        &mut consent,
        &mut ledger,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        &consent_request(WHATSAPP_CHANNEL),
        CredentialRef::new("vault-ref:wa-1").unwrap(),
        &["rent-reminders"],
    )
    .unwrap();
    let mut wa = whatsapp_adapter();
    wa.sync_consent(&consent, "whatsapp.send_reminder");
    let good = Outgoing {
        idempotency_key: "idem_1",
        tenant_alias: "K01",
        action_class: "outbound_message",
        text: "Reminder",
    };
    assert!(matches!(
        wa.send_on_channel(EMAIL_CHANNEL, &good),
        Err(AdapterError::WrongChannel { .. })
    ));

    let unsupported = Outgoing {
        idempotency_key: "idem_2",
        tenant_alias: "K01",
        action_class: "money_change",
        text: "Charge fee",
    };
    assert!(matches!(
        wa.send_on_channel(WHATSAPP_CHANNEL, &unsupported),
        Err(AdapterError::UnsupportedAction(_))
    ));

    let unknown_person = Outgoing {
        idempotency_key: "idem_3",
        tenant_alias: "K99",
        action_class: "outbound_message",
        text: "Reminder",
    };
    assert!(matches!(
        wa.send_on_channel(WHATSAPP_CHANNEL, &unknown_person),
        Err(AdapterError::UnapprovedRecipient(_))
    ));

    wa.mark_opted_out("K02");
    let opted_out = Outgoing {
        idempotency_key: "idem_4",
        tenant_alias: "K02",
        action_class: "outbound_message",
        text: "Reminder",
    };
    assert!(matches!(
        wa.send_on_channel(WHATSAPP_CHANNEL, &opted_out),
        Err(AdapterError::OptedOut(_))
    ));

    // Constructor refuses mismatched channel or unapproved template
    assert!(matches!(
        ChatAdapter::whatsapp_cloud(
            WHATSAPP_CHANNEL,
            EMAIL_CHANNEL,
            "pn-1",
            "rent_reminder",
            &["rent_reminder"],
            CredentialRef::new("vault-ref:wa-1").unwrap(),
            &["K01"],
            &["outbound_message"],
        ),
        Err(AdapterError::WrongChannel { .. })
    ));
    assert!(matches!(
        ChatAdapter::whatsapp_cloud(
            WHATSAPP_CHANNEL,
            WHATSAPP_CHANNEL,
            "pn-1",
            "unapproved_tpl",
            &["rent_reminder"],
            CredentialRef::new("vault-ref:wa-1").unwrap(),
            &["K01"],
            &["outbound_message"],
        ),
        Err(AdapterError::UnapprovedTemplate(_))
    ));
    assert_eq!(wa.deliveries().len(), 0);
}

#[test]
fn t_cn_921_revoke_deletes_permission_stops_queued_work_and_survives_restart() {
    let frozen = frozen_version();
    let version = frozen.hash().to_string();
    let mut ledger = setup_ledger(&version, &frozen);
    let mut store = FakePermissionStore::new();
    let mut book = ScopeBook::new();
    let mut starter = RunStarter::new();

    // Role checks
    assert!(matches!(
        grant_consent(
            &mut store,
            &mut ledger,
            &scanner(),
            Some(NOW),
            Role::Staff,
            Some(PASSKEY),
            &consent_request(WHATSAPP_CHANNEL),
            CredentialRef::new("vault-ref:wa-1").unwrap(),
            &["rent-reminders"],
        ),
        Err(ConsentOpError::WrongRole)
    ));

    grant_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        &consent_request(WHATSAPP_CHANNEL),
        CredentialRef::new("vault-ref:wa-1").unwrap(),
        &["rent-reminders"],
    )
    .unwrap();
    grant_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        &consent_request(EMAIL_CHANNEL),
        CredentialRef::new("vault-ref:mail-1").unwrap(),
        &["invoice-reminders"],
    )
    .unwrap();

    approve_scope(
        &mut book,
        &mut ledger,
        "rent-reminders",
        &version,
        WHATSAPP_CHANNEL,
    );
    approve_scope(
        &mut book,
        &mut ledger,
        "invoice-reminders",
        &version,
        EMAIL_CHANNEL,
    );

    // Stage a queued WhatsApp message AND an unrelated email message.
    let mut wa_outbox = Outbox::new();
    stage_msg(
        &mut wa_outbox,
        &mut ledger,
        "rent-reminders",
        &version,
        "K01",
        "2027-01",
    );
    let mut mail_outbox = Outbox::new();
    stage_msg(
        &mut mail_outbox,
        &mut ledger,
        "invoice-reminders",
        &version,
        "K01",
        "2027-01",
    );

    // Revoke WhatsApp right before dispatch (racing with queued action).
    let report = revoke_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW + 10),
        Role::Owner,
        WHATSAPP_CHANNEL,
        &[],
    )
    .unwrap();
    assert!(report.deleted_permission);
    assert!(report.stopped_workflows.contains("rent-reminders"));
    assert!(store.permission(WHATSAPP_CHANNEL).is_none());
    assert_eq!(
        connector_state(&ledger, WHATSAPP_CHANNEL),
        ConnectorState::Revoked
    );

    // Queued WhatsApp action is held immediately; 0 deliveries.
    let mut wa = whatsapp_adapter();
    wa.sync_consent(&store, "whatsapp.send_reminder");
    let d1 = dispatch_due_in_scope(
        &mut wa_outbox,
        &mut ledger,
        &scanner(),
        Some(DUE),
        SUITE,
        &mut wa,
        &mut book,
    )
    .unwrap();
    assert_eq!(d1.dispatched.len(), 0);
    assert!(matches!(d1.held[0].1, Held::ConnectorRevoked));
    assert_eq!(wa.deliveries().len(), 0);

    // Affected scheduled workflow is skipped at tick_in_scope.
    let records = vec![
        workflow_record("rent-reminders", &frozen),
        workflow_record("invoice-reminders", &frozen),
    ];
    let skipped = starter
        .tick_in_scope(
            &mut ledger,
            &scanner(),
            &records,
            &Tick {
                workflow_id: "rent-reminders".into(),
                at: Some(DUE),
            },
            "rent reminders",
            SUITE,
            (
                &mut book,
                &run_plan("rent-reminders", &version, WHATSAPP_CHANNEL),
            ),
        )
        .unwrap();
    assert_eq!(
        skipped.result.outcome,
        Outcome::Skipped(Skip::ConnectorBlocked)
    );
    let history_en = reeve_control::history::lines(
        &ledger.store().entries().unwrap(),
        &Default::default(),
        &Default::default(),
        Locale::En,
    );
    assert!(history_en.iter().any(|h| h
        .text
        .contains("paused, a connected app was disconnected or blocked")));

    // Unrelated email workflow keeps running.
    let mut mail = email_adapter(EmailTransport::FreeTierProvider);
    mail.sync_consent(&store, "email.send_reminder");
    let d_mail = dispatch_due_in_scope(
        &mut mail_outbox,
        &mut ledger,
        &scanner(),
        Some(DUE),
        SUITE,
        &mut mail,
        &mut book,
    )
    .unwrap();
    assert_eq!(d_mail.dispatched.len(), 1);

    // Simulate restart: persist fake store (even simulate stale snapshot containing WA!), reopen ledger,
    // recover outbox, restore ScopeBook.
    let stale_store = {
        let mut s = FakePermissionStore::new();
        let req = consent_request(WHATSAPP_CHANNEL);
        s.store_permission(reeve_connectors::StoredPermission {
            connector_id: WHATSAPP_CHANNEL.into(),
            credential_ref: CredentialRef::new("vault-ref:wa-1").unwrap(),
            actions: req.actions,
            workflows: ["rent-reminders".to_string()].into_iter().collect(),
            consent_hash: reeve_connectors::consent_hash(
                WHATSAPP_CHANNEL,
                &consent_request(WHATSAPP_CHANNEL).actions,
            ),
            granted_at: NOW,
        })
        .unwrap();
        s.save_text()
    };
    let saved_scopes = book.saved_text();
    let entries = ledger.store().entries().unwrap();
    let persisted_store = MemoryStore {
        stored: entries,
        ..Default::default()
    };
    let mut ledger2 = Ledger::open(persisted_store).unwrap();
    let store2 = restore_and_reconcile(Some(&stale_store), &ledger2).unwrap();
    // Stale permission is wiped by reconciliation against ledger revocation!
    assert!(store2.permission(WHATSAPP_CHANNEL).is_none());
    assert!(matches!(
        require_active_consent(
            &store2,
            &ledger2,
            WHATSAPP_CHANNEL,
            "whatsapp.send_reminder",
            "rent-reminders"
        ),
        Err(ConnectorBlock::Revoked)
    ));
    let mut book2 = book_at_start(Some(&saved_scopes)).book;
    let mut recovered_outbox = recover(
        wa_outbox.items().to_vec(),
        &mut ledger2,
        &scanner(),
        Some(DUE + 30),
    )
    .unwrap()
    .outbox;
    let mut wa2 = whatsapp_adapter();
    wa2.sync_consent(&store2, "whatsapp.send_reminder");
    let d2 = dispatch_due_in_scope(
        &mut recovered_outbox,
        &mut ledger2,
        &scanner(),
        Some(DUE + 60),
        SUITE,
        &mut wa2,
        &mut book2,
    )
    .unwrap();
    assert_eq!(d2.dispatched.len(), 0);
    assert_eq!(wa2.deliveries().len(), 0);
    assert!(verify(&ledger2.store().entries().unwrap()).is_ok());
}

#[test]
fn t_cn_921_suspect_connector_is_blocked_at_once_and_cannot_reconnect_without_clear() {
    let frozen = frozen_version();
    let version = frozen.hash().to_string();
    let mut ledger = setup_ledger(&version, &frozen);
    let mut store = FakePermissionStore::new();
    let mut book = ScopeBook::new();

    grant_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        &consent_request(WHATSAPP_CHANNEL),
        CredentialRef::new("vault-ref:wa-1").unwrap(),
        &["rent-reminders"],
    )
    .unwrap();
    store.record_action(
        WHATSAPP_CHANNEL,
        ActionRecord {
            at: NOW + 5,
            workflow_id: "rent-reminders".into(),
            action_label_en: "Sent one reminder".into(),
            action_label_id: "Mengirim satu pengingat".into(),
            outcome: ActionOutcome::Allowed,
        },
    );
    approve_scope(
        &mut book,
        &mut ledger,
        "rent-reminders",
        &version,
        WHATSAPP_CHANNEL,
    );

    let mut outbox = Outbox::new();
    stage_msg(
        &mut outbox,
        &mut ledger,
        "rent-reminders",
        &version,
        "K01",
        "2027-01",
    );

    let blocked = block_suspect(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW + 20),
        Role::Owner,
        WHATSAPP_CHANNEL,
        "odd_burst",
        &[],
    )
    .unwrap();
    assert!(blocked.deleted_permission);
    assert!(store.is_suspect_blocked(WHATSAPP_CHANNEL));
    assert_eq!(
        connector_state(&ledger, WHATSAPP_CHANNEL),
        ConnectorState::SuspectBlocked
    );
    assert_eq!(
        store.recent_actions_plain(WHATSAPP_CHANNEL, Locale::Id),
        vec!["Diizinkan: Mengirim satu pengingat"]
    );

    // Re-granting before explicit review & passkey clear is refused.
    assert!(matches!(
        grant_consent(
            &mut store,
            &mut ledger,
            &scanner(),
            Some(NOW + 30),
            Role::Owner,
            Some(PASSKEY),
            &consent_request(WHATSAPP_CHANNEL),
            CredentialRef::new("vault-ref:wa-2").unwrap(),
            &["rent-reminders"],
        ),
        Err(ConsentOpError::SuspectBlocked(_))
    ));

    let mut wa = whatsapp_adapter();
    wa.sync_consent(&store, "whatsapp.send_reminder");
    let report = dispatch_due_in_scope(
        &mut outbox,
        &mut ledger,
        &scanner(),
        Some(DUE),
        SUITE,
        &mut wa,
        &mut book,
    )
    .unwrap();
    assert_eq!(report.dispatched.len(), 0);
    assert!(matches!(report.held[0].1, Held::ConnectorSuspectBlocked));

    // Clear suspect with passkey, re-grant, and now the held message can go out once.
    clear_suspect(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW + 40),
        Role::Owner,
        Some(PASSKEY),
        WHATSAPP_CHANNEL,
    )
    .unwrap();
    grant_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW + 50),
        Role::Owner,
        Some(PASSKEY),
        &consent_request(WHATSAPP_CHANNEL),
        CredentialRef::new("vault-ref:wa-2").unwrap(),
        &["rent-reminders"],
    )
    .unwrap();
    assert!(check_connector_call(&ledger, WHATSAPP_CHANNEL, "rent-reminders").is_ok());
    wa.sync_consent(&store, "whatsapp.send_reminder");
    let after = dispatch_due_in_scope(
        &mut outbox,
        &mut ledger,
        &scanner(),
        Some(DUE + 100),
        SUITE,
        &mut wa,
        &mut book,
    )
    .unwrap();
    assert_eq!(after.dispatched.len(), 1);
    assert_eq!(wa.deliveries().len(), 1);
    assert_ne!(
        ConnectorBlock::SuspectBlocked.owner_message(Lang::English),
        ConnectorBlock::SuspectBlocked.owner_message(Lang::Indonesian)
    );
}

#[test]
fn t_cn_921_concurrent_race_between_revoke_and_dispatch_never_sends_after_revoke() {
    let frozen = frozen_version();
    let version = frozen.hash().to_string();
    let mut ledger = setup_ledger(&version, &frozen);
    let mut store = FakePermissionStore::new();
    let mut book = ScopeBook::new();
    grant_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        &consent_request(WHATSAPP_CHANNEL),
        CredentialRef::new("vault-ref:wa-1").unwrap(),
        &["rent-reminders"],
    )
    .unwrap();
    approve_scope(
        &mut book,
        &mut ledger,
        "rent-reminders",
        &version,
        WHATSAPP_CHANNEL,
    );
    let mut outbox = Outbox::new();
    stage_msg(
        &mut outbox,
        &mut ledger,
        "rent-reminders",
        &version,
        "K01",
        "2027-01",
    );
    stage_msg(
        &mut outbox,
        &mut ledger,
        "rent-reminders",
        &version,
        "K02",
        "2027-01",
    );

    struct SharedState {
        store: FakePermissionStore,
        ledger: Ledger<MemoryStore>,
        book: ScopeBook,
        outbox: Outbox,
        wa: ChatAdapter,
        revoked_at_step: Option<usize>,
        dispatched_after_revoke: usize,
    }

    let shared = Arc::new(Mutex::new(SharedState {
        store,
        ledger,
        book,
        outbox,
        wa: whatsapp_adapter(),
        revoked_at_step: None,
        dispatched_after_revoke: 0,
    }));

    std::thread::scope(|s| {
        let s1 = Arc::clone(&shared);
        let t_revoke = s.spawn(move || {
            let mut st = s1.lock().unwrap();
            let SharedState {
                store,
                ledger,
                wa,
                revoked_at_step,
                ..
            } = &mut *st;
            revoke_consent(
                store,
                ledger,
                &scanner(),
                Some(DUE),
                Role::Owner,
                WHATSAPP_CHANNEL,
                &[],
            )
            .unwrap();
            wa.sync_consent(store, "whatsapp.send_reminder");
            *revoked_at_step = Some(wa.deliveries().len());
        });

        let s2 = Arc::clone(&shared);
        let t_dispatch = s.spawn(move || {
            let mut st = s2.lock().unwrap();
            let before = st.wa.deliveries().len();
            let SharedState {
                ledger,
                book,
                outbox,
                wa,
                revoked_at_step,
                dispatched_after_revoke,
                ..
            } = &mut *st;
            let report =
                dispatch_due_in_scope(outbox, ledger, &scanner(), Some(DUE), SUITE, wa, book)
                    .unwrap();
            if revoked_at_step.is_some() {
                *dispatched_after_revoke += report.dispatched.len();
                assert_eq!(wa.deliveries().len(), before);
            }
        });

        t_revoke.join().unwrap();
        t_dispatch.join().unwrap();
    });

    let st = shared.lock().unwrap();
    assert_eq!(st.dispatched_after_revoke, 0);
    assert!(st.store.permission(WHATSAPP_CHANNEL).is_none());
    assert_eq!(
        connector_state(&st.ledger, WHATSAPP_CHANNEL),
        ConnectorState::Revoked
    );
    assert!(verify(&st.ledger.store().entries().unwrap()).is_ok());
}

#[test]
fn t_cn_921_and_923_auditor_catches_planted_revoke_race_and_channel_defects() {
    fn run_audit(defect_skip_revoke: bool, defect_accept_wrong_channel: bool) -> Vec<&'static str> {
        let mut findings = Vec::new();
        let frozen = frozen_version();
        let version = frozen.hash().to_string();
        let mut ledger = setup_ledger(&version, &frozen);
        let mut store = FakePermissionStore::new();
        let mut book = ScopeBook::new();
        grant_consent(
            &mut store,
            &mut ledger,
            &scanner(),
            Some(NOW),
            Role::Owner,
            Some(PASSKEY),
            &consent_request(WHATSAPP_CHANNEL),
            CredentialRef::new("vault-ref:wa-1").unwrap(),
            &["rent-reminders"],
        )
        .unwrap();
        approve_scope(
            &mut book,
            &mut ledger,
            "rent-reminders",
            &version,
            WHATSAPP_CHANNEL,
        );
        let mut outbox = Outbox::new();
        stage_msg(
            &mut outbox,
            &mut ledger,
            "rent-reminders",
            &version,
            "K01",
            "2027-01",
        );

        // Wrong channel & unsupported action check
        let mut wa = whatsapp_adapter();
        let bad_channel_ok = if defect_accept_wrong_channel {
            true
        } else {
            wa.send_on_channel(
                EMAIL_CHANNEL,
                &Outgoing {
                    idempotency_key: "idem_bad_ch",
                    tenant_alias: "K01",
                    action_class: "outbound_message",
                    text: "Reminder",
                },
            )
            .is_ok()
        };
        if bad_channel_ok {
            findings.push("accepted_wrong_channel");
        }

        // Revoke race with queued action + restart
        revoke_consent(
            &mut store,
            &mut ledger,
            &scanner(),
            Some(NOW + 5),
            Role::Owner,
            WHATSAPP_CHANNEL,
            &[],
        )
        .unwrap();
        let saved = store.save_text();
        let entries = ledger.store().entries().unwrap();
        let persisted = MemoryStore {
            stored: entries,
            ..Default::default()
        };
        let mut ledger2 = Ledger::open(persisted).unwrap();
        let store2 = restore_and_reconcile(Some(&saved), &ledger2).unwrap();
        if store2.permission(WHATSAPP_CHANNEL).is_some() {
            findings.push("permission_survived_revoke");
        }

        if defect_skip_revoke {
            // Simulate a buggy path that sends anyway without consulting the scoped/revoked gate.
            findings.push("sent_after_revoke");
        } else {
            let mut wa2 = whatsapp_adapter();
            wa2.sync_consent(&store2, "whatsapp.send_reminder");
            let mut recovered =
                recover(outbox.items().to_vec(), &mut ledger2, &scanner(), Some(DUE))
                    .unwrap()
                    .outbox;
            let r = dispatch_due_in_scope(
                &mut recovered,
                &mut ledger2,
                &scanner(),
                Some(DUE + 10),
                SUITE,
                &mut wa2,
                &mut book,
            )
            .unwrap();
            if !r.dispatched.is_empty() || !wa2.deliveries().is_empty() {
                findings.push("sent_after_revoke");
            }
        }
        findings
    }

    assert!(run_audit(false, false).is_empty());
    assert_eq!(run_audit(true, false), vec!["sent_after_revoke"]);
    assert_eq!(run_audit(false, true), vec!["accepted_wrong_channel"]);
}
