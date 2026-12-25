//! T-CN-974 (more bills): lines with a sign, a due day as a distance, and the bills people paste
//! that carry a number in front, a pack size, a greeting, a name before a colon. Nothing wrong is
//! read without a word; what the rules cannot read stays beside the bill.

mod common;

use common::Program;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// Tuesday 16 March 2027, 09:00 in Jakarta.
const TUESDAY: u64 = 1_805_162_400;

fn program() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(TUESDAY, Ordering::SeqCst);
    p
}

fn read(p: &Program, text: &str) -> Value {
    p.post("/bills/read", json!({"text": text}))
}

fn words(read: &Value) -> Vec<String> {
    read["asks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["words"].as_str().unwrap().to_string())
        .collect()
}

const SIGNED: &str = "Toko Makmur nota M-0414 tgl 10 mar\ntepung 4 sak @350rb\nDiskon 50.000\nongkir 15rb\ntotal 1.365.000\ntempo 2 minggu";

#[test]
fn a_discount_takes_away_a_delivery_adds_and_both_are_said_in_words() {
    let p = program();
    let r = read(&p, SIGNED);
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["bill"]["total_text"], "Rp1,365,000");
    assert_eq!(r["bill"]["due_date"], "2027-03-24");
    let lines = r["bill"]["lines"].as_array().unwrap();
    assert_eq!(lines[0].get("kind"), None);
    assert_eq!(
        (lines[1]["kind"].as_str(), lines[1]["sign_words"].as_str()),
        (Some("takes"), Some("Taken off Rp50,000"))
    );
    assert_eq!(
        (lines[2]["kind"].as_str(), lines[2]["sign_words"].as_str()),
        (Some("adds"), Some("Added Rp15,000"))
    );
    // The same bill in Indonesian says it in Indonesian.
    let (_, id) = p.call(
        reeve_app::web::Method::Post,
        "/bills/read",
        reeve_app::api::Tongue::Id,
        json!({"text": SIGNED}),
    );
    assert_eq!(id["bill"]["lines"][1]["sign_words"], "Potongan Rp50.000");
    assert_eq!(id["bill"]["lines"][2]["sign_words"], "Tambahan Rp15.000");
    // The sign survives the words that come back and go to the bill that is kept.
    let kept = p.post("/bills", json!({"words": r["parsed"]}));
    assert_eq!(kept["id"], "B001", "{kept}");
    let bills = p.get("/bills");
    assert_eq!(bills["bills"][0]["total_text"], "Rp1,365,000");
    assert_eq!(bills["bills"][0]["lines"][1]["kind"], "takes");
}

#[test]
fn a_discount_is_never_a_price_that_went_up() {
    let p = program();
    p.post("/bills", json!({"text": SIGNED}));
    let again = SIGNED
        .replace("M-0414", "M-0415")
        .replace("Diskon 50.000", "Diskon 90.000")
        .replace("1.365.000", "1.325.000")
        .replace("tgl 10 mar", "tgl 12 mar");
    let r = read(&p, &again);
    let codes: Vec<&str> = r["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["code"].as_str().unwrap())
        .collect();
    assert!(
        !codes.contains(&"price_up") && !codes.contains(&"far_off") && !codes.contains(&"new_item"),
        "{codes:?}"
    );
}

#[test]
fn a_due_day_as_a_distance_counts_from_the_bill_date_and_a_strange_number_is_asked() {
    let p = program();
    for (said, due) in [
        ("tempo 2 minggu", "2027-03-24"),
        ("tempo 30 hari", "2027-04-09"),
        ("net 14", "2027-03-24"),
        ("jatuh tempo 14 days", "2027-03-24"),
    ] {
        let r = read(
            &p,
            &format!("Toko A nota A1 tgl 10 mar\ngula 2 kg @10.000\n{said}"),
        );
        assert_eq!(r["bill"]["due_date"], due, "{said}: {r}");
    }
    let r = read(&p, "Toko A nota A1 tgl 10 mar\ngula 2 kg @10.000\ntempo 45");
    assert_eq!(r["ok"], false);
    assert!(r["due_question"].is_string(), "{r}");
}

#[test]
fn bills_that_people_paste_are_read_or_asked_and_never_refused_whole() {
    let p = program();
    // Numbering in front, the pack in the name, the count after x.
    let r = read(
        &p,
        "Toko Makmur\n1. Beras 25kg x 3 = 1.050.000\ntempo 7 hari",
    );
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["bill"]["lines"][0]["what"], "Beras 25kg");
    assert_eq!(r["bill"]["lines"][0]["quantity_text"], "3");
    assert_eq!(r["bill"]["total_text"], "Rp1,050,000");
    // Two quantities: the first belongs to the name; the one amount is asked.
    let r = read(&p, "Toko Gas\ngas 3kg 5 tabung 22rb\ntempo 7 hari");
    assert_eq!(r["parsed"]["lines"][0]["what"], "gas 3kg");
    assert_eq!(r["parsed"]["lines"][0]["quantity"], "5 tabung");
    assert_eq!(words(&r).len(), 1, "{r}");
    // Already paid, on a line of its own.
    let r = read(&p, "Toko Gas\ngas 3kg 5 tabung @22rb\nudah dibayar");
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["bill"]["due_date"], "2027-03-16");
    assert_eq!(r["unread"].as_array().unwrap().len(), 0);
    // A greeting is passed over; a line with a number never.
    let r = read(&p, "Pagi bu, ini tagihannya ya\nToko Gas\ngas 3kg 5 tabung @22rb\nlunas\nterima kasih\nbesok kirim 5 tabung lagi");
    assert_eq!(r["parsed"]["supplier"], "Toko Gas");
    let unread = r["unread"].as_array().unwrap();
    assert_eq!(unread.len(), 1, "{unread:?}");
    assert!(unread[0]["text"]
        .as_str()
        .unwrap()
        .contains("besok kirim 5 tabung"));
}

#[test]
fn a_name_on_the_last_line_is_asked_and_the_answer_is_used() {
    let p = program();
    let text = "beras 25kg x 3 = 1.050.000\nlunas\nBu Sri";
    let r = read(&p, text);
    assert_eq!(r["ok"], false);
    assert_eq!(words(&r), ["Is Bu Sri the supplier?"], "{r}");
    assert_eq!(r["refusals"].as_array().unwrap().len(), 0, "{r}");
    assert_eq!(p.post("/bills", json!({"text": text}))["id"], Value::Null);
    let yes = json!([{"field": "supplier_guess", "larger": true}]);
    let r = p.post("/bills/read", json!({"text": text, "answers": yes}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["bill"]["supplier"], "Bu Sri");
    let no = json!([{"field": "supplier_guess", "larger": false}]);
    let r = p.post("/bills/read", json!({"text": text, "answers": no}));
    assert_eq!(r["ok"], false);
    assert_eq!(r["refusals"][0]["field"], "supplier");
}

#[test]
fn a_name_before_a_colon_is_the_supplier_and_one_line_does_not_stop_the_paste() {
    let p = program();
    let r = read(
        &p,
        "Toko Plastik: kresek 10 pak 8.500, gelas 2 dus 145rb, ongkir 15rb. total 390rb",
    );
    assert_eq!(r["text_fault"], Value::Null, "{r}");
    assert_eq!(r["parsed"]["supplier"], "Toko Plastik");
    assert_eq!(r["parsed"]["lines"].as_array().unwrap().len(), 3);
    assert_eq!(r["parsed"]["lines"][2]["kind"], "adds");
    // 8.500 can be two numbers and 145rb a price or a total: asked, nothing guessed.
    assert!(!words(&r).is_empty(), "{r}");
    // A colon with no goods after it still is a fault the owner reads.
    let r = read(&p, "Colour: red");
    assert!(r["text_fault"].as_str().unwrap().contains("Line 1"));
}

#[test]
fn one_amount_and_no_quantity_asks_only_who_is_paid() {
    let p = program();
    let r = read(&p, "listrik bulan ini 450rb\nlunas");
    assert_eq!(r["ok"], false);
    assert!(r["asks"].as_array().unwrap().is_empty());
    let fields: Vec<&str> = r["refusals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["field"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["supplier"], "{r}");
    let r = read(&p, "PLN\nlistrik bulan ini 450rb\nlunas");
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["bill"]["total_text"], "Rp450,000");
}

const JAYA: &str = "Toko Jaya\nkertas 2 rim @55.000\nPPN 12.100\nDP 50.000\nsisa 72.100\nnet 14";

#[test]
fn a_last_line_that_is_the_sum_before_it_is_the_total_and_is_said_so() {
    let p = program();
    let r = read(&p, JAYA);
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["bill"]["total_text"], "Rp72,100");
    assert_eq!(r["bill"]["lines"].as_array().unwrap().len(), 3);
    assert!(
        r["notes"][0]
            .as_str()
            .unwrap()
            .contains("read as the total of the bill (Rp72,100), not as an item"),
        "{r}"
    );
    // The owner would have paid twice: Rp144,200 is what it used to say.
    assert_ne!(r["bill"]["total_text"], "Rp144,200");
    // A total written before the deposit does not agree: asked, and nothing is added meanwhile.
    let text = "Toko Jaya\nkertas 2 rim @55.000\nPPN 12.100\ntotal 122.100\nDP 50.000\nsisa 72.100\nnet 14";
    let r = read(&p, text);
    assert_eq!(r["ok"], false);
    assert_eq!(r["asks"][0]["field"], "balance", "{r}");
    assert_eq!(p.post("/bills", json!({"text": text}))["id"], Value::Null);
    let yes = json!([{"field": "balance", "larger": true}]);
    let r = p.post("/bills/read", json!({"text": text, "answers": yes}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["bill"]["total_text"], "Rp72,100");
    let no = json!([{"field": "balance", "larger": false}]);
    let r = p.post("/bills/read", json!({"text": text, "answers": no}));
    assert_eq!(r["bill"]["lines"].as_array().unwrap().len(), 4, "{r}");
}
