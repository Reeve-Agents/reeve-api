//! T-DP-948 after a restart: what the owner was asked, said no to, was sent and opted out of is
//! read back from the receipts (found by a run of SeniorWorker-Opus-Super: after a restart the owner
//! was asked again about a follow-up they had declined). A restart is a new book with the same
//! quotes and the same ledger. All values are invented.

use reeve_control::outbox::Outbox;
use reeve_control::quote_followup::{
    FollowUpExclusion, QuoteError, QuoteFollowUpBook, QuoteState, DEFAULT_NUDGE_AFTER_SECS,
};
use reeve_control::role::Role;
use reeve_receipts::{verify, Entry, Ledger, MemoryStore, PiiScanner, Store, StoreError};
use reeve_verify::validator::Facts;
use reeve_verify::Gate;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const NOW: u64 = 1_800_000_000;
const OWNER: &str = "owner-bakery-synth";
const VERSION: &str = "9f2c0a41d1e5b7c3a8f60d2e4b9a7c15e3d8f0a62b4c9e1d7a5f3b8c0e2d4a61";
const WAIT: u64 = DEFAULT_NUDGE_AFTER_SECS;

fn scanner() -> PiiScanner {
    PiiScanner::new(["Sari Contoh"])
}

/// The caller rebuilds its quotes after a restart: the same facts, nothing else.
fn book() -> QuoteFollowUpBook {
    let mut b = QuoteFollowUpBook::new(OWNER).unwrap();
    b.add_sent_quote(
        OWNER,
        "Q-1",
        "K01",
        100_000,
        NOW - WAIT - 60,
        NOW + 30 * 86_400,
    )
    .unwrap();
    b
}

fn facts() -> Facts {
    Facts {
        max_length: 300,
        ..Facts::default()
    }
}

macro_rules! plan {
    ($b:expr, $l:expr, $t:expr) => {
        $b.plan_follow_ups(OWNER, Some($t), &mut $l, &scanner())
    };
}

macro_rules! approve {
    ($b:expr, $l:expr, $o:expr, $batch:expr, $t:expr, $slot:expr) => {{
        let f = facts();
        let gate = Gate::new(&f);
        $b.approve_and_stage(
            OWNER,
            Role::Owner,
            $batch,
            "wf-quote-followup",
            VERSION,
            $slot,
            Some($t),
            &gate,
            &mut $o,
            &mut $l,
            &scanner(),
        )
    }};
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).unwrap()
}

fn excluded(plan: &reeve_control::quote_followup::FollowUpPlan) -> Vec<FollowUpExclusion> {
    plan.skipped.iter().map(|(_, e)| *e).collect()
}

#[test]
fn a_declined_follow_up_stays_declined_after_a_restart_until_its_wait_is_over() {
    let mut l = ledger();
    let mut b = book();
    let p = plan!(b, l, NOW).unwrap().prompt.unwrap();
    b.decline_batch(
        OWNER,
        Role::Owner,
        &p.batch_id,
        Some(NOW + 1),
        &mut l,
        &scanner(),
    )
    .unwrap();

    let mut restarted = book();
    let soon = plan!(restarted, l, NOW + 60).unwrap();
    assert!(soon.prompt.is_none(), "the owner said no a minute ago");
    assert_eq!(excluded(&soon), [FollowUpExclusion::TooNew]);

    // After the same wait that holds without a restart, it is asked again.
    let later = plan!(restarted, l, NOW + 1 + WAIT + 86_400).unwrap();
    assert!(later.prompt.is_some());
    verify(&l.store().entries().unwrap()).unwrap();
}

#[test]
fn an_unanswered_question_is_asked_again_after_a_restart_and_nothing_goes_out_alone() {
    let mut l = ledger();
    let mut o = Outbox::new();
    let mut b = book();
    let first = plan!(b, l, NOW).unwrap().prompt.unwrap();

    let mut restarted = book();
    // The old question is gone with the restart: approving it stages nothing.
    let old = approve!(restarted, l, o, &first.batch_id, NOW + 5, "2027-01-01");
    assert!(matches!(old, Err(QuoteError::NotFound(_))), "{old:?}");
    assert!(o.items().is_empty());
    assert_eq!(restarted.get(OWNER, "Q-1").unwrap().nudges_sent, 0);

    // It is asked again as a new question, and only that answer can stage it.
    let again = plan!(restarted, l, NOW + 10).unwrap().prompt.unwrap();
    assert_eq!(again.quote_ids, ["Q-1"]);
    assert!(o.items().is_empty());
    let staged = approve!(restarted, l, o, &again.batch_id, NOW + 20, "2027-01-01").unwrap();
    assert_eq!(staged, ["Q-1"]);
}

#[test]
fn a_nudge_that_was_sent_counts_after_a_restart() {
    let mut l = ledger();
    let mut o = Outbox::new();
    let mut b = book();
    let p1 = plan!(b, l, NOW).unwrap().prompt.unwrap();
    approve!(b, l, o, &p1.batch_id, NOW + 1, "2027-01-01").unwrap();

    // Restart right after: the wait holds, and the count is read back.
    let mut r1 = book();
    let none = plan!(r1, l, NOW + 120).unwrap();
    assert!(none.prompt.is_none());
    assert_eq!(excluded(&none), [FollowUpExclusion::TooNew]);
    assert_eq!(r1.get(OWNER, "Q-1").unwrap().nudges_sent, 1);

    // A second nudge after the wait; then the limit of 2 holds across another restart.
    let t2 = NOW + 1 + WAIT + 86_400;
    let p2 = plan!(r1, l, t2).unwrap().prompt.unwrap();
    approve!(r1, l, o, &p2.batch_id, t2 + 1, "2027-01-04").unwrap();
    let mut r2 = book();
    let t3 = t2 + 1 + WAIT + 86_400;
    let stop = plan!(r2, l, t3).unwrap();
    assert!(stop.prompt.is_none());
    assert_eq!(excluded(&stop), [FollowUpExclusion::MaxNudgesReached]);
}

#[test]
fn a_customer_who_opted_out_is_not_nudged_after_a_restart() {
    let mut l = ledger();
    let mut b = book();
    b.set_opted_out(
        OWNER,
        "Q-1",
        Some(NOW),
        &mut Outbox::new(),
        &mut l,
        &scanner(),
    )
    .unwrap();

    let mut restarted = book();
    let plan = plan!(restarted, l, NOW + 5).unwrap();
    assert!(plan.prompt.is_none());
    assert_eq!(excluded(&plan), [FollowUpExclusion::OptedOut]);
    assert!(restarted.get(OWNER, "Q-1").unwrap().opted_out);
}

#[test]
fn an_opt_out_after_the_question_was_asked_stops_the_nudge_at_staging() {
    let mut l = ledger();
    let mut o = Outbox::new();
    let mut b = book();
    let p = plan!(b, l, NOW).unwrap().prompt.unwrap();
    // The customer opts out through another path (a second book on the same ledger).
    let mut other = book();
    other
        .set_opted_out(
            OWNER,
            "Q-1",
            Some(NOW + 2),
            &mut Outbox::new(),
            &mut l,
            &scanner(),
        )
        .unwrap();
    let staged = approve!(b, l, o, &p.batch_id, NOW + 3, "2027-01-01").unwrap();
    assert!(staged.is_empty());
    assert!(o.items().is_empty());
}

#[test]
fn a_quote_that_was_won_or_lost_stays_closed_after_a_restart() {
    for won in [true, false] {
        let mut l = ledger();
        let mut b = book();
        b.mark_outcome(
            OWNER,
            Role::Owner,
            "Q-1",
            won,
            "plain reason",
            Some(NOW - 5),
            &mut Outbox::new(),
            &mut l,
            &scanner(),
        )
        .unwrap();
        let mut restarted = book();
        let plan = plan!(restarted, l, NOW).unwrap();
        assert!(plan.prompt.is_none());
        let expect = if won {
            FollowUpExclusion::AlreadyWon
        } else {
            FollowUpExclusion::AlreadyLost
        };
        assert_eq!(excluded(&plan), [expect]);
        assert!(!matches!(
            restarted.get(OWNER, "Q-1").unwrap().state,
            QuoteState::Waiting
        ));
    }
}

/// A store that can refuse chosen writes or reads from outside, in the middle of a call.
#[derive(Default)]
struct SwitchStore {
    stored: Vec<Entry>,
    refuse_actions: Rc<RefCell<Vec<String>>>,
    unreadable: Rc<Cell<bool>>,
}

impl Store for SwitchStore {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        if self.unreadable.get() {
            return Err(StoreError::Io("read refused (test)".into()));
        }
        Ok(self.stored.clone())
    }
    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        let action = entry
            .fields()
            .get("action")
            .and_then(|v| v.as_str())
            .map(String::from);
        if let Some(a) = action {
            if self.refuse_actions.borrow().contains(&a) {
                return Err(StoreError::Io("write refused (test)".into()));
            }
        }
        self.stored.push(entry.clone());
        Ok(())
    }
}

type Switch = (
    Ledger<SwitchStore>,
    Rc<RefCell<Vec<String>>>,
    Rc<Cell<bool>>,
);

fn switch_ledger() -> Switch {
    let store = SwitchStore::default();
    let refuse = store.refuse_actions.clone();
    let unreadable = store.unreadable.clone();
    (Ledger::open(store).unwrap(), refuse, unreadable)
}

#[test]
fn when_the_record_cannot_be_read_nothing_is_planned_and_nothing_is_staged() {
    let (mut l, _, unreadable) = switch_ledger();
    let mut o = Outbox::new();
    let mut b = book();
    let p = plan!(b, l, NOW).unwrap().prompt.unwrap();

    unreadable.set(true);
    let staged = approve!(b, l, o, &p.batch_id, NOW + 1, "2027-01-01");
    assert!(matches!(staged, Err(QuoteError::Unreadable)), "{staged:?}");
    assert!(o.items().is_empty());
    assert_eq!(b.get(OWNER, "Q-1").unwrap().nudges_sent, 0);
    let mut fresh = book();
    let planned = plan!(fresh, l, NOW + 2);
    assert!(
        matches!(planned, Err(QuoteError::Unreadable)),
        "{planned:?}"
    );

    // Readable again: the same question can still be answered.
    unreadable.set(false);
    let staged = approve!(b, l, o, &p.batch_id, NOW + 3, "2027-01-01").unwrap();
    assert_eq!(staged, ["Q-1"]);
}

#[test]
fn a_mark_that_cannot_be_written_is_not_pretended() {
    // The opt-out is not applied when it cannot be written down.
    let (mut l, refuse, _) = switch_ledger();
    refuse.borrow_mut().push("quote_opted_out".into());
    let mut b = book();
    assert!(b
        .set_opted_out(
            OWNER,
            "Q-1",
            Some(NOW),
            &mut Outbox::new(),
            &mut l,
            &scanner()
        )
        .is_err());
    assert!(!b.get(OWNER, "Q-1").unwrap().opted_out);
    refuse.borrow_mut().clear();
    l.resume().unwrap();

    // The question is not asked when the mark that it was asked cannot be written.
    refuse.borrow_mut().push("message_asked".into());
    assert!(plan!(b, l, NOW + 1).is_err());
    refuse.borrow_mut().clear();
    l.resume().unwrap();
    let p = plan!(b, l, NOW + 2).unwrap().prompt.unwrap();

    // A nudge whose "sent" mark cannot be written is not counted; the retry stages it once.
    let mut o = Outbox::new();
    refuse.borrow_mut().push("followup_sent".into());
    assert!(approve!(b, l, o, &p.batch_id, NOW + 3, "2027-01-01").is_err());
    assert_eq!(b.get(OWNER, "Q-1").unwrap().nudges_sent, 0);
    refuse.borrow_mut().clear();
    l.resume().unwrap();
    let staged = approve!(b, l, o, &p.batch_id, NOW + 4, "2027-01-01").unwrap();
    assert_eq!(staged, ["Q-1"]);
    assert_eq!(o.items().len(), 1, "the message is staged once, not twice");
    assert_eq!(b.get(OWNER, "Q-1").unwrap().nudges_sent, 1);
}
