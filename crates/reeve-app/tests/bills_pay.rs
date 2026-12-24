//! T-DP-970: what is due this week, and what the owner says she paid. Reeve pays nothing: it only
//! writes down what the owner did in her own bank app.

mod common;

use common::Program;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// Tuesday 16 March 2027, 09:00 in Jakarta.
const TUESDAY: u64 = 1_805_162_400;
const DAY: u64 = 86_400;

const DAY3: &str = "Supplier: Toko Makmur\nNumber: M-0412\nDate: 2027-03-03\nDue: 2027-03-17\n\
    Flour; 4 sack; 350.000; 1.400.000\nSugar; 10 kg; 17.500\nYeast; 2 pack; 48.000\nTotal: 1.671.000";
const EGGS: &str =
    "Supplier: Pak Joko\nNumber: J-88\nDate: 2027-03-08\nDue: 2027-03-22\nEggs; 12,5 kg; 28.000";
const GAS: &str = "Supplier: Agen Gas Barokah\nNumber: G-7\nDate: 2027-03-12\nDue: 2027-03-26\nGas; 3 tube; 22.000";

fn program() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(TUESDAY, Ordering::SeqCst);
    for text in [DAY3, EGGS, GAS] {
        p.post("/bills", json!({ "text": text }));
    }
    p
}

fn texts(v: &Value, key: &str) -> Vec<String> {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i[key].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn the_week_is_today_and_six_days_with_the_sum_and_a_limit_that_only_warns() {
    let p = program();
    let week = p.get("/bills/week");
    assert_eq!(
        (week["week_from"].as_str(), week["week_to"].as_str()),
        (Some("2027-03-16"), Some("2027-03-22"))
    );
    assert_eq!(texts(&week, "bill"), ["B001", "B002"]);
    assert_eq!(texts(&week, "due_words"), ["tomorrow", "in 6 days"]);
    assert_eq!(week["total_text"], "Rp2,021,000");
    assert_eq!(week["over_limit_text"], Value::Null);
    p.post("/bills/week/limit", json!({"limit": 2_000_000}));
    let week = p.get("/bills/week");
    assert_eq!(week["over_limit_text"], "Rp21,000 over the limit you set.");
    assert_eq!(
        week["items"].as_array().unwrap().len(),
        2,
        "a limit holds nothing back"
    );
    p.post("/bills/week/limit", json!({"limit": null}));
    assert_eq!(p.get("/bills/week")["limit"], Value::Null);
    assert_eq!(p.call_post("/bills/week/limit", json!({"limit": 0})).0, 422);
    // The gas bill is in the week when its day comes close, and an overdue bill stays in it.
    p.clock.store(TUESDAY + 5 * DAY, Ordering::SeqCst);
    assert_eq!(
        texts(&p.get("/bills/week"), "bill"),
        ["B001", "B002", "B003"]
    );
    p.clock.store(TUESDAY + 8 * DAY, Ordering::SeqCst);
    let week = p.get("/bills/week");
    assert_eq!(texts(&week, "due_words")[0], "overdue since 17 March");
    assert_eq!(week["items"][0]["overdue"], true);
}

#[test]
fn a_part_and_then_the_rest_are_written_down_and_more_than_is_open_is_refused() {
    let p = program();
    let done = p.post("/bills/B002", json!({"pay": 200_000}));
    assert_eq!(
        done["message"],
        "Marked as paid: Rp200,000. Rp150,000 is still open."
    );
    let list = p.get("/bills");
    assert_eq!(list["bills"][1]["state"], "part_paid");
    assert_eq!(list["bills"][1]["open_text"], "Rp150,000");
    assert_eq!(p.get("/bills/week")["total_text"], "Rp1,821,000");
    let (status, why) = p.refused("/bills/B002", json!({"pay": 200_000}));
    assert_eq!((status, why.as_str()), (422, "Only Rp150,000 is open."));
    assert_eq!(p.call_post("/bills/B002", json!({"pay": 0})).0, 422);
    let done = p.post("/bills/B002", json!({"pay": 150_000}));
    assert!(done["message"]
        .as_str()
        .unwrap()
        .ends_with("The bill is paid."));
    let list = p.get("/bills");
    assert_eq!(list["bills"][1]["state"], "paid");
    assert_eq!(list["bills"][1]["due_words"], "");
    assert_eq!(texts(&p.get("/bills/week"), "bill"), ["B001"]);
    assert_eq!(p.call_post("/bills/B002", json!({"pay": 1})).0, 422);
}

#[test]
fn a_mark_is_taken_back_in_ten_minutes_and_not_later_or_twice() {
    let p = program();
    p.post("/bills/B001", json!({"pay": 1_671_000}));
    let list = p.get("/bills");
    assert_eq!(list["bills"][0]["payments"][0]["can_take_back"], true);
    p.clock.fetch_add(599, Ordering::SeqCst);
    p.post("/bills/B001", json!({"take_back": 1}));
    let list = p.get("/bills");
    assert_eq!(list["bills"][0]["state"], "open");
    assert_eq!(list["bills"][0]["payments"][0]["taken_back"], true);
    assert_eq!(p.call_post("/bills/B001", json!({"take_back": 1})).0, 422);
    // A second payment, and ten minutes pass.
    p.post("/bills/B001", json!({"pay": 100_000}));
    p.clock.fetch_add(600, Ordering::SeqCst);
    let (status, why) = p.refused("/bills/B001", json!({"take_back": 2}));
    assert_eq!(status, 422);
    assert!(why.contains("ten minutes"), "{why}");
    assert_eq!(p.call_post("/bills/B001", json!({"take_back": 9})).0, 404);
}

#[test]
fn a_bill_with_a_payment_stays_and_an_id_is_never_given_twice() {
    let p = program();
    p.post("/bills/B003", json!({"pay": 10}));
    assert_eq!(p.call_post("/bills/B003", json!({"remove": true})).0, 422);
    p.post("/bills/B002", json!({"remove": true}));
    assert_eq!(p.get("/bills")["bills"].as_array().unwrap().len(), 2);
    let again = p.post("/bills", json!({"text": EGGS}));
    assert_eq!(again["id"], "B004", "B002 is not given again");
    assert_eq!(p.call_post("/bills/B002", json!({"pay": 1})).0, 404);
}

#[test]
fn one_thing_at_a_time_and_a_note_that_is_in_rupiah() {
    let p = program();
    assert_eq!(p.call_post("/bills/B001", json!({})).0, 422);
    assert_eq!(
        p.call_post("/bills/B001", json!({"pay": 5, "remove": true}))
            .0,
        422
    );
    assert_eq!(
        p.call_post("/bills/B001", json!({"note": "paid in dollars"}))
            .0,
        422
    );
    p.post("/bills/B001", json!({"note": "  Ask for a  discount "}));
    assert_eq!(p.get("/bills")["bills"][0]["note"], "Ask for a discount");
    p.post("/bills/B001", json!({"note": ""}));
    assert_eq!(p.get("/bills")["bills"][0]["note"], "");
}

#[test]
fn payments_and_the_limit_survive_a_restart_and_the_receipts_hold_no_name_and_no_sum() {
    let mut p = program();
    p.post("/bills/week/limit", json!({"limit": 3_000_000}));
    p.post("/bills/B002", json!({"pay": 200_000}));
    p.restart();
    let list = p.get("/bills");
    assert_eq!(list["bills"][1]["open_text"], "Rp150,000");
    assert_eq!(p.get("/bills/week")["limit"], 3_000_000);
    let receipts = p.get("/receipts").to_string();
    assert!(
        receipts.contains("marked a supplier bill as paid"),
        "{receipts}"
    );
    for word in ["Makmur", "Joko", "J-88", "200,000", "200000"] {
        assert!(!receipts.contains(word), "{word} is in the receipts");
    }
    let seen = p.words_in_receipts();
    assert!(!seen.iter().any(|w| w.contains("Joko")));
}
