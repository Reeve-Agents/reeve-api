//! Auditor attacks on the running program (T-VF-951, and the audit of #347): a message the owner
//! said yes to that could not leave when it should have. Every name is invented and the clock is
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

#[test]
fn a_yes_that_could_not_leave_that_day_is_told_and_never_sent_late() {
    let mut p = said_yes();
    p.off();
    p.clock
        .store(p.now() + 5 * DAY, std::sync::atomic::Ordering::SeqCst);
    p.restart();
    p.tick();
    assert_eq!(texts_from_us(&p, "K01"), 0);
    let day = p.get("/home").to_string();
    assert!(day.contains("was not sent"), "{day}");
}

#[test]
fn a_message_held_by_a_pause_is_taken_back_when_its_reason_is_gone() {
    for change in [json!({"paid": true}), json!({"remove": true})] {
        let p = said_yes();
        p.post("/pause", json!({"on": true}));
        p.wait(3_600);
        p.post("/people/K01", change.clone());
        p.post("/pause", json!({"on": false, "owner_code": CODE}));
        p.wait(900);
        assert_eq!(texts_from_us(&p, "K01"), 0, "{change}");
        assert_eq!(texts_from_us(&p, "K02"), 1, "{change}");
    }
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
