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
