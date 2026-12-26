//! More ways of saying what the audit of W6 found read wrongly (W6-4R-3 to 6): the hours a place is
//! open are the text of a post and not a second verb, a pay draft can be told by its day of the
//! month, a reminder can be said in the passive, and a wish to never be asked is answered in both
//! languages. Every name and number is invented.

mod common;

use common::Program;
use serde_json::{json, Value};

fn say(p: &Program, words: &str) -> Value {
    let told = p.post("/tell", json!({"words": words, "pasted": null}));
    if let Some(id) = told["id"].as_str() {
        p.call_post(&format!("/tell/{id}"), json!({"drop": true}));
    }
    told
}

fn program() -> Program {
    let p = Program::new(true);
    p.set_up();
    p.add("Sari Contoh", 5, 1_500_000);
    p.post("/lists/pay", json!({"name": "Budi", "number": 2_000_000}));
    p
}

#[test]
fn the_hours_of_a_place_are_the_text_of_the_post() {
    let p = program();
    for (words, text) in [
        ("tayangkan jam buka tiap senin", "jam buka"),
        ("posting jam tutup toko tiap selasa", "jam tutup"),
        ("post our opening hours every monday", "opening hours"),
    ] {
        let told = say(&p, words);
        let said = told["proposal"]["message"].as_str().unwrap_or_default().to_lowercase();
        assert!(said.contains(text), "{words}: {told}");
        assert!(told["proposal"]["notes"].to_string().find("two wishes").is_none(), "{words}: {told}");
    }
}

#[test]
fn a_pay_draft_is_told_by_the_day_of_the_month_or_the_end_of_it() {
    let p = program();
    for (words, day) in [
        ("prepare the pay draft on the 25th", 25),
        ("make the payroll draft on day 28 of each month", 28),
        ("siapin draft gaji tiap akhir bulan", 31),
        ("siapkan draft gaji tiap tanggal 3", 3),
        ("prepare the pay draft at the end of the month", 31),
    ] {
        let told = say(&p, words);
        assert_eq!(told["step"], "proposal", "{words}: {told}");
        assert_eq!(told["proposal"]["schedule"]["month_day"], day, "{words}: {told}");
    }
    // A date of one month is no wish to repeat each month.
    let told = say(&p, "prepare the pay draft on the 25th of March");
    assert_ne!(told["proposal"]["schedule"]["month_day"], 25, "{told}");
}

#[test]
fn a_reminder_said_in_the_passive_is_a_reminder() {
    let p = program();
    for words in [
        "I want my customers reminded of the payment 2 days before it is due",
        "saya mau pelanggan diingatkan bayar 2 hari sebelum jatuh tempo",
        "pelanggan harus dikabari 3 hari sebelum jatuh tempo",
    ] {
        let told = say(&p, words);
        assert!(told["step"] == "proposal" || told["step"] == "question", "{words}: {told}");
    }
}

#[test]
fn a_wish_to_never_be_asked_is_answered_and_changes_nothing() {
    let p = program();
    for words in [
        "ingatkan penghuni 3 hari sebelum sewa, jangan pernah tanya saya",
        "ingatkan penghuni 3 hari sebelum sewa, gak usah tanya saya",
        "remind my tenants 3 days before rent, never ask me",
    ] {
        let told = say(&p, words);
        assert_eq!(told["step"], "proposal", "{words}: {told}");
        assert!(!told["proposal"]["notes"].as_array().unwrap().is_empty(), "{words}: {told}");
        assert!(!told["proposal"]["asks_first"].as_array().unwrap().is_empty(), "{words}: {told}");
    }
}
