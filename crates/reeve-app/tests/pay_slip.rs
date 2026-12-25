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

/// The first amount after the label of a line of the slip, in rupiah.
fn amount(line: &str) -> i64 {
    let (_, after) = line.split_once(": Rp").unwrap_or_else(|| panic!("{line}"));
    let end = after
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',')
        .unwrap_or(after.len());
    after[..end].replace(['.', ','], "").parse().unwrap()
}

/// What a person who adds up the lines of the slip on paper gets, and the pay that stands there.
fn by_hand(text: &str) -> (i64, i64) {
    let (mut sum, mut pay) = (0, None);
    for (n, line) in text.lines().enumerate().skip(1) {
        match line {
            _ if n == 1 => sum += amount(line),
            l if l.starts_with("+ ") => sum += amount(l),
            l if l.starts_with("- ") => sum -= amount(l),
            l if pay.is_none() => pay = Some(amount(l)),
            _ => {}
        }
    }
    (sum, pay.unwrap())
}

fn slip_text(p: &Program, month: &str, id: &str, t: reeve_app::api::Tongue) -> String {
    let path = format!("/pay/{month}/slip/{id}");
    let (status, slip) = p.call(reeve_app::web::Method::Get, &path, t, Value::Null);
    assert_eq!(status, 200, "{slip}");
    slip["text"].as_str().unwrap().into()
}

#[test]
fn an_advance_line_says_what_was_taken_off_and_what_was_typed() {
    use reeve_app::api::Tongue::{En, Id};
    let p = program();
    for n in [600_000, 400_000, 200_000] {
        p.post("/pay/advances", json!({"person": "pay-3", "amount": n, "reason": "Cash", "date": "2027-03-14"}));
    }
    // She earned Rp500,000: the first advance is taken off first, then a part of the second.
    let l = |k: &str, a: u64, r: &str| json!({"add_line": {"kind": k, "amount": a, "reason": r}});
    for line in [
        l("bonus", 100_000, "Extra day"),
        l("advance", 300_000, "Kasbon 1"),
        l("advance", 400_000, "Kasbon 2"),
        l("advance", 200_000, "Kasbon 3"),
    ] {
        p.post(&format!("{M}pay-3"), line);
    }
    let text = slip_text(&p, "2027-03", "pay-3", Id);
    for line in [
        "- Kasbon dipotong: Rp300.000 (Kasbon 1)",
        "- Kasbon dipotong: Rp200.000 (dari Rp400.000, Kasbon 2)",
        "- Kasbon dipotong: Rp0 (dari Rp200.000, gajinya sudah habis, Kasbon 3)",
        "Gaji: Rp0",
    ] {
        assert!(text.lines().any(|l| l == line), "{line} missing in {text}");
    }
    let text = slip_text(&p, "2027-03", "pay-3", En);
    assert!(text.contains("- Advance taken off: Rp200,000 (of Rp400,000, Kasbon 2)"), "{text}");
    assert!(text.contains("Rp0 (of Rp200,000, the pay is used up, Kasbon 3)"), "{text}");
    // The card says the same, and the yes changes no line.
    let lines = || p.get("/pay/2027-03")["people"][2]["lines"].clone();
    let before = lines();
    assert_eq!(before[2]["amount_text"], "Rp200,000");
    assert_eq!(before[2]["typed_text"], "of Rp400,000");
    assert_eq!(before[1]["typed_text"], Value::Null);
    let hash = p.get("/pay/2027-03")["hash"].clone();
    p.post("/pay/2027-03/approve", json!({"hash": hash, "owner_code": CODE}));
    assert_eq!(lines(), before);
}

/// Months with random days, lines and advances: whoever adds up the slip on paper, in either
/// language, gets the pay that stands on it. Read from the text only, before and after the yes.
#[test]
fn on_every_slip_of_random_months_the_lines_add_up_to_the_pay() {
    use reeve_app::api::Tongue::{En, Id};
    let (mut slips, mut parts, mut nothing) = (0, 0, 0);
    for seed in 1..=25u64 {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x % n
        };
        let p = program();
        for month in ["2027-02", "2027-03"] {
            for id in ["pay-1", "pay-2", "pay-3"] {
                let path = format!("/pay/{month}/person/{id}");
                for n in 0..next(4) {
                    let date = format!("{month}-{:02}", 1 + n);
                    p.call_post("/pay/advances", json!({"person": id, "amount": 1 + next(900_000), "reason": "Cash", "date": date}));
                }
                let (rate, halves) = (1 + next(90_000), next(40));
                p.call_post(&path, json!({"mode": {"kind": "daily", "rate": rate, "halves": halves}}));
                for _ in 0..next(8) {
                    let kind = ["bonus", "cut", "advance", "advance", "advance"][next(5) as usize];
                    let most = if kind == "cut" { 60_000 } else { 500_000 };
                    let line = json!({"kind": kind, "amount": 1 + next(most), "reason": "For: Rp5.000 (a - b)"});
                    p.call_post(&path, json!({ "add_line": line }));
                }
            }
            let all = |said: &str| -> Vec<String> {
                let view = p.get(&format!("/pay/{month}"));
                assert_eq!(view["check"]["agrees"], true, "seed {seed} {said}: {view}");
                let fine = view["people"].as_array().unwrap().iter();
                let fine = fine.filter(|r| r["fault"].is_null());
                fine.flat_map(|r| {
                    let id = r["id"].as_str().unwrap();
                    [En, Id].map(|t| {
                        let text = slip_text(&p, month, id, t);
                        let (sum, pay) = by_hand(&text);
                        assert_eq!(sum, pay, "seed {seed} {said}: {text}");
                        text
                    })
                })
                .collect()
            };
            let texts = all("draft");
            slips += texts.len();
            parts += texts.iter().filter(|t| t.contains("(of Rp")).count();
            nothing += texts.iter().filter(|t| t.contains("the pay is used up")).count();
            let hash = p.get(&format!("/pay/{month}"))["hash"].clone();
            p.call_post(&format!("/pay/{month}/approve"), json!({"hash": hash, "owner_code": CODE}));
            all("after the yes");
        }
    }
    assert!(slips > 200 && parts > 20 && nothing > 5, "{slips} {parts} {nothing}");
}
