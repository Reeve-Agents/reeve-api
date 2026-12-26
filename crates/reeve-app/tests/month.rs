//! T-CN-972: the month page. Money counts in the month in which it left or came in; an advance
//! counts on the day it was given and not again when it is taken off a pay; what the owner typed is
//! said to be typed, not checked.

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// Tuesday 16 March 2027, 09:00 in Jakarta.
const TUESDAY: u64 = 1_805_162_400;
const DAY: u64 = 86_400;

const MAKMUR: &str = "Supplier: Toko Makmur\nNumber: M-0412\nDate: 2027-03-03\nDue: 2027-03-17\n\
    Flour; 4 sack; 350.000; 1.400.000\nSugar; 10 kg; 17.500\nYeast; 2 pack; 48.000\nTotal: 1.671.000";
const EGGS: &str =
    "Supplier: Pak Joko\nNumber: J-88\nDate: 2027-03-08\nDue: 2027-03-22\nEggs; 12,5 kg; 28.000";
const EGGS2: &str = "Supplier: Pak Joko\nNumber: J-91\nDate: 2027-03-20\nDue: 2027-03-30\n\
    Eggs; 10 kg; 28.000\nBoxes; 20; 1.500; 30.000";
const GAS: &str =
    "Supplier: Agen Gas\nNumber: G-7\nDate: 2027-03-12\nDue: 2027-03-26\nGas; 3 tube; 22.000";

/// The clock goes to this day of March 2027 (day 31 is the last), at 09:00.
fn on(p: &Program, day: i64) {
    p.clock.store(
        TUESDAY.wrapping_add_signed((day - 16) * DAY as i64),
        Ordering::SeqCst,
    );
}

fn hash(p: &Program) -> String {
    p.get("/pay/2027-03")["hash"].as_str().unwrap().to_string()
}

/// Ibu Sari's month, as the plan tells it. The pay is approved on day 28 and marked paid then,
/// unless `pay_on` says another day (the clock is in March; 32 is 1 April, 33 is 2 April).
fn story(pay_marked_day: i64) -> Program {
    let p = Program::new(false);
    p.set_up();
    on(&p, 3);
    p.add("Cafe Melati", 4, 1_800_000);
    p.add("Warung Tini", 4, 1_200_000);
    p.post("/bills", json!({"text": MAKMUR}));
    on(&p, 5);
    p.post("/people/K01", json!({"last_paid": true}));
    on(&p, 8);
    p.post("/bills", json!({"text": EGGS}));
    for (name, n) in [("Dewi", 2_340_000), ("Budi", 1_500_000), ("Rina", 400_000)] {
        p.post("/lists/pay", json!({"name": name, "number": n}));
    }
    p.post("/pay/advances", json!({"person": "pay-1", "amount": 300_000, "reason": "Advance of the 8th", "date": "2027-03-08"}));
    on(&p, 9);
    p.post("/people/K02", json!({"last_paid": true}));
    on(&p, 12);
    p.post("/bills", json!({"text": GAS}));
    on(&p, 14);
    p.post("/pay/advances", json!({"person": "pay-3", "amount": 600_000, "reason": "Advance of the 14th", "date": "2027-03-14"}));
    on(&p, 17);
    p.post("/bills/B001", json!({"pay": 1_671_000}));
    on(&p, 20);
    p.post("/bills", json!({"text": EGGS2}));
    on(&p, 22);
    p.post("/bills/B002", json!({"pay": 200_000}));
    on(&p, 26);
    p.post("/bills/B003", json!({"pay": 66_000}));
    on(&p, 28);
    let line =
        |k: &str, a: u64, r: &str| json!({"add_line": {"kind": k, "amount": a, "reason": r}});
    let m = "/pay/2027-03/person/";
    p.post(
        &format!("{m}pay-1"),
        json!({"mode": {"kind": "daily", "rate": 90_000, "halves": 52}}),
    );
    p.post(
        &format!("{m}pay-1"),
        line("bonus", 150_000, "Wedding weekend"),
    );
    p.post(
        &format!("{m}pay-1"),
        line("advance", 300_000, "Advance of the 8th"),
    );
    p.post(
        &format!("{m}pay-2"),
        json!({"mode": {"kind": "daily", "rate": 83_333, "halves": 37}}),
    );
    p.post(
        &format!("{m}pay-2"),
        line("cut", 25_000, "Left early on the 12th, agreed"),
    );
    p.post(
        &format!("{m}pay-3"),
        json!({"mode": {"kind": "daily", "rate": 80_000, "halves": 10}}),
    );
    p.post(
        &format!("{m}pay-3"),
        line("advance", 600_000, "Advance of the 14th"),
    );
    p.post(
        "/pay/2027-03/approve",
        json!({"hash": hash(&p), "owner_code": CODE}),
    );
    on(&p, pay_marked_day);
    for who in ["pay-1", "pay-2", "pay-3"] {
        p.post(&format!("/pay/2027-03/paid/{who}"), json!({"paid": true}));
    }
    on(&p, 30);
    p.post(
        "/month/2027-03/typed",
        json!({"note": "Counter sales", "amount": 11_350_000, "day": "2027-03-30"}),
    );
    on(&p, 31);
    p
}

fn texts(v: &Value) -> Vec<String> {
    v["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            format!(
                "{} {} {}",
                r["day"].as_str().unwrap(),
                r["what"].as_str().unwrap(),
                r["amount"]
            )
        })
        .collect()
}

#[test]
fn the_month_of_ibu_sari_comes_to_the_figures_of_the_plan() {
    let p = story(28);
    let page = p.get("/month/2027-03");
    assert_eq!(page["came_in"]["total"], 14_350_000, "{page}");
    assert_eq!(
        texts(&page["came_in"]),
        [
            "2027-03-05 Cafe Melati 1800000",
            "2027-03-09 Warung Tini 1200000",
            "2027-03-30 Counter sales 11350000"
        ]
    );
    assert_eq!(page["came_in"]["rows"][2]["words"], "typed, not checked");
    assert_eq!(page["went_out_bills"]["total"], 1_937_000);
    assert_eq!(
        texts(&page["went_out_bills"]),
        [
            "2027-03-17 Toko Makmur 1671000",
            "2027-03-22 Pak Joko 200000",
            "2027-03-26 Agen Gas 66000"
        ]
    );
    assert_eq!(page["went_out_pay"]["total"], 3_706_661);
    assert_eq!(page["went_out_advances"]["total"], 900_000);
    assert_eq!(
        texts(&page["went_out_advances"]),
        ["2027-03-08 Dewi 300000", "2027-03-14 Rina 600000"]
    );
    assert_eq!(page["went_out_pay_and_advances_text"], "Rp4,606,661");
    assert_eq!(page["went_out"], 6_543_661);
    assert_eq!(page["left"], 7_806_339);
    assert_eq!(page["left_text"], "Rp7,806,339");
    // Still open: Pak Joko 150.000 and 310.000.
    assert_eq!(page["open_bills"]["total"], 460_000);
    assert_eq!(page["left_if_paid"], 7_346_339);
    // Rina's advance of 600.000 was taken off only for 400.000: 200.000 is a line of its own.
    assert_eq!(page["staff_owe"]["total"], 200_000);
    assert_eq!(page["staff_owe"]["rows"][0]["what"], "Rina");
    assert_eq!(page["open_pay"]["total"], 0);
    // The cross-check of the plan: base + extra - cuts + the part of the advances not earned yet =
    // pay marked paid + advances given.
    assert_eq!(4_281_661 + 150_000 - 25_000 + 200_000, 4_606_661);
    assert_eq!(
        page["went_out_pay"]["total"].as_i64().unwrap()
            + page["went_out_advances"]["total"].as_i64().unwrap(),
        4_606_661
    );
    assert_eq!(page["empty"], false);
    assert!(page["says"]
        .as_str()
        .unwrap()
        .contains("not your books, not a tax figure and not advice"));
    let text = page["text"].as_str().unwrap();
    assert!(!text.contains("  2027-"), "a day is written in words: {text}");
    assert!(
        text.contains("Went out together: Rp6,543,661") && text.contains("typed, not checked"),
        "{text}"
    );
}

#[test]
fn a_pay_approved_on_day_28_and_paid_on_2_april_counts_in_april_only() {
    let p = story(33);
    let march = p.get("/month/2027-03");
    assert_eq!(march["went_out_pay"]["total"], 0, "{march}");
    assert_eq!(march["open_pay"]["total"], 3_706_661);
    // "Left over if everything still open is paid" takes off the open bills and this pay too.
    assert_eq!(
        march["left_if_paid"].as_i64().unwrap(),
        march["left"].as_i64().unwrap()
            - march["open_bills"]["total"].as_i64().unwrap()
            - 3_706_661
    );
    assert_eq!(
        texts(&march["open_pay"]),
        ["2027-03-28 Budi 1516661", "2027-03-28 Dewi 2190000"]
    );
    assert_eq!(march["went_out"], 1_937_000 + 900_000);
    // The advances of March stay in March, and the pay is not counted in March at all.
    let april = p.get("/month/2027-04");
    assert_eq!(april["went_out_pay"]["total"], 3_706_661);
    assert_eq!(april["went_out_pay"]["rows"][0]["day"], "2027-04-02");
    assert_eq!(april["went_out_advances"]["total"], 0);
    assert_eq!(april["open_pay"]["total"], 0);
    assert_eq!(april["left"], -3_706_661);
    assert_eq!(april["left_text"], "-Rp3,706,661");
}

#[test]
fn a_bill_paid_in_one_month_and_marked_in_another_counts_where_it_was_marked() {
    let p = story(28);
    // The bill of Pak Joko is paid for the rest on 3 April.
    p.clock.fetch_add(3 * DAY, Ordering::SeqCst);
    p.post("/bills/B002", json!({"pay": 150_000}));
    p.post("/bills/B004", json!({"pay": 310_000}));
    let (march, april) = (p.get("/month/2027-03"), p.get("/month/2027-04"));
    assert_eq!(march["went_out_bills"]["total"], 1_937_000);
    // At the end of March they were still open.
    assert_eq!(march["open_bills"]["total"], 460_000);
    assert_eq!(april["went_out_bills"]["total"], 460_000);
    assert_eq!(april["open_bills"]["total"], 0);
}

#[test]
fn a_pay_marked_twice_counts_once_and_a_mark_taken_back_is_gone() {
    let p = story(28);
    let (status, _) = p.refused("/pay/2027-03/paid/pay-1", json!({"paid": true}));
    assert_eq!(status, 422);
    assert_eq!(p.get("/month/2027-03")["went_out_pay"]["total"], 3_706_661);
    p.clock.fetch_add(60, Ordering::SeqCst);
    // The marks were made 3 days ago: they cannot be taken back any more, and stay.
    let (status, _) = p.refused("/pay/2027-03/paid/pay-1", json!({"paid": false}));
    assert_eq!(status, 422);
    assert_eq!(p.get("/month/2027-03")["went_out_pay"]["total"], 3_706_661);
}

#[test]
fn a_month_with_nothing_says_so_and_every_figure_is_zero() {
    let p = Program::new(false);
    p.set_up();
    on(&p, 16);
    let page = p.get("/month/2027-05");
    assert_eq!(page["empty"], true);
    assert_eq!(
        (page["went_out"].as_i64(), page["left"].as_i64()),
        (Some(0), Some(0))
    );
    assert_eq!(page["left_text"], "Rp0");
    let (status, _) = p.call_get("/month/2027-13");
    assert_eq!(status, 422);
}

#[test]
fn typed_lines_are_added_changed_and_removed_with_their_limits() {
    let p = Program::new(false);
    p.set_up();
    on(&p, 16);
    let add = |body: Value| p.call_post("/month/2027-03/typed", body);
    assert_eq!(
        add(json!({"note": "Market stall", "amount": 500_000})).0,
        200
    );
    let page = p.get("/month/2027-03");
    assert_eq!(page["came_in"]["rows"][0]["day"], "2027-03-16");
    assert_eq!(page["came_in"]["rows"][0]["typed_id"], 1);
    // The limits.
    for bad in [
        json!({"note": "ab", "amount": 1}),
        json!({"note": "x".repeat(81), "amount": 1}),
        json!({"note": "two\nlines", "amount": 1}),
        json!({"note": "Zero", "amount": 0}),
        json!({"note": "Out of the month", "amount": 5, "day": "2027-04-01"}),
        json!({"note": "Not a day", "amount": 5, "day": "17 March"}),
        json!({"note": "Too big", "amount": 100_000_000_001u64}),
    ] {
        let (status, _) = add(bad.clone());
        assert_eq!(status, 422, "{bad}");
    }
    assert_eq!(add(json!({"note": "abc", "amount": 1})).0, 200);
    assert_eq!(
        add(json!({"note": "x".repeat(80), "amount": 100_000_000_000u64})).0,
        200
    );
    assert_eq!(p.get("/month/2027-03")["came_in"]["count"], 3);
    // Change and remove.
    assert_eq!(
        p.call_post("/month/2027-03/typed/1", json!({"amount": 600_000}))
            .0,
        200
    );
    assert_eq!(
        p.call_post(
            "/month/2027-03/typed/1",
            json!({"note": "Market, Saturday"})
        )
        .0,
        200
    );
    assert_eq!(p.call_post("/month/2027-03/typed/1", json!({})).0, 422);
    assert_eq!(
        p.call_post("/month/2027-03/typed/1", json!({"note": "no"}))
            .0,
        422
    );
    let row = p.get("/month/2027-03")["came_in"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["typed_id"] == 1)
        .unwrap()
        .clone();
    assert_eq!(
        (row["what"].as_str(), row["amount"].as_i64()),
        (Some("Market, Saturday"), Some(600_000))
    );
    // Another month cannot change it.
    assert_eq!(
        p.call_post("/month/2027-04/typed/1", json!({"remove": true}))
            .0,
        404
    );
    assert_eq!(
        p.call_post("/month/2027-03/typed/1", json!({"remove": true}))
            .0,
        200
    );
    assert_eq!(
        p.call_post("/month/2027-03/typed/1", json!({"remove": true}))
            .0,
        404
    );
    assert_eq!(p.get("/month/2027-03")["came_in"]["count"], 2);
}

#[test]
fn what_is_typed_is_only_text_and_is_in_no_receipt() {
    let mut p = Program::new(false);
    p.set_up();
    on(&p, 16);
    let note = "<script>alert(1)</script> & \"quotes\" Ibu Sari 081200000011";
    assert_eq!(
        p.call_post(
            "/month/2027-03/typed",
            json!({"note": note, "amount": 70_000})
        )
        .0,
        200
    );
    let page = p.get("/month/2027-03");
    assert_eq!(page["came_in"]["rows"][0]["what"], note);
    p.restart();
    assert_eq!(p.get("/month/2027-03")["came_in"]["rows"][0]["what"], note);
    let receipts = std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap();
    let receipts = common::without_hashes(&receipts);
    assert!(receipts.contains("typed_added"));
    assert!(
        !receipts.contains("script")
            && !receipts.contains("Ibu Sari")
            && !receipts.contains("0812"),
        "{receipts}"
    );
}

#[test]
fn the_page_changes_nothing_and_no_money_moves() {
    let p = story(28);
    let before = std::fs::read(p.folder.join("state.json")).unwrap();
    let revision = p.get("/status")["revision"].clone();
    for _ in 0..3 {
        let _ = p.get("/month/2027-03");
    }
    assert_eq!(p.get("/status")["revision"], revision);
    assert_eq!(std::fs::read(p.folder.join("state.json")).unwrap(), before);
}

/// (what, day, amount, words) of everything that came in.
fn came(p: &Program, month: &str) -> Vec<(String, String, u64, String)> {
    let page = p.get(&format!("/month/{month}"));
    let word = |v: &Value| v.as_str().unwrap_or("").to_string();
    let all = page["came_in"]["rows"].as_array().unwrap().iter();
    let all: Vec<_> = all
        .map(|r| {
            (
                word(&r["what"]),
                word(&r["day"]),
                r["amount"].as_u64().unwrap(),
                word(&r["words"]),
            )
        })
        .collect();
    let sum: u64 = all.iter().map(|r| r.2).sum();
    assert_eq!(page["came_in"]["total"], sum);
    all
}

#[test]
fn a_part_of_what_somebody_owed_counts_in_the_month_of_its_own_day() {
    let p = Program::new(false);
    p.set_up();
    on(&p, 5);
    let owes = |name: &str, what: &str, amount: u64| {
        let new = json!({"name": name, "what": what, "kind": "service", "amount": amount, "due": "2027-03-01"});
        p.post("/promises", new)
    };
    owes("Rina Contoh", "foto nikah", 1_500_000);
    owes("Budi Contoh", "trip", 350_000);
    owes("Kopi Tiga", "video", 500_000);
    assert_eq!(came(&p, "2027-03"), []);
    p.post("/promises/promise-1", json!({"came": 500_000}));
    p.post(
        "/promises/promise-1",
        json!({"came": 400_000, "came_on": "2027-02-27"}),
    );
    // Let go and disputed: only what really came.
    p.post("/promises/promise-2", json!({"came": 100_000}));
    p.post("/promises/promise-2", json!({"given_up": true}));
    p.post("/promises/promise-3", json!({"came": 200_000}));
    p.post("/promises/promise-3", json!({"disputed": true}));
    let row = |what: &str, day: &str, amount| {
        (
            what.to_string(),
            day.to_string(),
            amount,
            "from what they owed".to_string(),
        )
    };
    let mut march = came(&p, "2027-03");
    march.sort();
    assert_eq!(
        march,
        [
            row("Budi Contoh, trip", "2027-03-05", 100_000),
            row("Kopi Tiga, video", "2027-03-05", 200_000),
            row("Rina Contoh, foto nikah", "2027-03-05", 500_000),
        ]
    );
    assert_eq!(
        came(&p, "2027-02"),
        [row("Rina Contoh, foto nikah", "2027-02-27", 400_000)]
    );
    // Taken back within ten minutes: gone from the page.
    p.post("/promises/promise-1", json!({"take_back": 1}));
    assert_eq!(came(&p, "2027-03").len(), 2);
}

#[test]
fn rent_written_down_twice_is_two_rows_that_say_which_is_which() {
    let p = Program::new(false);
    p.set_up();
    on(&p, 3);
    p.add("Dewi Contoh", 4, 900_000);
    p.add("Budi Contoh", 4, 500_000);
    p.post("/promises", json!({"person": "K01", "what": "sewa Maret", "kind": "rent", "amount": 900_000, "due": "2027-03-04"}));
    on(&p, 5);
    for k in ["K01", "K02"] {
        p.post(&format!("/people/{k}"), json!({"last_paid": true}));
    }
    // One of the two alone: nothing to tell apart.
    assert!(came(&p, "2027-03").iter().all(|r| r.3.is_empty()));
    p.post("/promises/promise-1", json!({"came": 900_000}));
    let all = came(&p, "2027-03");
    let words: Vec<(&str, &str)> = all.iter().map(|r| (r.0.as_str(), r.3.as_str())).collect();
    assert_eq!(all.len(), 3);
    assert!(words.contains(&("Dewi Contoh, sewa Maret", "from what they owed")));
    assert!(words.contains(&("Dewi Contoh", "marked as paid under People")));
    assert!(words.contains(&("Budi Contoh", "")));
}
