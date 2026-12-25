//! An advance is taken off once. What a month took when it was approved stays reserved, also when
//! somebody else's pay changes and the month is a draft again, until a new yes replaces it. A paid
//! person stays paid. Over all months, what was taken off is never more than what was given.

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// Sunday 28 March 2027, 09:00 in Jakarta.
const DAY28: u64 = 1_806_199_200;

fn program(people: &[(&str, u64)]) -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(DAY28, Ordering::SeqCst);
    for (name, n) in people {
        p.post("/lists/pay", json!({"name": name, "number": n}));
    }
    p
}

fn hash(p: &Program, month: &str) -> String {
    p.get(&format!("/pay/{month}"))["hash"]
        .as_str()
        .unwrap()
        .to_string()
}

fn yes(p: &Program, month: &str) -> (u16, Value) {
    p.call_post(
        &format!("/pay/{month}/approve"),
        json!({"hash": hash(p, month), "owner_code": CODE}),
    )
}

fn line(p: &Program, month: &str, who: &str, kind: &str, amount: u64) -> (u16, Value) {
    p.call_post(
        &format!("/pay/{month}/person/{who}"),
        json!({"add_line": {"kind": kind, "amount": amount, "reason": "Kasbon"}}),
    )
}

fn reopen(p: &Program, month: &str) -> (u16, Value) {
    p.call_post(
        &format!("/pay/{month}/reopen"),
        json!({"owner_code": CODE}),
    )
}

fn row(p: &Program, month: &str, who: usize) -> Value {
    p.get(&format!("/pay/{month}"))["people"][who].clone()
}

#[test]
fn an_advance_taken_in_december_is_not_taken_again_in_january() {
    let p = program(&[("Sari", 2_600_000), ("Joko", 1_800_000)]);
    p.post(
        "/pay/advances",
        json!({"person": "pay-1", "amount": 400_000, "reason": "Kasbon", "date": "2027-03-10"}),
    );
    assert_eq!(line(&p, "2027-03", "pay-1", "advance", 400_000).0, 200);
    assert_eq!(yes(&p, "2027-03").0, 200);
    assert_eq!(
        p.call_post("/pay/2027-03/paid/pay-1", json!({"paid": true}))
            .0,
        200
    );
    // Somebody was paid, so March stays as it is: no change, and no opening it again.
    assert_ne!(line(&p, "2027-03", "pay-2", "bonus", 5_000).0, 200);
    assert_ne!(reopen(&p, "2027-03").0, 200);
    assert_eq!(p.get("/pay/2027-03")["state"], "approved");
    // What was taken for Sari stays taken: April has nothing of it to use.
    assert_eq!(row(&p, "2027-04", 0)["advance_open_text"], "Rp0");
    line(&p, "2027-04", "pay-1", "advance", 400_000);
    let april = row(&p, "2027-04", 0);
    assert_eq!(april["taken_off_text"], "Rp0", "{april}");
    // March takes the same 400,000, once, and a yes again changes nothing.
    assert_eq!(yes(&p, "2027-03").0, 200);
    let march = row(&p, "2027-03", 0);
    assert_eq!(
        (march["taken_off_text"].as_str(), march["pay_text"].as_str()),
        (Some("Rp400,000"), Some("Rp2,200,000"))
    );
    assert_eq!(row(&p, "2027-04", 0)["pay_text"], "Rp2,600,000");
    // The slip of a paid person says so.
    let slip = p.get("/pay/2027-03/slip/pay-1");
    assert_eq!(slip["state"], "approved");
    assert_eq!(slip["paid_on"], "2027-03-28");
    let text = slip["text"].as_str().unwrap();
    assert!(
        text.contains("Marked as paid on 28 March 2027") && !text.contains("Draft"),
        "{text}"
    );
}

#[test]
fn a_month_that_took_an_advance_keeps_it_reserved_until_a_new_yes_replaces_it() {
    let p = program(&[("Sari", 2_600_000), ("Joko", 1_800_000)]);
    p.post(
        "/pay/advances",
        json!({"person": "pay-1", "amount": 400_000, "reason": "Kasbon", "date": "2027-03-10"}),
    );
    line(&p, "2027-03", "pay-1", "advance", 400_000);
    yes(&p, "2027-03");
    // Sari is not paid yet and the owner opens the month again on purpose: still reserved, April
    // cannot use it.
    assert_eq!(reopen(&p, "2027-03").0, 200);
    assert_eq!(p.get("/pay/2027-03")["state"], "draft");
    line(&p, "2027-03", "pay-2", "bonus", 5_000);
    assert_eq!(row(&p, "2027-04", 0)["advance_open_text"], "Rp0");
    // The advance cannot be taken off the list while it is reserved.
    let (status, _) = p.call_post("/pay/advances/1", json!({"remove": true}));
    assert_ne!(status, 200);
}

#[test]
fn what_a_later_month_has_taken_is_not_open_in_an_earlier_one() {
    let p = program(&[("Sari", 2_600_000)]);
    p.post(
        "/pay/advances",
        json!({"person": "pay-1", "amount": 400_000, "reason": "Kasbon", "date": "2027-02-10"}),
    );
    line(&p, "2027-03", "pay-1", "advance", 400_000);
    assert_eq!(yes(&p, "2027-03").0, 200);
    // February is earlier and the money was given in it, but March has it already.
    assert_eq!(row(&p, "2027-02", 0)["advance_open_text"], "Rp0");
}

/// What the program has kept: the months with what they took, and the advances given.
fn kept(p: &Program) -> Value {
    // The first line is a header; the state is the line after it.
    let text = std::fs::read_to_string(p.folder.join("state.json")).unwrap();
    let state = text.lines().filter(|l| !l.is_empty()).nth(1).unwrap();
    serde_json::from_str::<Value>(state).unwrap()["pay"].clone()
}

fn check_all(p: &Program, seed: u64, step: usize, said: &str) -> (usize, i64) {
    let book = kept(p);
    let none = Vec::new();
    let months = book["months"].as_array().unwrap_or(&none);
    let advances = book["advances"].as_array().unwrap_or(&none);
    let given_by = |who: &str, end: &str| -> i64 {
        advances
            .iter()
            .filter(|a| a["person"] == who)
            .filter(|a| {
                let d = &a["day"];
                format!(
                    "{:04}-{:02}",
                    d["year"].as_i64().unwrap(),
                    d["month"].as_i64().unwrap()
                )
                .as_str()
                    <= end
            })
            .map(|a| a["amount"].as_i64().unwrap())
            .sum()
    };
    for who in ["pay-1", "pay-2", "pay-3"] {
        let mut sum = 0;
        let mut sorted: Vec<&Value> = months.iter().collect();
        sorted.sort_by_key(|m| m["month"].as_str().unwrap().to_string());
        for m in sorted {
            sum += m["advance_taken"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|t| t[0] == who)
                .map(|t| t[1].as_i64().unwrap())
                .sum::<i64>();
            let end = m["month"].as_str().unwrap();
            assert!(
                sum <= given_by(who, end),
                "seed {seed} step {step} ({said}): {who} had {sum} taken off by {end}, given {} {book}",
                given_by(who, end)
            );
        }
    }
    let approved = months.iter().filter(|m| !m["approved"].is_null()).count();
    let taken: i64 = months
        .iter()
        .flat_map(|m| m["advance_taken"].as_array().unwrap().iter())
        .map(|t| t[1].as_i64().unwrap())
        .sum();
    // A month that was approved is still what it was approved with.
    for m in months.iter().filter(|m| !m["approved"].is_null()) {
        let key = m["month"].as_str().unwrap();
        assert_eq!(
            m["approved"]["hash"].as_str().unwrap(),
            hash(p, key),
            "seed {seed} step {step} ({said}): {key} was approved and is not what it was"
        );
    }
    (approved, taken)
}

#[test]
fn over_random_orders_never_more_is_taken_off_than_was_given() {
    let months = ["2027-02", "2027-03"];
    let people = ["pay-1", "pay-2", "pay-3"];
    let (mut approved_seen, mut taken_seen) = (0, 0);
    for seed in 1..=40u64 {
        let p = program(&[
            ("Sari", 2_000_000),
            ("Joko", 2_000_000),
            ("Rina", 2_000_000),
        ]);
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n as u64) as usize
        };
        for step in 0..40 {
            let (month, who) = (months[next(2)], people[next(3)]);
            let said = match next(7) {
                0 => {
                    let day = format!("{month}-{:02}", 1 + next(27));
                    p.call_post("/pay/advances", json!({"person": who, "amount": 50_000 * (1 + next(6)), "reason": "Kasbon", "date": day}));
                    format!("advance {who} {day}")
                }
                1 | 2 => {
                    line(&p, month, who, "advance", 100_000 * (1 + next(5)) as u64);
                    format!("take off {who} {month}")
                }
                3 => {
                    yes(&p, month);
                    format!("yes {month}")
                }
                4 => {
                    p.call_post(&format!("/pay/{month}/paid/{who}"), json!({"paid": true}));
                    format!("paid {who} {month}")
                }
                5 => {
                    p.call_post(&format!("/pay/{month}/paid/{who}"), json!({"paid": false}));
                    format!("take back {who} {month}")
                }
                _ => {
                    line(&p, month, who, "bonus", 5_000);
                    format!("colleague {who} {month}")
                }
            };
            let (a, t) = check_all(&p, seed, step, &said);
            approved_seen += a;
            taken_seen += t;
        }
    }
    // The runs did something: months were approved and advances were taken off.
    assert!(
        approved_seen > 50 && taken_seen > 0,
        "{approved_seen} {taken_seen}"
    );
}
