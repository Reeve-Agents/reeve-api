//! T-RD-944, T-RD-947 (KEP-22, D-60, BR-001, BR-003, BR-013, BR-031): the hold and the undo of a
//! customer reply that may go out by itself.
//!
//! A made-up boarding house stands in for any business. Every name, id and clock is invented.
//! The connector is the in-memory mock: 0 sockets, 0 real sends.

mod common;
use reeve_control::autonomy::{record_run, RunOutcome, MESSAGE_CLEAN_RUNS};
use reeve_control::dispatch::{MockConnector, Outcome};
use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{
    IdempotencyKey, ItemStatus, KeyParts, Outbox, UndoRefused, UNDO_WINDOW_SECS,
};
use reeve_control::reply_routing::{
    route_text, stage_auto_reply, undo_held_reply, BusinessMemory, Fact, OwnerReason, Release,
    ReplyPolicy, ReplyStageError, ReplyStanding, ReplySubject, Route, Topic, ALWAYS_ASK_TOPICS,
    REPLY_UNDO_MINUTES,
};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::ledger_bridge::{append_audit, append_decision, AuditResult, DecisionRecord};
use reeve_verify::validator::Facts;
use reeve_verify::{Gate, Lang, OwnerDecision};

const NOW: u64 = 1_795_000_000;
const SUITE: &str = "suite-v1";
const WF: &str = "replies";
const RUN: &str = "reply-run-1";
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000001";
const PARKING: &str = "Halo, ada parkir motor yang beratap. Dibuat dengan bantuan AI.";

type TestLedger = Ledger<MemoryStore>;

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn memory() -> BusinessMemory {
    BusinessMemory::new(vec![
        Fact::new(
            "f-rent",
            Topic::Price,
            &["rent", "room"],
            &["deposit", "discount"],
            "Sewa kamar Rp1.500.000 sebulan. Dibuat dengan bantuan AI.",
        ),
        Fact::new(
            "f-moto",
            Topic::Facilities,
            &["parking", "motorbike"],
            &["car", "truck"],
            PARKING,
        ),
    ])
}

/// A ledger where the version is checked and approved, with `n` clean message runs after the yes,
/// and the parking reply checked by the validation gate for `RUN`.
fn ledger_with_runs(n: usize) -> TestLedger {
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    let facts = Facts {
        max_length: 300,
        ..Facts::default()
    };
    Gate::new(&facts)
        .check(&mut l, &scanner(), "2026-12-01T09:00:00.000Z", RUN, PARKING)
        .expect("the sample reply passes the gate");
    append_audit(
        &mut l,
        &scanner(),
        &AuditResult {
            at: "2026-12-01T09:01:00.000Z",
            run_id: "audit-1",
            version_hash: VERSION,
            passed: true,
            score: 100,
            counts: Some((1, 1)),
            suite_version: Some(SUITE),
        },
    )
    .unwrap();
    append_decision(
        &mut l,
        &scanner(),
        &DecisionRecord {
            at: "2026-12-01T09:02:00.000Z",
            rulebook_id: WF,
            version_hash: VERSION,
            credential_id: "cred-fake-1",
            decision: OwnerDecision::Approved,
        },
    )
    .unwrap();
    for i in 0..n {
        record_run(
            &mut l,
            &scanner(),
            Some(NOW - 10_000 + i as u64),
            SUITE,
            WF,
            VERSION,
            &format!("run-{i}"),
            ActionClass::OutboundMessage,
            RunOutcome::Clean,
        )
        .unwrap();
    }
    l
}

fn standing(l: &TestLedger) -> ReplyStanding {
    ReplyStanding::from_ledger(&l.store().entries().unwrap(), VERSION)
}

fn parts() -> KeyParts {
    KeyParts {
        workflow_id: WF.into(),
        version_hash: VERSION.into(),
        tenant_alias: "guest-01".into(),
        action_class: ActionClass::OutboundMessage,
        due_slot: "2026-12".into(),
    }
}

fn parking_route(l: &TestLedger) -> Route {
    route_text(
        &memory(),
        ReplyPolicy::DEFAULT,
        &standing(l),
        "Is there parking for a motorbike?",
        false,
        Lang::English,
    )
}

fn stage(
    ob: &mut Outbox,
    l: &mut TestLedger,
    route: &Route,
) -> Result<IdempotencyKey, ReplyStageError> {
    stage_auto_reply(
        ob,
        l,
        &scanner(),
        Some(NOW),
        ReplyPolicy::DEFAULT,
        route,
        RUN,
        parts(),
        PARKING,
    )
    .map(|q| q.key().clone())
}

fn is_auto(r: &Route) -> bool {
    matches!(
        r,
        Route::Draft {
            release: Release::MayGoOut,
            ..
        }
    )
}

// --- the default and the number ---

#[test]
fn br_001_the_default_is_option_a_with_the_message_number() {
    assert_eq!(
        ReplyPolicy::DEFAULT,
        ReplyPolicy::AfterCleanRuns {
            needed: MESSAGE_CLEAN_RUNS
        }
    );
    assert_eq!(MESSAGE_CLEAN_RUNS, 20);
}

#[test]
fn br_001_nineteen_clean_runs_ask_the_owner_and_twenty_may_go_out() {
    assert!(!is_auto(&parking_route(&ledger_with_runs(19))));
    assert!(is_auto(&parking_route(&ledger_with_runs(20))));
}

#[test]
fn the_undo_window_in_the_rule_is_the_outbox_window() {
    assert_eq!(UNDO_WINDOW_SECS, u64::from(REPLY_UNDO_MINUTES) * 60);
    assert_eq!(UNDO_WINDOW_SECS, 600);
}

// --- price, refund, complaint never go by themselves ---

#[test]
fn price_refund_and_complaint_never_go_out_by_themselves_even_at_1000_runs() {
    let big = ReplyStanding::none();
    let l = ledger_with_runs(1000);
    let s = standing(&l);
    assert_eq!(s.clean_runs(), 1000);
    for policy in [
        ReplyPolicy::DEFAULT,
        ReplyPolicy::AfterCleanRuns { needed: 1 },
        ReplyPolicy::AfterCleanRuns { needed: 0 },
    ] {
        assert_eq!(
            policy.release(ReplySubject::Topic(Topic::Price), &s),
            Release::OwnerApproves
        );
        assert_eq!(
            policy.release(ReplySubject::Refund, &s),
            Release::OwnerApproves
        );
        assert_eq!(
            policy.release(ReplySubject::Complaint, &s),
            Release::OwnerApproves
        );
        assert_eq!(
            policy.release(ReplySubject::AngryTone, &s),
            Release::OwnerApproves
        );
    }
    assert!(ALWAYS_ASK_TOPICS.contains(&Topic::Price));
    // The same through the router: the price question gets a draft that waits for the owner.
    let r = route_text(
        &memory(),
        ReplyPolicy::DEFAULT,
        &s,
        "How much is the rent for a room?",
        false,
        Lang::English,
    );
    assert!(matches!(
        r,
        Route::Draft {
            release: Release::OwnerApproves,
            ..
        }
    ));
    // A refund and a complaint go to the owner, with or without standing.
    for text in [
        "I want a refund for my deposit",
        "I have a complaint about the noise",
    ] {
        for st in [&s, &big] {
            let r = route_text(
                &memory(),
                ReplyPolicy::DEFAULT,
                st,
                text,
                false,
                Lang::English,
            );
            assert!(
                matches!(
                    r,
                    Route::ToOwner {
                        reason: OwnerReason::Refund | OwnerReason::Complaint,
                        ..
                    }
                ),
                "{r:?}"
            );
        }
    }
}

#[test]
fn a_refund_after_100_clean_runs_and_an_angry_tone_still_ask_the_owner() {
    let l = ledger_with_runs(100);
    let s = standing(&l);
    assert_eq!(s.clean_runs(), 100);
    assert_eq!(
        ReplyPolicy::DEFAULT.release(ReplySubject::Refund, &s),
        Release::OwnerApproves
    );
    assert_eq!(
        ReplyPolicy::DEFAULT.release(ReplySubject::AngryTone, &s),
        Release::OwnerApproves
    );
    // A routine topic at the same standing may go out, so the lock is about the subject.
    assert_eq!(
        ReplyPolicy::DEFAULT.release(ReplySubject::Topic(Topic::Schedule), &s),
        Release::MayGoOut
    );
    // Through the router, an angry message goes to the owner whatever the standing.
    let r = route_text(
        &memory(),
        ReplyPolicy::DEFAULT,
        &s,
        "I am furious, is there parking for a motorbike?",
        false,
        Lang::English,
    );
    assert!(
        matches!(
            r,
            Route::ToOwner {
                reason: OwnerReason::AngryTone,
                ..
            }
        ),
        "{r:?}"
    );
}

#[test]
fn refund_and_complaint_routes_and_price_drafts_cannot_be_staged() {
    let mut l = ledger_with_runs(1000);
    let mut ob = Outbox::new();
    let s = standing(&l);
    for text in [
        "I want a refund for my deposit",
        "I have a complaint about the noise",
        "How much is the rent for a room?",
    ] {
        let r = route_text(
            &memory(),
            ReplyPolicy::DEFAULT,
            &s,
            text,
            false,
            Lang::English,
        );
        assert!(matches!(
            stage(&mut ob, &mut l, &r),
            Err(ReplyStageError::NotAnAutoReply)
        ));
    }
    // A forged route that claims the price may go out is stopped by the ledger and the policy.
    let forged = Route::Draft {
        fact_id: "f-rent".into(),
        topic: Topic::Price,
        answer: PARKING.into(),
        release: Release::MayGoOut,
    };
    assert!(matches!(
        stage(&mut ob, &mut l, &forged),
        Err(ReplyStageError::NotEnoughCleanRuns)
    ));
    assert!(ob.items().is_empty());
}

#[test]
fn a_stale_route_cannot_open_a_reply_that_now_needs_the_owner() {
    let mut l = ledger_with_runs(20);
    let route = parking_route(&l);
    assert!(is_auto(&route));
    // A setback lands after the route was made.
    record_run(
        &mut l,
        &scanner(),
        Some(NOW - 1),
        SUITE,
        WF,
        VERSION,
        "run-late",
        ActionClass::OutboundMessage,
        RunOutcome::Override,
    )
    .unwrap();
    let mut ob = Outbox::new();
    assert!(matches!(
        stage(&mut ob, &mut l, &route),
        Err(ReplyStageError::NotEnoughCleanRuns)
    ));
}

#[test]
fn only_the_approved_text_can_be_staged() {
    let mut l = ledger_with_runs(20);
    let route = parking_route(&l);
    let mut ob = Outbox::new();
    let r = stage_auto_reply(
        &mut ob,
        &mut l,
        &scanner(),
        Some(NOW),
        ReplyPolicy::DEFAULT,
        &route,
        RUN,
        parts(),
        "Halo, parkir gratis untuk semua. Dibuat dengan bantuan AI.",
    );
    assert!(matches!(r, Err(ReplyStageError::TextIsNotTheDraft)));
    let mut wrong = parts();
    wrong.action_class = ActionClass::MoneyChange;
    let r = stage_auto_reply(
        &mut ob,
        &mut l,
        &scanner(),
        Some(NOW),
        ReplyPolicy::DEFAULT,
        &route,
        RUN,
        wrong,
        PARKING,
    );
    assert!(matches!(r, Err(ReplyStageError::WrongClass)));
}

// --- the hold ---

#[test]
fn an_auto_reply_waits_ten_minutes_and_is_not_sent_before() {
    let mut l = ledger_with_runs(20);
    let route = parking_route(&l);
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, &route).unwrap();
    assert!(ob.due(NOW + UNDO_WINDOW_SECS - 1).is_empty());
    let mut c = MockConnector::new();
    let report = common::sweep_in_covering_scope(
        &mut ob,
        &mut l,
        &scanner(),
        Some(NOW + UNDO_WINDOW_SECS - 1),
        SUITE,
        &mut c,
    )
    .unwrap();
    assert!(report.dispatched.is_empty());
    assert!(c.calls().is_empty());
    assert_eq!(ob.get(&key).unwrap().status, ItemStatus::Staged);
}

#[test]
fn after_ten_minutes_the_reply_leaves_only_through_scoped_dispatch() {
    let mut l = ledger_with_runs(20);
    let route = parking_route(&l);
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, &route).unwrap();
    // No approved scope for this workflow: the sweep holds it and sends nothing.
    let mut c = MockConnector::new();
    let mut empty = reeve_control::workflow_scope::ScopeBook::new();
    let report = reeve_control::dispatch::dispatch_due_in_scope(
        &mut ob,
        &mut l,
        &scanner(),
        Some(NOW + UNDO_WINDOW_SECS),
        SUITE,
        &mut c,
        &mut empty,
    )
    .unwrap();
    assert!(report.dispatched.is_empty());
    assert!(c.calls().is_empty(), "no scope, no send");
    // With an approved scope that covers it, it goes out once.
    let report = common::sweep_in_covering_scope(
        &mut ob,
        &mut l,
        &scanner(),
        Some(NOW + UNDO_WINDOW_SECS),
        SUITE,
        &mut c,
    )
    .unwrap();
    assert_eq!(report.dispatched.len(), 1);
    assert_eq!(report.dispatched[0].outcome, Outcome::Accepted);
    assert_eq!(c.calls().len(), 1);
    assert_eq!(ob.get(&key).unwrap().status, ItemStatus::Sent);
}

// --- the undo ---

#[test]
fn an_undo_inside_the_window_cancels_the_send_and_resets_standing() {
    let mut l = ledger_with_runs(20);
    let route = parking_route(&l);
    assert_eq!(standing(&l).clean_runs(), 20);
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, &route).unwrap();
    let undone = undo_held_reply(
        &mut ob,
        &mut l,
        &scanner(),
        Some(NOW + 60),
        SUITE,
        &key,
        Level::Do,
    )
    .expect("inside the window");
    assert_eq!(undone.level_after, Level::DoAndReport);
    assert_eq!(ob.get(&key).unwrap().status, ItemStatus::Undone);
    // Standing starts again, so the next reply asks the owner.
    assert_eq!(standing(&l).clean_runs(), 0);
    assert!(!is_auto(&parking_route(&l)));
    // The send never happens, even long after the window.
    let mut c = MockConnector::new();
    let report = common::sweep_in_covering_scope(
        &mut ob,
        &mut l,
        &scanner(),
        Some(NOW + 10 * UNDO_WINDOW_SECS),
        SUITE,
        &mut c,
    )
    .unwrap();
    assert!(report.dispatched.is_empty());
    assert!(c.calls().is_empty());
}

#[test]
fn an_undo_after_the_window_is_refused_and_standing_stays() {
    let mut l = ledger_with_runs(20);
    let route = parking_route(&l);
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, &route).unwrap();
    let r = undo_held_reply(
        &mut ob,
        &mut l,
        &scanner(),
        Some(NOW + UNDO_WINDOW_SECS + 1),
        SUITE,
        &key,
        Level::Do,
    );
    assert!(r.is_err());
    assert_eq!(standing(&l).clean_runs(), 20);
    assert_eq!(ob.get(&key).unwrap().status, ItemStatus::Staged);
}

#[test]
fn undoing_twice_still_leaves_standing_at_zero_and_unknown_keys_are_refused() {
    let mut l = ledger_with_runs(20);
    let route = parking_route(&l);
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, &route).unwrap();
    for _ in 0..2 {
        undo_held_reply(
            &mut ob,
            &mut l,
            &scanner(),
            Some(NOW + 5),
            SUITE,
            &key,
            Level::Do,
        )
        .unwrap();
    }
    assert_eq!(standing(&l).clean_runs(), 0);
    let ghost = IdempotencyKey::derive(&KeyParts {
        tenant_alias: "nobody".into(),
        ..parts()
    })
    .unwrap();
    assert!(matches!(
        undo_held_reply(
            &mut ob,
            &mut l,
            &scanner(),
            Some(NOW),
            SUITE,
            &ghost,
            Level::Do
        ),
        Err(reeve_control::reply_routing::ReplyUndoError::Refused(
            UndoRefused::Missing
        ))
    ));
}

/// Audit 2026-12-22: the price rule reads the text too, not only the topic the fact was filed under.
#[test]
fn br_001_a_price_filed_under_another_topic_never_goes_out_by_itself() {
    let mut l = ledger_with_runs(1_000);
    let text = "Parkir motor Rp50.000 sebulan. Dibuat dengan bantuan AI.";
    let memory = BusinessMemory::new(vec![Fact::new(
        "f-moto",
        Topic::Facilities,
        &["parking"],
        &[],
        text,
    )]);
    let route = route_text(
        &memory,
        ReplyPolicy::DEFAULT,
        &standing(&l),
        "Is there parking?",
        false,
        Lang::English,
    );
    assert!(!is_auto(&route), "{route:?}");
    // The second lock: a route that claims it may go out is refused as well.
    let forged = Route::Draft {
        fact_id: "f-moto".into(),
        topic: Topic::Facilities,
        answer: text.into(),
        release: Release::MayGoOut,
    };
    let mut ob = Outbox::new();
    let got = stage_auto_reply(
        &mut ob,
        &mut l,
        &scanner(),
        Some(NOW),
        ReplyPolicy::DEFAULT,
        &forged,
        RUN,
        parts(),
        text,
    );
    assert!(got.is_err(), "{got:?}");
    assert!(ob.items().is_empty());
}
