//! T-VF-818: exactly one correction, then a hard hold for the owner.
//!
//! Every value here is invented. The drafts are rent reminders only as an example; the flow is the
//! same for an invoice, a bill, a subscription notice or a post.

use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner};
use reeve_verify::validator::Facts;
use reeve_verify::{
    draft_hash, FlowOutcome, Gate, GateError, HeldInbox, MockChat, Outbox, RetryError, RetryFlow,
    HELD_REASON,
};
use std::cell::Cell;

const RUN: &str = "run-7";
const GOOD: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const BAD_DISCOUNT: &str = "Halo, ada diskon 50% untuk sewa kamar K01. Dibuat dengan bantuan AI.";
const STILL_BAD: &str = "Halo, ada potongan sewa kamar K01 bulan ini. Dibuat dengan bantuan AI.";

fn facts() -> Facts {
    Facts {
        prices: vec![1_250_000],
        max_length: 300,
        ..Facts::default()
    }
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).expect("empty ledger opens")
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn at(n: u32) -> String {
    format!("2026-12-01T09:{n:02}:00.000Z")
}

/// `kind:event:reason` for every entry, in order.
fn trail(l: &Ledger<MemoryStore>) -> Vec<String> {
    l.store()
        .stored
        .iter()
        .map(|e| {
            let f = e.fields();
            let s = |k: &str| f.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            format!("{}:{}:{}", s("kind"), s("event"), s("reason"))
        })
        .collect()
}

#[test]
fn a_clean_first_draft_needs_no_correction() {
    let f = facts();
    let gate = Gate::new(&f);
    let (mut l, s, mut inbox) = (ledger(), scanner(), HeldInbox::default());
    let calls = Cell::new(0);
    let out = RetryFlow::new(&gate)
        .run(&mut l, &s, &mut inbox, &at(1), RUN, GOOD, |_| {
            calls.set(calls.get() + 1);
            String::new()
        })
        .expect("flow runs");
    assert_eq!(calls.get(), 0);
    assert_eq!(
        out,
        FlowOutcome::Passed {
            text: GOOD.into(),
            attempts: 1
        }
    );
    assert!(inbox.held().is_empty());
}

#[test]
fn first_failure_gets_the_reasons_and_exactly_one_correction() {
    let f = facts();
    let gate = Gate::new(&f);
    let (mut l, s, mut inbox) = (ledger(), scanner(), HeldInbox::default());
    let calls = Cell::new(0);
    let out = RetryFlow::new(&gate)
        .run(
            &mut l,
            &s,
            &mut inbox,
            &at(1),
            RUN,
            BAD_DISCOUNT,
            |reasons| {
                calls.set(calls.get() + 1);
                assert!(reasons.iter().any(|r| r.code == "R09"));
                assert!(reasons.iter().all(|r| !r.message.is_empty()));
                GOOD.to_string()
            },
        )
        .expect("flow runs");
    assert_eq!(calls.get(), 1);
    assert_eq!(
        out,
        FlowOutcome::Passed {
            text: GOOD.into(),
            attempts: 2
        }
    );
    assert!(inbox.held().is_empty());
    assert_eq!(
        trail(&l),
        [
            "lifecycle:validator_failed:R09",
            "lifecycle:validator_passed:"
        ]
    );
    // The corrected draft can now go out, through the usual gate.
    let (mut outbox, mut chat) = (Outbox::default(), MockChat::default());
    outbox.stage(&mut l, &s, &at(2), RUN, GOOD).expect("staged");
    chat.deliver(&l, RUN, GOOD).expect("delivered");
}

#[test]
fn second_failure_is_held_for_the_owner_and_never_sent() {
    let f = facts();
    let gate = Gate::new(&f);
    let (mut l, s, mut inbox) = (ledger(), scanner(), HeldInbox::default());
    let calls = Cell::new(0);
    let out = RetryFlow::new(&gate)
        .run(&mut l, &s, &mut inbox, &at(1), RUN, BAD_DISCOUNT, |_| {
            calls.set(calls.get() + 1);
            STILL_BAD.to_string()
        })
        .expect("flow runs");
    // Exactly one retry, then the inbox.
    assert_eq!(calls.get(), 1);
    let FlowOutcome::Held(held) = out else {
        panic!("expected a hold");
    };
    assert_eq!(held.run_id, RUN);
    assert_eq!(held.text, STILL_BAD);
    assert_eq!(held.hash, draft_hash(STILL_BAD));
    assert!(held.reasons.iter().any(|r| r.code == "R09"));
    assert_eq!(inbox.held(), std::slice::from_ref(&held));
    // The receipt trail: first failure, second failure, then the held receipt.
    assert_eq!(
        trail(&l),
        [
            "lifecycle:validator_failed:R09",
            "lifecycle:validator_failed:R09",
            &format!("lifecycle:validator_failed:{HELD_REASON}"),
        ]
    );
    verify(&l.store().stored).expect("chain verifies");
    // Neither draft can reach the outbox or the chat, whatever the caller does.
    let (mut outbox, mut chat) = (Outbox::default(), MockChat::default());
    for text in [BAD_DISCOUNT, STILL_BAD] {
        assert!(matches!(
            outbox.stage(&mut l, &s, &at(5), RUN, text),
            Err(GateError::HeldForOwner)
        ));
        assert!(matches!(
            chat.deliver(&l, RUN, text),
            Err(GateError::HeldForOwner)
        ));
    }
    assert!(outbox.staged().is_empty());
    assert!(chat.delivered().is_empty());
}

#[test]
fn a_held_run_cannot_be_tried_again() {
    let f = facts();
    let gate = Gate::new(&f);
    let (mut l, s, mut inbox) = (ledger(), scanner(), HeldInbox::default());
    let flow = RetryFlow::new(&gate);
    flow.run(&mut l, &s, &mut inbox, &at(1), RUN, BAD_DISCOUNT, |_| {
        STILL_BAD.to_string()
    })
    .expect("flow runs");
    let before = trail(&l).len();
    let calls = Cell::new(0);
    // Even a clean draft cannot jump the hold: the owner decides, not an agent.
    let err = flow
        .run(&mut l, &s, &mut inbox, &at(9), RUN, GOOD, |_| {
            calls.set(calls.get() + 1);
            GOOD.to_string()
        })
        .unwrap_err();
    assert!(matches!(err, RetryError::AlreadyHeld));
    assert_eq!(err.owner_message(), "This message needs your look.");
    assert_eq!(calls.get(), 0);
    assert_eq!(trail(&l).len(), before);
    assert_eq!(inbox.held().len(), 1);
    // A different message is not affected.
    let out = flow
        .run(&mut l, &s, &mut inbox, &at(10), "run-8", GOOD, |_| {
            String::new()
        })
        .expect("other run is fine");
    assert!(matches!(out, FlowOutcome::Passed { attempts: 1, .. }));
}

#[test]
fn a_correction_that_changes_nothing_is_still_the_one_retry() {
    let f = facts();
    let gate = Gate::new(&f);
    let (mut l, s, mut inbox) = (ledger(), scanner(), HeldInbox::default());
    let out = RetryFlow::new(&gate)
        .run(&mut l, &s, &mut inbox, &at(1), RUN, BAD_DISCOUNT, |_| {
            BAD_DISCOUNT.to_string()
        })
        .expect("flow runs");
    assert!(matches!(out, FlowOutcome::Held(_)));
}

#[test]
fn a_pack_check_can_fail_the_draft_too() {
    let f = facts();
    let mut gate = Gate::new(&f);
    let wrong_room = |t: &str| -> Vec<String> {
        if t.contains("K09") {
            vec!["room".to_string()]
        } else {
            Vec::new()
        }
    };
    gate.extra.push(&wrong_room);
    let (mut l, s, mut inbox) = (ledger(), scanner(), HeldInbox::default());
    let bad = GOOD.replace("K01", "K09");
    let seen = Cell::new(false);
    let out = RetryFlow::new(&gate)
        .run(&mut l, &s, &mut inbox, &at(1), RUN, &bad, |reasons| {
            seen.set(reasons.iter().any(|r| r.code == "room"));
            GOOD.to_string()
        })
        .expect("flow runs");
    assert!(seen.get());
    assert!(matches!(out, FlowOutcome::Passed { attempts: 2, .. }));
}
