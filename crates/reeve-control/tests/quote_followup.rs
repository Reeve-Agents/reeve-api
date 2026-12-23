//! T-DP-948: quote follow-up flow, once-only batch prompt, won/lost reasons, and BR-031 dispatch.
//! Includes Auditor checks: attempt follow-up on a won quote and an expired quote.

mod common;
use common::restart::{check_restarts, RestartWorld};
use reeve_connectors::{
    ActionKind, ConsentAction, ConsentRequest, CredentialRef, FakePermissionStore,
};
use reeve_control::chat_adapter::{ChatAdapter, WHATSAPP_CHANNEL};
use reeve_control::connector_consent::grant_consent;
use reeve_control::dispatch::{dispatch_due_in_scope, MockConnector};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::limits::Level;
use reeve_control::outbox::{ItemStatus, Outbox, UNDO_WINDOW_SECS};
use reeve_control::quote_followup::{
    FollowUpExclusion, QuoteError, QuoteFollowUpBook, QuoteState, DEFAULT_NUDGE_AFTER_SECS,
};
use reeve_control::role::Role;
use reeve_control::send_record::recover;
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

/// The practice WhatsApp line, allowed to send for this workflow.
fn followup_adapter(ledger: &mut Ledger<MemoryStore>) -> ChatAdapter {
    let mut store = FakePermissionStore::new();
    grant_consent(
        &mut store,
        ledger,
        &scanner(),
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
    adapter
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
        &mut Outbox::new(),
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

    let mut adapter = followup_adapter(&mut ledger);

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
        &mut Outbox::new(),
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
    // This one ends while its message would still wait out the undo time.
    book.add_sent_quote(OWNER, "Q-12", "K12", 130_000, sent_at, NOW + 500)
        .unwrap();
    let prompt = book
        .plan_follow_ups(OWNER, Some(NOW), &mut ledger, &sc)
        .unwrap()
        .prompt
        .unwrap();
    assert_eq!(prompt.quote_ids.len(), 3);

    // Q-10 is won while the question waits for the owner.
    book.mark_outcome(
        OWNER,
        Role::Owner,
        "Q-10",
        true,
        "Paid by transfer",
        Some(NOW + 1),
        &mut Outbox::new(),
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
        "the won and the ended quote are never staged"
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
            &mut Outbox::new(),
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

// ---- audit (Worker 7) ----

const DAY: u64 = 86_400;

#[derive(Debug)]
enum Step {
    /// Day number, then: ask about the quotes that are due.
    Ask(u64),
    /// The question is asked again if it was lost, and the owner says yes or no.
    Yes(u64),
    No(u64),
    Sweep(u64),
    Won(&'static str, u64),
    Stop(&'static str, u64),
}

/// Saved: the ledger, the queued messages and the owner's own list of quotes.
struct Quotes {
    version: String,
    ledger: Ledger<MemoryStore>,
    outbox: Outbox,
    book: QuoteFollowUpBook,
}

/// K01 has two quotes, K02 and K03 one each.
fn four_quotes() -> QuoteFollowUpBook {
    let mut book = QuoteFollowUpBook::new(OWNER).unwrap();
    for (id, who) in [
        ("Q-1", "K01"),
        ("Q-2", "K01"),
        ("Q-3", "K02"),
        ("Q-4", "K03"),
    ] {
        book.add_sent_quote(OWNER, id, who, 250_000, NOW, NOW + 60 * DAY)
            .unwrap();
    }
    book
}

impl Quotes {
    fn ask(&mut self, day: u64) -> Vec<String> {
        let now = Some(NOW + day * DAY);
        let plan = self
            .book
            .plan_follow_ups(OWNER, now, &mut self.ledger, &scanner())
            .unwrap();
        plan.prompt.map_or(vec![], |p| p.quote_ids)
    }

    /// The open question about the due quotes. A question lost in a restart is asked again.
    fn batch(&mut self, day: u64) -> Option<String> {
        self.ask(day);
        (1..20)
            .map(|n| format!("fq-{n:04}"))
            .rev()
            .find(|id| self.is_open(id, day))
    }

    fn is_open(&mut self, id: &str, day: u64) -> bool {
        // Staff may not answer, so this only tells an open question from a closed one.
        let mut copy = self.book.clone();
        let mut l = Ledger::open(MemoryStore::default()).unwrap();
        copy.decline_batch(
            OWNER,
            Role::Owner,
            id,
            Some(NOW + day * DAY),
            &mut l,
            &scanner(),
        )
        .is_ok()
    }
}

impl RestartWorld for Quotes {
    type Step = Step;

    fn new() -> Self {
        let (version, ledger, _) = setup_scope_and_ledger();
        Quotes {
            version,
            ledger,
            outbox: Outbox::new(),
            book: four_quotes(),
        }
    }

    fn restarted(mut self) -> Self {
        let items = self.outbox.items().to_vec();
        let back = recover(items, &mut self.ledger, &scanner(), Some(NOW)).unwrap();
        assert!(back.held.is_empty() && back.cards.is_empty(), "{back:?}");
        Quotes {
            outbox: back.outbox,
            book: four_quotes(),
            ..self
        }
    }

    fn step(&mut self, step: &Step) -> Vec<String> {
        let sc = scanner();
        match *step {
            Step::Ask(day) => self.ask(day),
            Step::Yes(day) => {
                let Some(id) = self.batch(day) else {
                    return vec!["nothing to answer".into()];
                };
                let facts = gate_facts();
                self.book
                    .approve_and_stage(
                        OWNER,
                        Role::Owner,
                        &id,
                        "wf-quote-followup",
                        &self.version,
                        "2027-01",
                        Some(NOW + day * DAY),
                        &Gate::new(&facts),
                        &mut self.outbox,
                        &mut self.ledger,
                        &sc,
                    )
                    .unwrap()
            }
            Step::No(day) => {
                let Some(id) = self.batch(day) else {
                    return vec!["nothing to answer".into()];
                };
                let now = Some(NOW + day * DAY);
                self.book
                    .decline_batch(OWNER, Role::Owner, &id, now, &mut self.ledger, &sc)
                    .unwrap();
                vec!["skipped".into()]
            }
            Step::Sweep(day) => {
                let mut mock = MockConnector::new();
                common::sweep_in_covering_scope(
                    &mut self.outbox,
                    &mut self.ledger,
                    &sc,
                    Some(NOW + day * DAY + 700),
                    SUITE,
                    &mut mock,
                )
                .unwrap();
                mock.calls()
                    .iter()
                    .map(|c| format!("{} gets: {}", c.tenant_alias, c.text))
                    .collect()
            }
            Step::Won(id, day) => {
                let now = Some(NOW + day * DAY);
                let done = self.book.mark_outcome(
                    OWNER,
                    Role::Owner,
                    id,
                    true,
                    "paid",
                    now,
                    &mut self.outbox,
                    &mut self.ledger,
                    &sc,
                );
                vec![done.map_or_else(|e| e.owner_message(Lang::English), |_| "won".into())]
            }
            Step::Stop(id, day) => {
                let now = Some(NOW + day * DAY);
                self.book
                    .set_opted_out(OWNER, id, now, &mut self.outbox, &mut self.ledger, &sc)
                    .unwrap();
                vec![]
            }
        }
    }

    fn open(&self) -> Vec<String> {
        vec![]
    }
}

#[test]
fn quote_follow_ups_go_the_same_with_a_restart_at_any_point() {
    let steps = [
        Step::Ask(1),
        Step::Yes(4),
        Step::Sweep(4),
        Step::Sweep(5),
        Step::Ask(5),
        Step::Won("Q-3", 6),
        Step::Stop("Q-4", 6),
        Step::No(9),
        Step::Ask(10),
        Step::Yes(14),
        Step::Sweep(14),
        Step::Yes(20),
        Step::Sweep(20),
    ];
    check_restarts::<Quotes>(&steps, &[]);
    let mut w = Quotes::new();
    let seen: Vec<Vec<String>> = steps.iter().map(|s| w.step(s)).collect();
    // Every quote that is followed up is one message, also two quotes of one customer.
    assert_eq!(seen[1].len(), 4, "{seen:#?}");
    assert_eq!(seen[2].len(), 4, "{seen:#?}");
    for id in ["Q-1", "Q-2", "Q-3", "Q-4"] {
        assert_eq!(seen[2].iter().filter(|t| t.contains(id)).count(), 1, "{id}");
    }
    // The won quote and the customer who stopped hear nothing more; the limit is two.
    assert_eq!(seen[10].len(), 2, "{seen:#?}");
    assert!(seen[3].is_empty() && seen[12].is_empty(), "{seen:#?}");
}

/// Asks about the due quotes and says yes at once. Nothing has left yet.
fn asked_and_approved() -> Quotes {
    let mut w = Quotes::new();
    w.step(&Step::Ask(4));
    assert_eq!(w.step(&Step::Yes(4)).len(), 4);
    w
}

#[test]
fn a_quote_that_closes_before_the_follow_up_leaves_takes_it_back() {
    let mut w = asked_and_approved();
    w.step(&Step::Won("Q-3", 4));
    let sent = w.step(&Step::Sweep(4));
    assert_eq!(sent.len(), 3, "{sent:#?}");
    assert!(!sent.iter().any(|t| t.starts_with("K02")), "{sent:#?}");
}

#[test]
fn an_opt_out_holds_for_every_quote_of_that_customer() {
    let mut w = asked_and_approved();
    // K01 has two quotes and answers on one of them.
    w.step(&Step::Stop("Q-1", 4));
    let sent = w.step(&Step::Sweep(4));
    assert!(!sent.iter().any(|t| t.starts_with("K01")), "{sent:#?}");
    assert_eq!(sent.len(), 2);
    // A quote made later is theirs too, also after a restart.
    let mut w = w.restarted();
    w.book
        .add_sent_quote(OWNER, "Q-9", "K01", 90_000, NOW, NOW + 60 * DAY)
        .unwrap();
    assert!(!w.ask(20).contains(&"Q-9".to_string()));
}

/// Refuses one write: the one after `fail_after` more have been stored.
#[derive(Debug, Default)]
struct OneBadWrite {
    inner: MemoryStore,
    fail_after: Option<u32>,
}

impl Store for OneBadWrite {
    fn entries(&self) -> Result<Vec<reeve_receipts::Entry>, reeve_receipts::StoreError> {
        self.inner.entries()
    }
    fn write(&mut self, e: &reeve_receipts::Entry) -> Result<(), reeve_receipts::StoreError> {
        if self.fail_after == Some(0) {
            self.fail_after = None;
            return Err(reeve_receipts::StoreError::Io("refused (test)".into()));
        }
        self.fail_after = self.fail_after.map(|left| left - 1);
        self.inner.write(e)
    }
}

#[test]
fn a_yes_that_was_cut_off_is_finished_by_saying_it_again_and_nobody_is_nudged_twice() {
    let (sc, facts) = (scanner(), gate_facts());
    let mut failures = 0;
    for write in 0..14 {
        let mut l = Ledger::open(OneBadWrite::default()).unwrap();
        let mut o = Outbox::new();
        let mut book = four_quotes();
        let now = NOW + 4 * DAY;
        let plan = book.plan_follow_ups(OWNER, Some(now), &mut l, &sc).unwrap();
        let id = plan.prompt.unwrap().batch_id;
        let mut yes = |l: &mut Ledger<OneBadWrite>, at: u64| {
            book.approve_and_stage(
                OWNER,
                Role::Owner,
                &id,
                "wf-quote-followup",
                &"1".repeat(64),
                "2027-01",
                Some(at),
                &Gate::new(&facts),
                &mut o,
                l,
                &sc,
            )
        };
        l.store_mut().fail_after = Some(write);
        if yes(&mut l, now + 1).is_err() {
            failures += 1;
            l.store_mut().fail_after = None;
            l.resume().unwrap();
            assert_eq!(yes(&mut l, now + 2).unwrap().len(), 4, "write {write}");
        }
        assert_eq!(o.items().len(), 4, "write {write}");
        for q in ["Q-1", "Q-2", "Q-3", "Q-4"] {
            assert_eq!(
                book.get(OWNER, q).unwrap().nudges_sent,
                1,
                "{q}, write {write}"
            );
        }
    }
    assert!(failures >= 12, "{failures}");
}

/// Quote Q-01, staged with the owner's yes, waiting in the outbox.
fn staged_nudge(valid_until: u64) -> (Outbox, Ledger<MemoryStore>, ScopeBook, ChatAdapter) {
    let (version_hash, mut ledger, scope_book) = setup_scope_and_ledger();
    let sc = scanner();
    let mut book = QuoteFollowUpBook::new(OWNER).unwrap();
    let sent_at = NOW - DEFAULT_NUDGE_AFTER_SECS - 60;
    book.add_sent_quote(OWNER, "Q-01", "K01", 250_000, sent_at, valid_until)
        .unwrap();
    let plan = book
        .plan_follow_ups(OWNER, Some(NOW), &mut ledger, &sc)
        .unwrap();
    let facts = Facts {
        max_length: 300,
        ..Facts::default()
    };
    let mut outbox = Outbox::new();
    let staged = book
        .approve_and_stage(
            OWNER,
            Role::Owner,
            &plan.prompt.unwrap().batch_id,
            "wf-quote-followup",
            &version_hash,
            "2027-01-01",
            Some(NOW + 10),
            &Gate::new(&facts),
            &mut outbox,
            &mut ledger,
            &sc,
        )
        .unwrap();
    assert_eq!(staged.len(), 1);
    let adapter = followup_adapter(&mut ledger);
    (outbox, ledger, scope_book, adapter)
}

fn sent_at_time(valid_until: u64, at: u64) -> (usize, Outbox) {
    let (mut outbox, mut ledger, mut scope_book, mut adapter) = staged_nudge(valid_until);
    dispatch_due_in_scope(
        &mut outbox,
        &mut ledger,
        &scanner(),
        Some(at),
        SUITE,
        &mut adapter,
        &mut scope_book,
    )
    .unwrap();
    verify(&ledger.store().entries().unwrap()).unwrap();
    (adapter.deliveries().len(), outbox)
}

/// T-PL-955: a pause or a program that was off can hold a nudge past the quote's last day.
#[test]
fn a_nudge_held_past_the_quotes_last_moment_is_not_sent() {
    let valid_until = NOW + 86_400;
    assert_eq!(sent_at_time(valid_until, valid_until - 1).0, 1);
    let (sent, outbox) = sent_at_time(valid_until, valid_until);
    assert_eq!(sent, 0);
    assert_eq!(outbox.items()[0].status, ItemStatus::Undone);
}
