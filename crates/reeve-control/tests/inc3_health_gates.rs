//! Independent health audit of run and dispatch boundaries.
use reeve_connectors::{
    ActionKind, ConsentAction, ConsentRequest, CredentialRef, FakePermissionStore,
};
use reeve_control::chat_adapter::{ChatAdapter, WHATSAPP_CHANNEL};
use reeve_control::connector_consent::grant_consent;
use reeve_control::connector_health::ConnectorHealthMonitor;
use reeve_control::dispatch::{dispatch_due_in_scope, Outgoing};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{KeyParts, Origin, Outbox, StageRequest, UNDO_WINDOW_SECS};
use reeve_control::role::Role;
use reeve_control::run_start::{Outcome, RunStarter, Tick, WorkflowRecord, WorkflowState};
use reeve_control::workflow_scope::{ApprovedScope, RunPlan, ScopeBook, ScopeLimits};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::plant::{sample_fixture, sample_recipe};
use reeve_verify::validator::Facts;
use reeve_verify::{
    audit_version, Attachments, Bundle, CheckSet, Draft, Frozen, Gate, SimulationSummary,
    TestEntry, TestSummary,
};
use reeve_workflow::triggers::Trigger;
use serde_json::json;
const SUITE: &str = "suite-v1";
const NOW: u64 = 1_800_000_000;
const DUE: u64 = NOW + UNDO_WINDOW_SECS;
const WF: &str = "practice-flow";
const TEXT: &str = "Reminder for case K01. Dibuat dengan bantuan AI.";
const PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "practice",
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

#[test]
fn unknown_health_blocks_both_run_and_dispatch() {
    let frozen = frozen_version();
    let hash = frozen.hash();
    let mut ledger = setup_ledger(hash, &frozen);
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
    let mut health = ConnectorHealthMonitor::new();
    health
        .register(WHATSAPP_CHANNEL, "WhatsApp", "WhatsApp", None, None)
        .unwrap();
    let mut guarded = whatsapp_adapter();
    guarded.sync_consent(&store, "whatsapp.send_reminder");
    guarded.require_health();
    let outgoing = Outgoing {
        idempotency_key: "practice",
        tenant_alias: "K01",
        action_class: "outbound_message",
        text: TEXT,
    };
    assert!(guarded
        .send_on_channel(WHATSAPP_CHANNEL, &outgoing)
        .is_err());
    assert!(guarded.deliveries().is_empty());
    health
        .record_unknown(&mut ledger, &scanner(), Some(NOW), WHATSAPP_CHANNEL)
        .unwrap();
    let mut book = ScopeBook::new();
    approve_scope(&mut book, &mut ledger, hash, &[WHATSAPP_CHANNEL]);
    let record = WorkflowRecord {
        id: WF.into(),
        state: WorkflowState::Active,
        trigger: Trigger::Schedule {
            interval_minutes: 1440,
            minute_wib: 480,
        },
        approved_hash: hash.into(),
        stored_version: frozen.to_json(),
    };
    let plan = RunPlan {
        workflow_id: WF.into(),
        version_hash: hash.into(),
        steps: vec!["outbound_message".into()],
        channels: vec![WHATSAPP_CHANNEL.into()],
        recipients: vec!["K01".into()],
        messages: 1,
        amount: 0,
        level: Level::DoAndReport,
    };
    let result = RunStarter::new()
        .tick_in_scope(
            &mut ledger,
            &scanner(),
            &[record],
            &Tick {
                workflow_id: WF.into(),
                at: Some(NOW),
            },
            "practice",
            SUITE,
            (&mut book, &plan),
        )
        .unwrap();
    assert!(
        !matches!(result.result.outcome, Outcome::Started { .. }),
        "unhealthy connector started a run"
    );
    let mut outbox = Outbox::new();
    stage_msg(&mut outbox, &mut ledger, hash, "2027-01-01");
    let mut adapter = whatsapp_adapter();
    adapter.sync_consent(&store, "whatsapp.send_reminder");
    let report = dispatch_due_in_scope(
        &mut outbox,
        &mut ledger,
        &scanner(),
        Some(DUE),
        SUITE,
        &mut adapter,
        &mut book,
    )
    .unwrap();
    assert!(
        report.dispatched.is_empty(),
        "unhealthy connector dispatched"
    );
    assert!(
        adapter.deliveries().is_empty(),
        "unhealthy connector delivered"
    );
    assert_eq!(report.held.len(), 1);
}
