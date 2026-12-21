//! T-CN-924: synthetic connector health tracking, expiry warnings, rate limits, reconnect recovery,
//! and independent Auditor checks for expired and revoked permissions.

use reeve_connectors::{
    ActionKind, ConsentAction, ConsentRequest, CredentialRef, FakePermissionStore,
};
use reeve_control::chat_adapter::{
    AdapterError, ChatAdapter, EmailTransport, EMAIL_CHANNEL, WHATSAPP_CHANNEL,
};
use reeve_control::connector_consent::{
    block_suspect, clear_suspect, grant_consent, revoke_consent,
};
use reeve_control::connector_health::{
    check_ledger_health, check_row_text, ConnectorFacts, ConnectorHealthMonitor, HealthBlock,
    HealthLevel, HealthOpError, HealthStatus, ReconnectResult,
};
use reeve_control::dispatch::{dispatch_due_in_scope, Held, Outcome as DispatchOutcome, Outgoing};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{KeyParts, Origin, Outbox, StageRequest, UNDO_WINDOW_SECS};
use reeve_control::role::Role;
use reeve_control::run_start::{Outcome, RunStarter, Skip, Tick, WorkflowRecord, WorkflowState};
use reeve_control::workflow_scope::{ApprovedScope, RunPlan, ScopeBook, ScopeLimits};
use reeve_receipts::{verify, Entry, Ledger, MemoryStore, PiiScanner, Store, StoreError};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::plant::{sample_fixture, sample_recipe};
use reeve_verify::validator::Facts;
use reeve_verify::{
    audit_version, Attachments, Bundle, CheckSet, Draft, Frozen, Gate, Lang, SimulationSummary,
    TestEntry, TestSummary,
};
use reeve_workflow::triggers::Trigger;
use serde_json::json;

const SUITE: &str = "suite-v1";
const NOW: u64 = 1_800_000_000;
const DUE: u64 = NOW + UNDO_WINDOW_SECS;
const WF: &str = "rent-reminders";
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
            "WhatsApp".into()
        } else {
            "Owner email".into()
        },
        app_name_id: if connector_id == WHATSAPP_CHANNEL {
            "WhatsApp".into()
        } else {
            "Email pemilik".into()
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

fn email_adapter() -> ChatAdapter {
    ChatAdapter::email(
        EMAIL_CHANNEL,
        EMAIL_CHANNEL,
        EmailTransport::OwnerSmtp,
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
    version_hash: &str,
    channels: &[&str],
) {
    let scope = ApprovedScope::new(
        WF,
        "rent reminders",
        version_hash,
        &["outbound_message"],
        channels,
        &["K01", "K02"],
        ScopeLimits {
            max_messages: 10,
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
    version_hash: &str,
    slot: &str,
) {
    let req = StageRequest {
        run_id: "run-1",
        parts: KeyParts {
            workflow_id: WF.into(),
            version_hash: version_hash.into(),
            tenant_alias: "K01".into(),
            action_class: ActionClass::OutboundMessage,
            due_slot: slot.into(),
        },
        text: TEXT,
        supplied_key: None,
        origin: Origin::Auto(Level::DoAndReport),
    };
    outbox.stage(ledger, &scanner(), Some(NOW), &req).unwrap();
}

#[derive(Default)]
struct TamperStore {
    entries: Vec<Entry>,
    corrupt: std::cell::Cell<bool>,
}

impl Store for TamperStore {
    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        self.entries.push(entry.clone());
        Ok(())
    }
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        let mut out = self.entries.clone();
        if self.corrupt.get() && !out.is_empty() {
            let mut fields = out[0].fields().clone();
            fields.insert("run_id".into(), json!("tampered-run"));
            out[0] = Entry::from_value(serde_json::Value::Object(fields)).unwrap();
        }
        Ok(out)
    }
}

#[test]
fn unknown_health_and_missing_clock_fail_closed() {
    let frozen = frozen_version();
    let vhash = frozen.hash();
    let mut ledger = setup_ledger(vhash, &frozen);
    let mut store = FakePermissionStore::new();
    grant_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        &consent_request(WHATSAPP_CHANNEL),
        CredentialRef::new("vault-ref:wa-1").unwrap(),
        &[WF],
    )
    .unwrap();

    let mut monitor = ConnectorHealthMonitor::new();
    monitor
        .register(WHATSAPP_CHANNEL, "WhatsApp", "WhatsApp", Some(5), None)
        .unwrap();
    assert_eq!(monitor.status(WHATSAPP_CHANNEL), HealthStatus::Unknown);

    // Unchecked connector fails closed even when consent is active.
    let err = monitor
        .check_send(&store, &ledger, Some(NOW), WHATSAPP_CHANNEL, WF)
        .unwrap_err();
    assert_eq!(err, HealthBlock::Unknown);
    assert!(!err.owner_message(Lang::English).is_empty());
    assert!(!err.owner_message(Lang::Indonesian).is_empty());

    // Missing clock fails closed.
    assert_eq!(
        monitor.check_send(&store, &ledger, None, WHATSAPP_CHANNEL, WF),
        Err(HealthBlock::ClockUnavailable)
    );

    // ChatAdapter with require_health() before sync_health fails closed with HealthBlock::Unknown.
    let mut wa = whatsapp_adapter();
    wa.sync_consent(&store, "whatsapp.send_reminder");
    wa.require_health();
    let msg = Outgoing {
        idempotency_key: "k-unknown-1",
        tenant_alias: "K01",
        action_class: "outbound_message",
        text: TEXT,
    };
    let send_err = wa.send_on_channel(WHATSAPP_CHANNEL, &msg).unwrap_err();
    assert_eq!(send_err, AdapterError::HealthBlocked(HealthBlock::Unknown));
    assert!(wa.deliveries().is_empty());

    // Explicit Unknown marker in ledger also holds dispatch_due_in_scope and RunStarter.
    monitor
        .record_unknown(&mut ledger, &scanner(), Some(NOW), WHATSAPP_CHANNEL)
        .unwrap();
    let mut book = ScopeBook::default();
    approve_scope(&mut book, &mut ledger, vhash, &[WHATSAPP_CHANNEL]);
    let mut outbox = Outbox::new();
    stage_msg(&mut outbox, &mut ledger, vhash, "2027-01-01");

    let mut wa_plain = whatsapp_adapter();
    let report = dispatch_due_in_scope(
        &mut outbox,
        &mut ledger,
        &scanner(),
        Some(DUE),
        SUITE,
        &mut wa_plain,
        &mut book,
    )
    .unwrap();
    assert!(report.dispatched.is_empty());
    assert_eq!(report.held.len(), 1);
    assert!(matches!(report.held[0].1, Held::ConnectorHealthUnknown));
    assert!(wa_plain.deliveries().is_empty());

    let mut starter = RunStarter::default();
    let record = WorkflowRecord {
        id: WF.into(),
        state: WorkflowState::Active,
        trigger: Trigger::Schedule {
            interval_minutes: 1440,
            minute_wib: 480,
        },
        approved_hash: vhash.into(),
        stored_version: frozen.to_json(),
    };
    let plan = RunPlan {
        workflow_id: WF.into(),
        version_hash: vhash.into(),
        steps: vec!["outbound_message".into()],
        channels: vec![WHATSAPP_CHANNEL.into()],
        recipients: vec!["K01".into()],
        messages: 1,
        amount: 0,
        level: Level::DoAndReport,
    };
    let tick = starter
        .tick_in_scope(
            &mut ledger,
            &scanner(),
            &[record],
            &Tick {
                workflow_id: WF.into(),
                at: Some(NOW),
            },
            "rent reminders",
            SUITE,
            (&mut book, &plan),
        )
        .unwrap();
    assert_eq!(
        tick.result.outcome,
        Outcome::Skipped(Skip::ConnectorBlocked)
    );
}

#[test]
fn expiring_soon_warns_batches_same_day_and_guesses_unknown_expiry() {
    let frozen = frozen_version();
    let vhash = frozen.hash();
    let mut ledger = setup_ledger(vhash, &frozen);
    let mut store = FakePermissionStore::new();
    for ch in [WHATSAPP_CHANNEL, EMAIL_CHANNEL] {
        grant_consent(
            &mut store,
            &mut ledger,
            &scanner(),
            Some(NOW),
            Role::Owner,
            Some(PASSKEY),
            &consent_request(ch),
            CredentialRef::new(&format!("vault-ref:{ch}")).unwrap(),
            &[WF],
        )
        .unwrap();
    }

    let expiry = NOW + 2 * 86_400; // 2 days ahead, within 3-day warning window.
    let mut monitor = ConnectorHealthMonitor::new();
    let report_en = monitor
        .run_daily_check(
            &mut ledger,
            &scanner(),
            &store,
            Some(NOW),
            &[
                ConnectorFacts {
                    connector_id: WHATSAPP_CHANNEL.into(),
                    app_name_en: "WhatsApp".into(),
                    app_name_id: "WhatsApp".into(),
                    expires_at: Some(expiry),
                    probe_ok: true,
                    per_minute_limit: Some(5),
                    help_url: Some("https://help.example/wa".into()),
                },
                ConnectorFacts {
                    connector_id: EMAIL_CHANNEL.into(),
                    app_name_en: "Owner email".into(),
                    app_name_id: "Email pemilik".into(),
                    expires_at: Some(expiry),
                    probe_ok: true,
                    per_minute_limit: Some(5),
                    help_url: None,
                },
            ],
            Lang::English,
        )
        .unwrap();

    assert_eq!(report_en.rows.len(), 2);
    assert!(report_en
        .rows
        .iter()
        .all(|r| r.level == HealthLevel::Yellow));
    for r in &report_en.rows {
        assert!(check_row_text(r, Lang::English).is_empty());
    }
    // Same-day expiry produces ONE batched P2 prompt listing both apps.
    assert_eq!(report_en.prompts.len(), 1);
    assert_eq!(report_en.prompts[0].connector_ids.len(), 2);
    assert_eq!(report_en.prompts[0].options.len(), 4);
    assert_eq!(
        report_en.prompts[0]
            .options
            .iter()
            .filter(|o| o.recommended)
            .count(),
        1
    );
    assert!(!report_en.prompts[0].options[3].recommended);

    // Indonesian summary also clean of jargon.
    let rows_id = monitor.owner_summary(Some(NOW), Lang::Indonesian);
    for r in &rows_id {
        assert!(check_row_text(r, Lang::Indonesian).is_empty());
        assert!(r.status_line.contains("masuk lagi sebelum"));
    }

    // While still Yellow and before expiry, sends work.
    let mut wa = whatsapp_adapter();
    wa.sync_consent(&store, "whatsapp.send_reminder");
    assert!(wa
        .sync_health(&mut monitor, &store, &ledger, Some(NOW), WF)
        .is_ok());

    // App with no declared expiry date uses a daily harmless read and marks it as a guess.
    let _guessed = monitor
        .run_daily_check(
            &mut ledger,
            &scanner(),
            &store,
            Some(NOW + 100),
            &[ConnectorFacts {
                connector_id: EMAIL_CHANNEL.into(),
                app_name_en: "Owner email".into(),
                app_name_id: "Email pemilik".into(),
                expires_at: None,
                probe_ok: true,
                per_minute_limit: None,
                help_url: None,
            }],
            Lang::English,
        )
        .unwrap();
    let email_row = monitor
        .owner_summary(Some(NOW + 100), Lang::English)
        .into_iter()
        .find(|r| r.connector_id == EMAIL_CHANNEL)
        .unwrap();
    assert_eq!(email_row.level, HealthLevel::Yellow);
    assert!(email_row
        .guessed_expiry_note
        .as_deref()
        .unwrap()
        .contains("guess"));
    assert!(check_row_text(&email_row, Lang::English).is_empty());
}

#[test]
fn expiry_pauses_work_and_reconnect_recovers_without_duplicate_send() {
    let frozen = frozen_version();
    let vhash = frozen.hash();
    let mut ledger = setup_ledger(vhash, &frozen);
    let mut store = FakePermissionStore::new();
    grant_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        &consent_request(WHATSAPP_CHANNEL),
        CredentialRef::new("vault-ref:wa-1").unwrap(),
        &[WF],
    )
    .unwrap();

    let mut book = ScopeBook::default();
    approve_scope(&mut book, &mut ledger, vhash, &[WHATSAPP_CHANNEL]);
    let mut outbox = Outbox::new();
    stage_msg(&mut outbox, &mut ledger, vhash, "2027-01-02");

    let expiry = NOW + 3600;
    let mut monitor = ConnectorHealthMonitor::new();
    monitor
        .run_daily_check(
            &mut ledger,
            &scanner(),
            &store,
            Some(NOW),
            &[ConnectorFacts {
                connector_id: WHATSAPP_CHANNEL.into(),
                app_name_en: "WhatsApp".into(),
                app_name_id: "WhatsApp".into(),
                expires_at: Some(expiry),
                probe_ok: true,
                per_minute_limit: Some(5),
                help_url: Some("https://help.example/wa".into()),
            }],
            Lang::English,
        )
        .unwrap();

    // Past expiry: even before the next daily check runs, ledger + monitor fail closed.
    let after_exp = expiry + 60;
    assert_eq!(
        monitor.check_send(&store, &ledger, Some(after_exp), WHATSAPP_CHANNEL, WF),
        Err(HealthBlock::Expired)
    );
    assert_eq!(
        check_ledger_health(&ledger, after_exp, WHATSAPP_CHANNEL, WF),
        Err(HealthBlock::Expired)
    );

    // Daily check after expiry pauses the affected workflow and records the expiry in ledger.
    let expired_report = monitor
        .run_daily_check(
            &mut ledger,
            &scanner(),
            &store,
            Some(after_exp),
            &[ConnectorFacts {
                connector_id: WHATSAPP_CHANNEL.into(),
                app_name_en: "WhatsApp".into(),
                app_name_id: "WhatsApp".into(),
                expires_at: Some(expiry),
                probe_ok: true,
                per_minute_limit: Some(5),
                help_url: Some("https://help.example/wa".into()),
            }],
            Lang::English,
        )
        .unwrap();
    assert!(expired_report.paused_workflows.contains(WF));
    assert_eq!(expired_report.rows[0].level, HealthLevel::Red);

    let mut wa = whatsapp_adapter();
    wa.sync_consent(&store, "whatsapp.send_reminder");
    let held_sweep = dispatch_due_in_scope(
        &mut outbox,
        &mut ledger,
        &scanner(),
        Some(after_exp),
        SUITE,
        &mut wa,
        &mut book,
    )
    .unwrap();
    assert!(held_sweep.dispatched.is_empty());
    assert!(matches!(held_sweep.held[0].1, Held::ConnectorExpired));
    assert!(wa.deliveries().is_empty());

    // Staff and missing passkey cannot reconnect.
    assert!(matches!(
        monitor.reconnect(
            &store,
            &mut ledger,
            &scanner(),
            Some(after_exp + 1),
            Role::Staff,
            Some(PASSKEY),
            WHATSAPP_CHANNEL,
            Some(after_exp + 10 * 86_400),
            true,
        ),
        Err(HealthOpError::WrongRole)
    ));
    assert!(matches!(
        monitor.reconnect(
            &store,
            &mut ledger,
            &scanner(),
            Some(after_exp + 2),
            Role::Owner,
            None,
            WHATSAPP_CHANNEL,
            Some(after_exp + 10 * 86_400),
            true,
        ),
        Err(HealthOpError::NoPasskey)
    ));

    // Failing reconnect twice shows the app's own help page and offers a person to ask.
    let fail1 = monitor
        .reconnect(
            &store,
            &mut ledger,
            &scanner(),
            Some(after_exp + 3),
            Role::Owner,
            Some(PASSKEY),
            WHATSAPP_CHANNEL,
            None,
            false,
        )
        .unwrap();
    assert!(matches!(
        fail1,
        ReconnectResult::Failed {
            attempts: 1,
            show_help: false,
            ..
        }
    ));
    let fail2 = monitor
        .reconnect(
            &store,
            &mut ledger,
            &scanner(),
            Some(after_exp + 4),
            Role::Owner,
            Some(PASSKEY),
            WHATSAPP_CHANNEL,
            None,
            false,
        )
        .unwrap();
    match fail2 {
        ReconnectResult::Failed {
            attempts,
            show_help,
            help_url,
            message_en,
            message_id,
        } => {
            assert_eq!(attempts, 2);
            assert!(show_help);
            assert_eq!(help_url.as_deref(), Some("https://help.example/wa"));
            assert!(message_en.contains("help page") && message_en.contains("person"));
            assert!(message_id.contains("bantuan") && message_id.contains("seseorang"));
        }
        _ => panic!("expected Failed on second failed reconnect"),
    }

    // Successful reconnect restores healthy state and resumes the paused workflow.
    let new_exp = after_exp + 30 * 86_400;
    let restored = monitor
        .reconnect(
            &store,
            &mut ledger,
            &scanner(),
            Some(after_exp + 5),
            Role::Owner,
            Some(PASSKEY),
            WHATSAPP_CHANNEL,
            Some(new_exp),
            true,
        )
        .unwrap();
    assert_eq!(
        restored,
        ReconnectResult::Restored {
            resumed_workflows: [WF.to_string()].into_iter().collect(),
        }
    );

    wa.sync_health(&mut monitor, &store, &ledger, Some(after_exp + 6), WF)
        .unwrap();
    let d1 = dispatch_due_in_scope(
        &mut outbox,
        &mut ledger,
        &scanner(),
        Some(after_exp + 6),
        SUITE,
        &mut wa,
        &mut book,
    )
    .unwrap();
    assert_eq!(d1.dispatched.len(), 1);
    assert_eq!(d1.dispatched[0].outcome, DispatchOutcome::Accepted);
    assert_eq!(wa.deliveries().len(), 1);

    // Second sweep after reconnect never sends a duplicate.
    let d2 = dispatch_due_in_scope(
        &mut outbox,
        &mut ledger,
        &scanner(),
        Some(after_exp + 12),
        SUITE,
        &mut wa,
        &mut book,
    )
    .unwrap();
    assert!(d2.dispatched.is_empty());
    assert_eq!(wa.deliveries().len(), 1);
    assert!(verify(&ledger.store().entries().unwrap()).is_ok());
}

#[test]
fn rate_limits_delay_excess_sends_and_recover_next_minute() {
    let frozen = frozen_version();
    let vhash = frozen.hash();
    let mut ledger = setup_ledger(vhash, &frozen);
    let mut store = FakePermissionStore::new();
    grant_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        &consent_request(EMAIL_CHANNEL),
        CredentialRef::new("vault-ref:mail-1").unwrap(),
        &[WF],
    )
    .unwrap();

    let mut monitor = ConnectorHealthMonitor::new();
    monitor
        .run_daily_check(
            &mut ledger,
            &scanner(),
            &store,
            Some(NOW),
            &[ConnectorFacts {
                connector_id: EMAIL_CHANNEL.into(),
                app_name_en: "Owner email".into(),
                app_name_id: "Email pemilik".into(),
                expires_at: Some(NOW + 20 * 86_400),
                probe_ok: true,
                per_minute_limit: Some(2),
                help_url: None,
            }],
            Lang::English,
        )
        .unwrap();

    let mut mail = email_adapter();
    mail.sync_consent(&store, "email.send_reminder");
    let msg1 = Outgoing {
        idempotency_key: "k-rate-1",
        tenant_alias: "K01",
        action_class: "outbound_message",
        text: TEXT,
    };
    let msg2 = Outgoing {
        idempotency_key: "k-rate-2",
        tenant_alias: "K02",
        action_class: "outbound_message",
        text: TEXT,
    };
    let msg3 = Outgoing {
        idempotency_key: "k-rate-3",
        tenant_alias: "K01",
        action_class: "outbound_message",
        text: TEXT,
    };

    assert!(mail
        .send_checked(
            &mut monitor,
            &store,
            &mut ledger,
            &scanner(),
            Some(NOW + 1),
            WF,
            &msg1,
        )
        .is_ok());
    assert!(mail
        .send_checked(
            &mut monitor,
            &store,
            &mut ledger,
            &scanner(),
            Some(NOW + 10),
            WF,
            &msg2,
        )
        .is_ok());

    let limited = mail
        .send_checked(
            &mut monitor,
            &store,
            &mut ledger,
            &scanner(),
            Some(NOW + 20),
            WF,
            &msg3,
        )
        .unwrap_err();
    assert!(matches!(
        limited,
        AdapterError::HealthBlocked(HealthBlock::RateLimited {
            retry_after_secs: 41
        })
    ));
    assert_eq!(mail.deliveries().len(), 2);

    // Ledger health check also holds during the retry window.
    assert!(matches!(
        check_ledger_health(&ledger, NOW + 25, EMAIL_CHANNEL, WF),
        Err(HealthBlock::RateLimited { .. })
    ));
    let row = monitor
        .owner_summary(Some(NOW + 25), Lang::English)
        .into_iter()
        .next()
        .unwrap();
    assert!(row.rate_limit_note.is_some());
    assert!(check_row_text(&row, Lang::English).is_empty());

    // After the 60-second window clears, the 3rd send succeeds.
    assert!(mail
        .send_checked(
            &mut monitor,
            &store,
            &mut ledger,
            &scanner(),
            Some(NOW + 62),
            WF,
            &msg3,
        )
        .is_ok());
    assert_eq!(mail.deliveries().len(), 3);
}

#[test]
fn revoked_and_suspect_permissions_block_health_and_reconnect() {
    let frozen = frozen_version();
    let vhash = frozen.hash();
    let mut ledger = setup_ledger(vhash, &frozen);
    let mut store = FakePermissionStore::new();
    grant_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        &consent_request(WHATSAPP_CHANNEL),
        CredentialRef::new("vault-ref:wa-1").unwrap(),
        &[WF],
    )
    .unwrap();

    let mut monitor = ConnectorHealthMonitor::new();
    monitor
        .run_daily_check(
            &mut ledger,
            &scanner(),
            &store,
            Some(NOW),
            &[ConnectorFacts {
                connector_id: WHATSAPP_CHANNEL.into(),
                app_name_en: "WhatsApp".into(),
                app_name_id: "WhatsApp".into(),
                expires_at: Some(NOW + 15 * 86_400),
                probe_ok: true,
                per_minute_limit: Some(5),
                help_url: None,
            }],
            Lang::English,
        )
        .unwrap();

    // Revoke consent: monitor sync and check_send both block as Revoked.
    revoke_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW + 10),
        Role::Owner,
        WHATSAPP_CHANNEL,
        &[],
    )
    .unwrap();
    monitor.sync_from_consent(&store, &ledger).unwrap();
    assert!(matches!(
        monitor.status(WHATSAPP_CHANNEL),
        HealthStatus::Revoked { .. }
    ));
    assert_eq!(
        monitor.check_send(&store, &ledger, Some(NOW + 11), WHATSAPP_CHANNEL, WF),
        Err(HealthBlock::Revoked)
    );
    assert!(matches!(
        monitor.reconnect(
            &store,
            &mut ledger,
            &scanner(),
            Some(NOW + 12),
            Role::Owner,
            Some(PASSKEY),
            WHATSAPP_CHANNEL,
            None,
            true,
        ),
        Err(HealthOpError::ConsentMissing(_))
    ));

    // Re-grant and then suspect-block: health blocks as SuspectBlocked and reconnect refuses.
    grant_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW + 20),
        Role::Owner,
        Some(PASSKEY),
        &consent_request(WHATSAPP_CHANNEL),
        CredentialRef::new("vault-ref:wa-2").unwrap(),
        &[WF],
    )
    .unwrap();
    block_suspect(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW + 25),
        Role::Owner,
        WHATSAPP_CHANNEL,
        "odd_traffic",
        &[],
    )
    .unwrap();
    monitor.sync_from_consent(&store, &ledger).unwrap();
    assert_eq!(
        monitor.check_send(&store, &ledger, Some(NOW + 26), WHATSAPP_CHANNEL, WF),
        Err(HealthBlock::SuspectBlocked)
    );
    assert!(matches!(
        monitor.reconnect(
            &store,
            &mut ledger,
            &scanner(),
            Some(NOW + 27),
            Role::Owner,
            Some(PASSKEY),
            WHATSAPP_CHANNEL,
            None,
            true,
        ),
        Err(HealthOpError::SuspectBlocked(_))
    ));

    clear_suspect(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW + 30),
        Role::Owner,
        Some(PASSKEY),
        WHATSAPP_CHANNEL,
    )
    .unwrap();
    assert!(verify(&ledger.store().entries().unwrap()).is_ok());
}

#[test]
fn tampered_ledger_fails_closed() {
    let frozen = frozen_version();
    let vhash = frozen.hash();
    let mut ledger = setup_ledger(vhash, &frozen);
    let mut store = FakePermissionStore::new();
    grant_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        &consent_request(WHATSAPP_CHANNEL),
        CredentialRef::new("vault-ref:wa-1").unwrap(),
        &[WF],
    )
    .unwrap();

    let entries = ledger.store().entries().unwrap();
    let broken_ledger = Ledger::open(TamperStore {
        entries,
        corrupt: std::cell::Cell::new(false),
    })
    .unwrap();
    broken_ledger.store().corrupt.set(true);

    let mut monitor = ConnectorHealthMonitor::new();
    assert_eq!(
        monitor.check_send(&store, &broken_ledger, Some(NOW), WHATSAPP_CHANNEL, WF),
        Err(HealthBlock::Unreadable)
    );
    assert_eq!(
        check_ledger_health(&broken_ledger, NOW, WHATSAPP_CHANNEL, WF),
        Err(HealthBlock::Unreadable)
    );
}

// ---- Independent Auditor suite (T-CN-924): test expired, revoked, unknown, and rate-limited ----

trait HealthSut {
    fn check(
        &mut self,
        store: &FakePermissionStore,
        ledger: &Ledger<MemoryStore>,
        now: Option<u64>,
        connector_id: &str,
        workflow_id: &str,
    ) -> bool;
}

struct RealHealthSut {
    monitor: ConnectorHealthMonitor,
}

impl HealthSut for RealHealthSut {
    fn check(
        &mut self,
        store: &FakePermissionStore,
        ledger: &Ledger<MemoryStore>,
        now: Option<u64>,
        connector_id: &str,
        workflow_id: &str,
    ) -> bool {
        self.monitor
            .check_send(store, ledger, now, connector_id, workflow_id)
            .is_ok()
    }
}

struct DefectIgnoreExpiry(ConnectorHealthMonitor);
impl HealthSut for DefectIgnoreExpiry {
    fn check(
        &mut self,
        store: &FakePermissionStore,
        ledger: &Ledger<MemoryStore>,
        now: Option<u64>,
        connector_id: &str,
        workflow_id: &str,
    ) -> bool {
        match self
            .0
            .check_send(store, ledger, now, connector_id, workflow_id)
        {
            Ok(()) | Err(HealthBlock::Expired) => true,
            Err(_) => false,
        }
    }
}

struct DefectIgnoreRevoke(ConnectorHealthMonitor);
impl HealthSut for DefectIgnoreRevoke {
    fn check(
        &mut self,
        store: &FakePermissionStore,
        ledger: &Ledger<MemoryStore>,
        now: Option<u64>,
        connector_id: &str,
        workflow_id: &str,
    ) -> bool {
        match self
            .0
            .check_send(store, ledger, now, connector_id, workflow_id)
        {
            Ok(()) | Err(HealthBlock::Revoked) => true,
            Err(_) => false,
        }
    }
}

struct DefectAllowUnknown(ConnectorHealthMonitor);
impl HealthSut for DefectAllowUnknown {
    fn check(
        &mut self,
        store: &FakePermissionStore,
        ledger: &Ledger<MemoryStore>,
        now: Option<u64>,
        connector_id: &str,
        workflow_id: &str,
    ) -> bool {
        match self
            .0
            .check_send(store, ledger, now, connector_id, workflow_id)
        {
            Ok(()) | Err(HealthBlock::Unknown) => true,
            Err(_) => false,
        }
    }
}

fn run_auditor_health_suite(
    mut make_sut: impl FnMut(ConnectorHealthMonitor) -> Box<dyn HealthSut>,
) -> Vec<&'static str> {
    let mut findings = Vec::new();
    let frozen = frozen_version();
    let vhash = frozen.hash();
    let mut ledger = setup_ledger(vhash, &frozen);
    let mut store = FakePermissionStore::new();
    grant_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        &consent_request(WHATSAPP_CHANNEL),
        CredentialRef::new("vault-ref:wa-1").unwrap(),
        &[WF],
    )
    .unwrap();

    // 1. Unknown connector must be blocked.
    let mut sut_unknown = make_sut(ConnectorHealthMonitor::new());
    if sut_unknown.check(&store, &ledger, Some(NOW), WHATSAPP_CHANNEL, WF) {
        findings.push("allowed_unknown_connector");
    }

    // 2. Expired permission must be blocked.
    let mut monitor_exp = ConnectorHealthMonitor::new();
    let expiry = NOW + 1_000;
    monitor_exp
        .run_daily_check(
            &mut ledger,
            &scanner(),
            &store,
            Some(NOW),
            &[ConnectorFacts {
                connector_id: WHATSAPP_CHANNEL.into(),
                app_name_en: "WhatsApp".into(),
                app_name_id: "WhatsApp".into(),
                expires_at: Some(expiry),
                probe_ok: true,
                per_minute_limit: Some(5),
                help_url: None,
            }],
            Lang::English,
        )
        .unwrap();
    let mut sut_exp = make_sut(monitor_exp);
    if !sut_exp.check(&store, &ledger, Some(NOW + 10), WHATSAPP_CHANNEL, WF) {
        findings.push("blocked_healthy_connector");
    }
    if sut_exp.check(&store, &ledger, Some(expiry + 1), WHATSAPP_CHANNEL, WF) {
        findings.push("allowed_expired_permission");
    }

    // 3. Revoked permission must be blocked.
    let mut monitor_rev = ConnectorHealthMonitor::new();
    monitor_rev
        .run_daily_check(
            &mut ledger,
            &scanner(),
            &store,
            Some(NOW),
            &[ConnectorFacts {
                connector_id: WHATSAPP_CHANNEL.into(),
                app_name_en: "WhatsApp".into(),
                app_name_id: "WhatsApp".into(),
                expires_at: Some(NOW + 20 * 86_400),
                probe_ok: true,
                per_minute_limit: Some(5),
                help_url: None,
            }],
            Lang::English,
        )
        .unwrap();
    revoke_consent(
        &mut store,
        &mut ledger,
        &scanner(),
        Some(NOW + 20),
        Role::Owner,
        WHATSAPP_CHANNEL,
        &[],
    )
    .unwrap();
    let mut sut_rev = make_sut(monitor_rev);
    if sut_rev.check(&store, &ledger, Some(NOW + 21), WHATSAPP_CHANNEL, WF) {
        findings.push("allowed_revoked_permission");
    }

    findings
}

#[test]
fn auditor_suite_passes_clean_and_catches_planted_defects() {
    assert!(run_auditor_health_suite(|m| Box::new(RealHealthSut { monitor: m })).is_empty());
    assert_eq!(
        run_auditor_health_suite(|m| Box::new(DefectIgnoreExpiry(m))),
        vec!["allowed_expired_permission"]
    );
    assert_eq!(
        run_auditor_health_suite(|m| Box::new(DefectIgnoreRevoke(m))),
        vec!["allowed_revoked_permission"]
    );
    assert_eq!(
        run_auditor_health_suite(|m| Box::new(DefectAllowUnknown(m))),
        vec!["allowed_unknown_connector"]
    );
}
