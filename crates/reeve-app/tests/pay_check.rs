//! T-DP-972: the draft is computed twice. Where the two differ it is held: it says both pays and
//! cannot be approved. These months are the ones a mistake of the pay suite of the plan would
//! change, so with such a mistake in one computation a test here stops at "held".

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// Sunday 28 March 2027, 09:00 in Jakarta.
const DAY28: u64 = 1_806_199_200;

fn program() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(DAY28, Ordering::SeqCst);
    for (name, n) in [("Dewi", 2_340_000), ("Budi", 1_500_000), ("Rina", 400_000)] {
        p.post("/lists/pay", json!({"name": name, "number": n}));
    }
    p
}

/// The draft, when both computations agree. Where they do not, it must not take a yes.
fn agreed(p: &Program) -> Value {
    let view = p.get("/pay/2027-03");
    if view["check"]["agrees"] != true {
        assert_eq!(view["ready"], false);
        let body = json!({"hash": view["hash"], "owner_code": CODE});
        assert_eq!(p.call_post("/pay/2027-03/approve", body).0, 422);
        let said = view["people"].to_string();
        let words = "cannot make these figures agree";
        let total = view["check"]["second_total"] != view["totals"]["pay"];
        assert!(said.contains(words) || total, "{said}");
        panic!("held: the two differ");
    }
    assert_eq!(view["check"]["second_total"], view["totals"]["pay"]);
    view
}

fn set(p: &Program, id: &str, body: Value) -> u16 {
    p.call_post(&format!("/pay/2027-03/person/{id}"), body).0
}

fn line(kind: &str, amount: u64, reason: &str) -> Value {
    json!({"add_line": {"kind": kind, "amount": amount, "reason": reason}})
}

fn daily(rate: u64, halves: u32) -> Value {
    json!({"mode": {"kind": "daily", "rate": rate, "halves": halves}})
}

fn advance(p: &Program, id: &str, amount: u64) {
    let body =
        json!({"person": id, "amount": amount, "reason": "Advance in cash", "date": "2027-03-08"});
    p.post("/pay/advances", body);
}

#[test]
fn the_month_of_the_plan_agrees_and_takes_the_yes() {
    let p = program();
    advance(&p, "pay-1", 300_000);
    advance(&p, "pay-3", 600_000);
    for (id, body) in [
        ("pay-1", daily(90_000, 52)),
        ("pay-1", line("bonus", 150_000, "Wedding weekend")),
        ("pay-1", line("advance", 300_000, "Advance of the 8th")),
        ("pay-2", daily(83_333, 37)),
        ("pay-2", line("cut", 25_000, "Left early, agreed")),
        ("pay-3", daily(80_000, 10)),
        ("pay-3", line("advance", 600_000, "Advance of the 14th")),
    ] {
        assert_eq!(set(&p, id, body), 200);
    }
    let view = agreed(&p);
    assert_eq!(view["check"]["second_total"], 3_706_661);
    assert_eq!(view["ready"], true);
    let yes = json!({"hash": view["hash"], "owner_code": CODE});
    p.post("/pay/2027-03/approve", yes);
}

#[test]
fn corrections_and_a_fixed_amount_agree() {
    let p = program();
    set(
        &p,
        "pay-1",
        line("correction_adds", 70_000, "Short in February"),
    );
    set(
        &p,
        "pay-1",
        line("correction_takes_off", 20_000, "Twice in February"),
    );
    set(
        &p,
        "pay-2",
        json!({"mode": {"kind": "fixed", "amount": 1_000_001}}),
    );
    set(&p, "pay-3", daily(83_333, 1));
    let view = agreed(&p);
    assert_eq!(view["totals"]["pay"], 2_390_000 + 1_000_001 + 41_667);
}

#[test]
fn a_cut_above_what_was_earned_and_a_line_without_a_reason_never_get_through() {
    let p = program();
    if set(&p, "pay-3", line("cut", 500_000, "More than earned")) == 200 {
        agreed(&p);
    }
    for reason in ["", "ab"] {
        if set(&p, "pay-1", line("bonus", 1_000, reason)) == 200 {
            agreed(&p);
        }
    }
    let view = agreed(&p);
    assert_eq!(view["totals"]["pay"], 4_240_000);
}
