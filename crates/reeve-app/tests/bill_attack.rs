//! T-VF-971 (the attack on the bills and the pay): what the attack found and could be seen on the
//! real program. A crash between a receipt and the state, a yes said again without the code, a
//! number that was lost, a currency written with its amount, a part left out, a limit for one week.

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// Tuesday 16 March 2027, 09:00 in Jakarta.
const TUESDAY: u64 = 1_805_162_400;
const DAY: u64 = 86_400;

const FLOUR: &str = "Supplier: Toko Makmur\nNumber: M-0412\nDate: 2027-03-10\nDue: 2027-03-20\nFlour; 4 sack; 350.000";

fn program() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(TUESDAY, Ordering::SeqCst);
    p
}

fn lines(p: &Program) -> String {
    p.get("/home")["attention"].to_string()
}

#[test]
fn a_crash_between_the_receipt_and_the_state_is_said_once_and_not_left_unseen() {
    let mut p = program();
    p.post("/bills", json!({"text": FLOUR.replace("\\\n", "\n")}));
    p.tick();
    // The program stopped after the receipt of "paid" and before the state: the state is the old one.
    let before = std::fs::read(p.folder.join("state.json")).unwrap();
    p.post("/bills/B001", json!({"pay": 400_000}));
    let receipts = std::fs::read(p.folder.join("receipts.jsonl")).unwrap();
    p.off();
    std::fs::write(p.folder.join("state.json"), before).unwrap();
    std::fs::write(p.folder.join("receipts.jsonl"), receipts).unwrap();
    let _ = std::fs::remove_file(p.folder.join("state.previous.json"));
    p.restart();
    p.tick();
    assert!(lines(&p).contains("stopped in the middle"), "{}", lines(&p));
    // Said once: a second look and a restart do not say it again.
    p.tick();
    p.restart();
    p.tick();
    assert_eq!(lines(&p).matches("stopped in the middle").count(), 1);
}

#[test]
fn a_clean_run_never_says_it() {
    let mut p = program();
    p.post("/bills", json!({"text": FLOUR.replace("\\\n", "\n")}));
    p.post("/bills/B001", json!({"pay": 400_000}));
    p.tick();
    p.restart();
    p.tick();
    assert!(!lines(&p).contains("stopped in the middle"));
}

#[test]
fn a_yes_said_again_needs_the_code_as_the_first_one_did() {
    let p = program();
    p.post("/bills", json!({"text": FLOUR.replace("\\\n", "\n")}));
    let hash = p.get("/bills/week")["list_hash"]
        .as_str()
        .unwrap()
        .to_string();
    p.post(
        "/bills/week/approve",
        json!({"list_hash": hash, "owner_code": CODE}),
    );
    for body in [
        json!({"list_hash": hash}),
        json!({"list_hash": hash, "owner_code": "111111"}),
    ] {
        let (status, why) = p.refused("/bills/week/approve", body);
        assert!(status == 403 || status == 422, "{status} {why}");
        assert!(!why.contains("already said yes"), "{why}");
    }
    let again = p.post(
        "/bills/week/approve",
        json!({"list_hash": hash, "owner_code": CODE}),
    );
    assert_eq!(again["message"], "You already said yes to this list.");
}

#[test]
fn a_pay_yes_said_again_needs_the_code_too() {
    let p = program();
    p.post("/lists/pay", json!({"name": "Sari", "number": 2_000_000}));
    let hash = p.get("/pay/2027-03")["hash"].as_str().unwrap().to_string();
    p.post(
        "/pay/2027-03/approve",
        json!({"hash": hash, "owner_code": CODE}),
    );
    let (_, why) = p.refused("/pay/2027-03/approve", json!({"hash": hash}));
    assert!(!why.contains("already said yes"), "{why}");
}

#[test]
fn a_number_with_the_label_in_english_is_read_when_a_line_has_no_semicolons() {
    let p = program();
    for extra in ["Ongkir 15rb", "Diskon 75.000"] {
        let text = format!("Supplier: Toko Uji\nNumber: M-7\nDate: 2027-03-10\nDue: 2027-03-20\nFlour; 4 sack; 350.000; 1.400.000\n{extra}")
            .replace("\\\n", "\n");
        let r = p.post("/bills/read", json!({"text": text}));
        assert_eq!(r["parsed"]["number"], "M-7", "{extra}: {r}");
        let said: Vec<String> = r["unread"]
            .as_array()
            .unwrap()
            .iter()
            .map(|u| u["text"].as_str().unwrap().to_string())
            .collect();
        assert!(said.is_empty(), "{extra}: {said:?}");
    }
}

#[test]
fn a_currency_written_with_its_amount_is_said_as_not_rupiah() {
    let p = program();
    let head = "Supplier: A\nNumber: 1\nDate: 2027-03-10\nDue: 2027-03-20\n".replace("\\\n", "\n");
    for said in ["RM12", "USD12", "12usd", "$12", "SGD 12"] {
        let r = p.post(
            "/bills/read",
            json!({"text": format!("{head}Flour; 1; {said}")}),
        );
        let words = r["refusals"][0]["words"].as_str().unwrap_or_default();
        assert!(words.contains("not in rupiah"), "{said}: {r}");
    }
}

#[test]
fn a_bill_with_the_number_of_a_bill_in_parts_but_no_part_is_held() {
    let p = program();
    let part = FLOUR
        .replace("Number: M-0412", "Number: M-0412\nPart: 1 of 2")
        .replace("\\\n", "\n");
    assert_eq!(p.post("/bills", json!({"text": part}))["id"], "B001");
    let whole = FLOUR.replace("\\\n", "\n");
    let r = p.post("/bills/read", json!({"text": whole}));
    assert_eq!(r["held"], true, "{r}");
    assert_eq!(p.post("/bills", json!({"text": whole}))["id"], Value::Null);
}

#[test]
fn the_limit_of_a_week_is_for_that_week_only() {
    let p = program();
    p.post("/bills", json!({"text": FLOUR.replace("\\\n", "\n")}));
    p.post("/bills/week/limit", json!({"limit": 100_000}));
    assert_eq!(p.get("/bills/week")["limit"], 100_000);
    p.clock.fetch_add(6 * DAY, Ordering::SeqCst);
    assert_eq!(
        p.get("/bills/week")["limit"],
        100_000,
        "still the week it was set in"
    );
    p.clock.fetch_add(DAY, Ordering::SeqCst);
    assert_eq!(
        p.get("/bills/week")["limit"],
        Value::Null,
        "a week later it is gone"
    );
}

#[test]
fn a_bill_that_comes_to_nothing_after_its_discount_is_a_bill() {
    let p = program();
    let text = "Toko A\nGula 1 kg @1000\nDiskon 1000\ntempo 7 hari";
    let r = p.post("/bills/read", json!({"text": text}));
    let words = r.to_string();
    assert!(!words.contains("at least Rp1"), "{words}");
    assert_eq!(r["bill"]["total_text"], "Rp0", "{words}");
    // A discount that is more than the goods is still refused, once the lines are read.
    let r = p.post(
        "/bills/read",
        json!({"text": "Toko A\nGula 1 kg @1000\nDiskon 2000\ntempo 7 hari"}),
    );
    assert!(r["refusals"].to_string().contains("below Rp0"), "{r}");
}
