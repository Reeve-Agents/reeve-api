//! Auditor attacks on the running program (T-VF-951, and the audit of #347): a message the owner
//! said yes to that a pause holds past its ten minutes, and guessing the owner code. Every name is invented and the clock is
//! moved by the test.

mod common;

use common::{Program, CODE, MONDAY};
use serde_json::json;

const DAY: u64 = 86_400;

/// Approved, run on Friday at 08:00, and the owner said "send": the messages wait ten minutes.
fn said_yes() -> Program {
    let p = Program::new(false);
    p.approved(&[("Sari Contoh", 1, 1_500_000), ("Budi Contoh", 1, 1_250_000)]);
    p.wait(MONDAY + 4 * DAY - 3_600 - p.now());
    let card = p.only("send_messages");
    p.decide(&card, json!({"answer": "send"}));
    p
}

fn texts_from_us(p: &Program, alias: &str) -> usize {
    p.thread(alias)
        .iter()
        .filter(|(from, _)| from == "business")
        .count()
}

/// A pause: no time is promised, and the message can still be taken back.
#[test]
fn a_yes_during_a_pause_promises_no_time() {
    let p = Program::new(false);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    p.wait(MONDAY + 4 * DAY - 3_600 - p.now());
    p.post("/pause", json!({"on": true}));
    let card = p.only("send_messages");
    let done = p.decide(&card, json!({"answer": "send"}));
    let said = done["message"].as_str().unwrap_or_default().to_string();
    assert!(said.contains("paused"), "{done}");
}

/// Held by a pause past its ten minutes, the message has not left, and the owner can still take
/// it back.
#[test]
fn a_held_message_can_still_be_taken_back() {
    let p = said_yes();
    p.post("/pause", json!({"on": true}));
    p.wait(3_600);
    let home = p.get("/home");
    let id = home["leaving_soon"][0]["id"]
        .as_str()
        .expect("still listed");
    p.post(&format!("/undo/{id}"), json!({}));
    p.post("/pause", json!({"on": false, "owner_code": CODE}));
    p.wait(900);
    assert_eq!(texts_from_us(&p, "K01") + texts_from_us(&p, "K02"), 1);
}

/// Guessing does not start over because the program did.
#[test]
fn a_wrong_owner_code_still_counts_after_a_restart() {
    let mut p = Program::new(false);
    p.set_up();
    p.post("/pause", json!({"on": true}));
    for _ in 0..5 {
        p.refused("/pause", json!({"on": false, "owner_code": "135790"}));
        p.restart();
    }
    // Five wrong ones close it for a while, also for the right one.
    p.refused("/pause", json!({"on": false, "owner_code": CODE}));
    p.wait(300);
    p.post("/pause", json!({"on": false, "owner_code": CODE}));
}

/// Two automations of one kind, both kept: the first has sent, the program starts again, and the
/// second still sends nothing more that day.
#[test]
fn nobody_gets_two_reminders_on_one_day_because_the_program_started_again() {
    let mut p = Program::new(false);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    let words = "remind my tenants three days before the rent is due";
    let told = p.post("/tell", json!({"words": words, "pasted": null}));
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    p.post(&path, json!({"change": {"time": "10:00"}}));
    p.post(&path, json!({"answer": "keep_both"}));
    p.post(&path, json!({"this_is_it": true}));
    let card = p.only("approve_automation");
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    // Friday 08:00: the first one asks, and its message leaves.
    p.wait(MONDAY + 4 * DAY - 3_600 - p.now());
    let card = p.only("send_messages");
    p.decide(&card, json!({"answer": "send"}));
    p.wait(1_200);
    assert_eq!(texts_from_us(&p, "K01"), 1);
    p.restart();
    // 10:00: the second one looks at the same person and the same due date.
    p.wait(3 * 3_600);
    let asks: Vec<_> = p
        .open()
        .into_iter()
        .filter(|c| c["kind"] == "send_messages")
        .collect();
    assert!(asks.is_empty(), "{asks:#?}");
}
