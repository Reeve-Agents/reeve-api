//! T-PL-971: the pay of a month from the pay list, with days in halves, lines with reasons and the
//! advances that were given. Reeve pays nothing; the figures are the owner's to look at.

mod common;

use common::Program;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// Sunday 28 March 2027, 09:00 in Jakarta.
const DAY28: u64 = 1_806_199_200;
const M: &str = "/pay/2027-03/person/";

fn program() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(DAY28, Ordering::SeqCst);
    for (name, n) in [("Dewi", 2_340_000), ("Budi", 1_500_000), ("Rina", 400_000)] {
        p.post("/lists/pay", json!({"name": name, "number": n}));
    }
    p
}

fn line(kind: &str, amount: u64, reason: &str) -> Value {
    json!({"add_line": {"kind": kind, "amount": amount, "reason": reason}})
}

fn story(p: &Program) {
    p.post("/pay/advances", json!({"person": "pay-1", "amount": 300_000, "reason": "Advance of the 8th", "date": "2027-03-08"}));
    p.post("/pay/advances", json!({"person": "pay-3", "amount": 600_000, "reason": "Advance of the 14th", "date": "2027-03-14"}));
    p.post(
        &format!("{M}pay-1"),
        json!({"mode": {"kind": "daily", "rate": 90_000, "halves": 52}}),
    );
    p.post(
        &format!("{M}pay-1"),
        line("bonus", 150_000, "Wedding weekend"),
    );
    p.post(
        &format!("{M}pay-1"),
        line("advance", 300_000, "Advance of the 8th"),
    );
    p.post(
        &format!("{M}pay-2"),
        json!({"mode": {"kind": "daily", "rate": 83_333, "halves": 37}}),
    );
    p.post(
        &format!("{M}pay-2"),
        line("cut", 25_000, "Left early on the 12th, agreed"),
    );
    p.post(
        &format!("{M}pay-3"),
        json!({"mode": {"kind": "daily", "rate": 80_000, "halves": 10}}),
    );
    p.post(
        &format!("{M}pay-3"),
        line("advance", 600_000, "Advance of the 14th"),
    );
}

#[test]
fn without_anything_set_everybody_gets_the_amount_of_the_pay_list() {
    let p = program();
    let v = p.get("/pay/2027-03");
    assert_eq!(v["month_text"], "March 2027");
    assert_eq!(v["state"], "draft");
    assert_eq!(v["people"].as_array().unwrap().len(), 3);
    assert_eq!(
        v["people"][0]["mode"],
        json!({"kind": "fixed", "amount": 2_340_000})
    );
    assert_eq!(v["totals"]["pay_text"], "Rp4,240,000");
    assert_eq!(v["ready"], true);
    assert!(v["says"].as_str().unwrap().contains("Reeve pays nothing"));
    assert!(v["says"]
        .as_str()
        .unwrap()
        .contains("not checked against minimum wage"));
}

#[test]
fn the_month_of_the_plan_comes_out_as_its_table() {
    let p = program();
    story(&p);
    let v = p.get("/pay/2027-03");
    let rows: Vec<(String, String, String)> = v["people"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["base_text"].as_str().unwrap().to_string(),
                r["pay_text"].as_str().unwrap().to_string(),
                r["advance_open_after_text"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("Rp2,340,000".into(), "Rp2,190,000".into(), "Rp0".into()),
            ("Rp1,541,661".into(), "Rp1,516,661".into(), "Rp0".into()),
            ("Rp400,000".into(), "Rp0".into(), "Rp200,000".into()),
        ]
    );
    assert_eq!(v["people"][2]["advance_clipped"], true);
    assert_eq!(v["people"][1]["days_text"], "18.5 days");
    let t = &v["totals"];
    assert_eq!(
        (
            t["base_text"].as_str(),
            t["extra_text"].as_str(),
            t["taken_off_text"].as_str(),
            t["pay"].as_i64(),
            t["advance_open_text"].as_str()
        ),
        (
            Some("Rp4,281,661"),
            Some("Rp150,000"),
            Some("Rp725,000"),
            Some(3_706_661),
            Some("Rp200,000")
        )
    );
    // The same in Indonesian, with the days written with a comma.
    let id = p
        .call(
            reeve_app::web::Method::Get,
            "/pay/2027-03",
            reeve_app::api::Tongue::Id,
            Value::Null,
        )
        .1;
    assert_eq!(id["people"][1]["days_text"], "18,5 hari");
    assert_eq!(id["totals"]["pay_text"], "Rp3.706.661");
}

#[test]
fn nothing_is_kept_that_would_leave_a_pay_that_cannot_be_made() {
    let p = program();
    story(&p);
    let before = p.get("/pay/2027-03");
    for (id, body, why) in [
        (
            "pay-3",
            line("cut", 400_001, "Too much"),
            "more than the Rp400,000 earned",
        ),
        (
            "pay-3",
            line("advance", 1, "More than given"),
            "of advances is open",
        ),
        ("pay-2", line("cut", 1_000, "ab"), "reason of 3 to 120"),
        ("pay-2", line("cut", 0, "No amount"), "at least Rp1"),
        ("pay-2", line("gift", 1_000, "Not a kind"), "bonus, a cut"),
        (
            "pay-2",
            json!({"mode": {"kind": "daily", "rate": 83_333, "halves": 63}}),
            "31 days at most",
        ),
        (
            "pay-2",
            json!({"mode": {"kind": "daily", "rate": 0, "halves": 2}}),
            "at least Rp1",
        ),
        ("pay-2", json!({}), "one thing at a time"),
        (
            "pay-2",
            json!({"remove_line": 0, "mode": {"kind": "fixed", "amount": 5}}),
            "one thing at a time",
        ),
    ] {
        let (status, said) = p.refused(&format!("{M}{id}"), body);
        assert_eq!(status, 422, "{said}");
        assert!(
            said.to_lowercase().contains(&why.to_lowercase()),
            "{why}: {said}"
        );
    }
    assert_eq!(
        p.call_post(&format!("{M}pay-9"), line("bonus", 1, "Nobody"))
            .0,
        404
    );
    assert_eq!(
        p.call_post("/pay/2027-13/person/pay-1", line("bonus", 1, "Month"))
            .0,
        422
    );
    assert_eq!(
        p.get("/pay/2027-03"),
        before,
        "a refused call changes nothing"
    );
    // A line is taken away by its place.
    p.post(&format!("{M}pay-2"), json!({"remove_line": 0}));
    assert_eq!(
        p.get("/pay/2027-03")["people"][1]["pay_text"],
        "Rp1,541,661"
    );
    assert_eq!(
        p.call_post(&format!("{M}pay-2"), json!({"remove_line": 0}))
            .0,
        404
    );
}

#[test]
fn an_advance_counts_from_its_day_and_leaves_a_receipt_without_a_name() {
    let p = program();
    let given = p.post(
        "/pay/advances",
        json!({"person": "pay-1", "amount": 300_000, "reason": "Advance of the 8th", "date": "2027-03-08"}),
    );
    assert!(given["message"]
        .as_str()
        .unwrap()
        .contains("on the day you gave it"));
    // An advance of April is not open in March.
    p.clock.store(DAY28 + 20 * 86_400, Ordering::SeqCst);
    p.post(
        "/pay/advances",
        json!({"person": "pay-1", "amount": 50_000, "reason": "Advance of April"}),
    );
    let march = p.get("/pay/2027-03");
    assert_eq!(march["people"][0]["advance_open_text"], "Rp300,000");
    assert_eq!(march["advances"].as_array().unwrap().len(), 1);
    let april = p.get("/pay/2027-04");
    assert_eq!(april["people"][0]["advance_open_text"], "Rp350,000");
    assert_eq!(april["advances"][1]["date"], "2027-04-17");
    // Refused: in the future, nobody, no reason, no amount.
    for body in [
        json!({"person": "pay-1", "amount": 1_000, "reason": "Tomorrow", "date": "2027-12-31"}),
        json!({"person": "pay-9", "amount": 1_000, "reason": "Nobody"}),
        json!({"person": "pay-1", "amount": 1_000, "reason": "x"}),
        json!({"person": "pay-1", "amount": 0, "reason": "Nothing"}),
    ] {
        assert_ne!(p.call_post("/pay/advances", body).0, 200);
    }
    // It comes off the list again, and an id is never given twice.
    p.post("/pay/advances/2", json!({"remove": true}));
    assert_eq!(
        p.get("/pay/2027-04")["advances"].as_array().unwrap().len(),
        1
    );
    p.post(
        "/pay/advances",
        json!({"person": "pay-2", "amount": 10_000, "reason": "Small"}),
    );
    assert_eq!(p.get("/pay/2027-04")["advances"][1]["id"], 3);
    assert_eq!(
        p.call_post("/pay/advances/2", json!({"remove": true})).0,
        404
    );
    let receipts = p.get("/receipts").to_string();
    assert!(
        receipts.contains("money you gave to a person"),
        "{receipts}"
    );
    for word in ["Dewi", "Rina", "300000", "300,000", "Advance of the 8th"] {
        assert!(!receipts.contains(word), "{word} is in the receipts");
    }
}

#[test]
fn the_pay_and_the_advances_are_still_there_after_a_restart() {
    let mut p = program();
    story(&p);
    let before = p.get("/pay/2027-03");
    p.restart();
    assert_eq!(p.get("/pay/2027-03"), before);
    // The list changes after the draft: a person who has no mode of their own follows the list.
    p.post("/lists/pay/pay-2", json!({"number": 1_600_000}));
    let v = p.get("/pay/2027-03");
    assert_eq!(
        v["people"][1]["mode"]["kind"], "daily",
        "a mode that was set stays"
    );
}

/// The plan says at most 60 people in a pay month, and the owner reads it at the 61st.
#[test]
fn the_pay_list_holds_sixty_people_and_says_so() {
    let p = Program::new(false);
    p.set_up();
    let add = |n: usize| {
        let row = json!({"name": format!("Orang {}", "a".repeat(n % 30 + 1) + &"b".repeat(n / 30)), "number": 1_000_000});
        p.call_post("/lists/pay", row)
    };
    for n in 0..60 {
        assert_eq!(add(n).0, 200, "{n}");
    }
    let (status, no) = add(60);
    assert_eq!(status, 422);
    let words = no["error"]["message"].as_str().unwrap();
    assert!(words.contains("at most 60 people"), "{words}");
    let first = p.get("/lists")["lists"][1]["rows"][0]["id"].clone();
    // Somebody who left makes room for one more.
    let row = format!("/lists/pay/{}", first.as_str().unwrap());
    p.post(&row, json!({"remove": true}));
    assert_eq!(add(60).0, 200);
    assert_eq!(add(61).0, 422);
}
