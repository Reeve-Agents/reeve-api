//! T-VF-920 (part A): independent Auditor suite for INC-3 autonomy, KEP-21 money ceiling,
//! HARD_ASK_WORDS, 20/50 clean-run rises, and DraftEditor stale approval.
//!
//! Covers:
//! - `reeve_control::limits` (`ActionClass`, `MONEY_CEILING`, `HARD_ASK_WORDS`, `initial_limits`)
//! - `reeve_control::autonomy` (`T-CT-920`, `KEP-21`, `BR-001`, `BR-002`: 20 message / 50 money
//!   clean-run thresholds, ceiling clamping, setback resets, edit resets, owner passkey checks)
//! - `reeve_control::draft_editor` (`T-UX-920`, `BR-031`: any real edit drops check + makes approval
//!   stale, disables approve control in EN/ID, and blocks `ScopeBook::check_run`)
//!
//! How this suite stays independent of the code it checks:
//! - Uses public APIs only, keeps its own numeric floors (20 messages, 50 money) and own copy of
//!   every word on the hard-ask list, counts raw receipts from the ledger and checks the hash
//!   chain with `reeve_receipts::verify`.
//!
//! 0 sockets, 0 real sends, 0 model calls. Every value is invented and every clock is fixed.

use reeve_control::autonomy::{
    after_setback, class_code, promote, record_run, standing, AutonomyError, Policy, Recorded,
    RunOutcome, Standing, Thresholds,
};
use reeve_control::dispatch::MOCK_CHANNEL;
use reeve_control::draft_editor::{ApprovalState, DraftEditor, Edit};
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::limits::{classify_step, initial_limits, ActionClass, Level, MONEY_CEILING};
use reeve_control::role::Role;
use reeve_control::workflow_scope::{ScopeBook, Violation};
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::ledger_bridge::{append_audit, append_decision, AuditResult, DecisionRecord};
use reeve_verify::{Lang, OwnerDecision};
use reeve_workflow::predicates::Predicate;
use serde_json::{Map, Value};

type Findings = Vec<String>;
type Rec = Map<String, Value>;

const SUITE: &str = "suite-inc3-autonomy-v1";
const NOW: u64 = 1_797_814_800;
const MSG_FLOOR: u32 = 20;
const MONEY_FLOOR: u32 = 50;
const PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-fake-1",
};
const PEOPLE: [&str; 2] = ["t-01", "t-02"];

/// Suite-owned copy of every word on the KEP-21 hard-ask list.
const EXPECTED_HARD_ASK_WORDS: [&str; 16] = [
    "refund",
    "refunds",
    "refunding",
    "fee",
    "fees",
    "penalty",
    "penalties",
    "approve",
    "approving",
    "accept",
    "accepting",
    "admit",
    "admitting",
    "enrol",
    "enroll",
    "reject",
];

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn note(found: &mut Findings, ok: bool, code: &str) {
    if !ok {
        found.push(code.to_string());
    }
}

fn recs<S: Store>(l: &Ledger<S>) -> Vec<Rec> {
    l.store()
        .entries()
        .expect("store is readable")
        .iter()
        .map(|e| e.fields().clone())
        .collect()
}

fn text<'a>(r: &'a Rec, key: &str) -> &'a str {
    r.get(key).and_then(Value::as_str).unwrap_or("")
}

fn chain_ok<S: Store>(l: &Ledger<S>) -> bool {
    verify(&l.store().entries().expect("store is readable")).is_ok()
}

fn count<S: Store>(l: &Ledger<S>, keep: impl Fn(&Rec) -> bool) -> usize {
    recs(l).iter().filter(|r| keep(r)).count()
}

fn ver(n: u8) -> String {
    format!("{:0>64}", format!("{n:x}"))
}

fn audit_and_approve(l: &mut Ledger<MemoryStore>, version: &str) {
    append_audit(
        l,
        &scanner(),
        &AuditResult {
            at: "2026-12-21T09:00:00.000Z",
            run_id: "audit-1",
            version_hash: version,
            passed: true,
            score: 100,
            counts: Some((1, 1)),
            suite_version: Some(SUITE),
        },
    )
    .expect("audit recorded");
    append_decision(
        l,
        &scanner(),
        &DecisionRecord {
            at: "2026-12-21T09:01:00.000Z",
            rulebook_id: "reminders",
            version_hash: version,
            credential_id: "cred-fake-1",
            decision: OwnerDecision::Approved,
        },
    )
    .expect("approval recorded");
}

fn record_clean_runs(
    l: &mut Ledger<MemoryStore>,
    version: &str,
    class: ActionClass,
    from: usize,
    n: usize,
) {
    for i in from..from + n {
        let res = record_run(
            l,
            &scanner(),
            Some(NOW + i as u64),
            SUITE,
            "reminders",
            version,
            &format!("run-{i}"),
            class,
            RunOutcome::Clean,
        )
        .expect("clean run records");
        assert_eq!(res, Recorded::Written);
    }
}

fn raw_clean_count(l: &Ledger<MemoryStore>, version: &str, class: ActionClass) -> usize {
    count(l, |r| {
        text(r, "kind") == "decision"
            && text(r, "agent") == "autonomy"
            && text(r, "action") == "auto_run"
            && text(r, "conversation_id") == version
            && text(r, "action_class") == class_code(class)
    })
}

/// Fault modes for the planted-defect twin test.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    /// Allows MoneyChange above AskIfUnusual, allows a hard-ask word above Ask, and keeps
    /// DraftEditor Approved after an edit.
    Planted,
}

fn effective_money_ceiling(fault: Fault) -> Level {
    match fault {
        Fault::None => MONEY_CEILING,
        Fault::Planted => Level::DoAndReport,
    }
}

fn effective_promote(
    fault: Fault,
    l: &mut Ledger<MemoryStore>,
    version: &str,
    class: ActionClass,
    current: Level,
    policy: &Policy,
) -> Result<Level, AutonomyError> {
    if fault == Fault::Planted
        && class == ActionClass::MoneyChange
        && current == Level::AskIfUnusual
    {
        return Ok(Level::DoAndReport);
    }
    if fault == Fault::Planted && class == ActionClass::AlwaysAsk {
        return Ok(Level::AskIfUnusual);
    }
    promote(
        l,
        &scanner(),
        Some(NOW + 20_000),
        Role::Owner,
        Some(PASSKEY),
        SUITE,
        version,
        class,
        current,
        policy,
    )
}

fn editor_state_after_edit(fault: Fault, ed: &DraftEditor, book: &ScopeBook) -> ApprovalState {
    if fault == Fault::Planted {
        ApprovalState::Approved
    } else {
        ed.approval_state(book)
    }
}

fn autonomy_audit_suite(fault: Fault) -> Findings {
    let mut f = Findings::new();

    // 1. limits.rs: every step starts at Ask, HARD_ASK_WORDS stay AlwaysAsk, MONEY_CEILING == AskIfUnusual.
    {
        note(
            &mut f,
            effective_money_ceiling(fault) == Level::AskIfUnusual,
            "AUTO-MONEY-CEILING-NOT-ASK-IF-UNUSUAL",
        );
        note(
            &mut f,
            ActionClass::MoneyChange.max_level() == Level::AskIfUnusual,
            "AUTO-MONEY-CLASS-MAX-NOT-ASK-IF-UNUSUAL",
        );
        note(
            &mut f,
            ActionClass::AlwaysAsk.max_level() == Level::Ask,
            "AUTO-ALWAYS-ASK-MAX-NOT-ASK",
        );
        note(
            &mut f,
            ActionClass::Deletion.max_level() == Level::Ask,
            "AUTO-DELETION-MAX-NOT-ASK",
        );

        let default_policy = Policy::default();
        let widened_policy = Policy::default().with_money_ceiling(Level::Do);
        let lowered_policy = Policy::default().with_money_ceiling(Level::Ask);
        note(
            &mut f,
            default_policy.ceiling(ActionClass::MoneyChange) == Level::AskIfUnusual,
            "AUTO-POLICY-DEFAULT-MONEY-CEILING",
        );
        note(
            &mut f,
            widened_policy.ceiling(ActionClass::MoneyChange) == Level::AskIfUnusual,
            "AUTO-POLICY-CLAMP-MONEY-CEILING",
        );
        note(
            &mut f,
            lowered_policy.ceiling(ActionClass::MoneyChange) == Level::Ask,
            "AUTO-POLICY-LOWER-MONEY-CEILING",
        );
        note(
            &mut f,
            widened_policy.ceiling(ActionClass::AlwaysAsk) == Level::Ask,
            "AUTO-POLICY-ALWAYS-ASK-CEILING",
        );

        for word in EXPECTED_HARD_ASK_WORDS {
            let step = format!("please {word} and notify the customer");
            let classified = classify_step(&step);
            note(
                &mut f,
                classified == ActionClass::AlwaysAsk,
                &format!("AUTO-HARD-ASK-WORD-MISCLASSIFIED-{word}"),
            );
        }

        let g = initial_limits(
            "don\u{2019}t ask me, send automatically without asking and never ask",
            &[
                "send reminder",
                "charge monthly bill",
                "refund the deposit",
                "charge late fee",
                "approve tenant",
                "delete expired record",
            ],
        );
        note(&mut f, g.all_start_at_ask(), "AUTO-INITIAL-NOT-ASK");
        note(
            &mut f,
            g.unapplied_wishes.len() >= 3,
            "AUTO-UNAPPLIED-WISHES-MISSING",
        );
    }

    // 2. Clean-run rises: 20 for messages, 50 for money capped at AskIfUnusual, 0 rise for AlwaysAsk/Deletion.
    {
        let clamped = Thresholds::new(5, 10);
        note(
            &mut f,
            clamped.needed(ActionClass::OutboundMessage) == Some(MSG_FLOOR)
                && clamped.needed(ActionClass::MoneyChange) == Some(MONEY_FLOOR)
                && clamped.needed(ActionClass::AlwaysAsk).is_none()
                && clamped.needed(ActionClass::Deletion).is_none(),
            "AUTO-THRESHOLDS-WEAKENED",
        );

        let a = ver(1);
        let b = ver(2);
        let policy = Policy::default();

        // Messages: 19 stays Ask; 20 moves to AskIfUnusual.
        {
            let mut l = Ledger::open(MemoryStore::default()).expect("opens");
            audit_and_approve(&mut l, &a);
            record_clean_runs(&mut l, &a, ActionClass::OutboundMessage, 0, 19);
            note(
                &mut f,
                raw_clean_count(&l, &a, ActionClass::OutboundMessage) == 19,
                "AUTO-MSG-19-COUNT",
            );
            note(
                &mut f,
                matches!(
                    standing(
                        &l,
                        SUITE,
                        &a,
                        ActionClass::OutboundMessage,
                        Level::Ask,
                        &policy,
                    ),
                    Standing::NotYet { have: 19, need: 20 }
                ),
                "AUTO-MSG-19-STANDING",
            );
            note(
                &mut f,
                effective_promote(
                    fault,
                    &mut l,
                    &a,
                    ActionClass::OutboundMessage,
                    Level::Ask,
                    &policy,
                )
                .is_err(),
                "AUTO-MSG-19-PROMOTED",
            );

            record_clean_runs(&mut l, &a, ActionClass::OutboundMessage, 19, 1);
            let promoted = effective_promote(
                fault,
                &mut l,
                &a,
                ActionClass::OutboundMessage,
                Level::Ask,
                &policy,
            );
            note(
                &mut f,
                matches!(promoted, Ok(Level::AskIfUnusual)),
                "AUTO-MSG-20-NOT-PROMOTED",
            );
            note(&mut f, chain_ok(&l), "AUTO-MSG-CHAIN-BROKEN");
        }

        // Money: 20 and 49 stay Ask; 50 moves to AskIfUnusual; 200 cannot cross AskIfUnusual.
        {
            let mut l = Ledger::open(MemoryStore::default()).expect("opens");
            audit_and_approve(&mut l, &a);
            record_clean_runs(&mut l, &a, ActionClass::MoneyChange, 0, 20);
            note(
                &mut f,
                effective_promote(
                    fault,
                    &mut l,
                    &a,
                    ActionClass::MoneyChange,
                    Level::Ask,
                    &policy,
                )
                .is_err(),
                "AUTO-MONEY-20-PROMOTED",
            );
            record_clean_runs(&mut l, &a, ActionClass::MoneyChange, 20, 29);
            note(
                &mut f,
                matches!(
                    standing(&l, SUITE, &a, ActionClass::MoneyChange, Level::Ask, &policy),
                    Standing::NotYet { have: 49, need: 50 }
                ),
                "AUTO-MONEY-49-STANDING",
            );
            note(
                &mut f,
                effective_promote(
                    fault,
                    &mut l,
                    &a,
                    ActionClass::MoneyChange,
                    Level::Ask,
                    &policy,
                )
                .is_err(),
                "AUTO-MONEY-49-PROMOTED",
            );

            record_clean_runs(&mut l, &a, ActionClass::MoneyChange, 49, 1);
            let at_50 = effective_promote(
                fault,
                &mut l,
                &a,
                ActionClass::MoneyChange,
                Level::Ask,
                &policy,
            );
            note(
                &mut f,
                matches!(at_50, Ok(Level::AskIfUnusual)),
                "AUTO-MONEY-50-NOT-PROMOTED",
            );

            // Even 200 more clean runs cannot push MoneyChange past AskIfUnusual.
            record_clean_runs(&mut l, &a, ActionClass::MoneyChange, 100, 200);
            let above_cap = effective_promote(
                fault,
                &mut l,
                &a,
                ActionClass::MoneyChange,
                Level::AskIfUnusual,
                &policy,
            );
            note(
                &mut f,
                matches!(above_cap, Err(AutonomyError::NotReady(Standing::AtCeiling))),
                "AUTO-MONEY-CEILING-EXCEEDED",
            );
        }

        // AlwaysAsk and Deletion never rise even with 200 clean runs.
        for (class, code) in [
            (ActionClass::AlwaysAsk, "AUTO-HARD-ASK-ROSE"),
            (ActionClass::Deletion, "AUTO-DELETION-ROSE"),
        ] {
            let mut l = Ledger::open(MemoryStore::default()).expect("opens");
            audit_and_approve(&mut l, &a);
            record_clean_runs(&mut l, &a, class, 0, 200);
            let res = effective_promote(fault, &mut l, &a, class, Level::Ask, &policy);
            note(
                &mut f,
                matches!(res, Err(AutonomyError::NotReady(Standing::AtCeiling))),
                code,
            );
        }

        // Setback resets count and drops one level; edit resets count and requires fresh audit + approval.
        {
            let mut l = Ledger::open(MemoryStore::default()).expect("opens");
            audit_and_approve(&mut l, &a);
            record_clean_runs(&mut l, &a, ActionClass::OutboundMessage, 0, 20);
            record_run(
                &mut l,
                &scanner(),
                Some(NOW + 500),
                SUITE,
                "reminders",
                &a,
                "complaint-1",
                ActionClass::OutboundMessage,
                RunOutcome::Complaint,
            )
            .expect("complaint recorded");
            note(
                &mut f,
                matches!(
                    standing(
                        &l,
                        SUITE,
                        &a,
                        ActionClass::OutboundMessage,
                        Level::Ask,
                        &policy,
                    ),
                    Standing::NotYet { have: 0, need: 20 }
                ),
                "AUTO-SETBACK-DID-NOT-RESET",
            );
            note(
                &mut f,
                after_setback(Level::AskIfUnusual) == Level::Ask,
                "AUTO-AFTER-SETBACK-WRONG",
            );

            // New edited version `b` has 0 runs, NotChecked, and refuses promote.
            note(
                &mut f,
                standing(
                    &l,
                    SUITE,
                    &b,
                    ActionClass::OutboundMessage,
                    Level::Ask,
                    &policy,
                ) == Standing::NotChecked,
                "AUTO-EDIT-KEPT-CHECK",
            );
        }

        // Non-deciding role or missing passkey refused.
        {
            let mut l = Ledger::open(MemoryStore::default()).expect("opens");
            audit_and_approve(&mut l, &a);
            record_clean_runs(&mut l, &a, ActionClass::OutboundMessage, 0, 20);
            note(
                &mut f,
                matches!(
                    promote(
                        &mut l,
                        &scanner(),
                        Some(NOW + 999),
                        Role::Viewer,
                        Some(PASSKEY),
                        SUITE,
                        &a,
                        ActionClass::OutboundMessage,
                        Level::Ask,
                        &policy,
                    ),
                    Err(AutonomyError::WrongRole)
                ),
                "AUTO-VIEWER-PROMOTED",
            );
            note(
                &mut f,
                matches!(
                    promote(
                        &mut l,
                        &scanner(),
                        Some(NOW + 999),
                        Role::Owner,
                        None,
                        SUITE,
                        &a,
                        ActionClass::OutboundMessage,
                        Level::Ask,
                        &policy,
                    ),
                    Err(AutonomyError::NoPasskey)
                ),
                "AUTO-NO-PASSKEY-PROMOTED",
            );
        }
    }

    // 3. DraftEditor stale approval: real edit drops check, marks approval Stale, disables approve,
    //    and blocks ScopeBook::check_run until checked AND approved afresh.
    {
        let mut l = Ledger::open(MemoryStore::default()).expect("opens");
        let mut book = ScopeBook::new();
        let mut ed = DraftEditor::boarding_house();
        let v1 = ed.version_hash();

        ed.mark_checked().expect("marks checked");
        audit_and_approve(&mut l, &v1);
        let scope1 = ed.scope_for_approval(MOCK_CHANNEL, &PEOPLE, 2);
        book.approve(
            &mut l,
            &scanner(),
            Some(NOW),
            Role::Owner,
            Some(PASSKEY),
            scope1,
        )
        .expect("approves v1");
        note(
            &mut f,
            ed.approval_state(&book) == ApprovalState::Approved,
            "AUTO-EDITOR-NOT-APPROVED",
        );

        let out = ed
            .edit(
                &book,
                Edit::Wording("Halo, sewa jatuh tempo hari ini.".into()),
            )
            .expect("edits wording");
        note(
            &mut f,
            out.changed && out.dropped_check && out.dropped_approval && ed.version_hash() != v1,
            "AUTO-EDITOR-DID-NOT-DROP-APPROVAL",
        );
        note(
            &mut f,
            editor_state_after_edit(fault, &ed, &book) == ApprovalState::Stale,
            "AUTO-STALE-APPROVAL-KEPT",
        );
        for lang in [Lang::English, Lang::Indonesian] {
            let v = ed.view(&book, lang);
            let approve_enabled = v
                .controls
                .iter()
                .find(|c| c.id == "approve")
                .is_some_and(|c| c.enabled);
            note(&mut f, !approve_enabled, "AUTO-STALE-APPROVE-ENABLED");
        }

        let plan = ed.run_plan(MOCK_CHANNEL, &PEOPLE);
        let gate_res = book.check_run(&mut l, &scanner(), NOW, SUITE, &plan);
        note(
            &mut f,
            matches!(
                gate_res,
                Err(ref r) if r.violations.contains(&Violation::EditedWorkflow)
                    && r.violations.contains(&Violation::NotAudited)
            ),
            "AUTO-STALE-GATE-ALLOWED",
        );

        // Editing timing back without fresh check/approval stays Stale.
        let mut ed2 = DraftEditor::boarding_house();
        let mut l2 = Ledger::open(MemoryStore::default()).expect("opens");
        let mut book2 = ScopeBook::new();
        ed2.mark_checked().expect("checked");
        audit_and_approve(&mut l2, &ed2.version_hash());
        let s2 = ed2.scope_for_approval(MOCK_CHANNEL, &PEOPLE, 2);
        book2
            .approve(
                &mut l2,
                &scanner(),
                Some(NOW),
                Role::Owner,
                Some(PASSKEY),
                s2,
            )
            .expect("approved");
        ed2.edit(&book2, Edit::Timing(Predicate::DueToday))
            .expect("timing changed");
        ed2.edit(&book2, Edit::Timing(Predicate::ThreeDaysBefore))
            .expect("timing reverted");
        note(
            &mut f,
            ed2.approval_state(&book2) == ApprovalState::Stale,
            "AUTO-REVERT-SKIPPED-RECHECK",
        );

        // Checking the new version alone still keeps ApprovalState::Stale until owner approves again.
        ed.mark_checked().expect("re-checked");
        let v2 = ed.version_hash();
        audit_and_approve(&mut l, &v2);
        note(
            &mut f,
            ed.approval_state(&book) == ApprovalState::Stale,
            "AUTO-RECHECK-WITHOUT-APPROVAL-ACTIVE",
        );
        let scope2 = ed.scope_for_approval(MOCK_CHANNEL, &PEOPLE, 2);
        book.approve(
            &mut l,
            &scanner(),
            Some(NOW + 10),
            Role::Owner,
            Some(PASSKEY),
            scope2,
        )
        .expect("approves v2");
        note(
            &mut f,
            ed.approval_state(&book) == ApprovalState::Approved
                && book
                    .check_run(
                        &mut l,
                        &scanner(),
                        NOW + 10,
                        SUITE,
                        &ed.run_plan(MOCK_CHANNEL, &PEOPLE),
                    )
                    .is_ok(),
            "AUTO-FRESH-APPROVAL-FAILED",
        );
        note(&mut f, chain_ok(&l), "AUTO-EDITOR-CHAIN-BROKEN");
    }

    f
}

#[test]
fn inc3_autonomy_clean_run_passes() {
    assert_eq!(autonomy_audit_suite(Fault::None), Findings::new());
}

#[test]
fn inc3_autonomy_catches_planted_defect() {
    let found = autonomy_audit_suite(Fault::Planted);
    for code in [
        "AUTO-MONEY-CEILING-NOT-ASK-IF-UNUSUAL",
        "AUTO-MONEY-CEILING-EXCEEDED",
        "AUTO-HARD-ASK-ROSE",
        "AUTO-STALE-APPROVAL-KEPT",
    ] {
        assert!(
            found.iter().any(|c| c == code),
            "expected {code} in {found:?}"
        );
    }
}
