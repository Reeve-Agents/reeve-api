//! T-VF-971: planted mistakes in the bills that no other test noticed. Everything here is invented.

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// Tuesday 16 March 2027, 09:00 in Jakarta.
const TUESDAY: u64 = 1_805_162_400;
const DAY: u64 = 86_400;

fn program() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(TUESDAY, Ordering::SeqCst);
    p
}

fn bill(number: &str, date: &str, lines: &str) -> String {
    format!("Supplier: Toko Makmur\nNumber: {number}\nDate: {date}\nDue: 2027-03-18\n{lines}")
}

fn codes(read: &Value) -> Vec<String> {
    let all = read["checks"].as_array().unwrap().iter();
    all.map(|c| c["code"].as_str().unwrap().to_string())
        .collect()
}

fn read(p: &Program, text: &str) -> Value {
    p.post("/bills/read", json!({ "text": text }))
}

#[test]
fn one_rupiah_off_is_fine_and_two_are_said_on_a_line_and_on_the_total() {
    let p = program();
    for (written, total, off) in [
        (1_001, "Rp1,001", false),
        (999, "Rp999", false),
        (1_002, "Rp1,000", true),
        (998, "Rp1,000", true),
    ] {
        let line = bill("A", "2027-03-10", &format!("Gula; 1; 1000; {written}"));
        let seen = read(&p, &line);
        assert_eq!(seen["bill"]["total_text"], total, "{written}");
        assert_eq!(codes(&seen).contains(&"sum_off".into()), off, "{written}");
    }
    for (written, off) in [(1_001, false), (999, false), (1_002, true), (998, true)] {
        let text = bill(
            "A",
            "2027-03-10",
            &format!("Gula; 1; 1000\nTotal: {written}"),
        );
        assert_eq!(
            codes(&read(&p, &text)).contains(&"sum_off".into()),
            off,
            "{written}"
        );
    }
}

#[test]
fn a_price_is_compared_with_the_newest_bill_also_when_an_older_one_was_added_last() {
    let p = program();
    p.post(
        "/bills",
        json!({"text": bill("B", "2027-03-01", "Gula; 1 kg; 20000")}),
    );
    p.post(
        "/bills",
        json!({"text": bill("A", "2027-02-01", "Gula; 1 kg; 25000")}),
    );
    assert_eq!(p.get("/bills")["bills"].as_array().unwrap().len(), 2);
    let seen = read(&p, &bill("C", "2027-03-15", "Gula; 1 kg; 22000"));
    assert_eq!(codes(&seen), ["price_up"], "{seen}");
}

#[test]
fn no_supplier_name_is_in_a_receipt() {
    let p = program();
    p.post(
        "/bills",
        json!({"text": bill("A", "2027-03-10", "Gula; 1; 1234567")}),
    );
    p.post("/bills/B001", json!({"pay": 1_000_000}));
    let seen = p.words_in_receipts();
    // The words are collected in small letters.
    for word in ["makmur", "toko", "gula", "1234567", "1000000"] {
        assert!(!seen.contains(word), "{word} is in a receipt: {seen:?}");
    }
}

#[test]
fn the_yes_is_for_these_amounts_this_week_and_nothing_more() {
    let p = program();
    p.post(
        "/bills",
        json!({"text": bill("A", "2027-03-10", "Gula; 1; 1000")}),
    );
    let week = || p.get("/bills/week");
    let yes = |hash: &Value| json!({"list_hash": hash, "owner_code": CODE});
    let before = week()["list_hash"].clone();
    p.post("/bills/B001", json!({"pay": 400}));
    // The amount changed after the list was looked at.
    assert_eq!(p.call_post("/bills/week/approve", yes(&before)).0, 409);
    p.post("/bills/week/approve", yes(&week()["list_hash"]));
    assert_eq!(week()["approved"], true);
    // The mark is taken back: more is open than the owner said yes to.
    p.post("/bills/B001", json!({"take_back": 1}));
    assert_eq!(week()["approved"], false);
    p.post("/bills/week/approve", yes(&week()["list_hash"]));
    // The bill is still late on the list, and the week of the yes is over.
    p.clock.fetch_add(7 * DAY, Ordering::SeqCst);
    assert_eq!(week()["items"].as_array().unwrap().len(), 1);
    assert_eq!(week()["approved"], false);
}

#[test]
fn a_week_that_comes_to_the_limit_is_not_over_it() {
    let p = program();
    p.post(
        "/bills",
        json!({"text": bill("A", "2027-03-10", "Gula; 1; 1000")}),
    );
    p.post("/bills/week/limit", json!({"limit": 1000}));
    assert_eq!(p.get("/bills/week")["over_limit_text"], Value::Null);
    p.post("/bills/week/limit", json!({"limit": 999}));
    let over = p.get("/bills/week")["over_limit_text"].clone();
    assert!(over.as_str().unwrap().starts_with("Rp1 "), "{over}");
}

#[test]
fn a_month_keeps_300_bills_and_not_one_more() {
    let p = program();
    let add = |n: u64| {
        // Another total each time, so that no two look alike.
        let text = bill(
            &format!("N{n}"),
            "2027-03-10",
            &format!("Gula; 1; {}", 1_000 + n),
        );
        p.call_post(
            "/bills",
            json!({"text": text, "accept": ["far_off", "total_far_off"]}),
        )
    };
    for n in 0..300 {
        let (status, said) = add(n);
        assert!(status == 200 && said["id"].is_string(), "{n}: {said}");
    }
    let (status, said) = add(300);
    assert_eq!(status, 422, "{said}");
}
