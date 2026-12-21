//! T-AG-924: build work shares the owner's monthly model budget (BR-023).
//! The paid work is a counter. 0 model calls, 0 network, fixed fake clock.

use reeve_builder::build_budget::{card, run, start, status, BuildWork, Done, Step, Stop};
use reeve_builder::cost_router::Route;
use reeve_control::role::Role;
use reeve_control::spend_limit::{budget, set_cap, HoldReason};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::Lang;
use std::sync::{Arc, Mutex};

const NOW: Option<u64> = Some(1_797_814_800);
const NEXT_MONTH: Option<u64> = Some(1_797_814_800 + 40 * 86_400);

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}
fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).unwrap()
}
fn routes(rate: Option<u64>) -> Vec<Route<'static>> {
    vec![
        Route {
            name: "big",
            class: "build_draft",
            rate: Some(90),
        },
        Route {
            name: "small",
            class: "build_draft",
            rate,
        },
        Route {
            name: "fix",
            class: "build_repair",
            rate: Some(5),
        },
    ]
}
fn ok(units: u64) -> impl FnOnce(&str) -> Result<Done<()>, ()> {
    move |_| {
        let _ = units;
        Ok(Done {
            value: (),
            actual: None,
        })
    }
}

#[test]
fn the_cheapest_route_for_the_work_is_reserved_and_the_real_cost_settles() {
    let mut l = ledger();
    let r = routes(Some(10));
    let step = Step {
        call_id: "b1",
        work: BuildWork::Draft,
        units: 100,
        routes: &r,
    };
    let ran = run(&mut l, &scanner(), NOW, &step, |route| {
        assert_eq!(route, "small");
        Ok::<_, ()>(Done {
            value: 7,
            actual: Some(400),
        })
    })
    .unwrap();
    assert_eq!(ran.value, 7);
    assert_eq!(ran.started.cleared.reservation.amount, 1_000);
    let b = budget(&l, NOW).unwrap();
    assert_eq!((b.settled, b.reserved), (400, 0));
}

#[test]
fn a_route_only_serves_the_work_it_was_approved_for() {
    let mut l = ledger();
    let r = routes(Some(10));
    let step = Step {
        call_id: "b1",
        work: BuildWork::Repair,
        units: 10,
        routes: &r,
    };
    let s = start(&mut l, &scanner(), NOW, &step).unwrap();
    assert_eq!(s.cleared.route, "fix");
    let step = Step {
        call_id: "b2",
        work: BuildWork::Tests,
        units: 1,
        routes: &r,
    };
    let h = start(&mut l, &scanner(), NOW, &step).unwrap_err();
    assert_eq!(h.reason, HoldReason::UnknownPrice);
}

#[test]
fn warns_once_at_exactly_80_percent_and_work_still_runs() {
    let mut l = ledger();
    let r = routes(Some(1));
    let mut warnings = vec![];
    for (id, units) in [("b1", 79_999), ("b2", 1), ("b3", 1)] {
        let step = Step {
            call_id: id,
            work: BuildWork::Draft,
            units,
            routes: &r,
        };
        let s = start(&mut l, &scanner(), NOW, &step).unwrap();
        warnings.push(s.warning(Lang::English));
    }
    assert_eq!(warnings[0], None, "Rp79,999 is below 80%");
    let line = warnings[1].as_deref().expect("Rp80,000 is exactly 80%");
    assert!(line.contains("Rp80,000 of Rp100,000"), "{line}");
    assert_eq!(warnings[2], None, "reported once");
    assert!(budget(&l, NOW).unwrap().warning());
}

#[test]
fn stops_at_exactly_100_percent_even_for_free_work() {
    let mut l = ledger();
    let r = routes(Some(1));
    let full = Step {
        call_id: "b1",
        work: BuildWork::Draft,
        units: 100_000,
        routes: &r,
    };
    start(&mut l, &scanner(), NOW, &full).unwrap();
    assert_eq!(budget(&l, NOW).unwrap().remaining(), 0);
    let free = routes(Some(0));
    for (id, units, rs) in [("b2", 1, &r), ("b3", 0, &r), ("b4", 5, &free)] {
        let step = Step {
            call_id: id,
            work: BuildWork::Draft,
            units,
            routes: rs,
        };
        let h = start(&mut l, &scanner(), NOW, &step).unwrap_err();
        assert_eq!(h.reason, HoldReason::CapReached, "{id}");
    }
    assert_eq!(budget(&l, NOW).unwrap().used(), 100_000);
    // A new month starts fresh.
    let step = Step {
        call_id: "b5",
        work: BuildWork::Draft,
        units: 1,
        routes: &r,
    };
    assert!(start(&mut l, &scanner(), NEXT_MONTH, &step).is_ok());
}

#[test]
fn one_rupiah_over_the_last_room_is_held_and_the_work_never_runs() {
    let mut l = ledger();
    let r = routes(Some(1));
    let first = Step {
        call_id: "b1",
        work: BuildWork::Draft,
        units: 99_999,
        routes: &r,
    };
    start(&mut l, &scanner(), NOW, &first).unwrap();
    let mut ran = 0;
    let over = Step {
        call_id: "b2",
        work: BuildWork::Draft,
        units: 2,
        routes: &r,
    };
    let out = run(&mut l, &scanner(), NOW, &over, |_| {
        ran += 1;
        Ok::<_, ()>(Done {
            value: (),
            actual: None,
        })
    });
    assert_eq!(ran, 0);
    match out {
        Err(Stop::Held(h)) => {
            assert_eq!(h.reason, HoldReason::CapReached);
            assert_eq!(h.remaining, Some(1));
            let c = card(&l, NOW, &h, Lang::Indonesian).unwrap();
            assert!(c.question.contains("Anggaran AI bulan ini sudah habis"));
            assert!(c.options.iter().filter(|o| o.recommended).count() == 1);
        }
        other => panic!("expected a hold, got {other:?}"),
    }
    let exact = Step {
        call_id: "b3",
        work: BuildWork::Draft,
        units: 1,
        routes: &r,
    };
    assert!(start(&mut l, &scanner(), NOW, &exact).is_ok());
}

#[test]
fn missing_data_never_starts_the_work() {
    let r = routes(Some(1));
    let mut ran = 0;
    let mut try_run = |l: &mut Ledger<MemoryStore>, now, rs: &[Route<'_>]| {
        let step = Step {
            call_id: "b1",
            work: BuildWork::Draft,
            units: 1,
            routes: rs,
        };
        run(l, &scanner(), now, &step, |_| {
            ran += 1;
            ok(1)("x")
        })
    };
    // No clock.
    let mut l = ledger();
    assert!(matches!(try_run(&mut l, None, &r), Err(Stop::Held(_))));
    // No route and an unknown price.
    assert!(
        matches!(try_run(&mut l, NOW, &[]), Err(Stop::Held(h)) if h.reason == HoldReason::UnknownPrice)
    );
    let unknown = routes(None);
    assert!(
        matches!(try_run(&mut l, NOW, &unknown), Err(Stop::Held(h)) if h.reason == HoldReason::UnknownPrice)
    );
    // A damaged ledger.
    let mut d = ledger();
    let step = Step {
        call_id: "x1",
        work: BuildWork::Draft,
        units: 1,
        routes: &r,
    };
    start(&mut d, &scanner(), NOW, &step).unwrap();
    d.store_mut().stored[0]
        .fields_mut()
        .insert("amount".into(), 5.into());
    assert!(
        matches!(try_run(&mut d, NOW, &r), Err(Stop::Held(h)) if h.reason == HoldReason::Unreadable)
    );
    assert!(status(&d, NOW, Lang::English).is_none());
    // A ledger that cannot be written.
    let mut w = ledger();
    w.store_mut().fail_writes = true;
    assert!(
        matches!(try_run(&mut w, NOW, &r), Err(Stop::Held(h)) if h.reason == HoldReason::Unreadable)
    );
    assert_eq!(ran, 0, "no work ran on missing data");
}

#[test]
fn failed_work_gives_its_room_back_and_a_cap_of_zero_stops_everything() {
    let mut l = ledger();
    let r = routes(Some(1));
    let step = Step {
        call_id: "b1",
        work: BuildWork::Draft,
        units: 60_000,
        routes: &r,
    };
    let out = run(&mut l, &scanner(), NOW, &step, |_| {
        Err::<Done<()>, _>("boom")
    });
    assert_eq!(out.unwrap_err(), Stop::Failed("boom"));
    assert_eq!(budget(&l, NOW).unwrap().used(), 0);
    assert_eq!(
        status(&l, NOW, Lang::English).as_deref(),
        Some("Rp0 of Rp100,000 monthly budget used.")
    );
    set_cap(&mut l, &scanner(), NOW, Role::Owner, 0, Some("cred-fake-1")).unwrap();
    let step = Step {
        call_id: "b2",
        work: BuildWork::Draft,
        units: 1,
        routes: &r,
    };
    assert_eq!(
        start(&mut l, &scanner(), NOW, &step).unwrap_err().reason,
        HoldReason::CapReached
    );
}

#[test]
fn concurrent_build_steps_never_pass_the_cap_and_never_double_reserve() {
    let shared = Arc::new(Mutex::new(ledger()));
    let started = Arc::new(Mutex::new(0u32));
    let handles: Vec<_> = (0..40)
        .map(|i| {
            let (shared, started) = (shared.clone(), started.clone());
            std::thread::spawn(move || {
                let r = routes(Some(1));
                // Threads 0 and 1 reuse one id: only one of the two may reserve.
                let id = if i < 2 {
                    "same".to_string()
                } else {
                    format!("t{i}")
                };
                let step = Step {
                    call_id: &id,
                    work: BuildWork::Draft,
                    units: 10_000,
                    routes: &r,
                };
                let res = {
                    let mut l = shared.lock().unwrap();
                    start(&mut l, &scanner(), NOW, &step)
                };
                if res.is_ok() {
                    *started.lock().unwrap() += 1;
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let l = shared.lock().unwrap();
    let b = budget(&l, NOW).unwrap();
    assert_eq!(
        *started.lock().unwrap(),
        10,
        "40 x Rp10,000 against Rp100,000"
    );
    assert_eq!(b.used(), 100_000);
    assert!(b.used() <= b.cap);
}
