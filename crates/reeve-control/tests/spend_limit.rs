//! T-CT-901: the owner's monthly spend limit holds work before a chargeable call.
//!
//! Every value is invented and every clock is a fixed fake. The paid call is a counter, never a
//! real model call: 0 sockets, 0 real spending. The examples are rent reminders and invoice
//! nudges; the same limit serves any provider.

use reeve_control::global_pause::{pause, PauseState};
use reeve_control::role::Role;
use reeve_control::spend_limit::{
    budget, hold_card, release, reserve, set_cap, settle, status_line, warning_line, Budget,
    CapError, FinishError, Hold, HoldReason, DEFAULT_MONTHLY_CAP,
};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::Lang;
use std::sync::{Arc, Mutex};

/// 2026-12-21 08:00 WIB.
const NOW: Option<u64> = Some(1_797_814_800);
/// 2027-01-02 08:00 WIB, the next month.
const NEXT_MONTH: Option<u64> = Some(1_798_851_600);
const PASSKEY: Option<&str> = Some("cred-fake-1");

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).expect("empty ledger opens")
}

fn reserved(l: &mut Ledger<MemoryStore>, id: &str, amount: u64) -> bool {
    reserve(l, &scanner(), NOW, id, Some(amount)).is_ok()
}

fn held_reason(l: &mut Ledger<MemoryStore>, id: &str, amount: Option<u64>) -> HoldReason {
    match reserve(l, &scanner(), NOW, id, amount) {
        Err(Hold { reason, .. }) => reason,
        Ok(_) => panic!("expected a hold"),
    }
}

fn now_budget(l: &Ledger<MemoryStore>) -> Budget {
    budget(l, NOW).expect("readable")
}

#[test]
fn default_cap_is_one_hundred_thousand_rupiah() {
    let l = ledger();
    assert_eq!(DEFAULT_MONTHLY_CAP, 100_000);
    let b = now_budget(&l);
    assert_eq!((b.cap, b.used(), b.remaining()), (100_000, 0, 100_000));
}

#[test]
fn boundary_exactly_at_the_cap_passes_and_one_more_rupiah_is_held() {
    let mut l = ledger();
    assert!(reserved(&mut l, "c1", 99_999));
    assert!(reserved(&mut l, "c2", 1));
    assert_eq!(now_budget(&l).remaining(), 0);
    assert_eq!(held_reason(&mut l, "c3", Some(1)), HoldReason::CapReached);
    assert_eq!(now_budget(&l).used(), 100_000);
}

#[test]
fn one_rupiah_over_is_held_in_one_step() {
    let mut l = ledger();
    assert_eq!(
        held_reason(&mut l, "c1", Some(100_001)),
        HoldReason::CapReached
    );
    assert_eq!(now_budget(&l).used(), 0);
}

#[test]
fn unknown_price_is_held_not_guessed() {
    let mut l = ledger();
    assert_eq!(held_reason(&mut l, "c1", None), HoldReason::UnknownPrice);
    assert_eq!(now_budget(&l).used(), 0);
}

#[test]
fn warning_comes_once_at_eighty_percent() {
    let mut l = ledger();
    let a = reserve(&mut l, &scanner(), NOW, "c1", Some(79_999)).unwrap();
    assert!(!a.crossed_warning);
    let b = reserve(&mut l, &scanner(), NOW, "c2", Some(1)).unwrap();
    assert!(b.crossed_warning, "80,000 of 100,000 is the 80% line");
    let c = reserve(&mut l, &scanner(), NOW, "c3", Some(5_000)).unwrap();
    assert!(!c.crossed_warning, "the owner is warned once");
    assert!(now_budget(&l).warning());
}

#[test]
fn global_pause_holds_before_the_budget_is_looked_at() {
    let mut l = ledger();
    pause(&mut l, &scanner(), NOW, Role::Owner).unwrap();
    assert_eq!(held_reason(&mut l, "c1", Some(10)), HoldReason::Paused);
    assert_ne!(
        reeve_control::global_pause::pause_state(&l),
        PauseState::Running
    );
    assert_eq!(now_budget(&l).used(), 0);
}

#[test]
fn settle_frees_unused_room_and_actual_cost_can_exceed_the_estimate() {
    let mut l = ledger();
    assert!(reserved(&mut l, "c1", 60_000));
    settle(&mut l, &scanner(), NOW, "c1", Some(10_000)).unwrap();
    let b = now_budget(&l);
    assert_eq!((b.settled, b.reserved, b.remaining()), (10_000, 0, 90_000));
    assert!(reserved(&mut l, "c2", 50_000));
    settle(&mut l, &scanner(), NOW, "c2", Some(95_000)).unwrap();
    assert_eq!(now_budget(&l).used(), 105_000, "real cost always counts");
    assert_eq!(now_budget(&l).remaining(), 0);
    assert_eq!(held_reason(&mut l, "c3", Some(1)), HoldReason::CapReached);
}

#[test]
fn unknown_actual_price_keeps_the_reserved_amount() {
    let mut l = ledger();
    assert!(reserved(&mut l, "c1", 30_000));
    settle(&mut l, &scanner(), NOW, "c1", None).unwrap();
    assert_eq!(now_budget(&l).used(), 30_000);
}

#[test]
fn release_gives_the_room_back_once() {
    let mut l = ledger();
    assert!(reserved(&mut l, "c1", 100_000));
    assert_eq!(held_reason(&mut l, "c2", Some(1)), HoldReason::CapReached);
    release(&mut l, &scanner(), NOW, "c1").unwrap();
    assert_eq!(now_budget(&l).used(), 0);
    assert_eq!(
        release(&mut l, &scanner(), NOW, "c1"),
        Err(FinishError::NotReserved)
    );
    assert_eq!(
        settle(&mut l, &scanner(), NOW, "c1", Some(5)),
        Err(FinishError::NotReserved)
    );
}

#[test]
fn settle_of_an_unknown_call_changes_nothing() {
    let mut l = ledger();
    assert_eq!(
        settle(&mut l, &scanner(), NOW, "ghost", Some(5)),
        Err(FinishError::NotReserved)
    );
    assert_eq!(now_budget(&l).used(), 0);
}

#[test]
fn the_same_call_id_cannot_reserve_twice() {
    let mut l = ledger();
    assert!(reserved(&mut l, "c1", 10));
    assert_eq!(
        held_reason(&mut l, "c1", Some(10)),
        HoldReason::DuplicateCall
    );
    assert_eq!(now_budget(&l).used(), 10);
}

#[test]
fn bad_call_id_or_missing_clock_is_held() {
    let mut l = ledger();
    assert_eq!(held_reason(&mut l, "", Some(1)), HoldReason::BadRequest);
    assert_eq!(held_reason(&mut l, "a b", Some(1)), HoldReason::BadRequest);
    let r = reserve(&mut l, &scanner(), None, "c1", Some(1));
    assert_eq!(r.unwrap_err().reason, HoldReason::BadRequest);
}

#[test]
fn a_new_month_starts_with_a_full_budget() {
    let mut l = ledger();
    assert!(reserved(&mut l, "c1", 100_000));
    assert_eq!(held_reason(&mut l, "c2", Some(1)), HoldReason::CapReached);
    assert!(reserve(&mut l, &scanner(), NEXT_MONTH, "c3", Some(100_000)).is_ok());
    assert_eq!(budget(&l, NEXT_MONTH).unwrap().used(), 100_000);
}

#[test]
fn damaged_or_unwritable_records_fail_closed() {
    let mut l = ledger();
    assert!(reserved(&mut l, "c1", 10));
    // A broken chain: change a stored amount.
    l.store_mut().stored[0]
        .fields_mut()
        .insert("amount".into(), 1.into());
    let r = reserve(&mut l, &scanner(), NOW, "c2", Some(1));
    assert_eq!(r.unwrap_err().reason, HoldReason::Unreadable);
    assert!(budget(&l, NOW).is_none());

    let mut w = ledger();
    w.store_mut().fail_writes = true;
    let r = reserve(&mut w, &scanner(), NOW, "c1", Some(1));
    assert_eq!(r.unwrap_err().reason, HoldReason::Unreadable);
}

#[test]
fn owner_sets_the_cap_with_a_passkey_and_it_takes_effect() {
    let mut l = ledger();
    set_cap(&mut l, &scanner(), NOW, Role::Owner, 250_000, PASSKEY).unwrap();
    assert_eq!(now_budget(&l).cap, 250_000);
    assert!(reserved(&mut l, "c1", 250_000));
    assert_eq!(held_reason(&mut l, "c2", Some(1)), HoldReason::CapReached);
}

#[test]
fn cap_of_zero_holds_every_paid_call() {
    let mut l = ledger();
    set_cap(&mut l, &scanner(), NOW, Role::Owner, 0, PASSKEY).unwrap();
    assert_eq!(held_reason(&mut l, "c1", Some(1)), HoldReason::CapReached);
    assert!(
        now_budget(&l).warning(),
        "a Rp0 budget is always at its limit"
    );
}

#[test]
fn only_the_owner_with_a_passkey_changes_the_cap() {
    let mut l = ledger();
    for role in [Role::Manager, Role::Staff] {
        assert_eq!(
            set_cap(&mut l, &scanner(), NOW, role, 5, PASSKEY),
            Err(CapError::WrongRole)
        );
    }
    assert_eq!(
        set_cap(&mut l, &scanner(), NOW, Role::Owner, 5, None),
        Err(CapError::NoPasskey)
    );
    assert_eq!(
        set_cap(&mut l, &scanner(), NOW, Role::Owner, 5, Some("bad id!")),
        Err(CapError::NoPasskey)
    );
    assert_eq!(
        set_cap(&mut l, &scanner(), None, Role::Owner, 5, PASSKEY),
        Err(CapError::ClockUnavailable)
    );
    assert_eq!(now_budget(&l).cap, DEFAULT_MONTHLY_CAP);
    assert!(l.store().stored.is_empty(), "nothing was written");
}

#[test]
fn a_cap_without_its_approval_does_nothing() {
    let mut l = ledger();
    // Stop the second write: let one write through, then fail.
    set_cap(&mut l, &scanner(), NOW, Role::Owner, 900_000, PASSKEY).unwrap();
    // Drop the approval entry again: the chain stays valid, the cap is pending only.
    l.store_mut().stored.pop();
    assert_eq!(l.store().stored.len(), 1);
    assert_eq!(now_budget(&l).cap, DEFAULT_MONTHLY_CAP);
}

#[test]
fn spend_receipts_hold_no_personal_data() {
    let mut l = ledger();
    assert!(reserved(&mut l, "c1", 10));
    let dump = format!("{:?}", l.store().stored);
    assert!(!dump.contains("Ani Contoh"));
    assert!(dump.contains("spend"));
}

/// 20 threads each ask for Rp10,000 against Rp100,000. Exactly 10 calls may run.
#[test]
fn concurrent_reservations_never_pass_the_cap() {
    let shared = Arc::new(Mutex::new(ledger()));
    let calls = Arc::new(Mutex::new(0u32));
    let mut handles = vec![];
    for i in 0..20 {
        let (shared, calls) = (shared.clone(), calls.clone());
        handles.push(std::thread::spawn(move || {
            let r = {
                let mut l = shared.lock().unwrap();
                reserve(&mut l, &scanner(), NOW, &format!("t{i}"), Some(10_000))
            };
            if r.is_ok() {
                *calls.lock().unwrap() += 1; // the fake paid call
            }
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(*calls.lock().unwrap(), 10);
    let l = shared.lock().unwrap();
    let b = budget(&l, NOW).unwrap();
    assert_eq!((b.used(), b.remaining()), (100_000, 0));
}

#[test]
fn owner_words_are_plain_in_both_languages() {
    let b = Budget {
        cap: 100_000,
        settled: 80_000,
        reserved: 0,
    };
    assert_eq!(
        status_line(&b, Lang::English),
        "Rp80,000 of Rp100,000 monthly budget used."
    );
    assert_eq!(
        status_line(&b, Lang::Indonesian),
        "Rp80.000 dari anggaran bulanan Rp100.000 terpakai."
    );
    let hold = Hold {
        reason: HoldReason::CapReached,
        remaining: Some(0),
    };
    for lang in [Lang::English, Lang::Indonesian] {
        let card = hold_card(&hold, Some(&b), lang).expect("a card");
        assert!((2..=4).contains(&card.options.len()));
        assert_eq!(card.options.iter().filter(|o| o.recommended).count(), 1);
        let explain = reeve_control::clarify::explain_label(lang);
        assert!(card.options.iter().any(|o| o.label == explain));
        let mut all = vec![
            card.question.clone(),
            card.detail.clone(),
            warning_line(&b, lang),
        ];
        all.extend(card.options.iter().map(|o| o.label.clone()));
        for t in all {
            assert_eq!(
                reeve_workflow::copy::contains_jargon(&t),
                None,
                "jargon in: {t}"
            );
        }
    }
    let dup = Hold {
        reason: HoldReason::DuplicateCall,
        remaining: None,
    };
    assert!(hold_card(&dup, None, Lang::English).is_none());
}
