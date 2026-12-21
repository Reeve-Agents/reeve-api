//! T-CT-014 (BR-031, KEP-17): a run does only what the approved workflow says.
//!
//! Every value is invented and every clock is a fixed fake. The workflows are rent reminders and
//! invoice nudges, two examples; the same guard serves a bill, a subscription notice or a post.
//! The connector is the in-memory mock: 0 sockets, 0 real sends. No model call.
//!
//! Each test name starts with `br_031` so the business-rule check can tie it to BR-031.

use reeve_connectors::{approved_tools, pin_tools};
use reeve_control::approval_hold::ApprovalHolds;
use reeve_control::approval_settlement::Settlements;
use reeve_control::clarify::explain_label;
use reeve_control::dispatch::{
    dispatch_due_in_scope, Behavior, Connector, DispatchReport, Held, MockConnector, Outgoing,
    SendFailure, MOCK_CHANNEL,
};
use reeve_control::global_pause::{pause, PasskeyRecord};
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{
    IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox, StageRequest, UNDO_WINDOW_SECS,
};
use reeve_control::p2_defs::{check, Undo};
use reeve_control::role::Role;
use reeve_control::send_record::recover;
use reeve_control::workflow_scope::{
    stored_version_hash, ApprovedScope, LimitKind, ReceiptState, RestoreError, RunPlan, ScopeBook,
    ScopeError, ScopeLimits, ScopeRefusal, Violation,
};
use reeve_receipts::{verify, Entry, Ledger, PiiScanner, Store, StoreError};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::plant::sample_recipe;
use reeve_verify::validator::Facts;
use reeve_verify::{
    Attachments, Bundle, Draft, Frozen, Gate, Lang, OwnerDecision, SimulationSummary, TestEntry,
    TestSummary,
};
use reeve_workflow::copy::contains_jargon;
use serde_json::json;
use std::cell::Cell;
use std::rc::Rc;

const RUN: &str = "run-1";
const TEXT: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000001";
const SUITE: &str = "suite-v1";
const NOW: u64 = 1_795_000_000;
const DUE: u64 = NOW + UNDO_WINDOW_SECS;
const PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-fake-1",
};
const WF: &str = "rent-reminders";

/// An in-memory store whose reads and writes can be switched off from outside.
#[derive(Default)]
struct FlagStore {
    stored: Vec<Entry>,
    fail_write: Rc<Cell<bool>>,
    fail_read: Rc<Cell<bool>>,
}

impl Store for FlagStore {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        if self.fail_read.get() {
            return Err(StoreError::Io("read refused (test)".into()));
        }
        Ok(self.stored.clone())
    }
    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        if self.fail_write.get() {
            return Err(StoreError::Io("write refused (test)".into()));
        }
        self.stored.push(entry.clone());
        Ok(())
    }
}

type TestLedger = Ledger<FlagStore>;

struct Flags {
    read: Rc<Cell<bool>>,
    write: Rc<Cell<bool>>,
}

/// The mock, but it reports another channel name.
struct OtherChannel(MockConnector);

impl Connector for OtherChannel {
    fn channel(&self) -> &str {
        "chat-app"
    }
    fn send(&mut self, msg: &Outgoing<'_>) -> Result<(), SendFailure> {
        self.0.send(msg)
    }
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn record_audit(l: &mut TestLedger, version: &str, suite_version: &str) {
    append_audit(
        l,
        &scanner(),
        &AuditResult {
            at: "2026-12-01T09:01:00.000Z",
            run_id: RUN,
            version_hash: version,
            passed: true,
            score: 100,
            counts: Some((1, 1)),
            suite_version: Some(suite_version),
        },
    )
    .expect("audit recorded");
}

fn checked_ledger() -> (TestLedger, Flags) {
    let store = FlagStore::default();
    let flags = Flags {
        read: store.fail_read.clone(),
        write: store.fail_write.clone(),
    };
    let mut l = Ledger::open(store).expect("empty ledger opens");
    let facts = Facts {
        prices: vec![1_250_000],
        max_length: 300,
        ..Facts::default()
    };
    Gate::new(&facts)
        .check(&mut l, &scanner(), "2026-12-01T09:00:00.000Z", RUN, TEXT)
        .expect("the sample draft passes");
    record_audit(&mut l, VERSION, SUITE);
    (l, flags)
}

fn limits() -> ScopeLimits {
    ScopeLimits {
        max_messages: 2,
        max_amount: 0,
        max_level: Level::Do,
    }
}

fn scope_with(workflow: &str, version: &str) -> ApprovedScope {
    ApprovedScope::new(
        workflow,
        "rent reminders",
        version,
        &["outbound_message"],
        &[MOCK_CHANNEL],
        &["t-01", "t-02"],
        limits(),
    )
}

fn scope() -> ApprovedScope {
    scope_with(WF, VERSION)
}

fn approve(book: &mut ScopeBook, l: &mut TestLedger, s: ApprovedScope) {
    book.approve(l, &scanner(), Some(NOW), Role::Owner, Some(PASSKEY), s)
        .expect("the owner approves");
}

fn approved_book(l: &mut TestLedger) -> ScopeBook {
    let mut book = ScopeBook::new();
    approve(&mut book, l, scope());
    book
}

fn stage_with(
    ob: &mut Outbox,
    l: &mut TestLedger,
    workflow: &str,
    version: &str,
    alias: &str,
    class: ActionClass,
    level: Level,
) -> IdempotencyKey {
    let req = StageRequest {
        run_id: RUN,
        parts: KeyParts {
            workflow_id: workflow.into(),
            version_hash: version.into(),
            tenant_alias: alias.into(),
            action_class: class,
            due_slot: "2027-01".into(),
        },
        text: TEXT,
        supplied_key: None,
        origin: Origin::Auto(level),
    };
    ob.stage(l, &scanner(), Some(NOW), &req)
        .expect("stages")
        .key()
        .clone()
}

fn stage(ob: &mut Outbox, l: &mut TestLedger, alias: &str) -> IdempotencyKey {
    stage_with(
        ob,
        l,
        WF,
        VERSION,
        alias,
        ActionClass::OutboundMessage,
        Level::Do,
    )
}

fn sweep(
    ob: &mut Outbox,
    l: &mut TestLedger,
    book: &mut ScopeBook,
    c: &mut impl Connector,
) -> DispatchReport {
    dispatch_due_in_scope(ob, l, &scanner(), Some(DUE), SUITE, c, book).expect("sweep runs")
}

fn refusal_of<'a>(report: &'a DispatchReport, key: &IdempotencyKey) -> &'a ScopeRefusal {
    report
        .held
        .iter()
        .find_map(|(k, why)| match why {
            Held::OutsideWorkflow(r) if k == key => Some(r.as_ref()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("not held outside the workflow: {:?}", report.held))
}

/// How many scope refusal receipts the ledger holds.
fn refusal_receipts(l: &TestLedger) -> usize {
    l.store()
        .stored
        .iter()
        .filter(|e| {
            let f = e.fields();
            f.get("kind").and_then(|v| v.as_str()) == Some("operation")
                && f.get("event").and_then(|v| v.as_str()) == Some("blocked")
                && f.get("ref")
                    .and_then(|v| v.as_str())
                    .is_some_and(|r| r.starts_with("scope_"))
        })
        .count()
}

fn assert_cards_ok(refusal: &ScopeRefusal) {
    let card = refusal.card.as_ref().expect("a decision card is raised");
    for lang in [Lang::English, Lang::Indonesian] {
        let t = card.for_lang(lang);
        assert!(check(t).is_empty(), "{lang:?}: {:?}", check(t));
        let recommended: Vec<_> = t.choices.iter().filter(|c| c.recommended).collect();
        assert_eq!(recommended.len(), 1);
        assert_ne!(recommended[0].label, explain_label(lang));
        assert!(t.choices.iter().any(|c| c.label == explain_label(lang)));
        assert!(contains_jargon(&t.question).is_none());
        assert!(contains_jargon(&t.impact).is_none());
        assert!(contains_jargon(&t.risk).is_none());
        assert!(contains_jargon(&t.explain_first).is_none());
        assert_eq!(t.undo, Undo::Minutes(60));
        // No hash, name or contact on the card.
        let all = format!("{t:?}");
        for banned in ["t-99", "Ani Contoh", "example.test", VERSION] {
            assert!(!all.contains(banned), "{banned} on the card");
        }
    }
}

// --- the approved workflow runs ---

#[test]
fn br_031_approved_workflow_runs_inside_its_scope() {
    let (mut l, _) = checked_ledger();
    let mut book = approved_book(&mut l);
    let mut ob = Outbox::new();
    let k1 = stage(&mut ob, &mut l, "t-01");
    let k2 = stage(&mut ob, &mut l, "t-02");
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert_eq!(r.dispatched.len(), 2, "{:?}", r.held);
    assert!(r.held.is_empty());
    assert_eq!(c.calls().len(), 2);
    assert_eq!(ob.get(&k1).unwrap().status, ItemStatus::Sent);
    assert_eq!(ob.get(&k2).unwrap().status, ItemStatus::Sent);
    assert_eq!(refusal_receipts(&l), 0);
}

#[test]
fn br_031_whole_run_inside_the_scope_passes_the_run_gate() {
    let (mut l, _) = checked_ledger();
    let mut book = approved_book(&mut l);
    let plan = RunPlan {
        workflow_id: WF.into(),
        version_hash: VERSION.into(),
        steps: vec!["outbound_message".into()],
        channels: vec![MOCK_CHANNEL.into()],
        recipients: vec!["t-01".into(), "t-02".into()],
        messages: 2,
        amount: 0,
        level: Level::Do,
    };
    assert!(book
        .check_run(&mut l, &scanner(), NOW, SUITE, &plan)
        .is_ok());
    assert_eq!(refusal_receipts(&l), 0);
}

// --- each kind of extra is refused with a receipt and a card ---

#[test]
fn br_031_extra_recipient_is_refused_with_receipt_and_card() {
    let (mut l, _) = checked_ledger();
    let mut book = approved_book(&mut l);
    let mut ob = Outbox::new();
    let ok = stage(&mut ob, &mut l, "t-01");
    let extra = stage(&mut ob, &mut l, "t-99");
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert_eq!(
        c.calls().len(),
        1,
        "only the approved person gets a message"
    );
    assert_eq!(c.calls_for(extra.as_str()), 0);
    assert_eq!(c.calls_for(ok.as_str()), 1);
    let refusal = refusal_of(&r, &extra);
    assert_eq!(
        refusal.violations,
        vec![Violation::ExtraRecipient("t-99".into())]
    );
    assert!(matches!(refusal.receipt, ReceiptState::Written));
    assert_eq!(refusal_receipts(&l), 1);
    assert_cards_ok(refusal);
    assert_eq!(ob.get(&extra).unwrap().status, ItemStatus::Staged);
}

#[test]
fn br_031_other_channel_is_refused_with_receipt_and_card() {
    let (mut l, _) = checked_ledger();
    let mut book = approved_book(&mut l);
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    let mut c = OtherChannel(MockConnector::new());
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert!(
        c.0.calls().is_empty(),
        "nothing goes out on another channel"
    );
    let refusal = refusal_of(&r, &key);
    assert_eq!(
        refusal.violations,
        vec![Violation::OtherChannel("chat-app".into())]
    );
    assert_eq!(refusal_receipts(&l), 1);
    assert_cards_ok(refusal);
}

#[test]
fn br_031_extra_step_is_refused_with_receipt_and_card() {
    let (mut l, _) = checked_ledger();
    let mut book = approved_book(&mut l);
    let mut ob = Outbox::new();
    // The workflow was approved to send messages only. Any other kind of action is another step.
    let key = stage_with(
        &mut ob,
        &mut l,
        WF,
        VERSION,
        "t-01",
        ActionClass::Other,
        Level::Do,
    );
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert!(c.calls().is_empty());
    let refusal = refusal_of(&r, &key);
    assert_eq!(
        refusal.violations,
        vec![Violation::ExtraStep("other".into())]
    );
    assert_eq!(refusal_receipts(&l), 1);
    assert_cards_ok(refusal);
}

#[test]
fn br_031_raised_message_limit_is_refused_with_receipt_and_card() {
    let (mut l, _) = checked_ledger();
    let mut book = approved_book(&mut l);
    let mut ob = Outbox::new();
    // The scope allows 2 messages. A third one in the same run is a raised limit, in this sweep or a later one.
    let k1 = stage(&mut ob, &mut l, "t-01");
    let k2 = stage(&mut ob, &mut l, "t-02");
    let mut wide = scope();
    wide.recipients.insert("t-03".into());
    // The third person is approved, so only the limit is in question.
    approve(&mut book, &mut l, wide);
    let k3 = stage(&mut ob, &mut l, "t-03");
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert_eq!(c.calls().len(), 2);
    let sent: Vec<_> = [&k1, &k2, &k3]
        .into_iter()
        .filter(|k| c.calls_for(k.as_str()) == 1)
        .collect();
    assert_eq!(sent.len(), 2);
    let over = [&k1, &k2, &k3]
        .into_iter()
        .find(|k| c.calls_for(k.as_str()) == 0)
        .expect("one message was held");
    let refusal = refusal_of(&r, over);
    assert_eq!(
        refusal.violations,
        vec![Violation::RaisedLimit(LimitKind::Messages)]
    );
    assert_eq!(refusal_receipts(&l), 1);
    assert_cards_ok(refusal);
}

#[test]
fn br_031_raised_level_is_refused_with_receipt_and_card() {
    let (mut l, _) = checked_ledger();
    let mut book = ScopeBook::new();
    let mut approved = scope();
    approved.limits.max_level = Level::DoAndReport;
    approve(&mut book, &mut l, approved);
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01"); // staged at Level::Do, one level higher
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert!(c.calls().is_empty());
    let refusal = refusal_of(&r, &key);
    assert_eq!(
        refusal.violations,
        vec![Violation::RaisedLimit(LimitKind::Level)]
    );
    assert_cards_ok(refusal);
}

#[test]
fn br_031_raised_amount_is_refused_at_the_run_gate() {
    let (mut l, _) = checked_ledger();
    let mut book = ScopeBook::new();
    let mut approved = scope();
    approved.steps.insert("money_change".into());
    approved.limits.max_amount = 500_000;
    approve(&mut book, &mut l, approved);
    let mut plan = RunPlan {
        workflow_id: WF.into(),
        version_hash: VERSION.into(),
        steps: vec!["outbound_message".into(), "money_change".into()],
        channels: vec![MOCK_CHANNEL.into()],
        recipients: vec!["t-01".into()],
        messages: 1,
        amount: 500_000,
        level: Level::Do,
    };
    assert!(book
        .check_run(&mut l, &scanner(), NOW, SUITE, &plan)
        .is_ok());
    plan.amount = 500_001;
    let refusal = book
        .check_run(&mut l, &scanner(), NOW, SUITE, &plan)
        .expect_err("one rupiah over is refused");
    assert_eq!(
        refusal.violations,
        vec![Violation::RaisedLimit(LimitKind::Amount)]
    );
    assert_eq!(refusal_receipts(&l), 1);
    assert_cards_ok(&refusal);
}

#[test]
fn br_031_every_extra_at_once_is_one_refusal_listing_all() {
    let (mut l, _) = checked_ledger();
    let mut book = approved_book(&mut l);
    let plan = RunPlan {
        workflow_id: WF.into(),
        version_hash: VERSION.into(),
        steps: vec!["outbound_message".into(), "deletion".into()],
        channels: vec![MOCK_CHANNEL.into(), "chat-app".into()],
        recipients: vec!["t-01".into(), "t-99".into()],
        messages: 3,
        amount: 10,
        level: Level::Do,
    };
    let refusal = book
        .check_run(&mut l, &scanner(), NOW, SUITE, &plan)
        .expect_err("refused");
    assert_eq!(refusal.violations.len(), 5);
    assert_eq!(refusal_receipts(&l), 1, "one receipt for one refusal");
    assert_cards_ok(&refusal);
}

// --- an edited workflow stays refused until it is approved again ---

fn frozen_text(code: &str) -> String {
    let bundle = Bundle {
        recipe: serde_json::to_value(sample_recipe()).unwrap(),
        code: code.into(),
        tests: vec![TestEntry {
            id: "t-a".into(),
            rule: "Remind from 3 days late".into(),
            input: json!({"days_late": 4, "paid": false}),
            expect: json!({"sent": 1}),
        }],
        tools: pin_tools(&approved_tools()).unwrap(),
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
            runs: 5,
            passed: 5,
            failed: 0,
            note: "5 invented records, 0 messages sent".into(),
        },
        "2027-01-01T00:00:00.000Z",
    ));
    Frozen::freeze(&draft).unwrap().to_json()
}

#[test]
fn br_031_edited_workflow_is_refused_until_it_is_approved_again() {
    let (mut l, _) = checked_ledger();
    let original = frozen_text("fn remind(items) { /* synthetic v1 */ }");
    let edited = frozen_text("fn remind(items) { /* synthetic v2 */ }");
    let v1 = stored_version_hash(&original).expect("v1 is readable");
    let v2 = stored_version_hash(&edited).expect("v2 is readable");
    assert_ne!(v1, v2);
    record_audit(&mut l, &v1, SUITE);
    record_audit(&mut l, &v2, SUITE);

    let mut book = ScopeBook::new();
    approve(&mut book, &mut l, scope_with(WF, &v1));
    let mut ob = Outbox::new();
    let mut c = MockConnector::new();

    // The approved version runs.
    let k1 = stage_with(
        &mut ob,
        &mut l,
        WF,
        &v1,
        "t-01",
        ActionClass::OutboundMessage,
        Level::Do,
    );
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert_eq!(r.dispatched.len(), 1);
    assert_eq!(c.calls_for(k1.as_str()), 1);

    // The edited version is refused, with a receipt and a card.
    let k2 = stage_with(
        &mut ob,
        &mut l,
        WF,
        &v2,
        "t-02",
        ActionClass::OutboundMessage,
        Level::Do,
    );
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert_eq!(c.calls_for(k2.as_str()), 0);
    let refusal = refusal_of(&r, &k2);
    assert_eq!(refusal.violations, vec![Violation::EditedWorkflow]);
    assert_eq!(refusal_receipts(&l), 1);
    assert_cards_ok(refusal);

    // Still refused on the next sweep, with no second receipt or card.
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    let again = refusal_of(&r, &k2);
    assert!(matches!(again.receipt, ReceiptState::AlreadyOpen));
    assert!(again.card.is_none());
    assert_eq!(refusal_receipts(&l), 1);
    assert_eq!(c.calls_for(k2.as_str()), 0);

    // The owner approves the new version: now it runs, and the old one no longer does.
    approve(&mut book, &mut l, scope_with(WF, &v2));
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert_eq!(r.dispatched.len(), 1, "{:?}", r.held);
    assert_eq!(c.calls_for(k2.as_str()), 1);
    let k3 = stage_with(
        &mut ob,
        &mut l,
        WF,
        &v1,
        "t-02",
        ActionClass::OutboundMessage,
        Level::Do,
    );
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    // This is also the run's third message (2 are allowed), so the limit is named too.
    assert!(refusal_of(&r, &k3)
        .violations
        .contains(&Violation::EditedWorkflow));
    assert_eq!(c.calls_for(k3.as_str()), 0);
}

#[test]
fn br_031_stored_version_edited_after_freezing_has_no_hash() {
    let original = frozen_text("fn remind(items) { /* synthetic v1 */ }");
    let tampered = original.replace("synthetic v1", "synthetic v9");
    assert_ne!(original, tampered);
    assert!(stored_version_hash(&original).is_some());
    assert!(stored_version_hash(&tampered).is_none());
    assert!(stored_version_hash("not a version").is_none());
}

#[test]
fn br_031_scope_edited_in_storage_is_not_trusted() {
    let (mut l, _) = checked_ledger();
    let mut book = approved_book(&mut l);
    // Someone adds a recipient to the stored scope. The approval on record is for other bytes.
    let mut widened = scope();
    widened.recipients.insert("t-99".into());
    book.load(widened);
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-99");
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert!(c.calls().is_empty());
    assert_eq!(
        refusal_of(&r, &key).violations,
        vec![Violation::NotApproved]
    );
    // Putting the approved scope back makes the approved people run again.
    book.load(scope());
    let ok = stage(&mut ob, &mut l, "t-01");
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert_eq!(c.calls_for(ok.as_str()), 1, "{:?}", r.held);
}

// --- who may approve ---

#[test]
fn br_031_only_owner_or_manager_with_a_passkey_can_approve() {
    let (mut l, _) = checked_ledger();
    let mut book = ScopeBook::new();
    let before = l.store().stored.len();
    for role in [Role::Staff, Role::Viewer] {
        let e = book
            .approve(&mut l, &scanner(), Some(NOW), role, Some(PASSKEY), scope())
            .expect_err("not allowed");
        assert!(matches!(e, ScopeError::WrongRole));
    }
    let e = book
        .approve(&mut l, &scanner(), Some(NOW), Role::Owner, None, scope())
        .expect_err("no passkey");
    assert!(matches!(e, ScopeError::NoPasskey));
    let bad = PasskeyRecord {
        credential_id: "has space",
    };
    let e = book
        .approve(
            &mut l,
            &scanner(),
            Some(NOW),
            Role::Owner,
            Some(bad),
            scope(),
        )
        .expect_err("bad passkey id");
    assert!(matches!(e, ScopeError::NoPasskey));
    let e = book
        .approve(
            &mut l,
            &scanner(),
            None,
            Role::Owner,
            Some(PASSKEY),
            scope(),
        )
        .expect_err("no clock");
    assert!(matches!(e, ScopeError::ClockUnavailable));
    let mut empty = scope();
    empty.steps.clear();
    let e = book
        .approve(
            &mut l,
            &scanner(),
            Some(NOW),
            Role::Owner,
            Some(PASSKEY),
            empty,
        )
        .expect_err("no steps");
    assert!(matches!(e, ScopeError::BadScope));
    assert_eq!(l.store().stored.len(), before, "nothing was written");
    assert!(book.scope_for(WF).is_none());
    for e in [
        ScopeError::WrongRole,
        ScopeError::NoPasskey,
        ScopeError::BadScope,
    ] {
        for lang in [Lang::English, Lang::Indonesian] {
            assert!(!e.owner_message(lang).is_empty());
        }
    }
    // A manager may approve.
    book.approve(
        &mut l,
        &scanner(),
        Some(NOW),
        Role::Manager,
        Some(PASSKEY),
        scope(),
    )
    .expect("a manager approves");
}

#[test]
fn br_031_the_label_is_display_only_and_not_part_of_the_approval() {
    let mut a = scope();
    let b = scope();
    a.subject = "monthly rent notes".into();
    assert_eq!(a.hash(), b.hash());
    let mut c = scope();
    c.recipients.insert("t-03".into());
    assert_ne!(c.hash(), b.hash());
    let mut d = scope();
    d.limits.max_messages += 1;
    assert_ne!(d.hash(), b.hash());
    assert_eq!(b.hash(), scope().hash(), "same scope, same hash");
}

// --- no approval, unreadable ledger, pause ---

#[test]
fn br_031_a_workflow_with_no_approval_does_not_run() {
    let (mut l, _) = checked_ledger();
    let mut book = ScopeBook::new();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert!(c.calls().is_empty());
    assert_eq!(
        refusal_of(&r, &key).violations,
        vec![Violation::NotApproved]
    );
    assert_eq!(refusal_receipts(&l), 1);
    assert_cards_ok(refusal_of(&r, &key));
}

#[test]
fn br_031_unreadable_ledger_fails_closed() {
    let (mut l, flags) = checked_ledger();
    let mut book = approved_book(&mut l);
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    flags.read.set(true);
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert!(c.calls().is_empty());
    assert!(r.dispatched.is_empty());
    assert_eq!(r.held.len(), 1);
    // The pause check reads the same ledger and fails closed first; either way nothing runs.
    assert!(matches!(
        r.held[0].1,
        Held::PauseUnreadable | Held::OutsideWorkflow(_)
    ));
    let plan = RunPlan {
        workflow_id: WF.into(),
        version_hash: VERSION.into(),
        steps: vec!["outbound_message".into()],
        channels: vec![MOCK_CHANNEL.into()],
        recipients: vec!["t-01".into()],
        messages: 1,
        amount: 0,
        level: Level::Do,
    };
    let refusal = book
        .check_run(&mut l, &scanner(), NOW, SUITE, &plan)
        .expect_err("fails closed");
    assert!(refusal.violations.contains(&Violation::Unreadable));
    assert_eq!(ob.get(&key).unwrap().status, ItemStatus::Staged);
}

#[test]
fn br_031_an_unwritable_ledger_still_refuses_and_sends_nothing() {
    let (mut l, flags) = checked_ledger();
    let mut book = approved_book(&mut l);
    let mut ob = Outbox::new();
    let extra = stage(&mut ob, &mut l, "t-99");
    flags.write.set(true);
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert!(
        c.calls().is_empty(),
        "no receipt, no send, and no extra send either"
    );
    let refusal = refusal_of(&r, &extra);
    assert!(matches!(refusal.receipt, ReceiptState::Failed(_)));
    assert_eq!(refusal_receipts(&l), 0);
    // After a failed write the ledger stays paused (it fails closed), so the receipt still
    // cannot be written and nothing is sent. The run keeps being refused, never allowed.
    flags.write.set(false);
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert!(matches!(
        refusal_of(&r, &extra).receipt,
        ReceiptState::Failed(_)
    ));
    assert_eq!(refusal_receipts(&l), 0);
    assert!(c.calls().is_empty());
}

#[test]
fn br_031_global_pause_still_wins_over_the_scope_gate() {
    let (mut l, _) = checked_ledger();
    let mut book = approved_book(&mut l);
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-99");
    pause(&mut l, &scanner(), Some(NOW + 100), Role::Owner).expect("paused");
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert!(c.calls().is_empty());
    assert!(r
        .held
        .iter()
        .any(|(k, why)| k == &key && matches!(why, Held::Paused)));
    assert_eq!(refusal_receipts(&l), 0, "the pause answered first");
}

// --- the message limit is per run, over every sweep (KEP-17) ---

/// A scope that names three people and allows 2 messages in a run.
fn wide_book(l: &mut TestLedger) -> ScopeBook {
    let mut book = ScopeBook::new();
    let mut wide = scope();
    wide.recipients.insert("t-03".into());
    wide.recipients.insert("t-04".into());
    approve(&mut book, l, wide);
    book
}

/// How many send receipts (sent or reserved) the ledger holds.
fn send_receipts(l: &TestLedger) -> usize {
    l.store()
        .stored
        .iter()
        .filter(|e| {
            let f = e.fields();
            f.get("kind").and_then(|v| v.as_str()) == Some("operation")
                && f.get("event").and_then(|v| v.as_str()) == Some("send_started")
        })
        .count()
}

#[test]
fn br_031_a_third_message_staged_after_the_first_sweep_is_refused() {
    let (mut l, _) = checked_ledger();
    let mut book = wide_book(&mut l);
    let mut ob = Outbox::new();
    stage(&mut ob, &mut l, "t-01");
    stage(&mut ob, &mut l, "t-02");
    let mut c = MockConnector::new();
    let first = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert_eq!(first.dispatched.len(), 2);
    // The third message of the same run arrives for a later sweep. It is still the third.
    let k3 = stage(&mut ob, &mut l, "t-03");
    let second = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert_eq!(c.calls().len(), 2, "no third send");
    let refusal = refusal_of(&second, &k3);
    assert_eq!(
        refusal.violations,
        vec![Violation::RaisedLimit(LimitKind::Messages)]
    );
    assert_eq!(refusal_receipts(&l), 1);
    assert_cards_ok(refusal);
    assert_eq!(ob.get(&k3).unwrap().status, ItemStatus::Staged);
}

#[test]
fn br_031_a_held_third_message_never_goes_out_in_a_later_sweep() {
    let (mut l, _) = checked_ledger();
    let mut book = wide_book(&mut l);
    let mut ob = Outbox::new();
    let keys = [
        stage(&mut ob, &mut l, "t-01"),
        stage(&mut ob, &mut l, "t-02"),
        stage(&mut ob, &mut l, "t-03"),
    ];
    let mut c = MockConnector::new();
    let first = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert_eq!(first.dispatched.len(), 2);
    assert_eq!(first.held.len(), 1);
    let held = first.held[0].0.clone();
    assert!(keys.contains(&held));
    // Per sweep, each of these sweeps would start from zero and let the held one go.
    for _ in 0..4 {
        let r = sweep(&mut ob, &mut l, &mut book, &mut c);
        assert!(r.dispatched.is_empty());
        assert_eq!(r.held.len(), 1);
        assert!(
            refusal_of(&r, &held).card.is_none(),
            "one problem, one card"
        );
    }
    assert_eq!(c.calls().len(), 2);
    assert_eq!(c.calls_for(held.as_str()), 0);
    assert_eq!(send_receipts(&l), 2);
    assert_eq!(refusal_receipts(&l), 1);
}

#[test]
fn br_031_two_sweeps_taking_turns_never_pass_the_limit() {
    // Two sweeps with their own outbox and book (two workers) share one ledger. Neither can see
    // the room the other used from its own batch, only from the receipts in the ledger.
    let (mut l, _) = checked_ledger();
    let mut book_a = wide_book(&mut l);
    let mut book_b = ScopeBook::new();
    let mut wide = scope();
    wide.recipients.insert("t-03".into());
    wide.recipients.insert("t-04".into());
    book_b.load(wide);
    let mut ob_a = Outbox::new();
    let mut ob_b = Outbox::new();
    stage(&mut ob_a, &mut l, "t-01");
    stage(&mut ob_a, &mut l, "t-02");
    stage(&mut ob_b, &mut l, "t-03");
    stage(&mut ob_b, &mut l, "t-04");
    let mut c = MockConnector::new();
    for _ in 0..3 {
        sweep(&mut ob_a, &mut l, &mut book_a, &mut c);
        sweep(&mut ob_b, &mut l, &mut book_b, &mut c);
        assert!(c.calls().len() <= 2, "{} sends", c.calls().len());
    }
    assert_eq!(c.calls().len(), 2);
    assert_eq!(send_receipts(&l), 2);
}

#[test]
fn br_031_the_count_survives_a_restart() {
    let (mut l, _) = checked_ledger();
    let mut book = wide_book(&mut l);
    let mut ob = Outbox::new();
    stage(&mut ob, &mut l, "t-01");
    stage(&mut ob, &mut l, "t-02");
    let mut c = MockConnector::new();
    assert_eq!(
        sweep(&mut ob, &mut l, &mut book, &mut c).dispatched.len(),
        2
    );
    let k3 = stage(&mut ob, &mut l, "t-03");
    // A fresh process: nothing in memory but the saved items and the ledger.
    let kept = ob.items().to_vec();
    let mut restarted = recover(kept, &mut l, &scanner(), Some(DUE))
        .expect("recovers")
        .outbox;
    let mut fresh_book = ScopeBook::new();
    let mut wide = scope();
    wide.recipients.insert("t-03".into());
    wide.recipients.insert("t-04".into());
    fresh_book.load(wide);
    let mut fresh_connector = MockConnector::new();
    let r = sweep(
        &mut restarted,
        &mut l,
        &mut fresh_book,
        &mut fresh_connector,
    );
    assert!(fresh_connector.calls().is_empty());
    assert_eq!(
        refusal_of(&r, &k3).violations,
        vec![Violation::RaisedLimit(LimitKind::Messages)]
    );
    assert_eq!(send_receipts(&l), 2);
}

#[test]
fn br_031_a_message_with_no_run_on_record_is_refused_not_counted_as_zero() {
    // The item is in the outbox, but this ledger never saw it staged: no run id, no count.
    let (mut other, _) = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut other, "t-01");
    let (mut l, _) = checked_ledger();
    let mut book = approved_book(&mut l);
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert!(c.calls().is_empty());
    assert_eq!(
        refusal_of(&r, &key).violations,
        vec![Violation::RaisedLimit(LimitKind::Messages)]
    );
    assert_eq!(send_receipts(&l), 0);
    assert_eq!(refusal_receipts(&l), 1);
}

#[test]
fn br_031_a_retry_of_the_same_message_does_not_use_a_second_place() {
    // One message tried twice is one message in the run.
    let (mut l, _) = checked_ledger();
    let mut book = wide_book(&mut l);
    let mut ob = Outbox::new();
    let k1 = stage(&mut ob, &mut l, "t-01");
    let mut failing = MockConnector::new().then(Behavior::NotDelivered("no route".into()));
    sweep(&mut ob, &mut l, &mut book, &mut failing);
    assert_eq!(ob.get(&k1).unwrap().status, ItemStatus::Failed);
    stage(&mut ob, &mut l, "t-02");
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    // The retry of the first message and the second message are both inside the limit of 2.
    assert_eq!(r.dispatched.len(), 2, "{:?}", r.held);
    assert_eq!(c.calls().len(), 2);
}

// --- one problem, one receipt; others keep running; privacy ---

#[test]
fn br_031_repeat_sweeps_write_one_receipt_and_one_card() {
    let (mut l, _) = checked_ledger();
    let mut book = approved_book(&mut l);
    let mut ob = Outbox::new();
    let extra = stage(&mut ob, &mut l, "t-99");
    let mut c = MockConnector::new();
    let first = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert!(refusal_of(&first, &extra).card.is_some());
    let count = l.store().stored.len();
    for _ in 0..3 {
        let r = sweep(&mut ob, &mut l, &mut book, &mut c);
        assert!(refusal_of(&r, &extra).card.is_none());
    }
    assert_eq!(l.store().stored.len(), count);
    assert_eq!(refusal_receipts(&l), 1);
}

#[test]
fn br_031_one_refused_workflow_does_not_stop_another_approved_one() {
    let (mut l, _) = checked_ledger();
    let mut book = approved_book(&mut l);
    approve(&mut book, &mut l, {
        let mut s = scope_with("invoice-nudges", VERSION);
        s.subject = "invoice nudges".into();
        s
    });
    let mut ob = Outbox::new();
    let bad = stage(&mut ob, &mut l, "t-99");
    let good = stage_with(
        &mut ob,
        &mut l,
        "invoice-nudges",
        VERSION,
        "t-02",
        ActionClass::OutboundMessage,
        Level::Do,
    );
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert_eq!(c.calls_for(bad.as_str()), 0);
    assert_eq!(c.calls_for(good.as_str()), 1);
    assert_eq!(r.dispatched.len(), 1);
}

#[test]
fn br_031_receipts_hold_codes_and_no_names() {
    let (mut l, _) = checked_ledger();
    let mut book = approved_book(&mut l);
    let mut ob = Outbox::new();
    let _ = stage(&mut ob, &mut l, "t-99");
    let mut c = MockConnector::new();
    let _ = sweep(&mut ob, &mut l, &mut book, &mut c);
    let entries = l.store().entries().expect("readable");
    verify(&entries).expect("the ledger still verifies");
    let all: String = entries
        .iter()
        .map(|e| format!("{:?}", e.fields()))
        .collect();
    assert!(!all.contains("t-99"), "no recipient alias in a receipt");
    assert!(all.contains("scope_recipient"));
}

#[test]
fn br_031_the_owner_message_is_plain_in_both_languages() {
    let (mut l, _) = checked_ledger();
    let mut book = approved_book(&mut l);
    let plan = RunPlan {
        workflow_id: WF.into(),
        version_hash: VERSION.into(),
        steps: vec!["outbound_message".into()],
        channels: vec![MOCK_CHANNEL.into()],
        recipients: vec!["t-99".into()],
        messages: 1,
        amount: 0,
        level: Level::Do,
    };
    let refusal = book
        .check_run(&mut l, &scanner(), NOW, SUITE, &plan)
        .expect_err("refused");
    for lang in [Lang::English, Lang::Indonesian] {
        let m = refusal.owner_message(lang);
        assert!(contains_jargon(m).is_none());
        assert!(m.contains("Nothing was sent") || m.contains("Tidak ada yang terkirim"));
    }
}

#[test]
fn br_031_a_workflow_with_no_approved_scope_sends_nothing() {
    // Scoped dispatch is the only sweep. With nothing approved, every due item is held and the
    // connector is never called (fail closed).
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let k1 = stage(&mut ob, &mut l, "t-99");
    let k2 = stage(&mut ob, &mut l, "t-98");
    let mut c = MockConnector::new();
    let mut book = ScopeBook::new();
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert!(r.dispatched.is_empty());
    assert_eq!(c.calls().len(), 0);
    for k in [&k1, &k2] {
        assert!(
            r.held
                .iter()
                .any(|(key, why)| key == k
                    && matches!(why, Held::OutsideWorkflow(f) if f.violations.contains(&Violation::NotApproved))),
            "item held as not approved"
        );
    }
}

#[test]
fn br_031_saved_scopes_load_at_start_and_send_after_a_restart() {
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    let book = approved_book(&mut l);
    // The program stops. Only the ledger and the saved text survive.
    let saved = book.saved_text();
    drop(book);
    let mut restored = ScopeBook::restore(&saved).expect("saved scopes read back");
    assert_eq!(restored.scope_for(WF), Some(&scope()));
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut restored, &mut c);
    assert_eq!(r.dispatched.len(), 1);
    assert_eq!(r.dispatched[0].key, key);
}

#[test]
fn br_031_a_restored_scope_without_an_approval_in_the_ledger_sends_nothing() {
    // The saved text alone is not proof. A ledger that never saw the owner's approval refuses.
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    stage(&mut ob, &mut l, "t-01");
    let mut other = ScopeBook::new();
    other.load(scope());
    let saved = other.saved_text();
    let mut restored = ScopeBook::restore(&saved).expect("reads back");
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut restored, &mut c);
    assert!(r.dispatched.is_empty());
    assert_eq!(c.calls().len(), 0);
    assert!(r.held.iter().any(|(_, why)| matches!(
        why,
        Held::OutsideWorkflow(f) if f.violations.contains(&Violation::NotApproved)
    )));
}

#[test]
fn br_031_an_edited_saved_scope_no_longer_matches_the_approval() {
    // Someone widens the saved recipients by hand. The approval in the ledger names the old scope.
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    stage(&mut ob, &mut l, "t-09");
    let book = approved_book(&mut l);
    let saved = book.saved_text().replace("\"t-02\"", "\"t-02\",\"t-09\"");
    assert_ne!(saved, book.saved_text(), "the text really changed");
    let mut restored = ScopeBook::restore(&saved).expect("still well formed");
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut restored, &mut c);
    assert!(r.dispatched.is_empty());
    assert_eq!(c.calls().len(), 0);
}

#[test]
fn br_031_the_book_at_start_is_restored_or_empty_and_never_partial() {
    use reeve_control::workflow_scope::book_at_start;
    // First start: nothing saved, nothing approved, no warning.
    let first = book_at_start(None);
    assert!(first.book.scope_for(WF).is_none() && first.unreadable.is_none());
    // Good text: the scope is back.
    let mut book = ScopeBook::new();
    book.load(scope());
    let good = book_at_start(Some(&book.saved_text()));
    assert_eq!(good.book.scope_for(WF), Some(&scope()));
    assert!(good.unreadable.is_none());
    // Bad text of every kind: an empty book and a reason, so nothing is sent.
    let dup = serde_json::to_string(&vec![scope(), scope()]).unwrap();
    for (text, why) in [
        ("", RestoreError::Unreadable),
        ("[{\"workflow_id\":", RestoreError::Unreadable),
        (dup.as_str(), RestoreError::Duplicate),
    ] {
        let at = book_at_start(Some(text));
        assert!(at.book.scope_for(WF).is_none());
        assert_eq!(at.unreadable, Some(why));
    }
}

#[test]
fn br_031_an_unreadable_saved_book_sends_nothing_even_with_an_approval_in_the_ledger() {
    use reeve_control::workflow_scope::book_at_start;
    let (mut l, _) = checked_ledger();
    let mut ob = Outbox::new();
    stage(&mut ob, &mut l, "t-01");
    // The owner approved earlier, so the ledger holds the approval. The saved text is gone.
    let _ = approved_book(&mut l);
    let mut at = book_at_start(Some("not scopes"));
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut at.book, &mut c);
    assert!(r.dispatched.is_empty());
    assert_eq!(c.calls().len(), 0);
    assert!(at.unreadable.is_some());
}

#[test]
fn br_031_saved_scopes_that_cannot_be_read_fail_closed() {
    assert_eq!(ScopeBook::restore("").err(), Some(RestoreError::Unreadable));
    assert_eq!(
        ScopeBook::restore("[{\"workflow_id\":").err(),
        Some(RestoreError::Unreadable)
    );
    // Out of shape: an empty step list.
    let mut bad = scope();
    bad.steps.clear();
    let text = serde_json::to_string(&vec![bad]).unwrap();
    assert_eq!(
        ScopeBook::restore(&text).err(),
        Some(RestoreError::BadScope)
    );
    // Two scopes for one workflow.
    let text = serde_json::to_string(&vec![scope(), scope()]).unwrap();
    assert_eq!(
        ScopeBook::restore(&text).err(),
        Some(RestoreError::Duplicate)
    );
    for lang in [Lang::English, Lang::Indonesian] {
        let m = RestoreError::Unreadable.owner_message(lang);
        assert!(contains_jargon(m).is_none(), "{m}");
    }
    // An empty book is a valid start, and it approves nothing.
    assert!(ScopeBook::restore("[]")
        .expect("empty")
        .scope_for(WF)
        .is_none());
}

#[test]
fn br_031_unaudited_and_suite_bumped_versions_are_refused_in_scope() {
    let (mut l, _) = checked_ledger();
    let v_un = stored_version_hash(&frozen_text("fn remind(items) { /* unaudited */ }")).unwrap();
    let mut book = ScopeBook::new();
    approve(&mut book, &mut l, scope_with(WF, &v_un));
    let plan = RunPlan {
        workflow_id: WF.into(),
        version_hash: v_un.clone(),
        steps: vec!["outbound_message".into()],
        channels: vec![MOCK_CHANNEL.into()],
        recipients: vec!["t-01".into()],
        messages: 1,
        amount: 0,
        level: Level::Do,
    };
    let refusal = book
        .check_run(&mut l, &scanner(), NOW, SUITE, &plan)
        .expect_err("unaudited must be refused");
    assert_eq!(refusal.violations, vec![Violation::NotAudited]);
    assert_cards_ok(&refusal);

    // Auditing v_un allows check_run and dispatch_due_in_scope; suite bump refuses until re-audited.
    record_audit(&mut l, &v_un, SUITE);
    assert!(book
        .check_run(&mut l, &scanner(), NOW, SUITE, &plan)
        .is_ok());

    let mut ob = Outbox::new();
    let _ = stage_with(
        &mut ob,
        &mut l,
        WF,
        &v_un,
        "t-01",
        ActionClass::OutboundMessage,
        Level::Do,
    );
    let mut c = MockConnector::new();
    let bumped = dispatch_due_in_scope(
        &mut ob,
        &mut l,
        &scanner(),
        Some(DUE),
        "suite-v2",
        &mut c,
        &mut book,
    )
    .expect("sweep runs");
    assert!(bumped.dispatched.is_empty());
    assert!(c.calls().is_empty());
    assert_eq!(
        refusal_of(&bumped, &ob.items()[0].key).violations,
        vec![Violation::NotAudited]
    );

    record_audit(&mut l, &v_un, "suite-v2");
    let ok = dispatch_due_in_scope(
        &mut ob,
        &mut l,
        &scanner(),
        Some(DUE),
        "suite-v2",
        &mut c,
        &mut book,
    )
    .expect("sweep runs");
    assert_eq!(ok.dispatched.len(), 1);
}

// --- T-CT-921: the owner's answer on the version itself, and the 24 hours (BR-027) ---

const T: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

/// Hold the version at `T`, then run `settle` on the holds. Returns the ledger afterwards.
fn with_holds(l: TestLedger, settle: impl FnOnce(&Settlements<FlagStore>)) -> TestLedger {
    let svc = Settlements::open(ApprovalHolds::in_memory(), l).expect("ledger opens");
    svc.hold("reminders", VERSION, T).expect("held");
    settle(&svc);
    svc.into_parts().expect("parts").1
}

/// One sweep after `settle`, with a scope the owner approved: (connector calls, held, receipts).
fn sweep_after(
    settle: impl FnOnce(&Settlements<FlagStore>),
) -> (usize, DispatchReport, usize, TestLedger) {
    let (l, _) = checked_ledger();
    let mut l = with_holds(l, settle);
    let mut book = approved_book(&mut l);
    let mut ob = Outbox::new();
    stage(&mut ob, &mut l, "t-01");
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    let receipts = refusal_receipts(&l);
    (c.calls().len(), r, receipts, l)
}

#[test]
fn br_031_a_version_still_waiting_for_its_answer_is_not_blocked_by_the_hold_itself() {
    // Inside the 24 hours the version has no decision yet. The scope approval decides.
    let (calls, r, receipts, _) = sweep_after(|_| {});
    assert_eq!(calls, 1, "{:?}", r.held);
    assert_eq!(receipts, 0);
}

#[test]
fn br_031_a_version_approved_in_time_still_runs() {
    let (calls, r, receipts, _) = sweep_after(|svc| {
        svc.answer(
            &scanner(),
            VERSION,
            "cred-fake-1",
            T + DAY - 1,
            OwnerDecision::Approved,
        )
        .expect("answered in time");
    });
    assert_eq!(calls, 1, "{:?}", r.held);
    assert_eq!(receipts, 0);
}

#[test]
fn br_031_an_expired_24_hour_hold_blocks_every_call() {
    let (calls, r, receipts, l) = sweep_after(|svc| {
        let expired = svc.expire(&scanner(), Some(T + DAY)).expect("sweep runs");
        assert_eq!(expired, vec![VERSION.to_string()]);
    });
    assert_eq!(calls, 0, "no call after the 24 hours ran out");
    assert_eq!(r.dispatched.len(), 0);
    let (_, why) = r.held.first().expect("held");
    let Held::OutsideWorkflow(refusal) = why else {
        panic!("not held outside the workflow: {why:?}");
    };
    assert_eq!(refusal.violations, vec![Violation::Revoked]);
    assert_eq!(receipts, 1);
    assert_cards_ok(refusal);
    // A second sweep keeps it held and writes no second receipt.
    let mut l = l;
    let mut book = approved_book(&mut l);
    let mut ob = Outbox::new();
    stage(&mut ob, &mut l, "t-01");
    let mut c = MockConnector::new();
    sweep(&mut ob, &mut l, &mut book, &mut c);
    sweep(&mut ob, &mut l, &mut book, &mut c);
    assert_eq!(c.calls().len(), 0);
    assert!(verify(&l.store().stored).is_ok());
}

#[test]
fn br_031_a_late_yes_after_the_24_hours_is_refused_and_calls_stay_shut() {
    let (calls, r, receipts, _) = sweep_after(|svc| {
        svc.expire(&scanner(), Some(T + DAY)).expect("sweep runs");
        let late = svc.answer(
            &scanner(),
            VERSION,
            "cred-fake-1",
            T + DAY + 1,
            OwnerDecision::Approved,
        );
        assert!(late.is_err(), "a late yes is refused");
    });
    assert_eq!(calls, 0, "{:?}", r.held);
    assert_eq!(receipts, 1);
}

#[test]
fn br_031_a_declined_or_change_requested_version_blocks_every_call() {
    for decision in [OwnerDecision::Declined, OwnerDecision::ChangeRequested] {
        let (calls, r, receipts, _) = sweep_after(|svc| {
            svc.answer(&scanner(), VERSION, "cred-fake-1", T + 60, decision)
                .expect("answered in time");
        });
        assert_eq!(calls, 0, "{decision:?}: {:?}", r.held);
        assert!(
            matches!(&r.held[0].1, Held::OutsideWorkflow(f) if f.violations == vec![Violation::Revoked]),
            "{decision:?}"
        );
        assert_eq!(receipts, 1, "{decision:?}");
    }
}

#[test]
fn br_031_the_pause_blocks_calls_even_when_scope_and_answer_are_good() {
    let (l, _) = checked_ledger();
    let mut l = with_holds(l, |svc| {
        svc.answer(
            &scanner(),
            VERSION,
            "cred-fake-1",
            T + 60,
            OwnerDecision::Approved,
        )
        .expect("answered in time");
    });
    let mut book = approved_book(&mut l);
    let mut ob = Outbox::new();
    stage(&mut ob, &mut l, "t-01");
    pause(&mut l, &scanner(), Some(DUE), Role::Owner).expect("the owner pauses");
    let mut c = MockConnector::new();
    let r = sweep(&mut ob, &mut l, &mut book, &mut c);
    assert_eq!(c.calls().len(), 0);
    assert!(r.dispatched.is_empty());
    assert_eq!(refusal_receipts(&l), 0, "the pause is not a scope refusal");
}

#[test]
fn br_031_the_expired_hold_card_names_no_hash_and_no_jargon_in_either_language() {
    let (_, r, _, _) = sweep_after(|svc| {
        svc.expire(&scanner(), Some(T + DAY)).expect("sweep runs");
    });
    let Held::OutsideWorkflow(refusal) = &r.held[0].1 else {
        panic!("held outside the workflow");
    };
    // The card text covers the revoked case in both languages.
    assert_cards_ok(refusal);
    for lang in [Lang::English, Lang::Indonesian] {
        let t = refusal.card.as_ref().unwrap().for_lang(lang);
        let all = format!("{t:?}");
        assert!(
            all.contains(match lang {
                Lang::English => "24 hours",
                Lang::Indonesian => "24 jam",
            }),
            "{lang:?}: {all}"
        );
    }
}
