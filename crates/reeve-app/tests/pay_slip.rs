//! T-DP-973: a slip for each person, for the owner's eyes only. It shows the base, each line with its
//! reason, the pay and the words that nothing was checked against the law. Nothing sends it, and it
//! is in no receipt. Reeve pays nothing.

mod common;

use common::{Program, CODE};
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
    let l = |k: &str, a: u64, r: &str| json!({"add_line": {"kind": k, "amount": a, "reason": r}});
    p.post("/pay/advances", json!({"person": "pay-1", "amount": 300_000, "reason": "Advance of the 8th", "date": "2027-03-08"}));
    p.post(
        &format!("{M}pay-1"),
        json!({"mode": {"kind": "daily", "rate": 90_000, "halves": 52}}),
    );
    p.post(&format!("{M}pay-1"), l("bonus", 150_000, "Wedding weekend"));
    p.post(
        &format!("{M}pay-1"),
        l("advance", 300_000, "Advance of the 8th"),
    );
    p
}

#[test]
fn the_slip_has_the_base_each_line_with_its_reason_and_the_pay() {
    let p = program();
    let slip = p.get("/pay/2027-03/slip/pay-1");
    assert_eq!(slip["name"], "Dewi");
    assert_eq!(slip["state"], "draft");
    assert_eq!(slip["pay_text"], "Rp2,190,000");
    let lines = slip["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["sign"], "+");
    assert_eq!(lines[0]["reason"], "Wedding weekend");
    assert_eq!(lines[1]["sign"], "-");
    let text = slip["text"].as_str().unwrap();
    for part in [
        "Dewi",
        "Rp2,340,000",
        "Rp150,000",
        "Wedding weekend",
        "Rp300,000",
        "Rp2,190,000",
        "Draft",
    ] {
        assert!(text.contains(part), "{part} missing in {text}");
    }
    assert!(
        text.contains("Not checked against minimum wage, social insurance or tax"),
        "{text}"
    );
    assert!(text.contains("does not send"), "{text}");
}

#[test]
fn after_the_yes_the_slip_is_final_and_the_slip_alone_makes_no_receipt() {
    let p = program();
    let before = p.get("/receipts").to_string();
    let _ = p.get("/pay/2027-03/slip/pay-1");
    assert_eq!(
        p.get("/receipts").to_string(),
        before,
        "a slip made a receipt"
    );
    let hash = p.get("/pay/2027-03")["hash"].as_str().unwrap().to_string();
    p.post(
        "/pay/2027-03/approve",
        json!({"hash": hash, "owner_code": CODE}),
    );
    let slip = p.get("/pay/2027-03/slip/pay-1");
    assert_eq!(slip["state"], "approved");
    assert!(!slip["text"].as_str().unwrap().contains("Draft"));
}

#[test]
fn a_slip_is_in_no_other_place() {
    let p = program();
    let slip = p.get("/pay/2027-03/slip/pay-1");
    let text = slip["text"].as_str().unwrap().to_string();
    for path in [
        "/status",
        "/home",
        "/chat",
        "/receipts",
        "/decisions",
        "/lists",
        "/bills",
        "/page",
        "/pay/2027-03",
    ] {
        let seen: Value = p.get(path);
        let s = seen.to_string();
        assert!(
            !s.contains(&text.replace('\n', "\\n")),
            "the slip text is in {path}"
        );
        assert!(!s.contains("eyes only"), "the slip words are in {path}");
    }
    // The chat and the receipts hold no name and no sum of it either.
    for path in ["/chat", "/receipts", "/home"] {
        let s = p.get(path).to_string();
        for bad in ["Wedding weekend", "2,190,000", "2190000"] {
            assert!(!s.contains(bad), "{bad} is in {path}");
        }
    }
}

#[test]
fn a_slip_for_nobody_or_for_a_wrong_address_is_not_here() {
    let p = program();
    for path in [
        "/pay/2027-03/slip/pay-9",
        "/pay/2027-03/slip",
        "/pay/2027-03/slip/pay-1/more",
        "/pay/2027-03/other/pay-1",
    ] {
        let (status, _) = p.call(
            reeve_app::web::Method::Get,
            path,
            reeve_app::api::Tongue::En,
            Value::Null,
        );
        assert_eq!(status, 404, "{path}");
    }
}

#[test]
fn nothing_but_a_get_can_ask_for_a_slip() {
    let p = program();
    let (status, _) = p.refused("/pay/2027-03/slip/pay-1", json!({}));
    assert!(status == 404 || status == 400, "{status}");
}

#[test]
fn a_person_whose_figures_do_not_hold_has_no_slip() {
    let p = program();
    assert_eq!(p.call_get("/pay/2027-03/slip/pay-1").0, 200);
    // The advance goes off the list while the line still takes it off the pay.
    p.post("/pay/advances/1", json!({"remove": true}));
    assert!(p.get("/pay/2027-03")["people"][0]["fault"].is_string());
    let (status, body) = p.call_get("/pay/2027-03/slip/pay-1");
    assert_ne!(status, 200, "{body}");
    assert!(body.to_string().contains("No slip yet"), "{body}");
}
