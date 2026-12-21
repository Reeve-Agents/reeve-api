//! T-DC-801: "Is this what you want?", with a fake clock.
//!
//! Every value here is invented. "T" is the moment the card was asked; times are Unix seconds
//! passed in by the test, so no real clock is used.

use reeve_control::approval_hold::ApprovalHolds;
use reeve_control::confirm::{
    check_card, confirm_card, Answer, ConfirmBook, ConfirmError, State, Target, CONFIRMED,
    CONFIRM_SECS, DECLINED, TIMED_OUT,
};
use reeve_control::p2_defs::{check, OnSilence};
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner};
use reeve_verify::Lang;

const T: u64 = 1_800_000_000;
const V1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const LANGS: [Lang; 2] = [Lang::English, Lang::Indonesian];
const SUMMARY: &str =
    "Every day at 08:00, check rent due in 3 days and ask you before sending any reminder.";

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).expect("empty ledger opens")
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn target(hash: &str) -> Target {
    Target {
        rulebook_id: "rent-reminders".to_string(),
        version_hash: hash.to_string(),
    }
}

/// The `action` of every confirmation receipt, oldest first.
fn actions(l: &Ledger<MemoryStore>) -> Vec<String> {
    l.store()
        .stored
        .iter()
        .filter_map(|e| e.fields().get("action"))
        .filter_map(|a| a.as_str().map(str::to_string))
        .collect()
}

fn asked() -> (ConfirmBook, Ledger<MemoryStore>) {
    let mut b = ConfirmBook::new();
    b.ask(target(V1), Some(T)).unwrap();
    (b, ledger())
}

#[test]
fn card_is_valid_in_both_languages() {
    for lang in LANGS {
        let card = confirm_card(lang, &target(V1), SUMMARY);
        assert_eq!(check_card(&card), Vec::<String>::new(), "{lang:?}");
        assert_eq!(check(&card.template), Vec::<String>::new(), "{lang:?}");
        assert!(card.template.question.split_whitespace().count() < 20);
    }
    assert_eq!(
        confirm_card(Lang::English, &target(V1), SUMMARY)
            .template
            .question,
        "Is this what you want?"
    );
}

#[test]
fn card_defaults_to_doing_nothing_and_explain_is_never_recommended() {
    for lang in LANGS {
        let card = confirm_card(lang, &target(V1), SUMMARY);
        assert_eq!(card.template.on_silence, OnSilence::Skip);
        assert_eq!(card.template.choices.len(), 3);
        let rec: Vec<&str> = card
            .template
            .choices
            .iter()
            .filter(|c| c.recommended)
            .map(|c| c.label.as_str())
            .collect();
        assert_eq!(rec, vec![Answer::Yes.label(lang)]);
        assert!(card
            .template
            .choices
            .iter()
            .all(|c| c.label != Answer::ExplainFirst.label(lang) || !c.recommended));
    }
}

#[test]
fn confirming_locks_the_target_and_writes_a_receipt() {
    let (mut b, mut l) = asked();
    assert!(!b.may_proceed(V1), "an open card lets nothing through");
    b.confirm(&mut l, &scanner(), V1, Some(T + 60)).unwrap();
    assert_eq!(b.get(V1).unwrap().state, State::Locked);
    assert!(b.may_proceed(V1));
    assert_eq!(b.locked("rent-reminders"), Some(&target(V1)));
    assert_eq!(actions(&l), vec![CONFIRMED]);
    assert!(verify(&l.store().stored).is_ok());
    // The receipt names this exact version and nothing else.
    let f = l.store().stored[0].fields();
    assert_eq!(f["trace_hash"], V1);
    assert_eq!(f["conversation_id"], "rent-reminders");
}

#[test]
fn locking_one_version_does_not_lock_another() {
    let mut b = ConfirmBook::new();
    let mut l = ledger();
    b.ask(target(V1), Some(T)).unwrap();
    b.ask(target(V2), Some(T)).unwrap();
    b.confirm(&mut l, &scanner(), V1, Some(T + 1)).unwrap();
    assert!(b.may_proceed(V1));
    assert!(!b.may_proceed(V2));
    assert!(!b.may_proceed("never-asked"));
}

#[test]
fn confirming_is_not_approving() {
    let (mut b, mut l) = asked();
    b.confirm(&mut l, &scanner(), V1, Some(T + 60)).unwrap();
    // Nothing may run: only the owner's passkey approval does that.
    let holds = ApprovalHolds::in_memory();
    assert!(!holds.may_run(&l, "", V1, "suite-v1", Some(T + 120)));
}

#[test]
fn declining_leaves_nothing_scheduled() {
    let (mut b, mut l) = asked();
    b.decline(&mut l, &scanner(), V1, Some(T + 60)).unwrap();
    assert_eq!(b.get(V1).unwrap().state, State::Declined);
    assert!(!b.may_proceed(V1));
    assert!(b.locked("rent-reminders").is_none());
    assert_eq!(actions(&l), vec![DECLINED]);
}

#[test]
fn timeout_defaults_to_nothing_at_exactly_24_hours() {
    let (mut b, mut l) = asked();
    // One second early: still open, no receipt.
    assert!(b
        .sweep(&mut l, &scanner(), Some(T + CONFIRM_SECS - 1))
        .unwrap()
        .is_empty());
    assert_eq!(b.get(V1).unwrap().state, State::Open);
    assert!(actions(&l).is_empty());
    // On the dot: timed out, one receipt, nothing may proceed.
    let out = b.sweep(&mut l, &scanner(), Some(T + CONFIRM_SECS)).unwrap();
    assert_eq!(out, vec![V1.to_string()]);
    assert_eq!(b.get(V1).unwrap().state, State::TimedOut);
    assert!(!b.may_proceed(V1));
    assert_eq!(actions(&l), vec![TIMED_OUT]);
    assert!(verify(&l.store().stored).is_ok());
}

#[test]
fn sweeping_again_writes_nothing_more() {
    let (mut b, mut l) = asked();
    for k in 0..10 {
        b.sweep(&mut l, &scanner(), Some(T + CONFIRM_SECS + k * 3_600))
            .unwrap();
    }
    assert_eq!(actions(&l), vec![TIMED_OUT]);
}

#[test]
fn a_late_yes_is_a_timeout_not_a_lock() {
    let (mut b, mut l) = asked();
    let err = b
        .confirm(&mut l, &scanner(), V1, Some(T + CONFIRM_SECS + 5))
        .unwrap_err();
    assert_eq!(err, ConfirmError::Expired);
    assert!(!b.may_proceed(V1));
    assert_eq!(b.get(V1).unwrap().state, State::TimedOut);
    assert_eq!(actions(&l), vec![TIMED_OUT]);
    for lang in LANGS {
        assert!(!err.owner_message(lang).is_empty());
    }
}

#[test]
fn the_first_answer_stands() {
    let (mut b, mut l) = asked();
    b.decline(&mut l, &scanner(), V1, Some(T + 10)).unwrap();
    let err = b.confirm(&mut l, &scanner(), V1, Some(T + 20)).unwrap_err();
    assert_eq!(err, ConfirmError::AlreadyAnswered(State::Declined));
    assert!(!b.may_proceed(V1));
    assert_eq!(actions(&l), vec![DECLINED]);
}

#[test]
fn no_clock_changes_nothing() {
    let (mut b, mut l) = asked();
    assert_eq!(
        b.confirm(&mut l, &scanner(), V1, None).unwrap_err(),
        ConfirmError::ClockUnavailable
    );
    assert_eq!(
        b.sweep(&mut l, &scanner(), None).unwrap_err(),
        ConfirmError::ClockUnavailable
    );
    assert_eq!(b.get(V1).unwrap().state, State::Open);
    assert!(actions(&l).is_empty());
}

#[test]
fn a_receipt_that_cannot_be_saved_means_no_answer_is_taken() {
    let (mut b, mut l) = asked();
    l.store_mut().fail_writes = true;
    assert_eq!(
        b.confirm(&mut l, &scanner(), V1, Some(T + 1)).unwrap_err(),
        ConfirmError::Receipt
    );
    assert_eq!(b.get(V1).unwrap().state, State::Open);
    assert!(!b.may_proceed(V1));
}

#[test]
fn unknown_version_and_double_ask_are_refused() {
    let (mut b, mut l) = asked();
    assert_eq!(
        b.confirm(&mut l, &scanner(), V2, Some(T + 1)).unwrap_err(),
        ConfirmError::Unknown
    );
    assert_eq!(
        b.ask(target(V1), Some(T + 2)).unwrap_err(),
        ConfirmError::AlreadyAsked
    );
    assert_eq!(
        ConfirmBook::new().ask(target(V1), None).unwrap_err(),
        ConfirmError::ClockUnavailable
    );
}

// Planted defects: the checker must catch each one.

#[test]
fn planted_card_defects_are_caught() {
    let good = confirm_card(Lang::English, &target(V1), SUMMARY);
    let mut cases = Vec::new();
    let mut c = good.clone();
    c.template.on_silence = OnSilence::Proceed;
    cases.push(c);
    let mut c = good.clone();
    c.template.choices[2].recommended = true;
    cases.push(c);
    let mut c = good.clone();
    c.template.choices.pop();
    cases.push(c);
    let mut c = good.clone();
    c.summary = String::new();
    cases.push(c);
    let mut c = good.clone();
    c.target.version_hash = String::new();
    cases.push(c);
    let mut c = good.clone();
    c.template.risk = "The webhook may fail.".to_string();
    cases.push(c);
    let mut c = good.clone();
    c.summary = "Writes a receipt to the ledger.".to_string();
    cases.push(c);
    let mut c = good;
    c.template.question = "Is this really and truly and completely exactly what you wanted us to do for you today, my friend, after all of that careful thought?".to_string();
    cases.push(c);
    for (i, c) in cases.iter().enumerate() {
        assert!(!check_card(c).is_empty(), "case {i} was not caught");
    }
}
