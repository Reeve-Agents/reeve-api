//! Customers who say STOP: what the owner's day shows, and that there is one question for words
//! that may mean stop. Every name is invented.

mod common;

use common::{Program, MONDAY};
use serde_json::{json, Value};

const DAY: u64 = 86_400;
const FRIDAY_8: u64 = MONDAY + 4 * DAY - 3_600;

/// Friday: both are asked about, the owner said send, and the messages wait their ten minutes.
fn leaving() -> Program {
    let p = Program::new(false);
    p.approved(&[("Sari Contoh", 1, 1_500_000), ("Budi Contoh", 1, 1_250_000)]);
    p.wait(FRIDAY_8 - p.now());
    let card = p.only("send_messages");
    p.decide(&card, json!({"answer": "send"}));
    p
}

fn lines(p: &Program) -> Vec<String> {
    let home = p.get("/home");
    ["attention", "activity"]
        .iter()
        .flat_map(|k| home[k].as_array().unwrap().clone())
        .map(|l| l["text"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_plain_stop_shows_the_waiting_message_as_not_sent_and_why() {
    let mut p = leaving();
    p.says("K02", "STOP");
    let day = lines(&p);
    assert!(
        day.iter()
            .any(|l| l == "Budi Contoh: not sent, the customer asked us to stop."),
        "{day:#?}"
    );
    assert!(day.iter().any(|l| l.contains("Budi Contoh wrote STOP")));
    // One line for one message, and only for the one who wrote.
    assert_eq!(day.iter().filter(|l| l.contains("not sent")).count(), 1);
    p.wait(DAY);
    assert_eq!(p.thread("K02").len(), 1, "only their own word");
    assert_eq!(p.thread("K01").len(), 1, "their reminder left");
    let day = lines(&p);
    assert_eq!(day.iter().filter(|l| l.contains("not sent")).count(), 1);
}

#[test]
fn the_line_is_in_bahasa_indonesia_for_an_owner_who_reads_it() {
    let mut p = leaving();
    p.says("K02", "STOP");
    let (status, home) = p.call(
        reeve_app::web::Method::Get,
        "/home",
        reeve_app::api::Tongue::Id,
        Value::Null,
    );
    assert_eq!(status, 200);
    let text = home.to_string();
    assert!(
        text.contains(
            "Budi Contoh: tidak dikirim, pelanggan meminta kami berhenti mengirim pesan."
        ),
        "{text}"
    );
}

#[test]
fn a_yes_to_the_stop_question_also_shows_what_did_not_leave() {
    let mut p = leaving();
    p.says("K02", "tolong berhenti kirim");
    let card = p.only("customer_asks");
    p.decide(&card, json!({"answer": "they_stop"}));
    let day = lines(&p);
    assert!(
        day.iter()
            .any(|l| l == "Budi Contoh: not sent, the customer asked us to stop."),
        "{day:#?}"
    );
    assert!(p.open().is_empty());
}

#[test]
fn words_that_may_mean_stop_are_one_card_and_it_cannot_be_answered_around() {
    let mut p = leaving();
    p.says("K02", "tolong berhenti kirim");
    let card = p.only("customer_asks");
    assert!(card["id"].as_str().unwrap().starts_with("stop-"), "{card}");
    assert_eq!(p.get("/status")["open_decisions"], 1);
    // The other card is not there, so it cannot be answered by its name either.
    let asked = p.get("/decisions");
    assert_eq!(asked["open"].as_array().unwrap().len(), 1);
    assert_eq!(asked["summary"], "1 thing waits for you.");
}
