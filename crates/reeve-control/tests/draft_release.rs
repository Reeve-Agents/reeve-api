//! T-WF-856: the owner's way out for a hard-blocked draft.
//!
//! Auditor check: every answer, a wrong role, a stale answer, a repeat answer and a wrong version.
//! Every value is invented and every clock is a fixed fake. The drafts are rent reminders only as an
//! example; the release path is the same for an invoice, a bill, a subscription notice or a post.
//! The mock chat is in memory: 0 sockets, 0 real sends.

use reeve_control::draft_release::{
    check_release_card, release_card, Raised, ReleaseAnswer, ReleaseAnswerError, ReleaseDesk,
    ReleaseOutcome, ReleaseReply, MAX_REASON_CHARS, REF_EXPLAIN, REF_HASH_MISMATCH, REF_KEEP,
    REF_NO_REASON, REF_REPEAT, REF_SILENT, REF_WRONG_ROLE,
};
use reeve_control::p2_defs::OnSilence;
use reeve_control::role::Role;
use reeve_receipts::{verify, Entry, Ledger, MemoryStore, PiiScanner};
use reeve_verify::validator::Facts;
use reeve_verify::{
    draft_hash, is_blocked, jargon_in, reason_code, FlowOutcome, Gate, GateError, HeldDraft,
    HeldInbox, Lang, MockChat, Outbox, RetryFlow, RELEASE_RAIL, RELEASE_REF_PREFIX,
};

const RUN: &str = "run-3";
const OTHER_RUN: &str = "run-4";
/// Short enough to pass at 300 characters, too long at 40: the same text fails or passes with the
/// facts, which is how a wrong rule setting looks in real life.
const TEXT: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const OTHER_TEXT: &str =
    "Halo, sewa kamar K02 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const REASON: &str = "Checked the amount by hand, the rule limit was set too low.";
/// A fixed fake "now".
const NOW: u64 = 1_795_000_000;

fn strict() -> Facts {
    Facts {
        prices: vec![1_250_000],
        max_length: 40,
        ..Facts::default()
    }
}

fn fixed() -> Facts {
    Facts {
        prices: vec![1_250_000],
        max_length: 300,
        ..Facts::default()
    }
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn at(n: u32) -> String {
    format!("2026-12-01T09:{n:02}:00.000Z")
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).expect("empty ledger opens")
}

/// A run held for the owner: `text` failed twice under the strict facts.
fn held(run: &str, text: &str) -> (Ledger<MemoryStore>, HeldDraft) {
    let f = strict();
    let gate = Gate::new(&f);
    let (mut l, s, mut inbox) = (ledger(), scanner(), HeldInbox::default());
    let out = RetryFlow::new(&gate)
        .run(&mut l, &s, &mut inbox, &at(1), run, text, |_| {
            text.to_string()
        })
        .expect("flow runs");
    assert!(matches!(out, FlowOutcome::Held(_)));
    let draft = inbox.held()[0].clone();
    assert_eq!(draft.hash, draft_hash(text));
    (l, draft)
}

fn desk_with(l: &Ledger<MemoryStore>, d: &HeldDraft) -> ReleaseDesk {
    let mut desk = ReleaseDesk::new();
    assert_eq!(desk.raise(l, d).expect("raised"), Raised::Opened);
    desk
}

fn reply<'a>(
    run: &'a str,
    hash: &'a str,
    role: Role,
    answer: ReleaseAnswer,
    reason: Option<&'a str>,
) -> ReleaseReply<'a> {
    ReleaseReply {
        run_id: run,
        version_hash: hash,
        role,
        answer,
        reason,
    }
}

fn fields(e: &Entry) -> serde_json::Map<String, serde_json::Value> {
    e.fields().clone()
}

/// Every operation receipt on the release rail: `(event, ref, operation_id, receipt_hash)`.
fn rail(l: &Ledger<MemoryStore>) -> Vec<(String, String, String, String)> {
    l.store()
        .stored
        .iter()
        .map(fields)
        .filter(|f| f.get("rail").and_then(|v| v.as_str()) == Some(RELEASE_RAIL))
        .map(|f| {
            let s = |k: &str| f.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            (s("event"), s("ref"), s("operation_id"), s("receipt_hash"))
        })
        .collect()
}

fn last_ref(l: &Ledger<MemoryStore>) -> String {
    rail(l).pop().expect("a receipt").1
}

fn blocked(l: &Ledger<MemoryStore>, run: &str, text: &str) -> bool {
    is_blocked(l, run, &draft_hash(text)).expect("chain verifies")
}

// ---------- each answer ----------

#[test]
fn keep_it_blocked_changes_nothing_but_writes_a_receipt() {
    let (mut l, d) = held(RUN, TEXT);
    let mut desk = desk_with(&l, &d);
    let before = l.store().stored.len();
    let out = desk
        .answer(
            &mut l,
            &scanner(),
            Some(NOW),
            reply(RUN, &d.hash, Role::Owner, ReleaseAnswer::KeepBlocked, None),
        )
        .expect("accepted");
    assert_eq!(out, ReleaseOutcome::StillBlocked);
    assert!(blocked(&l, RUN, TEXT));
    assert_eq!(l.store().stored.len(), before + 1);
    let (event, r#ref, run, hash) = rail(&l).pop().expect("receipt");
    assert_eq!(event, "blocked");
    assert_eq!(r#ref, REF_KEEP);
    assert_eq!(run, RUN);
    assert_eq!(hash, d.hash);
    // The exits still refuse.
    let (mut outbox, mut chat) = (Outbox::default(), MockChat::default());
    assert!(matches!(
        outbox.stage(&mut l, &scanner(), &at(5), RUN, TEXT),
        Err(GateError::HeldForOwner)
    ));
    assert!(matches!(
        chat.deliver_recorded(&mut l, &scanner(), &at(5), RUN, TEXT),
        Err(GateError::HeldForOwner)
    ));
    verify(&l.store().stored).expect("chain verifies");
}

#[test]
fn release_with_a_reason_lifts_the_block_for_this_version_only() {
    let (mut l, d) = held(RUN, TEXT);
    let mut desk = desk_with(&l, &d);
    let out = desk
        .answer(
            &mut l,
            &scanner(),
            Some(NOW),
            reply(
                RUN,
                &d.hash,
                Role::Owner,
                ReleaseAnswer::ReleaseThisOne,
                Some(REASON),
            ),
        )
        .expect("accepted");
    assert_eq!(out, ReleaseOutcome::Released);
    assert!(!blocked(&l, RUN, TEXT));
    assert!(desk.open_runs().is_empty());
    let (event, r#ref, run, hash) = rail(&l).pop().expect("receipt");
    assert_eq!(event, "exception_raised");
    assert_eq!(
        r#ref,
        format!("{RELEASE_REF_PREFIX}{}", reason_code(REASON))
    );
    assert_eq!(run, RUN);
    assert_eq!(hash, d.hash);
    verify(&l.store().stored).expect("chain verifies");
}

#[test]
fn explain_first_changes_nothing_and_the_question_stays_open() {
    let (mut l, d) = held(RUN, TEXT);
    let mut desk = desk_with(&l, &d);
    let out = desk
        .answer(
            &mut l,
            &scanner(),
            Some(NOW),
            reply(
                RUN,
                &d.hash,
                Role::Manager,
                ReleaseAnswer::ExplainFirst,
                None,
            ),
        )
        .expect("accepted");
    assert_eq!(out, ReleaseOutcome::Explained);
    assert!(blocked(&l, RUN, TEXT));
    assert_eq!(desk.open_runs(), vec![RUN]);
    assert_eq!(last_ref(&l), REF_EXPLAIN);
    // Asking twice is fine, and the owner can still release afterwards.
    desk.answer(
        &mut l,
        &scanner(),
        Some(NOW + 1),
        reply(RUN, &d.hash, Role::Owner, ReleaseAnswer::ExplainFirst, None),
    )
    .expect("asked again");
    desk.answer(
        &mut l,
        &scanner(),
        Some(NOW + 2),
        reply(
            RUN,
            &d.hash,
            Role::Owner,
            ReleaseAnswer::ReleaseThisOne,
            Some(REASON),
        ),
    )
    .expect("released");
    assert!(!blocked(&l, RUN, TEXT));
}

#[test]
fn silence_keeps_it_blocked_and_the_question_open() {
    let (mut l, d) = held(RUN, TEXT);
    let mut desk = desk_with(&l, &d);
    desk.on_silence(&mut l, &scanner(), Some(NOW), RUN)
        .expect("silence recorded");
    assert!(blocked(&l, RUN, TEXT));
    assert_eq!(last_ref(&l), REF_SILENT);
    assert_eq!(desk.open_runs(), vec![RUN]);
    // Silence on a question that is not open is refused and writes nothing.
    let before = l.store().stored.len();
    assert!(matches!(
        desk.on_silence(&mut l, &scanner(), Some(NOW), "run-99"),
        Err(ReleaseAnswerError::NotWaiting)
    ));
    assert!(matches!(
        desk.on_silence(&mut l, &scanner(), None, RUN),
        Err(ReleaseAnswerError::ClockUnavailable)
    ));
    assert_eq!(l.store().stored.len(), before);
}

// ---------- the written reason ----------

#[test]
fn release_needs_a_written_reason() {
    let (mut l, d) = held(RUN, TEXT);
    let mut desk = desk_with(&l, &d);
    let long = "x".repeat(MAX_REASON_CHARS + 1);
    for (reason, why) in [
        (None, REF_NO_REASON),
        (Some(""), REF_NO_REASON),
        (Some("   "), REF_NO_REASON),
        (Some(long.as_str()), REF_NO_REASON),
    ] {
        let err = desk
            .answer(
                &mut l,
                &scanner(),
                Some(NOW),
                reply(
                    RUN,
                    &d.hash,
                    Role::Owner,
                    ReleaseAnswer::ReleaseThisOne,
                    reason,
                ),
            )
            .unwrap_err();
        match reason {
            Some(r) if r.len() > MAX_REASON_CHARS => {
                assert!(matches!(err, ReleaseAnswerError::ReasonTooLong))
            }
            _ => assert!(matches!(err, ReleaseAnswerError::ReasonRequired)),
        }
        assert_eq!(last_ref(&l), why);
        assert!(blocked(&l, RUN, TEXT));
    }
    // A reason at the limit is fine.
    let edge = "y".repeat(MAX_REASON_CHARS);
    desk.answer(
        &mut l,
        &scanner(),
        Some(NOW),
        reply(
            RUN,
            &d.hash,
            Role::Owner,
            ReleaseAnswer::ReleaseThisOne,
            Some(&edge),
        ),
    )
    .expect("released");
}

// ---------- who may answer ----------

#[test]
fn only_the_owner_or_a_manager_may_answer() {
    for role in [Role::Staff, Role::Viewer] {
        for answer in [
            ReleaseAnswer::KeepBlocked,
            ReleaseAnswer::ReleaseThisOne,
            ReleaseAnswer::ExplainFirst,
        ] {
            let (mut l, d) = held(RUN, TEXT);
            let mut desk = desk_with(&l, &d);
            let err = desk
                .answer(
                    &mut l,
                    &scanner(),
                    Some(NOW),
                    reply(RUN, &d.hash, role, answer, Some(REASON)),
                )
                .unwrap_err();
            assert!(matches!(err, ReleaseAnswerError::WrongRole));
            assert!(blocked(&l, RUN, TEXT));
            assert_eq!(last_ref(&l), REF_WRONG_ROLE);
            // The question is still open for the right person.
            assert_eq!(desk.open_runs(), vec![RUN]);
            desk.answer(
                &mut l,
                &scanner(),
                Some(NOW + 1),
                reply(
                    RUN,
                    &d.hash,
                    Role::Manager,
                    ReleaseAnswer::ReleaseThisOne,
                    Some(REASON),
                ),
            )
            .expect("a manager may release");
            assert!(!blocked(&l, RUN, TEXT));
        }
    }
}

#[test]
fn a_wrong_role_on_a_question_that_is_not_open_writes_nothing() {
    let (mut l, d) = held(RUN, TEXT);
    let mut desk = ReleaseDesk::new();
    let before = l.store().stored.len();
    let err = desk
        .answer(
            &mut l,
            &scanner(),
            Some(NOW),
            reply(
                RUN,
                &d.hash,
                Role::Viewer,
                ReleaseAnswer::ReleaseThisOne,
                Some(REASON),
            ),
        )
        .unwrap_err();
    assert!(matches!(err, ReleaseAnswerError::WrongRole));
    assert_eq!(l.store().stored.len(), before);
}

// ---------- stale and repeat answers ----------

#[test]
fn a_stale_answer_is_refused() {
    let (mut l, d) = held(RUN, TEXT);
    // Never raised (for example lost in a restart): refused, nothing written, still blocked.
    let mut desk = ReleaseDesk::new();
    let before = l.store().stored.len();
    let err = desk
        .answer(
            &mut l,
            &scanner(),
            Some(NOW),
            reply(
                RUN,
                &d.hash,
                Role::Owner,
                ReleaseAnswer::ReleaseThisOne,
                Some(REASON),
            ),
        )
        .unwrap_err();
    assert!(matches!(err, ReleaseAnswerError::NotWaiting));
    assert_eq!(l.store().stored.len(), before);
    assert!(blocked(&l, RUN, TEXT));
    // An unknown run is refused the same way.
    assert!(matches!(
        desk.answer(
            &mut l,
            &scanner(),
            Some(NOW),
            reply(
                "run-99",
                &d.hash,
                Role::Owner,
                ReleaseAnswer::KeepBlocked,
                None
            ),
        ),
        Err(ReleaseAnswerError::NotWaiting)
    ));
}

#[test]
fn a_question_for_a_draft_that_is_not_blocked_cannot_be_raised() {
    // One failure only: not blocked.
    let f = strict();
    let (mut l, s) = (ledger(), scanner());
    assert!(Gate::new(&f).check(&mut l, &s, &at(1), RUN, TEXT).is_err());
    let draft = HeldDraft {
        run_id: RUN.into(),
        text: TEXT.into(),
        hash: draft_hash(TEXT),
        reasons: Vec::new(),
    };
    let mut desk = ReleaseDesk::new();
    assert!(matches!(
        desk.raise(&l, &draft),
        Err(ReleaseAnswerError::NotWaiting)
    ));
    assert!(desk.open_runs().is_empty());
}

#[test]
fn raising_twice_opens_one_question() {
    let (l, d) = held(RUN, TEXT);
    let mut desk = ReleaseDesk::new();
    assert_eq!(desk.raise(&l, &d).expect("first"), Raised::Opened);
    assert_eq!(desk.raise(&l, &d).expect("second"), Raised::AlreadyOpen);
    assert_eq!(desk.open_runs(), vec![RUN]);
}

#[test]
fn a_second_release_is_a_repeat_and_is_refused() {
    let (mut l, d) = held(RUN, TEXT);
    let mut desk = desk_with(&l, &d);
    let release = reply(
        RUN,
        &d.hash,
        Role::Owner,
        ReleaseAnswer::ReleaseThisOne,
        Some(REASON),
    );
    desk.answer(&mut l, &scanner(), Some(NOW), release)
        .expect("first release");
    let after_first = l.store().stored.len();
    let err = desk
        .answer(&mut l, &scanner(), Some(NOW + 1), release)
        .unwrap_err();
    assert!(matches!(err, ReleaseAnswerError::AlreadyAnswered));
    assert_eq!(last_ref(&l), REF_REPEAT);
    // Only the refusal was added; no second release.
    assert_eq!(l.store().stored.len(), after_first + 1);
    let releases = rail(&l)
        .iter()
        .filter(|r| r.1.starts_with(RELEASE_REF_PREFIX))
        .count();
    assert_eq!(releases, 1);
}

#[test]
fn a_second_desk_that_was_still_waiting_is_told_it_was_already_released() {
    let (mut l, d) = held(RUN, TEXT);
    let (mut one, mut two) = (desk_with(&l, &d), desk_with(&l, &d));
    one.answer(
        &mut l,
        &scanner(),
        Some(NOW),
        reply(
            RUN,
            &d.hash,
            Role::Owner,
            ReleaseAnswer::ReleaseThisOne,
            Some(REASON),
        ),
    )
    .expect("released");
    let err = two
        .answer(
            &mut l,
            &scanner(),
            Some(NOW + 1),
            reply(
                RUN,
                &d.hash,
                Role::Manager,
                ReleaseAnswer::KeepBlocked,
                None,
            ),
        )
        .unwrap_err();
    assert!(matches!(err, ReleaseAnswerError::AlreadyAnswered));
    assert_eq!(last_ref(&l), REF_REPEAT);
    // The stale question is closed.
    assert!(two.open_runs().is_empty());
    assert!(!blocked(&l, RUN, TEXT));
}

#[test]
fn a_repeat_after_a_restart_is_still_refused() {
    let (mut l, d) = held(RUN, TEXT);
    let mut desk = desk_with(&l, &d);
    desk.answer(
        &mut l,
        &scanner(),
        Some(NOW),
        reply(
            RUN,
            &d.hash,
            Role::Owner,
            ReleaseAnswer::ReleaseThisOne,
            Some(REASON),
        ),
    )
    .expect("released");
    // The desk lives in memory only. A restart loses it; the ledger remembers the release.
    let mut fresh = ReleaseDesk::new();
    assert!(matches!(
        fresh.raise(&l, &d),
        Err(ReleaseAnswerError::NotWaiting)
    ));
    let err = fresh
        .answer(
            &mut l,
            &scanner(),
            Some(NOW + 5),
            reply(
                RUN,
                &d.hash,
                Role::Owner,
                ReleaseAnswer::ReleaseThisOne,
                Some(REASON),
            ),
        )
        .unwrap_err();
    assert!(matches!(err, ReleaseAnswerError::AlreadyAnswered));
}

#[test]
fn a_restart_while_blocked_lets_the_owner_be_asked_again() {
    let (mut l, d) = held(RUN, TEXT);
    drop(desk_with(&l, &d));
    let mut fresh = ReleaseDesk::new();
    assert_eq!(fresh.raise(&l, &d).expect("raised"), Raised::Opened);
    fresh
        .answer(
            &mut l,
            &scanner(),
            Some(NOW),
            reply(
                RUN,
                &d.hash,
                Role::Owner,
                ReleaseAnswer::ReleaseThisOne,
                Some(REASON),
            ),
        )
        .expect("released");
    assert!(!blocked(&l, RUN, TEXT));
}

#[test]
fn saying_keep_it_blocked_twice_is_a_repeat() {
    let (mut l, d) = held(RUN, TEXT);
    let mut desk = desk_with(&l, &d);
    let keep = reply(RUN, &d.hash, Role::Owner, ReleaseAnswer::KeepBlocked, None);
    desk.answer(&mut l, &scanner(), Some(NOW), keep)
        .expect("first");
    let err = desk
        .answer(&mut l, &scanner(), Some(NOW + 1), keep)
        .unwrap_err();
    assert!(matches!(err, ReleaseAnswerError::AlreadyAnswered));
    assert_eq!(last_ref(&l), REF_REPEAT);
    // The owner can still change their mind and release.
    desk.answer(
        &mut l,
        &scanner(),
        Some(NOW + 2),
        reply(
            RUN,
            &d.hash,
            Role::Owner,
            ReleaseAnswer::ReleaseThisOne,
            Some(REASON),
        ),
    )
    .expect("released");
}

// ---------- the version ----------

#[test]
fn an_answer_for_another_version_is_refused() {
    let (mut l, d) = held(RUN, TEXT);
    let mut desk = desk_with(&l, &d);
    let other = draft_hash(OTHER_TEXT);
    let before = l.store().stored.len();
    let err = desk
        .answer(
            &mut l,
            &scanner(),
            Some(NOW),
            reply(
                RUN,
                &other,
                Role::Owner,
                ReleaseAnswer::ReleaseThisOne,
                Some(REASON),
            ),
        )
        .unwrap_err();
    assert!(matches!(err, ReleaseAnswerError::HashMismatch));
    // Only the refusal was added, on the draft the card was raised for.
    assert_eq!(l.store().stored.len(), before + 1);
    let (event, r#ref, _, hash) = rail(&l).pop().expect("receipt");
    assert_eq!(
        (event.as_str(), r#ref.as_str()),
        ("blocked", REF_HASH_MISMATCH)
    );
    assert_eq!(hash, d.hash);
    assert!(blocked(&l, RUN, TEXT));
    assert!(!rail(&l).iter().any(|r| r.1.starts_with(RELEASE_REF_PREFIX)));
    // Junk in the hash field is a mismatch too.
    assert!(matches!(
        desk.answer(
            &mut l,
            &scanner(),
            Some(NOW),
            reply(
                RUN,
                "not-a-hash",
                Role::Owner,
                ReleaseAnswer::ReleaseThisOne,
                Some(REASON)
            ),
        ),
        Err(ReleaseAnswerError::HashMismatch)
    ));
    assert_eq!(desk.open_runs(), vec![RUN]);
}

#[test]
fn release_never_reaches_another_version_or_another_run() {
    // The same run holds a second text that also failed: it stays blocked.
    let f = strict();
    let gate = Gate::new(&f);
    let (mut l, s) = (ledger(), scanner());
    let mut inbox = HeldInbox::default();
    RetryFlow::new(&gate)
        .run(&mut l, &s, &mut inbox, &at(1), RUN, TEXT, |_| {
            OTHER_TEXT.to_string()
        })
        .expect("flow runs");
    let d = inbox.held()[0].clone();
    assert_eq!(d.hash, draft_hash(OTHER_TEXT));
    let mut desk = desk_with(&l, &d);
    desk.answer(
        &mut l,
        &s,
        Some(NOW),
        reply(
            RUN,
            &d.hash,
            Role::Owner,
            ReleaseAnswer::ReleaseThisOne,
            Some(REASON),
        ),
    )
    .expect("released");
    assert!(!blocked(&l, RUN, OTHER_TEXT));
    // The first draft of the same run is a different version: still blocked.
    assert!(blocked(&l, RUN, TEXT));
    // The same text under another run is not released.
    assert!(blocked(&l, OTHER_RUN, OTHER_TEXT));
    let fixed = fixed();
    assert!(matches!(
        Gate::new(&fixed).check(&mut l, &s, &at(9), OTHER_RUN, OTHER_TEXT),
        Err(GateError::HeldForOwner)
    ));
    // A new text in the same run is covered by the old failures.
    assert!(matches!(
        Gate::new(&fixed).check(&mut l, &s, &at(10), RUN, TEXT),
        Err(GateError::HeldForOwner)
    ));
}

// ---------- history and the checks that still run ----------

#[test]
fn the_block_history_stays_and_the_chain_still_verifies() {
    let (mut l, d) = held(RUN, TEXT);
    let before: Vec<_> = l.store().stored.iter().map(fields).collect();
    let mut desk = desk_with(&l, &d);
    desk.answer(
        &mut l,
        &scanner(),
        Some(NOW),
        reply(
            RUN,
            &d.hash,
            Role::Owner,
            ReleaseAnswer::ReleaseThisOne,
            Some(REASON),
        ),
    )
    .expect("released");
    let after: Vec<_> = l.store().stored.iter().map(fields).collect();
    // Every earlier receipt is untouched, in place; one receipt was added.
    assert_eq!(after.len(), before.len() + 1);
    assert_eq!(&after[..before.len()], &before[..]);
    verify(&l.store().stored).expect("chain verifies");
    // The failed-check receipts, including the one that says "held", are all still there.
    let failed = |all: &[serde_json::Map<String, serde_json::Value>]| {
        all.iter()
            .filter(|f| f.get("event").and_then(|v| v.as_str()) == Some("validator_failed"))
            .count()
    };
    assert!(failed(&before) >= 2);
    assert_eq!(failed(&after), failed(&before));
}

#[test]
fn release_only_lifts_the_hold_the_checks_still_run() {
    let (mut l, d) = held(RUN, TEXT);
    let s = scanner();
    // An older, forged passing receipt must not count after the release.
    {
        use reeve_receipts::{append_checked, Body, LifecycleBody, LifecycleEvent};
        let forged = Body::Lifecycle(LifecycleBody {
            at: at(2),
            run_id: RUN.into(),
            event: LifecycleEvent::ValidatorPassed,
            operation_id: None,
            reason: None,
            receipt_hash: Some(d.hash.clone()),
        });
        append_checked(&mut l, &s, &forged).expect("written");
    }
    let mut desk = desk_with(&l, &d);
    desk.answer(
        &mut l,
        &s,
        Some(NOW),
        reply(
            RUN,
            &d.hash,
            Role::Owner,
            ReleaseAnswer::ReleaseThisOne,
            Some(REASON),
        ),
    )
    .expect("released");
    // Not blocked any more, but nothing is sent: there is no passing receipt after the release.
    let (mut outbox, mut chat) = (Outbox::default(), MockChat::default());
    assert!(matches!(
        outbox.stage(&mut l, &s, &at(5), RUN, TEXT),
        Err(GateError::NoReceipt)
    ));
    assert!(matches!(
        chat.deliver_recorded(&mut l, &s, &at(5), RUN, TEXT),
        Err(GateError::NoReceipt)
    ));
    // The checks run again. Under the same strict facts the text fails again, and that blocks it
    // again with one failure.
    let f = strict();
    assert!(matches!(
        Gate::new(&f).check(&mut l, &s, &at(6), RUN, TEXT),
        Err(GateError::Failed(_))
    ));
    assert!(blocked(&l, RUN, TEXT));
    assert!(matches!(
        outbox.stage(&mut l, &s, &at(7), RUN, TEXT),
        Err(GateError::HeldForOwner)
    ));
    verify(&l.store().stored).expect("chain verifies");
}

#[test]
fn a_released_draft_that_now_passes_can_go_out_and_only_then() {
    let (mut l, d) = held(RUN, TEXT);
    let s = scanner();
    let mut desk = desk_with(&l, &d);
    desk.answer(
        &mut l,
        &s,
        Some(NOW),
        reply(
            RUN,
            &d.hash,
            Role::Owner,
            ReleaseAnswer::ReleaseThisOne,
            Some(REASON),
        ),
    )
    .expect("released");
    // The rule limit was fixed. The check passes and writes a new passing receipt.
    let f = fixed();
    Gate::new(&f)
        .check(&mut l, &s, &at(6), RUN, TEXT)
        .expect("passes now");
    let (mut outbox, mut chat) = (Outbox::default(), MockChat::default());
    outbox
        .stage(&mut l, &s, &at(7), RUN, TEXT)
        .expect("staged after a new pass");
    chat.deliver_recorded(&mut l, &s, &at(8), RUN, TEXT)
        .expect("delivered after a new pass");
    // A different version still needs its own passing receipt.
    assert!(matches!(
        outbox.stage(&mut l, &s, &at(9), RUN, OTHER_TEXT),
        Err(GateError::HeldForOwner)
    ));
}

#[test]
fn a_second_block_can_be_released_again_after_a_new_question() {
    let (mut l, d) = held(RUN, TEXT);
    let s = scanner();
    let mut desk = desk_with(&l, &d);
    let release = |reason| {
        reply(
            RUN,
            &d.hash,
            Role::Owner,
            ReleaseAnswer::ReleaseThisOne,
            Some(reason),
        )
    };
    desk.answer(&mut l, &s, Some(NOW), release("first reason"))
        .expect("released");
    let f = strict();
    assert!(Gate::new(&f).check(&mut l, &s, &at(6), RUN, TEXT).is_err());
    assert!(blocked(&l, RUN, TEXT));
    assert_eq!(desk.raise(&l, &d).expect("raised again"), Raised::Opened);
    desk.answer(&mut l, &s, Some(NOW + 9), release("second reason"))
        .expect("released again");
    assert!(!blocked(&l, RUN, TEXT));
}

// ---------- clock, ledger, privacy ----------

#[test]
fn no_clock_means_no_answer() {
    let (mut l, d) = held(RUN, TEXT);
    let mut desk = desk_with(&l, &d);
    let before = l.store().stored.len();
    let err = desk
        .answer(
            &mut l,
            &scanner(),
            None,
            reply(
                RUN,
                &d.hash,
                Role::Owner,
                ReleaseAnswer::ReleaseThisOne,
                Some(REASON),
            ),
        )
        .unwrap_err();
    assert!(matches!(err, ReleaseAnswerError::ClockUnavailable));
    assert_eq!(l.store().stored.len(), before);
    assert!(blocked(&l, RUN, TEXT));
}

#[test]
fn a_broken_chain_means_no_release() {
    let (mut l, d) = held(RUN, TEXT);
    let mut desk = desk_with(&l, &d);
    l.store_mut().stored.remove(0);
    let err = desk
        .answer(
            &mut l,
            &scanner(),
            Some(NOW),
            reply(
                RUN,
                &d.hash,
                Role::Owner,
                ReleaseAnswer::ReleaseThisOne,
                Some(REASON),
            ),
        )
        .unwrap_err();
    assert!(matches!(err, ReleaseAnswerError::LedgerUntrusted));
    assert!(!rail(&l).iter().any(|r| r.1.starts_with(RELEASE_REF_PREFIX)));
    assert!(matches!(
        desk.raise(&l, &d),
        Err(ReleaseAnswerError::LedgerUntrusted)
    ));
}

#[test]
fn no_receipt_holds_the_message_or_the_written_reason() {
    let (mut l, d) = held(RUN, TEXT);
    let mut desk = desk_with(&l, &d);
    let secret_reason = "Pak Budi said it is fine by phone";
    for (answer, reason) in [
        (ReleaseAnswer::ExplainFirst, None),
        (ReleaseAnswer::KeepBlocked, None),
        (ReleaseAnswer::ReleaseThisOne, Some(secret_reason)),
    ] {
        desk.answer(
            &mut l,
            &scanner(),
            Some(NOW),
            reply(RUN, &d.hash, Role::Owner, answer, reason),
        )
        .expect("accepted");
    }
    let all = format!("{:?}", l.store().stored);
    assert!(!all.contains("Halo") && !all.contains("K01"));
    assert!(!all.contains("Budi") && !all.contains("phone"));
    assert!(all.contains(&reason_code(secret_reason)));
}

// ---------- the card ----------

#[test]
fn the_release_card_follows_the_p2_shape_in_both_languages() {
    for lang in [Lang::English, Lang::Indonesian] {
        let t = release_card(lang);
        assert_eq!(check_release_card(&t, lang), Vec::<String>::new());
        assert_eq!(t.on_silence, OnSilence::Wait);
        assert!((2..=4).contains(&t.choices.len()));
        assert_eq!(t.choices.iter().filter(|c| c.recommended).count(), 1);
        let rec = t.choices.iter().find(|c| c.recommended).expect("one");
        assert_eq!(rec.label, ReleaseAnswer::KeepBlocked.label(lang));
        assert!(t.question.split_whitespace().count() < 20);
        for line in [&t.question, &t.impact, &t.risk, &t.cost, &t.explain_first] {
            assert!(!line.contains('\u{2014}'));
            assert_eq!(jargon_in(line), None, "jargon in: {line}");
        }
        // Every button maps to an answer, in this language.
        for c in &t.choices {
            assert!(ReleaseAnswer::from_label(&c.label).is_some());
        }
    }
    assert_ne!(
        release_card(Lang::English).question,
        release_card(Lang::Indonesian).question
    );
    assert_eq!(ReleaseAnswer::from_label("Something else"), None);
}

#[test]
fn a_card_that_could_release_on_silence_is_flagged() {
    let mut t = release_card(Lang::English);
    t.on_silence = OnSilence::Proceed;
    assert!(!check_release_card(&t, Lang::English).is_empty());
    let mut t = release_card(Lang::English);
    for c in &mut t.choices {
        c.recommended = c.label == "Release this one";
    }
    assert!(!check_release_card(&t, Lang::English).is_empty());
}

#[test]
fn every_refusal_has_plain_words_in_both_languages() {
    let errors = [
        ReleaseAnswerError::WrongRole,
        ReleaseAnswerError::NotWaiting,
        ReleaseAnswerError::AlreadyAnswered,
        ReleaseAnswerError::HashMismatch,
        ReleaseAnswerError::ReasonRequired,
        ReleaseAnswerError::ReasonTooLong,
        ReleaseAnswerError::ClockUnavailable,
        ReleaseAnswerError::LedgerUntrusted,
    ];
    for e in &errors {
        let (en, id) = (
            e.owner_message(Lang::English),
            e.owner_message(Lang::Indonesian),
        );
        assert_ne!(en, id);
        for line in [en, id] {
            assert!(!line.is_empty() && !line.contains('\u{2014}'));
            assert_eq!(jargon_in(line), None, "jargon in: {line}");
            let low = line.to_lowercase();
            for w in ["hash", "ledger", "receipt", "run_id", "validator"] {
                assert!(!low.contains(w), "{w} in: {line}");
            }
        }
    }
}
