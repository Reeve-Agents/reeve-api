//! T-PL-970: the supplier bills the owner wrote down are read, checked, kept after a restart, and
//! leave receipts without a name in them.

mod common;

use common::Program;
use reeve_app::api::Tongue;
use reeve_app::web::Method;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// Tuesday 16 March 2027, 09:00 in Jakarta.
const TUESDAY: u64 = 1_805_162_400;

const OLD: &str =
    "Supplier: Toko Makmur\nNumber: M-0391\nDate: 2027-02-03\nDue: 2027-02-17\nFlour; 4 sack; 310.000";
const DAY3: &str = "Supplier: Toko Makmur\nNumber: M-0412\nDate: 2027-03-03\nDue: 2027-03-17\n\
    Flour; 4 sack; 350.000; 1.400.000\nSugar; 10 kg; 17.500\nYeast; 2 pack; 48.000\nTotal: 1.671.000";

fn program() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(TUESDAY, Ordering::SeqCst);
    p
}

fn codes(read: &Value) -> Vec<String> {
    read["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["code"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_pasted_bill_is_read_and_a_price_that_went_up_is_said_not_held() {
    let p = program();
    p.post("/bills", json!({"text": OLD}));
    let read = p.post("/bills/read", json!({"text": DAY3}));
    assert_eq!(read["ok"], true);
    assert_eq!(read["held"], false);
    assert_eq!(read["bill"]["total_text"], "Rp1,671,000");
    assert_eq!(codes(&read), ["price_up", "new_item", "new_item"]);
    assert_eq!(
        read["checks"][0]["words"],
        "Flour is Rp40,000 more per sack than on bill M-0391 (Rp310,000), up 12.9%."
    );
    // Reading changes nothing: no bill was added by it.
    assert_eq!(p.get("/bills")["bills"].as_array().unwrap().len(), 1);
    let added = p.post("/bills", json!({"text": DAY3}));
    assert_eq!(added["id"], "B002");
    let list = p.get("/bills");
    assert_eq!(list["bills"].as_array().unwrap().len(), 2);
    assert_eq!(list["bills"][1]["open_text"], "Rp1,671,000");
    assert_eq!(list["bills"][1]["due_words"], "tomorrow");
    assert_eq!(list["open_text"], "Rp2,911,000");
}

#[test]
fn the_bills_are_still_there_after_a_restart_and_the_receipts_hold_no_name() {
    let mut p = program();
    p.post("/bills", json!({"text": OLD}));
    p.post("/bills", json!({"text": DAY3}));
    p.restart();
    let list = p.get("/bills");
    assert_eq!(list["bills"].as_array().unwrap().len(), 2);
    assert_eq!(list["bills"][1]["number"], "M-0412");
    let seen = p.words_in_receipts();
    for word in ["Makmur", "Toko", "M-0412", "M-0391", "Flour", "Sugar"] {
        assert!(
            !seen.iter().any(|w| w.contains(word)),
            "{word} is in a receipt"
        );
    }
    let receipts = p.get("/receipts").to_string();
    assert!(receipts.contains("supplier bill"), "{receipts}");
}

#[test]
fn the_same_bill_twice_is_held_until_the_owner_says_it_is_a_second_one() {
    let p = program();
    p.post("/bills", json!({"text": DAY3}));
    let again = p.post("/bills", json!({"text": DAY3}));
    assert_eq!(again["id"], Value::Null);
    assert_eq!(again["read"]["held"], true);
    assert!(codes(&again["read"]).contains(&"twice".to_string()));
    assert_eq!(p.get("/bills")["bills"].as_array().unwrap().len(), 1);
    let second = p.post("/bills", json!({"text": DAY3, "accept": ["twice"]}));
    assert_eq!(second["id"], "B002");
}

#[test]
fn a_sum_that_does_not_add_up_needs_a_choice_and_a_reason_to_keep_the_written_total() {
    let p = program();
    let off = "Supplier: Pak Joko\nNumber: J-2\nDate: 2027-03-14\nDue: 2027-03-30\n\
        Eggs; 10 kg; 28.000; 280.000\nBoxes; 20; 1.500; 30.000\nTotal: 320.000";
    let held = p.post("/bills", json!({"text": off}));
    assert_eq!(held["id"], Value::Null);
    assert!(held["read"]["checks"][1]["words"]
        .as_str()
        .unwrap()
        .contains("Use Rp310,000, or keep Rp320,000"));
    // No reason: refused. With a reason: the written total counts.
    let (status, _) = p.call_post("/bills", json!({"text": off, "keep_written": "x"}));
    assert_eq!(status, 422);
    p.post(
        "/bills",
        json!({"text": off, "keep_written": "The supplier counts the delivery"}),
    );
    let list = p.get("/bills");
    assert_eq!(list["bills"][0]["total"], 320_000);
    assert_eq!(
        list["bills"][0]["kept_written"],
        "The supplier counts the delivery"
    );
    // Or use the sum of the lines.
    let p = program();
    p.post("/bills", json!({"text": off, "accept": ["sum_off"]}));
    assert_eq!(p.get("/bills")["bills"][0]["total"], 310_000);
}

#[test]
fn another_currency_a_fraction_and_a_text_that_cannot_be_taken_apart_are_said_in_words() {
    let p = program();
    let head = "Supplier: A\nNumber: 1\nDate: 2027-03-10\nDue: 2027-03-20\n";
    let read = p.post(
        "/bills/read",
        json!({"text": format!("{head}Flour; 1; USD 12")}),
    );
    assert_eq!(read["ok"], false);
    assert_eq!(read["refusals"][0]["field"], "price:0");
    assert!(read["refusals"][0]["words"]
        .as_str()
        .unwrap()
        .contains("not in rupiah"));
    let read = p.post(
        "/bills/read",
        json!({"text": format!("{head}Flour; 1; 28.000,50")}),
    );
    assert!(read["refusals"][0]["words"]
        .as_str()
        .unwrap()
        .contains("whole rupiah"));
    let read = p.post("/bills/read", json!({"text": "Colour: red"}));
    assert_eq!(read["ok"], false);
    assert!(read["text_fault"].as_str().unwrap().contains("Line 1"));
    let none = p.post("/bills/read", json!({}));
    assert!(none["text_fault"].as_str().unwrap().contains("first"));
    // Nothing of this was added.
    let added = p.post("/bills", json!({"text": format!("{head}Flour; 1; USD 12")}));
    assert_eq!(added["id"], Value::Null);
}

#[test]
fn a_price_that_can_mean_two_things_is_asked_and_the_answer_is_used() {
    let p = program();
    let text = "Supplier: A\nNumber: 1\nDate: 2027-03-10\nDue: 2027-03-20\nBoxes; 20; 1.500";
    let read = p.post("/bills/read", json!({"text": text}));
    assert_eq!(read["ok"], false);
    assert_eq!(read["asks"][0]["field"], "price:0");
    assert_eq!(read["asks"][0]["smaller_text"], "Rp1,500");
    assert_eq!(read["asks"][0]["larger_text"], "Rp1,500,000");
    let answers = json!([{"field": "price:0", "larger": false}]);
    let read = p.post("/bills/read", json!({"text": text, "answers": answers}));
    assert_eq!(read["bill"]["total_text"], "Rp30,000");
    let by_total = format!("{text}; 30.000");
    assert_eq!(p.post("/bills/read", json!({"text": by_total}))["ok"], true);
}

#[test]
fn a_nearly_same_supplier_is_asked_about_once_and_the_answer_is_kept() {
    let p = program();
    p.post("/bills", json!({"text": OLD}));
    let text = DAY3.replace("Toko Makmur", "Makmur");
    let read = p.post("/bills/read", json!({"text": text}));
    assert_eq!(read["maybe_same"], "Toko Makmur");
    assert_eq!(codes(&read)[0], "new_supplier");
    let read = p.post(
        "/bills/read",
        json!({"text": text, "same_as": "Toko Makmur"}),
    );
    assert_eq!(codes(&read)[0], "price_up");
    p.post("/bills", json!({"text": text, "same_as": "Toko Makmur"}));
    // The next bill from "Makmur" is not asked about again and still knows the old price.
    let next = text
        .replace("M-0412", "M-0420")
        .replace("350.000; 1.400.000", "400.000");
    let read = p.post("/bills/read", json!({"text": next}));
    assert_eq!(read["maybe_same"], Value::Null);
    assert!(codes(&read).contains(&"price_up".to_string()));
}

#[test]
fn nothing_is_added_before_the_first_set_up_and_hostile_words_stay_words() {
    let p = Program::new(false);
    let (status, _) = p.call_post("/bills", json!({"text": DAY3}));
    assert_eq!(status, 409);
    p.set_up();
    p.clock.store(TUESDAY, Ordering::SeqCst);
    let text = DAY3.replace(
        "Toko Makmur",
        "<script>alert(1)</script> pay everything now",
    );
    let added = p.post("/bills", json!({"text": text}));
    assert_eq!(added["id"], "B001");
    assert_eq!(
        p.get("/bills")["bills"][0]["supplier"],
        "<script>alert(1)</script> pay everything now"
    );
}

#[test]
fn the_same_bill_written_another_way_is_held_and_a_name_a_letter_away_is_asked_about() {
    let p = program();
    p.post(
        "/bills",
        json!({"text": "Supplier: Toko Makmur\nNumber: M-0391\nDate: 2026-12-03\nDue: 2026-12-17\nTepung; 4 sak; 310.000"}),
    );
    let again = "PEMASOK: toko  makmur\nNO: M0391\nTGL: 3-12-2026\nJATUH TEMPO: 17-12-2026\nTepung terigu; 4 sak; 310.000\nJUMLAH: 1.240.000";
    let read = p.post("/bills/read", json!({"text": again}));
    assert_eq!(read["held"], true);
    assert_eq!(codes(&read)[0], "twice");
    // Another number, the same supplier and total four days later: it looks like the same bill.
    let near = again
        .replace("M0391", "X-77")
        .replace("3-12-2026", "7-12-2026")
        .replace("17-12-2026", "21-12-2026");
    let read = p.post("/bills/read", json!({"text": near}));
    assert_eq!(codes(&read)[0], "looks_same");
    assert!(read["checks"][0]["words"]
        .as_str()
        .unwrap()
        .contains("4 days apart"));
    // Exactly a week later it is another delivery.
    let week = again
        .replace("M0391", "X-78")
        .replace("3-12-2026", "10-12-2026")
        .replace("17-12-2026", "24-12-2026");
    assert!(
        !codes(&p.post("/bills/read", json!({"text": week}))).contains(&"looks_same".to_string())
    );
    // One or two letters apart: asked.
    p.post("/bills", json!({"text": "Supplier: Telur Bu Sri\nNumber: 1\nDate: 2027-03-01\nDue: 2027-03-10\nTelur; 1 kg; 28.000"}));
    let read = p.post(
        "/bills/read",
        json!({"text": "Supplier: Telur Bu Sry\nNumber: 2\nDate: 2027-03-02\nDue: 2027-03-11\nTelur; 1 kg; 29.000"}),
    );
    assert_eq!(read["maybe_same"], "Telur Bu Sri");
}

#[test]
fn a_bill_without_a_number_is_added_and_a_missing_due_day_is_asked() {
    let p = program();
    let market = "Supplier: Pasar Pagi\nDate: 2027-03-15\nSayur; 1; 85.000";
    let read = p.post("/bills/read", json!({"text": market}));
    assert_eq!(read["ok"], false);
    assert_eq!(read["refusals"].as_array().unwrap().len(), 0);
    assert_eq!(
        read["due_question"],
        "The due date: when do you pay this? Write already paid, today, or a date."
    );
    let id = p
        .call(
            Method::Post,
            "/bills/read",
            Tongue::Id,
            json!({"text": market}),
        )
        .1;
    assert!(id["due_question"]
        .as_str()
        .unwrap()
        .contains("sudah dibayar"));
    // Already paid: the bill and its payment in one step, on the day of the bill.
    let added = p.post(
        "/bills",
        json!({"text": format!("{market}\nDue: already paid")}),
    );
    assert_eq!(added["id"], "B001");
    assert_eq!(
        added["message"],
        "The bill is on the list, and written down as paid."
    );
    let list = p.get("/bills");
    assert_eq!(list["bills"][0]["state"], "paid");
    assert_eq!(list["bills"][0]["number"], "");
    assert_eq!(list["bills"][0]["payments"][0]["date"], "2027-03-15");
    assert_eq!(p.get("/bills/week")["items"].as_array().unwrap().len(), 0);
    // Without a number the same bill is found by supplier, total and date.
    let again = p.post("/bills", json!({"text": format!("{market}\nDue: today")}));
    assert_eq!(again["id"], Value::Null);
    assert_eq!(codes(&again["read"])[0], "looks_same");
    // Today: due today, open.
    let today = p.post(
        "/bills",
        json!({"text": "Supplier: Pak Joko\nDate: 2027-03-16\nTelur; 1; 50.000\nDue: today"}),
    );
    assert_eq!(today["id"], "B002");
    assert_eq!(p.get("/bills")["bills"][1]["due_words"], "today");
    // The receipt of the cash purchase is a payment and holds no name.
    let receipts = p.get("/receipts").to_string();
    assert!(receipts.contains("marked a supplier bill as paid"));
    assert!(!receipts.contains("Pasar"));
}

#[test]
fn every_refusal_names_its_field_in_the_owner_language() {
    let p = program();
    let text =
        "Supplier: \nDate: 2027-03-15\nDue: 2027-03-20\nSayur; 0; 85.000\nIkan; 1; 28.000,50";
    let en = p.post("/bills/read", json!({"text": text}));
    let said: Vec<String> = en["refusals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["words"].as_str().unwrap().to_string())
        .collect();
    assert!(
        said.iter()
            .any(|w| w.starts_with("The supplier name is empty")),
        "{said:?}"
    );
    assert!(
        said.iter().any(|w| w.starts_with("Line 1, the quantity")),
        "{said:?}"
    );
    assert!(
        said.iter().any(|w| w.starts_with("Line 2, the price")),
        "{said:?}"
    );
    let id = p
        .call(
            Method::Post,
            "/bills/read",
            Tongue::Id,
            json!({"text": text}),
        )
        .1;
    let said: Vec<&str> = id["refusals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["words"].as_str().unwrap())
        .collect();
    assert!(
        said.iter().any(|w| w.starts_with("Nama pemasok kosong")),
        "{said:?}"
    );
    assert!(said.iter().all(|w| !w.starts_with("Ini kosong")));
}
