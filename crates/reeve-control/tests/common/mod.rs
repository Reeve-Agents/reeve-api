//! Shared test helper for the scoped sweep (T-CT-014, BR-031).
//!
//! Production sends only through `dispatch_due_in_scope`. The sweep tests in this folder are about
//! other rules (the undo window, crashes, unknown answers, the pause), so they need an approved
//! scope that simply covers what they staged. [`sweep_in_covering_scope`] builds that scope from
//! the outbox, has the (fake) owner approve it once in the ledger, and runs the scoped sweep.
//! Every value is invented. The mock passkey is a fake name, never a real credential.
#![allow(dead_code)]

pub mod restart;

use reeve_control::dispatch::{
    dispatch_due_in_scope, Connector, DispatchError, DispatchReport, Outgoing, SendFailure,
};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::limits::Level;
use reeve_control::outbox::{class_name, Outbox};
use reeve_control::role::Role;
use reeve_control::run_start::StartError;
use reeve_control::run_start::{RunStarter, Tick, TickResult, WorkflowRecord};
use reeve_control::schedule::{Scheduler, ScopeGate, SlotResult};
use reeve_control::workflow_scope::{
    ApprovedScope, MessagePlan, RunPlan, ScopeBook, ScopeLimits, ScopeProof,
};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use std::collections::BTreeMap;

const FAKE_PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-fake-1",
};

/// One scope per workflow, wide enough for every message now in the outbox.
pub fn covering_scopes(outbox: &Outbox, channel: &str) -> Vec<ApprovedScope> {
    let mut by_workflow: BTreeMap<String, ApprovedScope> = BTreeMap::new();
    for item in outbox.items() {
        let p = &item.parts;
        let scope = by_workflow.entry(p.workflow_id.clone()).or_insert_with(|| {
            ApprovedScope::new(
                &p.workflow_id,
                "test messages",
                &p.version_hash,
                &[],
                &[channel],
                &[],
                ScopeLimits {
                    max_messages: u32::MAX,
                    max_amount: 0,
                    max_level: Level::Do,
                },
            )
        });
        scope.steps.insert(class_name(p.action_class).to_string());
        scope.recipients.insert(p.tenant_alias.clone());
    }
    by_workflow.into_values().collect()
}

fn approved_in_ledger<S: Store>(ledger: &Ledger<S>, scope: &ApprovedScope) -> bool {
    let hash = scope.hash();
    ledger.store().entries().is_ok_and(|entries| {
        entries.iter().any(|e| {
            let f = e.fields();
            f.get("kind").and_then(|v| v.as_str()) == Some("approval")
                && f.get("receipt_hash").and_then(|v| v.as_str()) == Some(hash.as_str())
        })
    })
}

/// Fill a book with the covering scopes. An approval already in the ledger is only loaded; a new
/// one is written once. If the approval cannot be written, the scope stays out of the book and
/// the sweep holds the item as not approved (fail closed).
pub fn covering_book<S: Store>(
    outbox: &Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    channel: &str,
) -> ScopeBook {
    let mut book = ScopeBook::new();
    // With no clock nothing is approved and the sweep itself reports the missing clock.
    if now.is_none() {
        return book;
    }
    for scope in covering_scopes(outbox, channel) {
        if approved_in_ledger(ledger, &scope) {
            book.load(scope);
        } else {
            let _ = book.approve(ledger, scanner, now, Role::Owner, Some(FAKE_PASSKEY), scope);
        }
    }
    book
}

/// The scoped sweep, with an approved scope that covers the whole outbox. The owner's approval is
/// written once per distinct scope. A test that breaks the store on purpose calls
/// [`covering_book`] first, while the store still works.
pub fn sweep_in_covering_scope<S: Store, C: Connector>(
    outbox: &mut Outbox,
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    expected_suite_version: &str,
    connector: &mut C,
) -> Result<DispatchReport, DispatchError> {
    let mut book = covering_book(outbox, ledger, scanner, now, connector.channel());
    dispatch_due_in_scope(
        outbox,
        ledger,
        scanner,
        now,
        expected_suite_version,
        connector,
        &mut book,
    )
}

/// The one step, channel and person every covered scheduled run uses in these tests.
const RUN_STEP: &str = "send_reminder";
const RUN_CHANNEL: &str = "whatsapp";
const RUN_PERSON: &str = "tenant-1";

/// What a scheduled run of this workflow is about to do in these tests: one reminder.
pub fn one_reminder_plan(workflow_id: &str, version_hash: &str) -> RunPlan {
    RunPlan {
        workflow_id: workflow_id.to_string(),
        version_hash: version_hash.to_string(),
        steps: vec![RUN_STEP.to_string()],
        channels: vec![RUN_CHANNEL.to_string()],
        recipients: vec![RUN_PERSON.to_string()],
        messages: 1,
        amount: 0,
        level: Level::DoAndReport,
    }
}

/// A book whose scopes cover exactly one reminder for each record. The fake owner approves each
/// scope once in the ledger; an approval already there is only loaded. If the approval cannot be
/// written the scope stays out of the book and the run is refused as not approved (fail closed).
pub fn reminder_book<S: Store>(
    ledger: &mut Ledger<S>,
    scanner: &PiiScanner,
    now: Option<u64>,
    records: &[WorkflowRecord],
) -> ScopeBook {
    let mut book = ScopeBook::new();
    if now.is_none() {
        return book;
    }
    for rec in records {
        let scope = ApprovedScope::new(
            &rec.id,
            "test reminders",
            &rec.approved_hash,
            &[RUN_STEP],
            &[RUN_CHANNEL],
            &[RUN_PERSON],
            ScopeLimits {
                max_messages: 1,
                max_amount: 0,
                max_level: Level::DoAndReport,
            },
        );
        if approved_in_ledger(ledger, &scope) {
            book.load(scope);
        } else {
            let _ = book.approve(ledger, scanner, now, Role::Owner, Some(FAKE_PASSKEY), scope);
        }
    }
    book
}

/// Scheduler and run starter ticks, inside an approved scope that covers one reminder per record.
/// Production has no tick without a scope check; the tests about other rules use these.
pub trait CoveredTick {
    fn tick_covered<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        records: &[WorkflowRecord],
        now: Option<u64>,
        expected_suite_version: &str,
    ) -> Result<Vec<SlotResult>, StartError>;
}

impl CoveredTick for Scheduler {
    fn tick_covered<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        records: &[WorkflowRecord],
        now: Option<u64>,
        expected_suite_version: &str,
    ) -> Result<Vec<SlotResult>, StartError> {
        let mut book = reminder_book(ledger, scanner, now, records);
        let plan_for = |id: &str| one_reminder_plan(id, "");
        self.tick(
            ledger,
            scanner,
            records,
            now,
            expected_suite_version,
            &mut ScopeGate {
                book: &mut book,
                plan_for: &plan_for,
            },
        )
    }
}

pub trait CoveredStart {
    fn tick_covered<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        records: &[WorkflowRecord],
        tick: &Tick,
        subject: &str,
        expected_suite_version: &str,
    ) -> Result<TickResult, StartError>;
}

impl CoveredStart for RunStarter {
    fn tick_covered<S: Store>(
        &mut self,
        ledger: &mut Ledger<S>,
        scanner: &PiiScanner,
        records: &[WorkflowRecord],
        tick: &Tick,
        subject: &str,
        expected_suite_version: &str,
    ) -> Result<TickResult, StartError> {
        let mut book = reminder_book(ledger, scanner, tick.at, records);
        let plan = one_reminder_plan(&tick.workflow_id, "");
        let version = records
            .iter()
            .find(|r| r.id == tick.workflow_id)
            .map(|r| r.approved_hash.clone())
            .unwrap_or_default();
        let plan = RunPlan {
            version_hash: version,
            ..plan
        };
        self.tick_in_scope(
            ledger,
            scanner,
            records,
            tick,
            subject,
            expected_suite_version,
            (&mut book, &plan),
        )
        .map(|t| t.result)
    }
}

/// A real [`ScopeProof`] for one message, made the same way the scoped sweep makes it: a fake
/// owner approves a scope that covers this message, a passing audit receipt is in the ledger, and
/// [`ScopeBook::prove_message`] checks it. There is no shortcut: a proof only comes from the
/// scope check (BR-031). Used by connector tests that call `send_scoped` on their own.
pub fn proof_for(msg: &Outgoing<'_>, channel: &str) -> ScopeProof {
    const SUITE: &str = "suite-v1";
    const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000001";
    const NOW: u64 = 1_795_000_000;
    let scanner = PiiScanner::new(["Example"]);
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    append_audit(
        &mut ledger,
        &scanner,
        &AuditResult {
            at: "2026-12-01T09:01:00.000Z",
            run_id: "run-proof",
            version_hash: VERSION,
            passed: true,
            score: 100,
            counts: Some((1, 1)),
            suite_version: Some(SUITE),
        },
    )
    .unwrap();
    let scope = ApprovedScope::new(
        "wf-proof",
        "test message",
        VERSION,
        &[msg.action_class],
        &[channel],
        &[msg.tenant_alias],
        ScopeLimits {
            max_messages: u32::MAX,
            max_amount: 0,
            max_level: Level::Do,
        },
    );
    let mut book = ScopeBook::new();
    book.approve(
        &mut ledger,
        &scanner,
        Some(NOW),
        Role::Owner,
        Some(FAKE_PASSKEY),
        scope,
    )
    .unwrap();
    book.prove_message(
        &mut ledger,
        &scanner,
        NOW,
        SUITE,
        &MessagePlan {
            key: msg.idempotency_key,
            workflow_id: "wf-proof",
            version_hash: VERSION,
            step: msg.action_class,
            channel,
            recipient: msg.tenant_alias,
            sent_in_run: Some(0),
            level: Level::Do,
        },
    )
    .unwrap()
}

/// Send one message the legitimate way: with a real proof. Tests that check what a connector does
/// after the scope check use this; the unscoped route is tested separately and must refuse.
pub trait SendInScope: Connector {
    fn send_in_scope(&mut self, msg: &Outgoing<'_>) -> Result<(), SendFailure> {
        let proof = proof_for(msg, self.channel());
        self.send_scoped(msg, &proof)
    }
}

impl<C: Connector> SendInScope for C {}
