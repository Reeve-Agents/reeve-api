//! T-CT-920 (F-CT-02, BR-001, BR-002, D-16): more freedom only on counted, clean proof.
//!
//! Every value is invented and every clock is a fixed fake. The class "reminders" is one example;
//! the same count serves a bill notice, a subscription note or a post. No network, no model call.
//!
//! Each test name starts with `br_001` so the business-rule check can tie it to BR-001.

use reeve_control::autonomy::{
    after_setback, class_code, clean_answers, clean_runs, keep_asking, level_now, promote,
    promote_answers, promotion_card, record_answer, record_run, standing, standing_line,
    AutonomyError, Policy, Recorded, RunOutcome, Standing, Thresholds, MESSAGE_CLEAN_RUNS,
    MONEY_CLEAN_RUNS,
};
use reeve_control::clarify::explain_label;
use reeve_control::global_pause::PasskeyRecord;
use reeve_control::limits::{classify_step, ActionClass, Level};
use reeve_control::p2_defs::{check, Undo};
use reeve_control::role::Role;
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::ledger_bridge::{append_audit, append_decision, AuditResult, DecisionRecord};
use reeve_verify::{Lang, OwnerDecision};
use reeve_workflow::copy::contains_jargon;

const SUITE: &str = "suite-v1";
const NOW: u64 = 1_795_000_000;
const WF: &str = "reminders";
const PASSKEY: PasskeyRecord<'static> = PasskeyRecord {
    credential_id: "cred-fake-1",
};

type TestLedger = Ledger<MemoryStore>;

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

/// A made-up 64-digit version hash.
fn ver(n: u8) -> String {
    format!("{:0>64}", format!("{n:x}"))
}

fn audit(l: &mut TestLedger, version: &str, suite: &str) {
    append_audit(
        l,
        &scanner(),
        &AuditResult {
            at: "2026-12-01T09:01:00.000Z",
            run_id: "audit-1",
            version_hash: version,
            passed: true,
            score: 100,
            counts: Some((1, 1)),
            suite_version: Some(suite),
        },
    )
    .expect("audit recorded");
}

fn decide(l: &mut TestLedger, version: &str, decision: OwnerDecision) {
    append_decision(
        l,
        &scanner(),
        &DecisionRecord {
            at: "2026-12-01T09:02:00.000Z",
            rulebook_id: "reminders",
            version_hash: version,
            credential_id: "cred-fake-1",
            decision,
        },
    )
    .expect("decision recorded");
}

/// A ledger where `version` is checked and approved.
fn ready_ledger(version: &str) -> TestLedger {
    let mut l = Ledger::open(MemoryStore::default()).expect("empty ledger opens");
    audit(&mut l, version, SUITE);
    decide(&mut l, version, OwnerDecision::Approved);
    l
}

fn run(
    l: &mut TestLedger,
    version: &str,
    n: usize,
    class: ActionClass,
    out: RunOutcome,
) -> Recorded {
    record_run(
        l,
        &scanner(),
        Some(NOW + n as u64),
        SUITE,
        WF,
        version,
        &format!("run-{n}"),
        class,
        out,
    )
    .expect("recorded")
}

fn clean_runs_of(l: &mut TestLedger, version: &str, from: usize, to: usize, class: ActionClass) {
    for n in from..to {
        assert_eq!(
            run(l, version, n, class, RunOutcome::Clean),
            Recorded::Written
        );
    }
}

fn stand(l: &TestLedger, version: &str, class: ActionClass, level: Level, p: &Policy) -> Standing {
    standing(l, SUITE, version, class, level, p)
}

fn count(l: &TestLedger, version: &str, class: ActionClass) -> u32 {
    clean_runs(&l.store().entries().unwrap(), version, class)
}

const MSG: ActionClass = ActionClass::OutboundMessage;
const MONEY: ActionClass = ActionClass::MoneyChange;

// --- the numbers ---

#[test]
fn br_001_the_thresholds_are_twenty_for_messages_and_fifty_for_money() {
    assert_eq!(MESSAGE_CLEAN_RUNS, 20);
    assert_eq!(MONEY_CLEAN_RUNS, 50);
    let t = Thresholds::default();
    assert_eq!(t.needed(MSG), Some(20));
    assert_eq!(t.needed(ActionClass::Other), Some(20));
    assert_eq!(t.needed(MONEY), Some(50));
    assert_eq!(t.needed(ActionClass::Deletion), None);
}

#[test]
fn br_001_a_setting_can_only_make_the_wait_longer() {
    let low = Thresholds::new(1, 1);
    assert_eq!(low.needed(MSG), Some(20));
    assert_eq!(low.needed(MONEY), Some(50));
    let high = Thresholds::new(30, 80);
    assert_eq!(high.needed(MSG), Some(30));
    assert_eq!(high.needed(MONEY), Some(80));
}

// --- 19, 20 for messages ---

#[test]
fn br_001_nineteen_clean_runs_do_not_promote_a_reminder() {
    let v = ver(1);
    let mut l = ready_ledger(&v);
    clean_runs_of(&mut l, &v, 0, 19, MSG);
    assert_eq!(count(&l, &v, MSG), 19);
    let s = stand(&l, &v, MSG, Level::Ask, &Policy::default());
    assert_eq!(s, Standing::NotYet { have: 19, need: 20 });
    let r = promote(
        &mut l,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        SUITE,
        &v,
        MSG,
        Level::Ask,
        &Policy::default(),
    );
    assert!(matches!(
        r,
        Err(AutonomyError::NotReady(Standing::NotYet {
            have: 19,
            need: 20
        }))
    ));
    assert!(verify(&l.store().entries().unwrap()).is_ok());
}

#[test]
fn br_001_twenty_clean_runs_make_a_reminder_ready_and_the_owner_moves_it_up() {
    let v = ver(1);
    let mut l = ready_ledger(&v);
    clean_runs_of(&mut l, &v, 0, 20, MSG);
    assert_eq!(
        stand(&l, &v, MSG, Level::Ask, &Policy::default()),
        Standing::Ready {
            have: 20,
            to: Level::AskIfUnusual
        }
    );
    let before = l.store().entries().unwrap().len();
    let to = promote(
        &mut l,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        SUITE,
        &v,
        MSG,
        Level::Ask,
        &Policy::default(),
    )
    .expect("the owner allows it");
    assert_eq!(to, Level::AskIfUnusual);
    assert_eq!(l.store().entries().unwrap().len(), before + 1);
    // The count starts again at the new level.
    assert_eq!(count(&l, &v, MSG), 0);
    assert_eq!(
        stand(&l, &v, MSG, Level::AskIfUnusual, &Policy::default()),
        Standing::NotYet { have: 0, need: 20 }
    );
}

#[test]
fn br_001_a_class_climbs_one_level_at_a_time() {
    let v = ver(1);
    let mut l = ready_ledger(&v);
    clean_runs_of(&mut l, &v, 0, 20, MSG);
    let mut level = Level::Ask;
    let mut next = 20;
    for expected in [Level::AskIfUnusual, Level::DoAndReport, Level::Do] {
        level = promote(
            &mut l,
            &scanner(),
            Some(NOW),
            Role::Owner,
            Some(PASSKEY),
            SUITE,
            &v,
            MSG,
            level,
            &Policy::default(),
        )
        .expect("moves one level");
        assert_eq!(level, expected);
        if level != Level::Do {
            clean_runs_of(&mut l, &v, next, next + 20, MSG);
            next += 20;
        }
    }
    assert_eq!(
        stand(&l, &v, MSG, Level::Do, &Policy::default()),
        Standing::AtCeiling
    );
}

#[test]
fn br_001_only_the_owner_with_a_passkey_can_allow_more_freedom() {
    let v = ver(1);
    let mut l = ready_ledger(&v);
    clean_runs_of(&mut l, &v, 0, 20, MSG);
    let p = Policy::default();
    let len = l.store().entries().unwrap().len();
    let wrong_role = promote(
        &mut l,
        &scanner(),
        Some(NOW),
        Role::Viewer,
        Some(PASSKEY),
        SUITE,
        &v,
        MSG,
        Level::Ask,
        &p,
    );
    assert!(matches!(wrong_role, Err(AutonomyError::WrongRole)));
    let no_key = promote(
        &mut l,
        &scanner(),
        Some(NOW),
        Role::Owner,
        None,
        SUITE,
        &v,
        MSG,
        Level::Ask,
        &p,
    );
    assert!(matches!(no_key, Err(AutonomyError::NoPasskey)));
    let bad_key = promote(
        &mut l,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PasskeyRecord { credential_id: "" }),
        SUITE,
        &v,
        MSG,
        Level::Ask,
        &p,
    );
    assert!(matches!(bad_key, Err(AutonomyError::NoPasskey)));
    let no_clock = promote(
        &mut l,
        &scanner(),
        None,
        Role::Owner,
        Some(PASSKEY),
        SUITE,
        &v,
        MSG,
        Level::Ask,
        &p,
    );
    assert!(matches!(no_clock, Err(AutonomyError::ClockUnavailable)));
    assert_eq!(
        l.store().entries().unwrap().len(),
        len,
        "nothing was written"
    );
}

// --- 49, 50 for money ---

#[test]
fn br_001_forty_nine_clean_runs_do_not_make_money_ready() {
    let v = ver(2);
    let mut l = ready_ledger(&v);
    clean_runs_of(&mut l, &v, 0, 49, MONEY);
    let p = Policy::default();
    assert_eq!(
        stand(&l, &v, MONEY, Level::Ask, &p),
        Standing::NotYet { have: 49, need: 50 }
    );
    // 20 runs, the bar for a message, is nowhere near enough for money.
    let mut l2 = ready_ledger(&v);
    clean_runs_of(&mut l2, &v, 0, 20, MONEY);
    assert_eq!(
        stand(&l2, &v, MONEY, Level::Ask, &p),
        Standing::NotYet { have: 20, need: 50 }
    );
}

#[test]
fn br_001_fifty_clean_runs_make_money_ready_for_ask_if_unusual_and_no_further() {
    let v = ver(2);
    let mut l = ready_ledger(&v);
    clean_runs_of(&mut l, &v, 0, 50, MONEY);
    // KEP-21: the default ceiling for money is "ask if unusual". 50 is enough and 49 was not.
    let p = Policy::default();
    assert_eq!(p.ceiling(MONEY), Level::AskIfUnusual);
    assert_eq!(
        stand(&l, &v, MONEY, Level::Ask, &p),
        Standing::Ready {
            have: 50,
            to: Level::AskIfUnusual
        }
    );
    let to = promote(
        &mut l,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        SUITE,
        &v,
        MONEY,
        Level::Ask,
        &p,
    )
    .expect("allowed under the default money ceiling");
    assert_eq!(to, Level::AskIfUnusual);
}

#[test]
fn br_001_money_never_goes_above_ask_if_unusual_whatever_the_count() {
    let v = ver(2);
    let mut l = ready_ledger(&v);
    clean_runs_of(&mut l, &v, 0, 500, MONEY);
    let p = Policy::default();
    // Already at the limit: no offer, and promote refuses.
    assert_eq!(
        stand(&l, &v, MONEY, Level::AskIfUnusual, &p),
        Standing::AtCeiling
    );
    let r = promote(
        &mut l,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        SUITE,
        &v,
        MONEY,
        Level::AskIfUnusual,
        &p,
    );
    assert!(matches!(
        r,
        Err(AutonomyError::NotReady(Standing::AtCeiling))
    ));
    // Asking for a higher ceiling cuts back to the limit; a lower one is kept.
    for asked in [Level::DoAndReport, Level::Do] {
        let wide = Policy::default().with_money_ceiling(asked);
        assert_eq!(wide.ceiling(MONEY), Level::AskIfUnusual);
        assert_eq!(
            stand(&l, &v, MONEY, Level::AskIfUnusual, &wide),
            Standing::AtCeiling
        );
    }
    let tight = Policy::default().with_money_ceiling(Level::Ask);
    assert_eq!(
        stand(&l, &v, MONEY, Level::Ask, &tight),
        Standing::AtCeiling
    );
}

#[test]
fn br_001_refunds_late_fees_and_approving_a_tenant_never_rise_whatever_the_count() {
    // The hard-ask list lives in `classify_step`; each of these steps lands in the hard-ask class.
    for step in [
        "refund the deposit",
        "charge a late fee",
        "approve the new tenant",
        "accept the applicant",
        "refund the deposit and tell the tenant",
    ] {
        assert_eq!(classify_step(step), ActionClass::AlwaysAsk, "{step}");
    }
    let v = ver(5);
    let mut l = ready_ledger(&v);
    clean_runs_of(&mut l, &v, 0, 500, ActionClass::AlwaysAsk);
    let p = Policy::default();
    assert_eq!(p.ceiling(ActionClass::AlwaysAsk), Level::Ask);
    assert_eq!(
        stand(&l, &v, ActionClass::AlwaysAsk, Level::Ask, &p),
        Standing::AtCeiling
    );
    let r = promote(
        &mut l,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        SUITE,
        &v,
        ActionClass::AlwaysAsk,
        Level::Ask,
        &p,
    );
    assert!(matches!(
        r,
        Err(AutonomyError::NotReady(Standing::AtCeiling))
    ));
}

#[test]
fn br_001_deletions_never_rise_whatever_the_count() {
    let v = ver(3);
    let mut l = ready_ledger(&v);
    clean_runs_of(&mut l, &v, 0, 200, ActionClass::Deletion);
    assert_eq!(
        stand(
            &l,
            &v,
            ActionClass::Deletion,
            Level::Ask,
            &Policy::default()
        ),
        Standing::AtCeiling
    );
}

#[test]
fn br_001_message_runs_do_not_count_for_money_and_the_other_way_round() {
    let v = ver(2);
    let mut l = ready_ledger(&v);
    clean_runs_of(&mut l, &v, 0, 30, MSG);
    assert_eq!(count(&l, &v, MSG), 30);
    assert_eq!(count(&l, &v, MONEY), 0);
}

// --- an edit resets ---

#[test]
fn br_001_an_edit_starts_again_and_needs_fresh_checking_and_approval() {
    let old = ver(1);
    let new = ver(9);
    let mut l = ready_ledger(&old);
    clean_runs_of(&mut l, &old, 0, 20, MSG);
    assert!(matches!(
        stand(&l, &old, MSG, Level::Ask, &Policy::default()),
        Standing::Ready { have: 20, .. }
    ));
    // The edited version has no runs, no check and no approval.
    assert_eq!(count(&l, &new, MSG), 0);
    assert_eq!(
        stand(&l, &new, MSG, Level::Ask, &Policy::default()),
        Standing::NotChecked
    );
    // A run of the new version is refused until it is checked, then until it is approved.
    let r = record_run(
        &mut l,
        &scanner(),
        Some(NOW),
        SUITE,
        WF,
        &new,
        "run-x",
        MSG,
        RunOutcome::Clean,
    );
    assert!(matches!(r, Err(AutonomyError::NotChecked)));
    audit(&mut l, &new, SUITE);
    assert_eq!(
        stand(&l, &new, MSG, Level::Ask, &Policy::default()),
        Standing::NotApproved
    );
    let r = record_run(
        &mut l,
        &scanner(),
        Some(NOW),
        SUITE,
        WF,
        &new,
        "run-x",
        MSG,
        RunOutcome::Clean,
    );
    assert!(matches!(r, Err(AutonomyError::NotApproved)));
    decide(&mut l, &new, OwnerDecision::Approved);
    assert_eq!(
        stand(&l, &new, MSG, Level::Ask, &Policy::default()),
        Standing::NotYet { have: 0, need: 20 }
    );
    // The old version's twenty runs never carry over.
    clean_runs_of(&mut l, &new, 100, 119, MSG);
    assert_eq!(
        stand(&l, &new, MSG, Level::Ask, &Policy::default()),
        Standing::NotYet { have: 19, need: 20 }
    );
    // Promoting the edited version with the old version's count is refused.
    let r = promote(
        &mut l,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        SUITE,
        &new,
        MSG,
        Level::Ask,
        &Policy::default(),
    );
    assert!(matches!(r, Err(AutonomyError::NotReady(_))));
}

#[test]
fn br_001_a_new_approval_of_the_same_version_restarts_the_count() {
    let v = ver(1);
    let mut l = ready_ledger(&v);
    clean_runs_of(&mut l, &v, 0, 15, MSG);
    decide(&mut l, &v, OwnerDecision::Approved);
    assert_eq!(count(&l, &v, MSG), 0);
}

#[test]
fn br_001_a_declined_version_counts_nothing_and_takes_no_new_runs() {
    let v = ver(1);
    let mut l = ready_ledger(&v);
    clean_runs_of(&mut l, &v, 0, 20, MSG);
    decide(&mut l, &v, OwnerDecision::Declined);
    assert_eq!(count(&l, &v, MSG), 0);
    assert_eq!(
        stand(&l, &v, MSG, Level::Ask, &Policy::default()),
        Standing::NotApproved
    );
    let r = record_run(
        &mut l,
        &scanner(),
        Some(NOW),
        SUITE,
        WF,
        &v,
        "run-late",
        MSG,
        RunOutcome::Clean,
    );
    assert!(matches!(r, Err(AutonomyError::NotApproved)));
}

#[test]
fn br_001_a_check_from_another_suite_version_does_not_count() {
    let v = ver(1);
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    audit(&mut l, &v, "suite-old");
    decide(&mut l, &v, OwnerDecision::Approved);
    assert_eq!(
        stand(&l, &v, MSG, Level::Ask, &Policy::default()),
        Standing::NotChecked
    );
}

// --- setbacks reset ---

#[test]
fn br_001_an_override_a_complaint_or_an_undo_restarts_the_count() {
    for bad in [
        RunOutcome::Override,
        RunOutcome::Complaint,
        RunOutcome::Undo,
        RunOutcome::AskAgain,
        RunOutcome::OtherAnswer,
    ] {
        let v = ver(1);
        let mut l = ready_ledger(&v);
        clean_runs_of(&mut l, &v, 0, 19, MSG);
        run(&mut l, &v, 500, MSG, bad);
        assert_eq!(count(&l, &v, MSG), 0, "{bad:?}");
        clean_runs_of(&mut l, &v, 600, 619, MSG);
        assert_eq!(
            stand(&l, &v, MSG, Level::Ask, &Policy::default()),
            Standing::NotYet { have: 19, need: 20 },
            "{bad:?}"
        );
        clean_runs_of(&mut l, &v, 700, 701, MSG);
        assert!(matches!(
            stand(&l, &v, MSG, Level::Ask, &Policy::default()),
            Standing::Ready { have: 20, .. }
        ));
    }
}

#[test]
fn br_001_a_setback_on_money_does_not_reset_messages() {
    let v = ver(1);
    let mut l = ready_ledger(&v);
    clean_runs_of(&mut l, &v, 0, 20, MSG);
    run(&mut l, &v, 900, MONEY, RunOutcome::Complaint);
    assert_eq!(count(&l, &v, MSG), 20);
}

#[test]
fn br_001_a_setback_drops_one_level_at_once() {
    assert_eq!(after_setback(Level::Do), Level::DoAndReport);
    assert_eq!(after_setback(Level::AskIfUnusual), Level::Ask);
    assert_eq!(after_setback(Level::Ask), Level::Ask);
}

// --- what counts ---

#[test]
fn br_001_the_same_run_counts_once() {
    let v = ver(1);
    let mut l = ready_ledger(&v);
    assert_eq!(
        run(&mut l, &v, 1, MSG, RunOutcome::Clean),
        Recorded::Written
    );
    let len = l.store().entries().unwrap().len();
    assert_eq!(
        run(&mut l, &v, 1, MSG, RunOutcome::Clean),
        Recorded::AlreadyCounted
    );
    assert_eq!(l.store().entries().unwrap().len(), len);
    assert_eq!(count(&l, &v, MSG), 1);
}

#[test]
fn br_001_unchecked_or_unapproved_runs_are_refused_and_nothing_is_written() {
    let v = ver(1);
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    let r = record_run(
        &mut l,
        &scanner(),
        Some(NOW),
        SUITE,
        WF,
        &v,
        "run-1",
        MSG,
        RunOutcome::Clean,
    );
    assert!(matches!(r, Err(AutonomyError::NotChecked)));
    assert!(l.store().entries().unwrap().is_empty());
}

#[test]
fn br_001_a_run_without_a_clock_or_a_readable_id_is_refused() {
    let v = ver(1);
    let mut l = ready_ledger(&v);
    let no_clock = record_run(
        &mut l,
        &scanner(),
        None,
        SUITE,
        WF,
        &v,
        "run-1",
        MSG,
        RunOutcome::Clean,
    );
    assert!(matches!(no_clock, Err(AutonomyError::ClockUnavailable)));
    let bad_run = record_run(
        &mut l,
        &scanner(),
        Some(NOW),
        SUITE,
        WF,
        &v,
        "  ",
        MSG,
        RunOutcome::Clean,
    );
    assert!(matches!(bad_run, Err(AutonomyError::BadInput)));
    let bad_version = record_run(
        &mut l,
        &scanner(),
        Some(NOW),
        SUITE,
        WF,
        "not-a-hash",
        "run-1",
        MSG,
        RunOutcome::Clean,
    );
    assert!(matches!(bad_version, Err(AutonomyError::BadInput)));
}

#[test]
fn br_001_bad_news_is_written_even_for_an_unchecked_version() {
    let v = ver(1);
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    let r = record_run(
        &mut l,
        &scanner(),
        Some(NOW),
        SUITE,
        WF,
        &v,
        "run-1",
        MSG,
        RunOutcome::Complaint,
    );
    assert_eq!(r.unwrap(), Recorded::Written);
}

#[test]
fn br_001_a_ledger_that_cannot_be_trusted_fails_closed() {
    // A tampered chain never reads as ready.
    let v = ver(1);
    let mut l = ready_ledger(&v);
    clean_runs_of(&mut l, &v, 0, 20, MSG);
    let mut entries = l.store().entries().unwrap();
    assert!(verify(&entries).is_ok());
    entries.remove(2);
    assert!(verify(&entries).is_err());
}

#[test]
fn br_001_receipts_carry_short_codes_and_hashes_only() {
    let v = ver(1);
    let mut l = ready_ledger(&v);
    clean_runs_of(&mut l, &v, 0, 20, MSG);
    promote(
        &mut l,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        SUITE,
        &v,
        MSG,
        Level::Ask,
        &Policy::default(),
    )
    .unwrap();
    let text = format!("{:?}", l.store().entries().unwrap());
    for banned in ["Ani Contoh", "example.test", "+62"] {
        assert!(!text.contains(banned));
    }
    assert!(text.contains("auto_run"));
    assert_eq!(class_code(MSG), "message");
    assert_eq!(class_code(MONEY), "money");
}

// --- owner words and card ---

#[test]
fn br_001_owner_lines_are_plain_and_in_both_languages() {
    let states = [
        Standing::NotChecked,
        Standing::NotApproved,
        Standing::AtCeiling,
        Standing::NotYet { have: 12, need: 20 },
        Standing::Ready {
            have: 20,
            to: Level::AskIfUnusual,
        },
    ];
    for s in states {
        for lang in [Lang::English, Lang::Indonesian] {
            let line = standing_line(&s, "Rent reminders", lang);
            assert!(contains_jargon(&line).is_none(), "{lang:?}: {line}");
            assert!(!line.contains("0000"), "no hash: {line}");
            assert!(!line.contains("—"), "no em dash: {line}");
        }
    }
    let en = standing_line(
        &Standing::NotYet { have: 12, need: 20 },
        "Reminders",
        Lang::English,
    );
    assert!(en.contains("12 of 20"));
    let id = standing_line(
        &Standing::NotYet { have: 12, need: 20 },
        "Pengingat",
        Lang::Indonesian,
    );
    assert!(id.contains("12 dari 20"));
    for e in [
        AutonomyError::NotChecked,
        AutonomyError::NotApproved,
        AutonomyError::WrongRole,
        AutonomyError::NoPasskey,
        AutonomyError::ClockUnavailable,
        AutonomyError::NotReady(Standing::AtCeiling),
        AutonomyError::BadInput,
    ] {
        for lang in [Lang::English, Lang::Indonesian] {
            let m = e.owner_message(lang);
            assert!(contains_jargon(m).is_none(), "{m}");
        }
    }
}

#[test]
fn br_001_the_promotion_card_follows_the_decision_shape() {
    for class in [MSG, MONEY] {
        for lang in [Lang::English, Lang::Indonesian] {
            let t = promotion_card("Rent reminders", class, 20, lang);
            assert!(check(&t).is_empty(), "{lang:?} {class:?}: {:?}", check(&t));
            let rec: Vec<_> = t.choices.iter().filter(|c| c.recommended).collect();
            assert_eq!(rec.len(), 1);
            assert_ne!(rec[0].label, explain_label(lang));
            assert!(t.choices.iter().any(|c| c.label == explain_label(lang)));
            assert!(contains_jargon(&t.question).is_none());
            assert!(contains_jargon(&t.impact).is_none());
            assert!(contains_jargon(&t.risk).is_none());
            assert!(contains_jargon(&t.explain_first).is_none());
            assert_eq!(t.undo, Undo::Minutes(60));
            assert!(t.question.split_whitespace().count() < 20);
        }
    }
    // For money the careful choice is the recommendation, never the move up.
    let t = promotion_card("Late fees", MONEY, 50, Lang::English);
    let rec = t.choices.iter().find(|c| c.recommended).unwrap();
    assert_eq!(rec.label, "Keep asking me");
}

/// KEP-30: the level is read from the receipts, never told by the caller.
#[test]
fn br_001_the_level_follows_from_the_receipts_alone() {
    let class = ActionClass::OutboundMessage;
    let (v, other) = (ver(1), ver(2));
    let mut l = ready_ledger(&v);
    decide(&mut l, &other, OwnerDecision::Approved);
    let level = |l: &TestLedger, v: &str| level_now(&l.store().entries().unwrap(), v, class);
    clean_runs_of(&mut l, &v, 0, 20, class);
    assert_eq!(level(&l, &v), Level::Ask, "clean runs alone raise nothing");
    let now = Some(NOW + 100);
    let policy = Policy::default();
    let up = |l: &mut TestLedger, from| {
        promote(
            l,
            &scanner(),
            now,
            Role::Owner,
            Some(PASSKEY),
            SUITE,
            &v,
            class,
            from,
            &policy,
        )
    };
    up(&mut l, Level::Ask).unwrap();
    assert_eq!(level(&l, &v), Level::AskIfUnusual);
    assert_eq!(
        level(&l, &other),
        Level::Ask,
        "another version earned nothing"
    );
    let money = level_now(&l.store().entries().unwrap(), &v, ActionClass::MoneyChange);
    assert_eq!(money, Level::Ask, "another class earned nothing");
    // One down for each setback, and never below asking.
    run(&mut l, &v, 200, class, RunOutcome::Complaint);
    assert_eq!(level(&l, &v), Level::Ask);
    run(&mut l, &v, 201, class, RunOutcome::Undo);
    assert_eq!(level(&l, &v), Level::Ask);
    // A new yes to the version starts from asking; a no to it too.
    clean_runs_of(&mut l, &v, 300, 320, class);
    up(&mut l, Level::Ask).unwrap();
    assert_eq!(level(&l, &v), Level::AskIfUnusual);
    decide(&mut l, &v, OwnerDecision::Declined);
    assert_eq!(level(&l, &v), Level::Ask);
    decide(&mut l, &v, OwnerDecision::Approved);
    assert_eq!(level(&l, &v), Level::Ask);
}

/// KEP-30: "keep asking" raises nothing, and the next offer needs twenty more.
#[test]
fn br_001_keep_asking_starts_the_count_again_and_raises_nothing() {
    let class = ActionClass::OutboundMessage;
    let v = ver(1);
    let mut l = ready_ledger(&v);
    clean_runs_of(&mut l, &v, 0, 20, class);
    keep_asking(&mut l, &scanner(), Some(NOW), "owner", &v, class).unwrap();
    let entries = l.store().entries().unwrap();
    assert_eq!(level_now(&entries, &v, class), Level::Ask);
    assert_eq!(clean_runs(&entries, &v, class), 0);
    verify(&entries).unwrap();
    clean_runs_of(&mut l, &v, 20, 39, class);
    let policy = Policy::default();
    let at = |l: &TestLedger| stand(l, &v, class, Level::Ask, &policy);
    assert_eq!(at(&l), Standing::NotYet { have: 19, need: 20 });
    clean_runs_of(&mut l, &v, 39, 40, class);
    assert!(matches!(at(&l), Standing::Ready { .. }));
    // Without a clock, a name for who said it, or a version nothing is written.
    let before = l.store().entries().unwrap().len();
    for (now, by, version) in [
        (None, "owner", v.as_str()),
        (Some(NOW), " ", v.as_str()),
        (Some(NOW), "owner", "x"),
    ] {
        assert!(keep_asking(&mut l, &scanner(), now, by, version, class).is_err());
    }
    assert_eq!(l.store().entries().unwrap().len(), before);
}

/// T-CN-955: answers are counted without a yes to the whole kind, because each one had its own. The
/// kind rises only with the owner's yes, on the owner's passkey, and a fresh count.
#[test]
fn br_001_answers_count_before_the_yes_and_rise_only_for_the_owner() {
    let class = ActionClass::OutboundMessage;
    let v = ver(7);
    let policy = Policy::default();
    let mut l: TestLedger = Ledger::open(MemoryStore::default()).unwrap();
    let answer = |l: &mut TestLedger, n: usize, out| {
        let run = format!("reply-{n}");
        record_answer(
            l,
            &scanner(),
            Some(NOW),
            SUITE,
            "answers-hours",
            &v,
            &run,
            out,
        )
    };
    let count = |l: &TestLedger| clean_answers(&l.store().entries().unwrap(), &v, class);
    let unchecked = answer(&mut l, 0, RunOutcome::Clean);
    assert!(matches!(unchecked, Err(AutonomyError::NotChecked)));
    audit(&mut l, &v, SUITE);
    for n in 0..19 {
        assert_eq!(
            answer(&mut l, n, RunOutcome::Clean).unwrap(),
            Recorded::Written
        );
    }
    let twice = answer(&mut l, 3, RunOutcome::Clean).unwrap();
    assert_eq!((twice, count(&l)), (Recorded::AlreadyCounted, 19));
    let up = |l: &mut TestLedger, role, passkey| {
        promote_answers(l, &scanner(), Some(NOW), role, passkey, SUITE, &v, &policy)
    };
    decide(&mut l, &v, OwnerDecision::Approved);
    let early = up(&mut l, Role::Owner, Some(PASSKEY));
    let not_yet = Standing::NotYet { have: 19, need: 20 };
    assert!(matches!(early, Err(AutonomyError::NotReady(s)) if s == not_yet));
    // The yes to the kind does not start the count again.
    answer(&mut l, 19, RunOutcome::Clean).unwrap();
    assert_eq!(count(&l), 20);
    assert!(matches!(
        up(&mut l, Role::Manager, Some(PASSKEY)),
        Err(AutonomyError::WrongRole)
    ));
    assert!(matches!(
        up(&mut l, Role::Owner, None),
        Err(AutonomyError::NoPasskey)
    ));
    assert_eq!(
        up(&mut l, Role::Owner, Some(PASSKEY)).unwrap(),
        Level::AskIfUnusual
    );
    let level = |l: &TestLedger| level_now(&l.store().entries().unwrap(), &v, class);
    assert_eq!((level(&l), count(&l)), (Level::AskIfUnusual, 0));
    assert!(
        up(&mut l, Role::Owner, Some(PASSKEY)).is_err(),
        "no second step"
    );
    answer(&mut l, 20, RunOutcome::Undo).unwrap();
    assert_eq!(level(&l), Level::Ask);
    // Without the owner's yes to the kind twenty are not enough either.
    let w = ver(8);
    audit(&mut l, &w, SUITE);
    for n in 0..20 {
        let run = format!("reply-{n}");
        let clean = RunOutcome::Clean;
        record_answer(
            &mut l,
            &scanner(),
            Some(NOW),
            SUITE,
            "answers-place",
            &w,
            &run,
            clean,
        )
        .unwrap();
    }
    let no = promote_answers(
        &mut l,
        &scanner(),
        Some(NOW),
        Role::Owner,
        Some(PASSKEY),
        SUITE,
        &w,
        &policy,
    );
    assert!(matches!(no, Err(AutonomyError::NotApproved)));
}
