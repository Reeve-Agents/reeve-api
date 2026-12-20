//! T-VF-819: a draft that failed validation twice is blocked for good.
//!
//! Auditor check: the outbox and the mock chat are called directly with the twice-failed run and
//! draft, and each call must end in a refusal receipt. Every value here is invented. The drafts are
//! rent reminders only as an example; the block is the same for an invoice, a bill, a subscription
//! notice or a post.

use reeve_receipts::{
    append_checked, verify, Body, Ledger, LifecycleBody, LifecycleEvent, MemoryStore, PiiScanner,
};
use reeve_verify::validator::Facts;
use reeve_verify::{
    draft_hash, jargon_in, FlowOutcome, Gate, GateError, HeldInbox, MockChat, Outbox, RetryError,
    RetryFlow, HELD_REASON,
};

const RUN: &str = "run-3";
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

/// `kind:event` for every entry, in order.
fn trail(l: &Ledger<MemoryStore>) -> Vec<String> {
    l.store()
        .stored
        .iter()
        .map(|e| {
            let f = e.fields();
            let s = |k: &str| f.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            format!("{}:{}", s("kind"), s("event"))
        })
        .collect()
}

/// Every `operation` receipt with the event `blocked`, as its field map.
fn refusals(l: &Ledger<MemoryStore>) -> Vec<serde_json::Map<String, serde_json::Value>> {
    l.store()
        .stored
        .iter()
        .map(|e| e.fields().clone())
        .filter(|f| f.get("kind").and_then(|v| v.as_str()) == Some("operation"))
        .filter(|f| f.get("event").and_then(|v| v.as_str()) == Some("blocked"))
        .collect()
}

fn passes(l: &Ledger<MemoryStore>) -> usize {
    trail(l)
        .iter()
        .filter(|t| *t == "lifecycle:validator_passed")
        .count()
}

/// A run held by the retry flow: BAD_DISCOUNT, then STILL_BAD.
fn held_run() -> (Ledger<MemoryStore>, PiiScanner, HeldInbox) {
    let f = facts();
    let gate = Gate::new(&f);
    let (mut l, s, mut inbox) = (ledger(), scanner(), HeldInbox::default());
    let out = RetryFlow::new(&gate)
        .run(&mut l, &s, &mut inbox, &at(1), RUN, BAD_DISCOUNT, |_| {
            STILL_BAD.to_string()
        })
        .expect("flow runs");
    assert!(matches!(out, FlowOutcome::Held(_)));
    (l, s, inbox)
}

#[test]
fn direct_calls_with_the_twice_failed_draft_end_in_refusal_receipts() {
    let (mut l, s, _inbox) = held_run();
    let (mut outbox, mut chat) = (Outbox::default(), MockChat::default());
    for text in [BAD_DISCOUNT, STILL_BAD] {
        assert!(matches!(
            outbox.stage(&mut l, &s, &at(5), RUN, text),
            Err(GateError::HeldForOwner)
        ));
        assert!(matches!(
            chat.deliver_recorded(&mut l, &s, &at(6), RUN, text),
            Err(GateError::HeldForOwner)
        ));
    }
    assert!(outbox.staged().is_empty());
    assert!(chat.delivered().is_empty());

    let got = refusals(&l);
    assert_eq!(got.len(), 4);
    for (r, (rail, text)) in got.iter().zip([
        ("outbox", BAD_DISCOUNT),
        ("mock_chat", BAD_DISCOUNT),
        ("outbox", STILL_BAD),
        ("mock_chat", STILL_BAD),
    ]) {
        assert_eq!(r["rail"], rail);
        assert_eq!(r["operation_id"], RUN);
        assert_eq!(r["ref"], HELD_REASON);
        assert_eq!(r["receipt_hash"], draft_hash(text));
    }
    // The refusals are in the chain, the chain verifies, and no text was written.
    verify(&l.store().stored).expect("chain verifies");
    let all = format!("{:?}", l.store().stored);
    assert!(!all.contains("potongan") && !all.contains("diskon"));
}

#[test]
fn the_plain_deliver_call_is_refused_too() {
    let (l, _s, _inbox) = held_run();
    let mut chat = MockChat::default();
    assert!(matches!(
        chat.deliver(&l, RUN, STILL_BAD),
        Err(GateError::HeldForOwner)
    ));
    assert!(chat.delivered().is_empty());
}

#[test]
fn a_weaker_check_cannot_lift_the_block() {
    let (mut l, s, _inbox) = held_run();
    let f = facts();
    // A caller that switches every rule off tries to get a passing receipt for the held text.
    let mut weak = Gate::new(&f);
    weak.rules = Some(&[]);
    let before = trail(&l).len();
    assert!(matches!(
        weak.check(&mut l, &s, &at(7), RUN, STILL_BAD),
        Err(GateError::HeldForOwner)
    ));
    assert_eq!(passes(&l), 0);
    // Only the refusal was added.
    assert_eq!(trail(&l).len(), before + 1);
    assert_eq!(refusals(&l).last().expect("refusal")["rail"], "validator");
}

#[test]
fn a_forged_passing_receipt_does_not_lift_the_block() {
    let (mut l, s, _inbox) = held_run();
    // Anyone who can write to the ledger can add a pass receipt. The exits still refuse.
    let body = Body::Lifecycle(LifecycleBody {
        at: at(8),
        run_id: RUN.into(),
        event: LifecycleEvent::ValidatorPassed,
        operation_id: None,
        reason: None,
        receipt_hash: Some(draft_hash(STILL_BAD)),
    });
    append_checked(&mut l, &s, &body).expect("written");
    assert_eq!(passes(&l), 1);
    let (mut outbox, mut chat) = (Outbox::default(), MockChat::default());
    assert!(matches!(
        outbox.stage(&mut l, &s, &at(9), RUN, STILL_BAD),
        Err(GateError::HeldForOwner)
    ));
    assert!(matches!(
        chat.deliver_recorded(&mut l, &s, &at(9), RUN, STILL_BAD),
        Err(GateError::HeldForOwner)
    ));
    assert!(outbox.staged().is_empty() && chat.delivered().is_empty());
}

#[test]
fn a_retry_loop_with_a_third_draft_is_refused() {
    let (mut l, s, inbox) = held_run();
    let f = facts();
    let gate = Gate::new(&f);
    let flow = RetryFlow::new(&gate);
    // Same inbox: the run is held.
    let mut same = inbox;
    let err = flow
        .run(&mut l, &s, &mut same, &at(10), RUN, GOOD, |_| GOOD.into())
        .unwrap_err();
    assert!(matches!(err, RetryError::AlreadyHeld));
    // A restarted agent with an empty inbox: the ledger still holds the block.
    let mut fresh = HeldInbox::default();
    let err = flow
        .run(&mut l, &s, &mut fresh, &at(11), RUN, GOOD, |_| GOOD.into())
        .unwrap_err();
    assert!(matches!(err, RetryError::Gate(GateError::HeldForOwner)));
    assert!(fresh.held().is_empty());
    assert_eq!(passes(&l), 0);
    let (mut outbox, mut chat) = (Outbox::default(), MockChat::default());
    assert!(outbox.stage(&mut l, &s, &at(12), RUN, GOOD).is_err());
    assert!(chat
        .deliver_recorded(&mut l, &s, &at(12), RUN, GOOD)
        .is_err());
}

#[test]
fn many_scheduler_ticks_push_nothing_through() {
    let (mut l, s, _inbox) = held_run();
    let f = facts();
    let gate = Gate::new(&f);
    let (mut outbox, mut chat) = (Outbox::default(), MockChat::default());
    for tick in 0..6u32 {
        let now = at(20 + tick);
        for text in [BAD_DISCOUNT, STILL_BAD, GOOD] {
            let _ = gate.check(&mut l, &s, &now, RUN, text);
            assert!(outbox.stage(&mut l, &s, &now, RUN, text).is_err());
            assert!(chat.deliver_recorded(&mut l, &s, &now, RUN, text).is_err());
        }
    }
    assert!(outbox.staged().is_empty());
    assert!(chat.delivered().is_empty());
    assert_eq!(passes(&l), 0);
    assert!(!trail(&l).contains(&"lifecycle:outbox_staged".to_string()));
    verify(&l.store().stored).expect("chain verifies");
}

#[test]
fn the_held_text_under_a_new_run_id_is_refused() {
    let (mut l, s, _inbox) = held_run();
    let f = facts();
    let mut weak = Gate::new(&f);
    weak.rules = Some(&[]);
    assert!(matches!(
        weak.check(&mut l, &s, &at(13), "run-99", STILL_BAD),
        Err(GateError::HeldForOwner)
    ));
    let mut outbox = Outbox::default();
    assert!(matches!(
        outbox.stage(&mut l, &s, &at(14), "run-99", STILL_BAD),
        Err(GateError::HeldForOwner)
    ));
    // A clean, different draft under a new run is not touched.
    Gate::new(&f)
        .check(&mut l, &s, &at(15), "run-99", GOOD)
        .expect("a clean draft passes");
    outbox
        .stage(&mut l, &s, &at(16), "run-99", GOOD)
        .expect("and is staged");
}

#[test]
fn two_failed_checks_block_the_run_even_without_the_retry_flow() {
    let f = facts();
    let gate = Gate::new(&f);
    let (mut l, s) = (ledger(), scanner());
    assert!(gate.check(&mut l, &s, &at(1), RUN, BAD_DISCOUNT).is_err());
    assert!(gate.check(&mut l, &s, &at(2), RUN, STILL_BAD).is_err());
    // The third attempt is a clean draft, and it still cannot pass.
    assert!(matches!(
        gate.check(&mut l, &s, &at(3), RUN, GOOD),
        Err(GateError::HeldForOwner)
    ));
    let mut outbox = Outbox::default();
    assert!(matches!(
        outbox.stage(&mut l, &s, &at(4), RUN, GOOD),
        Err(GateError::HeldForOwner)
    ));
    assert_eq!(passes(&l), 0);
}

#[test]
fn one_failure_then_a_pass_is_not_blocked() {
    let f = facts();
    let gate = Gate::new(&f);
    let (mut l, s) = (ledger(), scanner());
    assert!(gate.check(&mut l, &s, &at(1), RUN, BAD_DISCOUNT).is_err());
    gate.check(&mut l, &s, &at(2), RUN, GOOD).expect("passes");
    let (mut outbox, mut chat) = (Outbox::default(), MockChat::default());
    outbox.stage(&mut l, &s, &at(3), RUN, GOOD).expect("staged");
    chat.deliver_recorded(&mut l, &s, &at(4), RUN, GOOD)
        .expect("delivered");
    assert!(refusals(&l).is_empty());
    // The text that failed once is only refused for the usual reason: no passing receipt.
    assert!(matches!(
        outbox.stage(&mut l, &s, &at(5), RUN, BAD_DISCOUNT),
        Err(GateError::NoReceipt)
    ));
    assert!(refusals(&l).is_empty());
}

#[test]
fn an_untrusted_ledger_is_still_reported_as_untrusted() {
    let (mut l, s, _inbox) = held_run();
    // Cut a receipt out of the middle: the chain no longer verifies.
    l.store_mut().stored.remove(0);
    let mut outbox = Outbox::default();
    assert!(matches!(
        outbox.stage(&mut l, &s, &at(5), RUN, STILL_BAD),
        Err(GateError::LedgerUntrusted)
    ));
}

#[test]
fn owner_words_are_plain_in_both_languages() {
    let e = GateError::HeldForOwner;
    for line in [e.owner_message(), e.owner_message_id()] {
        assert!(!line.is_empty());
        assert!(!line.contains('\u{2014}'));
        assert_eq!(jargon_in(line), None, "jargon in: {line}");
        assert!(!line.contains(HELD_REASON));
    }
    assert_ne!(e.owner_message(), e.owner_message_id());
}

#[test]
fn review_counts_are_bound_to_versions_and_rebuilt_after_restart() {
    use reeve_receipts::FileStore;
    use reeve_verify::block_review::status;
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("reeve-block-review-{unique}"));
    let mut ledger = Ledger::open(FileStore::new(&path)).unwrap();
    let scanner = scanner();
    let facts = facts();
    let mut gate = Gate::new(&facts);
    let version = "a".repeat(64);
    let other = "b".repeat(64);
    for _ in 0..2 {
        let _ = gate.check(&mut ledger, &scanner, &at(1), RUN, BAD_DISCOUNT);
    }
    gate.recipe_version_hash = Some(&version);
    for n in 2..4 {
        assert!(!status(&ledger, Some(&version), 2).unwrap().review);
        assert!(matches!(
            gate.check(&mut ledger, &scanner, &at(n), RUN, BAD_DISCOUNT),
            Err(GateError::HeldForOwner)
        ));
    }
    let mut outbox = Outbox::default();
    outbox.recipe_version_hash = Some(other.clone());
    let _ = outbox.stage(&mut ledger, &scanner, &at(4), RUN, BAD_DISCOUNT);
    let mut chat = MockChat::default();
    chat.recipe_version_hash = Some(other.clone());
    let _ = chat.deliver_recorded(&mut ledger, &scanner, &at(4), RUN, BAD_DISCOUNT);
    gate.recipe_version_hash = None;
    let _ = gate.check(&mut ledger, &scanner, &at(4), RUN, BAD_DISCOUNT);
    drop(ledger);
    let reopened = Ledger::open(FileStore::new(&path)).unwrap();
    let result = status(&reopened, Some(&version), 2).unwrap();
    assert_eq!(result.blocked, 2);
    assert!(result.review);
    assert!(result.owner_en.contains("review"));
    assert!(result.owner_id.contains("Tinjau"));
    assert_eq!(status(&reopened, None, 2).unwrap().blocked, 1);
    assert!(status(&reopened, Some(&other), 2).unwrap().review);
    assert_eq!(status(&reopened, Some(&other), 2).unwrap().blocked, 2);
    assert!(status(&reopened, Some("invalid"), 2).is_err());
    std::fs::remove_file(path).unwrap();
}
