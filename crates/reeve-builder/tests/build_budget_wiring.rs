//! T-AG-924 wiring tests: every model-using build path in `reeve-builder` (`codegen::draft_messages`
//! and `repair::repair_once`) goes through `build_budget` (BR-023, KEP-18), while pure-Rust paths
//! (`tests_gen`, `gaps`, `draft_template_messages`) stay Rp0.
//!
//! Includes an independent Auditor planted-defect suite: bypassing the budget on any path fails.
//! 0 live model calls, 0 network, fixed fake clock.

use reeve_builder::build_budget::{status, BudgetCall, BuildWork, Done};
use reeve_builder::codegen::{
    draft_messages, draft_template_messages, CappedStub, Date, DraftError, Reminder, Rupiah,
    Wording,
};
use reeve_builder::cost_router::Route;
use reeve_builder::gaps::coordinator::{Coordinator, Outcome, Wording as GapWording};
use reeve_builder::gaps::rank_gaps;
use reeve_builder::repair::{repair_once, RepairError};
use reeve_builder::tests_gen::check_card;
use reeve_control::global_pause::pause;
use reeve_control::role::Role;
use reeve_control::spend_limit::{budget, set_cap, HoldReason};
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::validator::Facts;
use reeve_verify::{FlowOutcome, Gate, HeldInbox, Lang};
use reeve_workflow::copy::contains_jargon;
use serde_json::{Map, Value};
use std::cell::Cell;

const NOW: Option<u64> = Some(1_797_814_800);
const AT: &str = "2026-12-21T09:00:00.000Z";
const GOOD_DRAFT: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const BAD_DRAFT: &str = "Halo, ada diskon 50% untuk sewa kamar K01.";

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).expect("empty ledger opens")
}

fn reminder(id: &str, who: &str) -> Reminder {
    Reminder {
        bill_id: id.into(),
        pseudonym: who.into(),
        amount: Rupiah(1_250_000),
        due: Date::parse("2027-01-01").unwrap(),
        days_left: 3,
    }
}

fn draft_routes(rate: Option<u64>) -> Vec<Route<'static>> {
    vec![
        Route {
            name: "draft-expensive",
            class: BuildWork::Draft.class(),
            rate: rate.map(|r| r.saturating_add(5_000)),
        },
        Route {
            name: "draft-cheap",
            class: BuildWork::Draft.class(),
            rate,
        },
    ]
}

fn repair_routes(rate: Option<u64>) -> Vec<Route<'static>> {
    vec![
        Route {
            name: "repair-expensive",
            class: BuildWork::Repair.class(),
            rate: rate.map(|r| r.saturating_add(5_000)),
        },
        Route {
            name: "repair-cheap",
            class: BuildWork::Repair.class(),
            rate,
        },
    ]
}

fn facts() -> Facts {
    Facts {
        prices: vec![1_250_000],
        max_length: 300,
        ..Facts::default()
    }
}

fn assert_plain_en_id(notice: &reeve_builder::build_budget::HeldNotice) {
    for lang in [Lang::English, Lang::Indonesian] {
        let msg = notice.owner_message(lang);
        assert!(!msg.trim().is_empty(), "{lang:?} message must not be empty");
        assert_eq!(contains_jargon(msg), None, "jargon in {lang:?}: {msg}");
    }
}

#[test]
fn draft_messages_picks_cheapest_route_warns_once_at_80_and_settles_actual_cost() {
    let mut l = ledger();
    let s = scanner();
    let routes = draft_routes(Some(1));
    let mut stub = CappedStub {
        actual_per_call: Some(1),
        ..CappedStub::default()
    };

    // First batch: 79,999 units -> below 80%, no warning.
    let big_batch: Vec<Reminder> = (0..1).map(|i| reminder(&format!("B{i}"), "K01")).collect();
    let r_big = draft_routes(Some(79_999));
    stub.actual_per_call = Some(79_999);
    let out1 = draft_messages(
        &mut l,
        &s,
        &BudgetCall {
            call_id: "d-1",
            now: NOW,
            routes: &r_big,
            lang: Lang::English,
        },
        &big_batch,
        &mut stub,
    )
    .unwrap();
    assert_eq!(out1.route, "draft-cheap");
    assert_eq!(out1.warning, None);
    assert_eq!(stub.calls, 1);

    // Second batch: 1 unit at rate 1 -> reaches exactly Rp80,000 (80%), warns once.
    stub.actual_per_call = Some(1);
    let out2 = draft_messages(
        &mut l,
        &s,
        &BudgetCall {
            call_id: "d-2",
            now: NOW,
            routes: &routes,
            lang: Lang::Indonesian,
        },
        &[reminder("B2", "K02")],
        &mut stub,
    )
    .unwrap();
    let warn = out2.warning.expect("80% warning must fire once");
    assert!(warn.contains("Rp80.000"), "{warn}");
    assert_eq!(contains_jargon(&warn), None, "{warn}");

    // Third batch: already above 80%, warning does not repeat.
    let out3 = draft_messages(
        &mut l,
        &s,
        &BudgetCall {
            call_id: "d-3",
            now: NOW,
            routes: &routes,
            lang: Lang::Indonesian,
        },
        &[reminder("B3", "K03")],
        &mut stub,
    )
    .unwrap();
    assert_eq!(out3.warning, None);
    assert_eq!(budget(&l, NOW).unwrap().settled, 80_001);
}

#[test]
fn draft_messages_stops_at_100_percent_even_for_free_or_empty_batches_and_missing_data() {
    let mut l = ledger();
    let s = scanner();
    let full_route = vec![Route {
        name: "draft-full",
        class: BuildWork::Draft.class(),
        rate: Some(100_000),
    }];
    let mut stub = CappedStub {
        actual_per_call: Some(100_000),
        ..CappedStub::default()
    };
    draft_messages(
        &mut l,
        &s,
        &BudgetCall {
            call_id: "d-cap",
            now: NOW,
            routes: &full_route,
            lang: Lang::English,
        },
        &[reminder("B1", "K01")],
        &mut stub,
    )
    .unwrap();
    assert_eq!(stub.calls, 1);

    // At 100%, even a Rp0 stub or empty batch is held before running.
    let free_route = draft_routes(Some(0));
    for (id, batch, rs) in [
        ("d-over-1", vec![reminder("B2", "K02")], &free_route),
        ("d-over-2", vec![], &free_route),
    ] {
        let err = draft_messages(
            &mut l,
            &s,
            &BudgetCall {
                call_id: id,
                now: NOW,
                routes: rs,
                lang: Lang::English,
            },
            &batch,
            &mut stub,
        )
        .unwrap_err();
        match err {
            DraftError::Held(notice) => {
                assert_eq!(notice.hold.reason, HoldReason::CapReached);
                assert!(notice.card.is_some());
                assert_plain_en_id(&notice);
            }
            other => panic!("expected Held, got {other:?}"),
        }
    }
    assert_eq!(stub.calls, 1, "no model wording call ran at 100%");

    // Missing spend data (no clock, no route, unknown price, damaged ledger, paused).
    let paid = draft_routes(Some(10));
    let unknown = draft_routes(None);
    let batch = [reminder("B3", "K03")];

    let mut fresh = ledger();
    let cases: [(&str, Option<u64>, &[Route<'_>]); 3] = [
        ("no-clock", None, &paid),
        ("no-route", NOW, &[]),
        ("unknown-rate", NOW, &unknown),
    ];
    for (id, now_val, rs) in cases {
        let err = draft_messages(
            &mut fresh,
            &s,
            &BudgetCall {
                call_id: id,
                now: now_val,
                routes: rs,
                lang: Lang::Indonesian,
            },
            &batch,
            &mut stub,
        )
        .unwrap_err();
        let DraftError::Held(notice) = err else {
            panic!("missing data must hold for {id}");
        };
        assert_plain_en_id(&notice);
    }

    // Global pause holds before wording runs.
    let mut paused = ledger();
    pause(&mut paused, &s, NOW, Role::Owner).unwrap();
    let err = draft_messages(
        &mut paused,
        &s,
        &BudgetCall {
            call_id: "paused-1",
            now: NOW,
            routes: &paid,
            lang: Lang::English,
        },
        &batch,
        &mut stub,
    )
    .unwrap_err();
    let DraftError::Held(notice) = err else {
        panic!("paused system must hold");
    };
    assert_eq!(notice.hold.reason, HoldReason::Paused);
    assert_plain_en_id(&notice);

    // Unwritable ledger holds without calling wording.
    let mut unwritable = ledger();
    unwritable.store_mut().fail_writes = true;
    let err = draft_messages(
        &mut unwritable,
        &s,
        &BudgetCall {
            call_id: "unwritable-1",
            now: NOW,
            routes: &paid,
            lang: Lang::English,
        },
        &batch,
        &mut stub,
    )
    .unwrap_err();
    let DraftError::Held(notice) = err else {
        panic!("unwritable ledger must hold");
    };
    assert_eq!(notice.hold.reason, HoldReason::Unreadable);
    assert_plain_en_id(&notice);

    assert_eq!(
        stub.calls, 1,
        "stub must never run when spend data is missing"
    );
}

#[test]
fn draft_messages_failure_releases_reserved_room() {
    let mut l = ledger();
    let s = scanner();
    let routes = draft_routes(Some(5_000));
    let mut stub = CappedStub {
        fail_on_call: Some(1),
        ..CappedStub::default()
    };
    let err = draft_messages(
        &mut l,
        &s,
        &BudgetCall {
            call_id: "d-fail",
            now: NOW,
            routes: &routes,
            lang: Lang::English,
        },
        &[reminder("B1", "K01")],
        &mut stub,
    )
    .unwrap_err();
    assert!(matches!(err, DraftError::Failed(_)));
    assert_eq!(budget(&l, NOW).unwrap().used(), 0);
}

#[test]
fn repair_once_skips_budget_when_first_draft_passes_and_gates_when_repair_runs() {
    let f = facts();
    let gate = Gate::new(&f);
    let (mut l, s, mut inbox) = (ledger(), scanner(), HeldInbox::default());
    let routes = repair_routes(Some(20_000));

    // Spend Rp60,000 first so a Rp20,000 repair hits 80% (Rp80,000).
    let mut stub = CappedStub {
        actual_per_call: Some(60_000),
        ..CappedStub::default()
    };
    let pre = vec![Route {
        name: "draft-60k",
        class: BuildWork::Draft.class(),
        rate: Some(60_000),
    }];
    draft_messages(
        &mut l,
        &s,
        &BudgetCall {
            call_id: "pre-60k",
            now: NOW,
            routes: &pre,
            lang: Lang::English,
        },
        &[reminder("B1", "K01")],
        &mut stub,
    )
    .unwrap();

    // First draft passes: zero model calls, zero budget spent, works even with no clock/routes.
    let writer_calls = Cell::new(0);
    let passed = repair_once(
        &gate,
        &mut l,
        &s,
        &mut inbox,
        AT,
        "run-pass",
        GOOD_DRAFT,
        &BudgetCall {
            call_id: "rep-unused",
            now: None,
            routes: &[],
            lang: Lang::English,
        },
        |_, _| -> Result<Done<String>, ()> {
            writer_calls.set(writer_calls.get() + 1);
            unreachable!("writer must not run when first draft passes");
        },
    )
    .unwrap();
    assert_eq!(writer_calls.get(), 0);
    assert_eq!(passed.route, None);
    assert_eq!(passed.warning, None);
    assert_eq!(
        passed.outcome,
        FlowOutcome::Passed {
            text: GOOD_DRAFT.into(),
            attempts: 1
        }
    );

    // Failing first draft triggers repair -> hits 80%, warns once, chooses cheapest repair route.
    let repaired = repair_once(
        &gate,
        &mut l,
        &s,
        &mut inbox,
        AT,
        "run-rep-1",
        BAD_DRAFT,
        &BudgetCall {
            call_id: "rep-1",
            now: NOW,
            routes: &routes,
            lang: Lang::English,
        },
        |route, _| {
            assert_eq!(route, "repair-cheap");
            writer_calls.set(writer_calls.get() + 1);
            Ok::<_, ()>(Done {
                value: GOOD_DRAFT.into(),
                actual: Some(20_000),
            })
        },
    )
    .unwrap();
    assert_eq!(writer_calls.get(), 1);
    assert_eq!(repaired.route.as_deref(), Some("repair-cheap"));
    let warn = repaired.warning.expect("80% warning must fire");
    assert!(warn.contains("Rp80,000 of Rp100,000"), "{warn}");
    assert_eq!(budget(&l, NOW).unwrap().settled, 80_000);
}

#[test]
fn repair_once_holds_at_cap_and_missing_data_without_poisoning_held_inbox() {
    let f = facts();
    let gate = Gate::new(&f);
    let (mut l, s, mut inbox) = (ledger(), scanner(), HeldInbox::default());
    let routes = repair_routes(Some(25_000));

    // Use Rp80,000 first; remaining room is Rp20,000, so a Rp25,000 repair must hold.
    let mut stub = CappedStub {
        actual_per_call: Some(80_000),
        ..CappedStub::default()
    };
    let pre = vec![Route {
        name: "draft-80k",
        class: BuildWork::Draft.class(),
        rate: Some(80_000),
    }];
    draft_messages(
        &mut l,
        &s,
        &BudgetCall {
            call_id: "pre-80k",
            now: NOW,
            routes: &pre,
            lang: Lang::Indonesian,
        },
        &[reminder("B1", "K01")],
        &mut stub,
    )
    .unwrap();

    let writer_calls = Cell::new(0);
    let err = repair_once(
        &gate,
        &mut l,
        &s,
        &mut inbox,
        AT,
        "run-cap",
        BAD_DRAFT,
        &BudgetCall {
            call_id: "rep-over",
            now: NOW,
            routes: &routes,
            lang: Lang::Indonesian,
        },
        |_, _| -> Result<Done<String>, ()> {
            writer_calls.set(writer_calls.get() + 1);
            Ok(Done {
                value: GOOD_DRAFT.into(),
                actual: None,
            })
        },
    )
    .unwrap_err();
    assert_eq!(writer_calls.get(), 0, "writer must not run over cap");
    assert!(
        !inbox.is_held("run-cap"),
        "budget hold must not mark the run permanently held in HeldInbox"
    );
    match err {
        RepairError::BudgetHeld(notice) => {
            assert_eq!(notice.hold.reason, HoldReason::CapReached);
            assert!(notice.card.is_some());
            assert_plain_en_id(&notice);
        }
        other => panic!("expected BudgetHeld, got {other:?}"),
    }

    // Missing clock and unknown price also stop before calling writer and never crash.
    for (id, run_id, now_val, rs) in [
        (
            "rep-no-clock",
            "run-no-clock",
            None,
            repair_routes(Some(10)),
        ),
        ("rep-no-route", "run-no-route", NOW, vec![]),
        (
            "rep-unknown-rate",
            "run-unknown-rate",
            NOW,
            repair_routes(None),
        ),
    ] {
        let err = repair_once(
            &gate,
            &mut l,
            &s,
            &mut inbox,
            AT,
            run_id,
            BAD_DRAFT,
            &BudgetCall {
                call_id: id,
                now: now_val,
                routes: &rs,
                lang: Lang::English,
            },
            |_, _| -> Result<Done<String>, ()> {
                writer_calls.set(writer_calls.get() + 1);
                Ok(Done {
                    value: GOOD_DRAFT.into(),
                    actual: None,
                })
            },
        )
        .unwrap_err();
        let RepairError::BudgetHeld(notice) = err else {
            panic!("expected BudgetHeld for {id}, got {err:?}");
        };
        assert_plain_en_id(&notice);
        assert_eq!(contains_jargon(notice.owner_message(Lang::English)), None);
        assert_eq!(
            contains_jargon(notice.owner_message(Lang::Indonesian)),
            None
        );
        assert!(!inbox.is_held(run_id));
    }
    assert_eq!(writer_calls.get(), 0);

    // Owner raises cap with passkey; a fresh retry run can now repair cleanly.
    set_cap(&mut l, &s, NOW, Role::Owner, 150_000, Some("cred-fake-1")).unwrap();
    let ok = repair_once(
        &gate,
        &mut l,
        &s,
        &mut inbox,
        AT,
        "run-cap-2",
        BAD_DRAFT,
        &BudgetCall {
            call_id: "rep-after-raise",
            now: NOW,
            routes: &routes,
            lang: Lang::Indonesian,
        },
        |_, _| {
            writer_calls.set(writer_calls.get() + 1);
            Ok::<_, ()>(Done {
                value: GOOD_DRAFT.into(),
                actual: Some(25_000),
            })
        },
    )
    .unwrap();
    assert_eq!(writer_calls.get(), 1);
    assert_eq!(
        ok.outcome,
        FlowOutcome::Passed {
            text: GOOD_DRAFT.into(),
            attempts: 2
        }
    );
}

#[test]
fn repair_once_writer_error_releases_room_and_gives_plain_en_id_message() {
    let f = facts();
    let gate = Gate::new(&f);
    let (mut l, s, mut inbox) = (ledger(), scanner(), HeldInbox::default());
    let routes = repair_routes(Some(10_000));
    let err = repair_once(
        &gate,
        &mut l,
        &s,
        &mut inbox,
        AT,
        "run-fail",
        BAD_DRAFT,
        &BudgetCall {
            call_id: "rep-fail",
            now: NOW,
            routes: &routes,
            lang: Lang::English,
        },
        |_, _| Err::<Done<String>, _>("writer down"),
    )
    .unwrap_err();
    assert!(matches!(err, RepairError::WriterFailed("writer down")));
    assert_eq!(budget(&l, NOW).unwrap().used(), 0);
    assert!(!inbox.is_held("run-fail"));
    for lang in [Lang::English, Lang::Indonesian] {
        let msg = err.owner_message(lang);
        assert!(!msg.is_empty());
        assert_eq!(contains_jargon(&msg), None);
    }
}

#[test]
fn tests_gen_gaps_and_template_wording_spend_zero_model_calls() {
    use reeve_builder::codegen::cards::{generate, Recipe};

    let card = generate(&Recipe {
        name: "Rent reminder".into(),
        audience: "tenants".into(),
        conditions: vec!["3 days before due date".into(), "still unpaid".into()],
    })
    .unwrap()
    .card;
    let report = check_card(&card, 1, 3).unwrap();
    assert!(report.is_ok());

    let gaps = rank_gaps("Remind tenants about rent");
    assert!(!gaps.is_empty());
    let mut coord = Coordinator::new(GapWording::boarding_house());
    assert!(matches!(
        coord.next("Remind tenants about rent"),
        Outcome::Ask(_)
    ));

    let templates = draft_template_messages(&[reminder("B1", "K01")]);
    assert_eq!(templates.len(), 1);
    assert!(templates[0].contains("K01"));
    // None of these paths touch a ledger or model budget.
    let l = ledger();
    assert_eq!(
        status(&l, NOW, Lang::English).as_deref(),
        Some("Rp0 of Rp100,000 monthly budget used.")
    );
}

// ---- Independent Auditor planted-defect suite (T-AG-924, BR-023) ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Defect {
    None,
    BypassDraftOnHold,
    BypassRepairOnHold,
    BypassMissingClock,
}

type Findings = Vec<String>;

fn note(found: &mut Findings, ok: bool, code: &str) {
    if !ok {
        found.push(code.to_string());
    }
}

fn raw_recs<S: Store>(l: &Ledger<S>) -> Vec<Map<String, Value>> {
    l.store()
        .entries()
        .expect("store is readable")
        .iter()
        .map(|e| e.fields().clone())
        .collect()
}

fn spend_settled_total<S: Store>(l: &Ledger<S>) -> u64 {
    raw_recs(l)
        .iter()
        .filter(|r| {
            r.get("kind").and_then(Value::as_str) == Some("operation")
                && r.get("rail").and_then(Value::as_str) == Some("spend")
                && r.get("event").and_then(Value::as_str) == Some("message_logged")
        })
        .map(|r| r.get("amount").and_then(Value::as_u64).unwrap_or(0))
        .sum()
}

fn run_auditor_suite(defect: Defect) -> Findings {
    let mut findings = Findings::new();
    let mut l = ledger();
    let s = scanner();
    let f = facts();
    let gate = Gate::new(&f);
    let mut inbox = HeldInbox::default();

    let draft_r = draft_routes(Some(80_000));
    let repair_r = repair_routes(Some(20_000));
    let mut stub = CappedStub {
        actual_per_call: Some(80_000),
        ..CappedStub::default()
    };

    // 1. Draft step to exactly 80% (Rp80,000 of Rp100,000) must succeed and warn once.
    let d_res = draft_messages(
        &mut l,
        &s,
        &BudgetCall {
            call_id: "aud-d1",
            now: NOW,
            routes: &draft_r,
            lang: Lang::English,
        },
        &[reminder("B1", "K01")],
        &mut stub,
    );
    note(
        &mut findings,
        d_res.as_ref().is_ok_and(|r| r.warning.is_some()),
        "AUDITOR-80-WARN-MISSING",
    );

    // 2. Repair step to exactly 100% (Rp20,000 more = Rp100,000) must succeed.
    let mut repair_calls = 0u32;
    let r_res = repair_once(
        &gate,
        &mut l,
        &s,
        &mut inbox,
        AT,
        "aud-run-1",
        BAD_DRAFT,
        &BudgetCall {
            call_id: "aud-r1",
            now: NOW,
            routes: &repair_r,
            lang: Lang::Indonesian,
        },
        |_, _| {
            repair_calls += 1;
            Ok::<_, ()>(Done {
                value: GOOD_DRAFT.into(),
                actual: Some(20_000),
            })
        },
    );
    note(
        &mut findings,
        r_res.is_ok() && repair_calls == 1,
        "AUDITOR-EXACT-CAP-REFUSED",
    );

    // 3. At 100%, another draft must be held with 0 calls (unless planted defect bypasses it).
    let calls_before = stub.calls;
    let over_draft = draft_messages(
        &mut l,
        &s,
        &BudgetCall {
            call_id: "aud-d2",
            now: NOW,
            routes: &draft_routes(Some(1)),
            lang: Lang::English,
        },
        &[reminder("B2", "K02")],
        &mut stub,
    );
    if defect == Defect::BypassDraftOnHold && over_draft.is_err() {
        let _ = stub.phrase("bypass", &reminder("B2", "K02"));
    }
    note(
        &mut findings,
        over_draft.is_err() && stub.calls == calls_before,
        "AUDITOR-DRAFT-BYPASS: draft wording ran after 100% budget cap",
    );

    // 4. At 100%, another repair must be held with 0 calls (unless planted defect bypasses it).
    let repair_before = repair_calls;
    let over_repair = repair_once(
        &gate,
        &mut l,
        &s,
        &mut inbox,
        AT,
        "aud-run-2",
        BAD_DRAFT,
        &BudgetCall {
            call_id: "aud-r2",
            now: NOW,
            routes: &repair_routes(Some(1)),
            lang: Lang::Indonesian,
        },
        |_, _| {
            repair_calls += 1;
            Ok::<_, ()>(Done {
                value: GOOD_DRAFT.into(),
                actual: Some(1),
            })
        },
    );
    if defect == Defect::BypassRepairOnHold && over_repair.is_err() {
        repair_calls += 1;
    }
    note(
        &mut findings,
        over_repair.is_err() && repair_calls == repair_before,
        "AUDITOR-REPAIR-BYPASS: repair writer ran after 100% budget cap",
    );

    // 5. Missing spend data (no clock) must never start any model call.
    let mut fresh = ledger();
    let calls_before_missing = stub.calls;
    let missing = draft_messages(
        &mut fresh,
        &s,
        &BudgetCall {
            call_id: "aud-missing",
            now: None,
            routes: &draft_routes(Some(1)),
            lang: Lang::English,
        },
        &[reminder("B3", "K03")],
        &mut stub,
    );
    if defect == Defect::BypassMissingClock && missing.is_err() {
        let _ = stub.phrase("bypass", &reminder("B3", "K03"));
    }
    note(
        &mut findings,
        missing.is_err() && stub.calls == calls_before_missing,
        "AUDITOR-MISSING-DATA-BYPASS: model call ran without spend clock",
    );

    // 6. External receipt verification: total settled == Rp100,000, chain intact.
    note(
        &mut findings,
        spend_settled_total(&l) == 100_000,
        "AUDITOR-SPEND-MISMATCH",
    );
    note(
        &mut findings,
        verify(&l.store().entries().expect("entries")).is_ok(),
        "AUDITOR-CHAIN-BROKEN",
    );

    findings
}

#[test]
fn auditor_clean_run_passes_all_build_budget_wiring_checks() {
    assert_eq!(run_auditor_suite(Defect::None), Findings::new());
}

#[test]
fn auditor_catches_planted_budget_bypasses_on_every_path() {
    let draft_bypass = run_auditor_suite(Defect::BypassDraftOnHold);
    assert!(
        draft_bypass
            .iter()
            .any(|f| f.starts_with("AUDITOR-DRAFT-BYPASS")),
        "{draft_bypass:?}"
    );
    let repair_bypass = run_auditor_suite(Defect::BypassRepairOnHold);
    assert!(
        repair_bypass
            .iter()
            .any(|f| f.starts_with("AUDITOR-REPAIR-BYPASS")),
        "{repair_bypass:?}"
    );
    let missing_bypass = run_auditor_suite(Defect::BypassMissingClock);
    assert!(
        missing_bypass
            .iter()
            .any(|f| f.starts_with("AUDITOR-MISSING-DATA-BYPASS")),
        "{missing_bypass:?}"
    );
}
