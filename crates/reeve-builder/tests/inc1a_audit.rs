//! Audit of INC-1a row T-VF-820 as it is used by T-AG-814 (second look by a worker who did not
//! build them). The saved blocked cases are also stored inside the recipe monitor, so a damaged
//! suite must be refused on that route too. All values are invented.

use reeve_builder::lessons::{MonitorError, RecipeMonitor};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::validator::Facts;
use reeve_verify::{Gate, GateError};
use serde_json::{json, Value};

const DISCOUNT: &str = "Halo, ada diskon 50% untuk kamar K01. Dibuat dengan bantuan AI.";
const VERSION: &str = "9f2c0a41d1e5b7c3a8f60d2e4b9a7c15e3d8f0a62b4c9e1d7a5f3b8c0e2d4a61";

fn facts() -> Facts {
    Facts {
        prices: vec![1_250_000],
        max_length: 300,
        ..Facts::default()
    }
}

fn stored_monitor() -> String {
    let f = facts();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let scanner = PiiScanner::new(["Ani Contoh"]);
    let codes = match Gate::new(&f).check(
        &mut ledger,
        &scanner,
        "2026-12-01T09:00:00.000Z",
        "run-1",
        DISCOUNT,
    ) {
        Err(GateError::Failed(c)) => c,
        other => panic!("expected the Gate to block this draft: {other:?}"),
    };
    let mut monitor = RecipeMonitor::new("recipe-1");
    monitor
        .record_blocked(&Gate::new(&f), VERSION, DISCOUNT, &codes)
        .unwrap();
    monitor.to_json().unwrap()
}

#[test]
fn a_stored_monitor_reads_back_whole() {
    let raw = stored_monitor();
    let back = RecipeMonitor::from_json(&raw).unwrap();
    assert_eq!(back.blocked_total(), 1);
    assert_eq!(back.suite().cases().len(), 1);
}

// The fault was in the suite's own reader. The monitor reads the suite through serde, not through
// the suite's `from_json`, so it needs its own test that a damaged suite is refused.
#[test]
fn a_stored_monitor_with_a_damaged_suite_is_refused_not_read_as_catching_everything() {
    let mut v: Value = serde_json::from_str(&stored_monitor()).unwrap();
    v["suite"]["cases"][0]["expected"] = json!([]);
    let got = RecipeMonitor::from_json(&v.to_string());
    assert!(matches!(got, Err(MonitorError::Storage(_))), "{got:?}");

    let mut v: Value = serde_json::from_str(&stored_monitor()).unwrap();
    v["suite"]["cases"][0]["draft"] = json!("Halo, kamar K01 jatuh tempo besok.");
    let got = RecipeMonitor::from_json(&v.to_string());
    assert!(matches!(got, Err(MonitorError::Storage(_))), "{got:?}");
}
