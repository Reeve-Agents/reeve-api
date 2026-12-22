//! T-DP-948: quote follow-up flow, once-only batch prompt, won/lost reasons, and BR-031 dispatch.
//! Includes Auditor checks: attempt follow-up on a won quote and an expired quote.

use reeve_connectors::{
    ActionKind, ConsentAction, ConsentRequest, CredentialRef, FakePermissionStore,
};
use reeve_control::chat_adapter::{ChatAdapter, WHATSAPP_CHANNEL};
use reeve_control::connector_consent::grant_consent;
use reeve_control::dispatch::dispatch_due_in_scope;
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::limits::Level;
use reeve_control::outbox::{Outbox, UNDO_WINDOW_SECS};
use reeve_control::quote_followup::{
    FollowUpExclusion, QuoteError, QuoteFollowUpBook, QuoteState, DEFAULT_NUDGE_AFTER_SECS,
};
use reeve_control::role::Role;
use reeve_control::workflow_scope::{ApprovedScope, ScopeBook, ScopeLimits};
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::ledger_bridge::{append_audit, AuditResult};
use reeve_verify::plant::{sample_fixture, sample_recipe};
use reeve_verify::validator::Facts;
use reeve_verify::{
    audit_version, Attachments, Bundle, CheckSet, Draft, Frozen, Gate, Lang, SimulationSummary,
    TestEntry, TestSummary,
};
use serde_json::json;

const NOW: u64 = 1_800_000_000;
const OWNER: &str = "owner-bakery-synth";
const SUITE: &str = "suite-v1";
const PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-fake-owner-1",
};

fn scanner() -> PiiScanner {
    PiiScanner::new(["Sari Contoh"])
}

fn setup_scope_and_ledger() -> (String, Ledger<MemoryStore>, ScopeBook) {
    let bundle = Bundle {
        recipe: serde_json::to_value(sample_recipe()).unwrap(),
        code: "fn followup() { /* synthetic */ }".into(),
        tests: vec![TestEntry {
            id: "t-q".into(),
            rule: "Follow up on waiting quote".into(),
            input: json!({"age_days": 3}),
            expect: json!({"nudged": 1}),
        }],
        tools: reeve_connectors::pin_tools(&reeve_connectors::approved_tools()).unwrap(),
    };
    let mut draft = Draft::new(bundle);
    let h = draft.bundle_hash().unwrap();
    draft.attach(Attachments::new(
        &h,
        TestSummary {
            total: 1,
            passed: 1,
            failed: 0,
        },
        SimulationSummary {
            runs: 1,
            passed: 1,
            failed: 0,
            note: "1 synthetic record".into(),
        },
        "2027-01-01T00:00:00.000Z",
    ));
    let frozen = Frozen::freeze(&draft).unwrap();
    let version_hash = frozen.hash().to_string();

    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let sc = scanner();
    let suite = CheckSet::recorded(
        &sample_recipe(),
        vec![("reminder".into(), sample_fixture())],
    );
    audit_version(
        &mut ledger,
        &sc,
        &frozen,
        &suite,
        SUITE,
        "2026-12-01T09:00:00.000Z",
        "audit-q-1",
    )
    .unwrap();
    append_audit(
        &mut ledger,
        &sc,
        &AuditResult {
            at: "2026-12-01T09:01:00.000Z",
            run_id: "audit-q-1",
            version_hash: &version_hash,
            passed: true,
            score: 100,
            counts: Some((1, 1)),
            suite_version: Some(SUITE),
        },
    )
    .unwrap();

    let mut scope_book = ScopeBook::new();
    let scope = ApprovedScope::new(
        "wf-quote-followup",
        "quote follow-ups",
        &version_hash,
        &["outbound_message"],
        &[WHATSAPP_CHANNEL],
        &["K01", "K02", "K03"],
        ScopeLimits {
            max_messages: 5,
            max_amount: 0,
            max_level: Level::Ask,
        },
    );
    scope_book
        .approve(
            &mut ledger,
            &sc,
            Some(NOW),
            Role::Owner,
            Some(PASSKEY),
            scope,
        )
        .unwrap();

    (version_hash, ledger, scope_book)
}

#[test]
fn t_dp_948_auditor_skips_won_and_expired_quotes_asks_once_and_dispatches_in_scope() {
    let (version_hash, mut ledger, mut scope_book) = setup_scope_and_ledger();
    let sc = scanner();
    let mut book = QuoteFollowUpBook::new(OWNER).unwrap();
    assert!(book.is_empty());

    let sent_at = NOW - DEFAULT_NUDGE_AFTER_SECS - 60;
    let valid_future = NOW + 5 * 24 * 60 * 60;
    let expired_past = NOW - 60;

    // Q1: eligible waiting quote
    book.add_sent_quote(OWNER, "Q-01", "K01", 250_000, sent_at, valid_future)
        .unwrap();
    // Q2: won quote (must NOT be followed up)
    book.add_sent_quote(OWNER, "Q-02", "K02", 180_000, sent_at, valid_future)
        .unwrap();
    book.mark_outcome(
        OWNER,
        Role::Owner,
        "Q-02",
        true,
        "Customer paid deposit",
        Some(NOW - 30),
        &mut ledger,
        &sc,
    )
    .unwrap();
    // Q3: expired quote (must NOT be followed up)
    book.add_sent_quote(OWNER, "Q-03", "K03", 95_000, sent_at, expired_past)
        .unwrap();

    // Auditor direct eligibility checks refuse won and expired quotes.
    assert!(matches!(
        book.check_eligibility(OWNER, "Q-02", Some(NOW))
            .unwrap_err(),
        QuoteError::Excluded(FollowUpExclusion::AlreadyWon)
    ));
    assert!(matches!(
        book.check_eligibility(OWNER, "Q-03", Some(NOW))
            .unwrap_err(),
        QuoteError::Excluded(FollowUpExclusion::Expired)
    ));

    // Plan selects only Q-01 and asks `"Follow up on these quotes?"` once.
    let plan = book
        .plan_follow_ups(OWNER, Some(NOW), &mut ledger, &sc)
        .unwrap();
    let prompt = plan.prompt.expect("expected prompt for Q-01");
    assert_eq!(prompt.quote_ids, vec!["Q-01".to_string()]);
    assert_eq!(prompt.question(Lang::English), "Follow up on these quotes?");
    assert_eq!(
        prompt.question(Lang::Indonesian),
        "Tindak lanjuti penawaran ini?"
    );
    assert!(plan
        .skipped
        .contains(&("Q-02".to_string(), FollowUpExclusion::AlreadyWon)));
    assert!(plan
        .skipped
        .contains(&("Q-03".to_string(), FollowUpExclusion::Expired)));

    // Calling plan_follow_ups again does NOT ask a second time for Q-01.
    let second_plan = book
        .plan_follow_ups(OWNER, Some(NOW + 5), &mut ledger, &sc)
        .unwrap();
    assert!(second_plan.prompt.is_none());

    // Owner approves batch -> stages Q-01 into Outbox and dispatches via BR-031 ChatAdapter.
    let facts = Facts {
        max_length: 300,
        ..Facts::default()
    };
    let gate = Gate::new(&facts);
    let mut outbox = Outbox::new();
    let staged = book
        .approve_and_stage(
            OWNER,
            Role::Owner,
            &prompt.batch_id,
            "wf-quote-followup",
            &version_hash,
            "2027-01-01",
            Some(NOW + 10),
            &gate,
            &mut outbox,
            &mut ledger,
            &sc,
        )
        .unwrap();
    assert_eq!(staged, vec!["Q-01".to_string()]);

    let mut store = FakePermissionStore::new();
    grant_consent(
        &mut store,
        &mut ledger,
        &sc,
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        &ConsentRequest {
            connector_id: WHATSAPP_CHANNEL.into(),
            app_name_en: "WhatsApp (practice)".into(),
            app_name_id: "WhatsApp (latihan)".into(),
            actions: vec![ConsentAction {
                id: "whatsapp.send".into(),
                kind: ActionKind::Send,
                permission: "whatsapp:send".into(),
                plain_en: "Send quote follow-up".into(),
                plain_id: "Mengirim tindak lanjut penawaran".into(),
                ask_first: true,
            }],
            cost_en: None,
            cost_id: None,
        },
        CredentialRef::new("vault-ref:wa-followup").unwrap(),
        &["wf-quote-followup"],
    )
    .unwrap();
    let mut adapter = ChatAdapter::whatsapp_cloud(
        WHATSAPP_CHANNEL,
        WHATSAPP_CHANNEL,
        "pn-mock-1",
        "quote_followup",
        &["quote_followup"],
        CredentialRef::new("vault-ref:wa-followup").unwrap(),
        &["K01", "K02", "K03"],
        &["outbound_message"],
    )
    .unwrap();
    adapter.sync_consent(&store, "whatsapp.send");

    let report = dispatch_due_in_scope(
        &mut outbox,
        &mut ledger,
        &sc,
        Some(NOW + 10 + UNDO_WINDOW_SECS),
        SUITE,
        &mut adapter,
        &mut scope_book,
    )
    .unwrap();
    assert!(report.held.is_empty(), "held: {:?}", report.held);
    assert_eq!(report.dispatched.len(), 1);
    assert_eq!(adapter.deliveries().len(), 1);

    // Later mark Q-01 lost with a reason.
    book.mark_outcome(
        OWNER,
        Role::Owner,
        "Q-01",
        false,
        "Bought from closer shop",
        Some(NOW + 100),
        &mut ledger,
        &sc,
    )
    .unwrap();
    let q1 = book.get(OWNER, "Q-01").unwrap();
    assert!(matches!(
        q1.state,
        QuoteState::Lost { ref reason, .. } if reason == "Bought from closer shop"
    ));

    let entries = ledger.store().entries().unwrap();
    verify(&entries).unwrap();
    assert!(sc.scan_entries(&entries).is_empty());
}

fn gate_facts() -> Facts {
    Facts {
        max_length: 300,
        ..Facts::default()
    }
}

#[test]
fn t_dp_948_auditor_quote_won_after_asking_is_not_staged_and_staff_cannot_approve() {
    let (version_hash, mut ledger, _scope_book) = setup_scope_and_ledger();
    let sc = scanner();
    let mut book = QuoteFollowUpBook::new(OWNER).unwrap();
    let sent_at = NOW - DEFAULT_NUDGE_AFTER_SECS - 60;
    book.add_sent_quote(OWNER, "Q-10", "K10", 100_000, sent_at, NOW + 86_400)
        .unwrap();
    book.add_sent_quote(OWNER, "Q-11", "K11", 120_000, sent_at, NOW + 86_400)
        .unwrap();
    let prompt = book
        .plan_follow_ups(OWNER, Some(NOW), &mut ledger, &sc)
        .unwrap()
        .prompt
        .unwrap();
    assert_eq!(prompt.quote_ids.len(), 2);

    // Q-10 is won while the question waits for the owner.
    book.mark_outcome(
        OWNER,
        Role::Owner,
        "Q-10",
        true,
        "Paid by transfer",
        Some(NOW + 1),
        &mut ledger,
        &sc,
    )
    .unwrap();

    let facts = gate_facts();
    let gate = Gate::new(&facts);
    let mut outbox = Outbox::new();
    // A staff member may not answer for the owner; nothing is staged.
    let err = book
        .approve_and_stage(
            OWNER,
            Role::Staff,
            &prompt.batch_id,
            "wf-quote-followup",
            &version_hash,
            "2027-01-01",
            Some(NOW + 2),
            &gate,
            &mut outbox,
            &mut ledger,
            &sc,
        )
        .unwrap_err();
    assert!(matches!(err, QuoteError::WrongRole));
    // Another business cannot answer either.
    assert!(matches!(
        book.decline_batch(
            "other-owner",
            Role::Owner,
            &prompt.batch_id,
            Some(NOW),
            &mut ledger,
            &sc
        )
        .unwrap_err(),
        QuoteError::WrongOwner
    ));

    let staged = book
        .approve_and_stage(
            OWNER,
            Role::Owner,
            &prompt.batch_id,
            "wf-quote-followup",
            &version_hash,
            "2027-01-01",
            Some(NOW + 3),
            &gate,
            &mut outbox,
            &mut ledger,
            &sc,
        )
        .unwrap();
    assert_eq!(
        staged,
        vec!["Q-11".to_string()],
        "the won quote is never staged"
    );
    // The question cannot be answered twice, and a closed quote cannot be closed again.
    assert!(matches!(
        book.approve_and_stage(
            OWNER,
            Role::Owner,
            &prompt.batch_id,
            "wf-quote-followup",
            &version_hash,
            "2027-01-01",
            Some(NOW + 4),
            &gate,
            &mut outbox,
            &mut ledger,
            &sc,
        )
        .unwrap_err(),
        QuoteError::AlreadyAnswered(_)
    ));
    assert!(matches!(
        book.mark_outcome(
            OWNER,
            Role::Owner,
            "Q-10",
            false,
            "Changed my mind",
            Some(NOW + 5),
            &mut ledger,
            &sc,
        )
        .unwrap_err(),
        QuoteError::AlreadyClosed(_)
    ));
    let entries = ledger.store().entries().unwrap();
    verify(&entries).unwrap();
    assert!(sc.scan_entries(&entries).is_empty());
}

#[test]
fn t_dp_948_skip_waits_then_asks_again_and_nudge_limit_stops_it() {
    let (version_hash, mut ledger, _scope_book) = setup_scope_and_ledger();
    let sc = scanner();
    let mut book = QuoteFollowUpBook::new(OWNER).unwrap();
    let sent_at = NOW - DEFAULT_NUDGE_AFTER_SECS - 60;
    book.add_sent_quote(OWNER, "Q-20", "K20", 100_000, sent_at, NOW + 30 * 86_400)
        .unwrap();

    // Round 1: the owner skips. Nothing is staged and Reeve waits before asking again.
    let p1 = book
        .plan_follow_ups(OWNER, Some(NOW), &mut ledger, &sc)
        .unwrap()
        .prompt
        .unwrap();
    book.decline_batch(
        OWNER,
        Role::Owner,
        &p1.batch_id,
        Some(NOW + 1),
        &mut ledger,
        &sc,
    )
    .unwrap();
    assert!(matches!(
        book.decline_batch(
            OWNER,
            Role::Owner,
            &p1.batch_id,
            Some(NOW + 2),
            &mut ledger,
            &sc
        )
        .unwrap_err(),
        QuoteError::AlreadyAnswered(_)
    ));
    assert!(book
        .plan_follow_ups(OWNER, Some(NOW + 60), &mut ledger, &sc)
        .unwrap()
        .prompt
        .is_none());
    assert_eq!(book.get(OWNER, "Q-20").unwrap().nudges_sent, 0);

    // Round 2: after the wait, Reeve asks again and the owner approves.
    let t2 = NOW + 1 + DEFAULT_NUDGE_AFTER_SECS;
    let p2 = book
        .plan_follow_ups(OWNER, Some(t2), &mut ledger, &sc)
        .unwrap()
        .prompt
        .unwrap();
    let facts = gate_facts();
    let gate = Gate::new(&facts);
    let mut outbox = Outbox::new();
    let staged = book
        .approve_and_stage(
            OWNER,
            Role::Owner,
            &p2.batch_id,
            "wf-quote-followup",
            &version_hash,
            "2027-01-01",
            Some(t2),
            &gate,
            &mut outbox,
            &mut ledger,
            &sc,
        )
        .unwrap();
    assert_eq!(staged.len(), 1);
    assert_eq!(book.get(OWNER, "Q-20").unwrap().nudges_sent, 1);

    // Round 3: a second nudge is allowed after another wait, then the limit of 2 stops it.
    let t3 = t2 + DEFAULT_NUDGE_AFTER_SECS;
    let p3 = book
        .plan_follow_ups(OWNER, Some(t3), &mut ledger, &sc)
        .unwrap()
        .prompt
        .unwrap();
    book.approve_and_stage(
        OWNER,
        Role::Owner,
        &p3.batch_id,
        "wf-quote-followup",
        &version_hash,
        "2027-01-04",
        Some(t3),
        &gate,
        &mut outbox,
        &mut ledger,
        &sc,
    )
    .unwrap();
    let t4 = t3 + DEFAULT_NUDGE_AFTER_SECS;
    let plan4 = book
        .plan_follow_ups(OWNER, Some(t4), &mut ledger, &sc)
        .unwrap();
    assert!(plan4.prompt.is_none());
    assert!(plan4
        .skipped
        .contains(&("Q-20".to_string(), FollowUpExclusion::MaxNudgesReached)));
    let entries = ledger.store().entries().unwrap();
    verify(&entries).unwrap();
    assert!(sc.scan_entries(&entries).is_empty());
}
