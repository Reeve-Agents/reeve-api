//! T-CT-901: the price check and the owner's spend limit work together before a paid call.
//! The paid call is a counter. 0 model calls, 0 network, fixed fake clock.

use reeve_builder::cost_router::Route;
use reeve_builder::spend_gate::route_and_reserve;
use reeve_control::global_pause::pause;
use reeve_control::role::Role;
use reeve_control::spend_limit::{budget, release, set_cap, settle, HoldReason};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use std::sync::{Arc, Mutex};

const NOW: Option<u64> = Some(1_797_814_800);

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}
fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).unwrap()
}
fn route<'a>(name: &'a str, rate: Option<u64>) -> Route<'a> {
    Route {
        name,
        class: "draft",
        rate,
    }
}

#[test]
fn cheapest_route_is_reserved_before_the_call() {
    let mut l = ledger();
    let routes = [route("big", Some(50)), route("small", Some(10))];
    let c = route_and_reserve(&mut l, &scanner(), NOW, "c1", "draft", 100, &routes).unwrap();
    assert_eq!(c.route, "small");
    assert_eq!(c.reservation.amount, 1_000);
    assert_eq!(budget(&l, NOW).unwrap().reserved, 1_000);
}

#[test]
fn exact_fit_runs_and_one_unit_more_is_held_with_zero_calls() {
    let mut l = ledger();
    let routes = [route("small", Some(10))];
    let mut calls = 0;
    for (id, units) in [("c1", 9_999), ("c2", 1), ("c3", 1)] {
        if route_and_reserve(&mut l, &scanner(), NOW, id, "draft", units, &routes).is_ok() {
            calls += 1;
        }
    }
    assert_eq!(calls, 2, "the third call is held");
    assert_eq!(budget(&l, NOW).unwrap().used(), 100_000);
}

#[test]
fn unknown_price_missing_route_and_over_cap_make_no_call() {
    let mut l = ledger();
    let mut calls = 0;
    let cases: [(&str, Vec<Route>, u64, HoldReason); 3] = [
        ("c1", vec![route("a", None)], 1, HoldReason::UnknownPrice),
        ("c2", vec![], 1, HoldReason::UnknownPrice),
        (
            "c3",
            vec![route("a", Some(1))],
            100_001,
            HoldReason::CapReached,
        ),
    ];
    for (id, routes, units, want) in cases {
        match route_and_reserve(&mut l, &scanner(), NOW, id, "draft", units, &routes) {
            Ok(_) => calls += 1,
            Err(h) => assert_eq!(h.reason, want),
        }
    }
    assert_eq!(calls, 0);
    assert_eq!(budget(&l, NOW).unwrap().used(), 0);
}

#[test]
fn pause_and_zero_cap_hold_every_call() {
    let routes = [route("a", Some(1))];
    let mut l = ledger();
    set_cap(&mut l, &scanner(), NOW, Role::Owner, 0, Some("cred-fake-1")).unwrap();
    let h = route_and_reserve(&mut l, &scanner(), NOW, "c1", "draft", 1, &routes).unwrap_err();
    assert_eq!(h.reason, HoldReason::CapReached);

    let mut p = ledger();
    pause(&mut p, &scanner(), NOW, Role::Owner).unwrap();
    let h = route_and_reserve(&mut p, &scanner(), NOW, "c1", "draft", 1, &routes).unwrap_err();
    assert_ne!(h.reason, HoldReason::CapReached);
}

#[test]
fn settling_and_releasing_free_room_for_the_next_call() {
    let mut l = ledger();
    let routes = [route("a", Some(1))];
    route_and_reserve(&mut l, &scanner(), NOW, "c1", "draft", 100_000, &routes).unwrap();
    assert!(route_and_reserve(&mut l, &scanner(), NOW, "c2", "draft", 1, &routes).is_err());
    settle(&mut l, &scanner(), NOW, "c1", Some(40_000)).unwrap();
    route_and_reserve(&mut l, &scanner(), NOW, "c3", "draft", 60_000, &routes).unwrap();
    release(&mut l, &scanner(), NOW, "c3").unwrap();
    assert_eq!(budget(&l, NOW).unwrap().used(), 40_000);
}

#[test]
fn concurrent_callers_cannot_overshoot_the_cap() {
    let shared = Arc::new(Mutex::new(ledger()));
    let calls = Arc::new(Mutex::new(0u32));
    let handles: Vec<_> = (0..30)
        .map(|i| {
            let (shared, calls) = (shared.clone(), calls.clone());
            std::thread::spawn(move || {
                let routes = [route("a", Some(10))];
                let r = {
                    let mut l = shared.lock().unwrap();
                    route_and_reserve(
                        &mut l,
                        &scanner(),
                        NOW,
                        &format!("t{i}"),
                        "draft",
                        1_000,
                        &routes,
                    )
                };
                if r.is_ok() {
                    *calls.lock().unwrap() += 1;
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(
        *calls.lock().unwrap(),
        10,
        "30 x Rp10,000 against Rp100,000"
    );
    assert_eq!(
        budget(&shared.lock().unwrap(), NOW).unwrap().used(),
        100_000
    );
}
