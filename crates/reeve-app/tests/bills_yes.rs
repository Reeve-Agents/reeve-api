//! T-CT-970: the owner's yes to the list of the week needs the owner code, names exactly the list
//! she looked at, and pays nothing. A payment that is not on the list she approved is shown as such.

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// Tuesday 16 March 2027, 09:00 in Jakarta.
const TUESDAY: u64 = 1_805_162_400;
const DAY: u64 = 86_400;

const DAY3: &str = "Supplier: Toko Makmur\nNumber: M-0412\nDate: 2027-03-03\nDue: 2027-03-17\nFlour; 4 sack; 350.000";
const EGGS: &str =
    "Supplier: Pak Joko\nNumber: J-88\nDate: 2027-03-08\nDue: 2027-03-22\nEggs; 12,5 kg; 28.000";
const EGGS_LATER: &str =
    "Supplier: Pak Joko\nNumber: J-90\nDate: 2027-03-10\nDue: 2027-03-21\nEggs; 1 kg; 28.000";
const GAS: &str = "Supplier: Agen Gas Barokah\nNumber: G-7\nDate: 2027-03-12\nDue: 2027-03-26\nGas; 3 tube; 22.000";
const FAR: &str = "Supplier: Agen Gas Barokah\nNumber: G-9\nDate: 2027-03-12\nDue: 2027-03-28\nGas; 3 tube; 22.000";

fn program(bills: &[&str]) -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(TUESDAY, Ordering::SeqCst);
    for text in bills {
        p.post("/bills", json!({ "text": text }));
    }
    p
}

fn hash(p: &Program) -> String {
    p.get("/bills/week")["list_hash"]
        .as_str()
        .unwrap()
        .to_string()
}

fn yes(p: &Program, hash: &str) -> Value {
    p.post(
        "/bills/week/approve",
        json!({"list_hash": hash, "owner_code": CODE}),
    )
}

fn said_yes(p: &Program) -> usize {
    p.get("/receipts")
        .to_string()
        .matches("You said yes to the list of bills")
        .count()
}

#[test]
fn one_bill_is_said_as_one_bill() {
    let p = program(&[DAY3]);
    assert_eq!(
        yes(&p, &hash(&p))["message"],
        "Yes, written down: Rp1,400,000 for 1 bill. Reeve pays nothing. You pay, and tell Reeve."
    );
}

#[test]
fn the_yes_needs_the_owner_code_and_pays_nothing() {
    let mut p = program(&[DAY3, EGGS, GAS]);
    let h = hash(&p);
    assert_eq!(p.get("/bills/week")["approved"], false);
    let (status, why) = p.refused("/bills/week/approve", json!({"list_hash": h}));
    assert_eq!(status, 403, "{why}");
    assert!(why.contains("owner code"), "{why}");
    let (_, why) = p.refused(
        "/bills/week/approve",
        json!({"list_hash": h, "owner_code": "111111"}),
    );
    assert!(why.contains("not your owner code"), "{why}");
    assert_eq!(said_yes(&p), 0);
    let done = yes(&p, &h);
    assert_eq!(
        done["message"],
        "Yes, written down: Rp1,750,000 for 2 bills. Reeve pays nothing. You pay, and tell Reeve."
    );
    assert_eq!(p.get("/bills/week")["approved"], true);
    assert_eq!(said_yes(&p), 1);
    p.restart();
    assert_eq!(
        p.get("/bills/week")["approved"],
        true,
        "the yes is still there after a restart"
    );
    // Nothing was paid by it.
    for bill in p.get("/bills")["bills"].as_array().unwrap() {
        assert_eq!(bill["state"], "open");
    }
    // The same list again is not a second yes. The code is asked first, as for the first one.
    let (status, _) = p.refused("/bills/week/approve", json!({"list_hash": h}));
    assert_eq!(status, 403);
    let again = p.post(
        "/bills/week/approve",
        json!({"list_hash": h, "owner_code": CODE}),
    );
    assert_eq!(again["message"], "You already said yes to this list.");
    assert_eq!(said_yes(&p), 1);
}

#[test]
fn a_list_that_changed_is_not_the_one_she_looked_at_and_a_new_bill_needs_a_new_yes() {
    let p = program(&[DAY3]);
    let old = hash(&p);
    p.post("/bills", json!({"text": EGGS}));
    let (status, why) = p.refused(
        "/bills/week/approve",
        json!({"list_hash": old, "owner_code": CODE}),
    );
    assert_eq!(status, 409, "{why}");
    assert!(why.contains("changed"), "{why}");
    assert_eq!(said_yes(&p), 0);
    yes(&p, &hash(&p));
    assert_eq!(p.get("/bills/week")["approved"], true);
    p.post("/bills", json!({"text": GAS}));
    assert_eq!(
        p.get("/bills/week")["approved"],
        true,
        "the gas is not due this week"
    );
    p.post("/bills/B002", json!({"pay": 1}));
    assert_eq!(
        p.get("/bills/week")["approved"],
        true,
        "a list that gets smaller keeps its yes"
    );
    // A bill that was not on it needs a new yes.
    p.post("/bills", json!({"text": EGGS_LATER}));
    assert_eq!(
        p.get("/bills/week")["approved"],
        false,
        "a new bill needs a new yes"
    );
    // Nothing to say yes to.
    let p = program(&[GAS]);
    let (status, _) = p.refused(
        "/bills/week/approve",
        json!({"list_hash": hash(&p), "owner_code": CODE}),
    );
    assert_eq!(status, 422);
}

#[test]
fn a_payment_that_is_not_on_the_approved_list_is_shown_as_outside_it() {
    let mut p = program(&[DAY3, EGGS, GAS]);
    // Before a yes there is no list to be outside of.
    p.post("/bills/B003", json!({"pay": 1_000}));
    yes(&p, &hash(&p));
    p.post("/bills/B001", json!({"pay": 1_400_000}));
    p.post("/bills/B003", json!({"pay": 2_000}));
    p.restart();
    let list = p.get("/bills");
    let outside = |n: usize, k: usize| list["bills"][n]["payments"][k]["outside_list"].clone();
    assert_eq!(outside(0, 0), false);
    assert_eq!(outside(2, 0), false);
    assert_eq!(outside(2, 1), true);
}

#[test]
fn the_receipt_of_the_yes_holds_no_name_and_no_sum() {
    let p = program(&[DAY3, EGGS]);
    yes(&p, &hash(&p));
    let receipts = p.get("/receipts").to_string();
    for word in ["Makmur", "Joko", "1,750,000", "1750000", "1.750.000"] {
        assert!(!receipts.contains(word), "{word} is in the receipts");
    }
}

#[test]
fn the_home_screen_asks_on_mondays_and_when_a_bill_is_near_or_late() {
    let p = program(&[DAY3, EGGS]);
    let card = p.get("/home")["bills_due"].clone();
    assert_eq!(card["count"], 2);
    assert_eq!(
        card["text"],
        "2 bills are due by 22 March, Rp1,750,000 together. Reeve pays nothing: you pay, and tell it."
    );
    assert_eq!(card["approved"], false);
    yes(&p, &hash(&p));
    assert_eq!(p.get("/home")["bills_due"]["approved"], true);
    // A bill that is far off on a Tuesday: no card. On Monday: a card. Three days before: a card.
    let p = program(&[FAR]);
    assert_eq!(p.get("/home")["bills_due"], Value::Null);
    p.clock.store(TUESDAY + 6 * DAY, Ordering::SeqCst);
    assert_eq!(p.get("/home")["bills_due"]["count"], 1);
    p.clock.store(TUESDAY + 7 * DAY, Ordering::SeqCst);
    assert_eq!(
        p.get("/home")["bills_due"],
        Value::Null,
        "Tuesday, and the bill is not near"
    );
    p.clock.store(TUESDAY + 10 * DAY, Ordering::SeqCst);
    assert_eq!(p.get("/home")["bills_due"]["count"], 1, "near the due day");
    // Nothing open: no card.
    p.post("/bills/B001", json!({"pay": 66_000}));
    assert_eq!(p.get("/home")["bills_due"], Value::Null);
}

#[test]
fn paying_from_the_approved_list_does_not_ask_for_the_code_again() {
    let p = program(&[]);
    let two = |name: &str, number: &str, price: &str| {
        format!("Supplier: {name}\nNumber: {number}\nDate: 2027-03-10\nDue: 2027-03-18\nThing; 1; {price}")
    };
    p.post("/bills", json!({"text": two("Toko A", "A-1", "300.000")}));
    p.post("/bills", json!({"text": two("Toko B", "B-1", "200.000")}));
    yes(&p, &hash(&p));
    assert_eq!(p.get("/home")["bills_due"]["approved"], true);
    // A first part, the second one paid off, a rest: still the list she said yes to.
    p.post("/bills/B001", json!({"pay": 50_000}));
    assert_eq!(p.get("/bills/week")["approved"], true);
    assert_eq!(p.get("/home")["bills_due"]["approved"], true);
    p.post("/bills/B002", json!({"pay": 200_000}));
    assert_eq!(p.get("/bills/week")["approved"], true);
    // Taken back, it is the same as it was, and not above it.
    p.post("/bills/B002", json!({"take_back": 1}));
    assert_eq!(p.get("/bills/week")["approved"], true);
    // Everything paid: nothing is left to approve.
    p.post("/bills/B001", json!({"pay": 250_000}));
    p.post("/bills/B002", json!({"pay": 200_000}));
    assert_eq!(p.get("/bills/week")["approved"], false);
    assert_eq!(p.get("/home")["bills_due"], Value::Null);
}
