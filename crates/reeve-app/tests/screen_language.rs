//! T-UX-906: the language pressed on a screen is kept with the business, over a restart. It is a
//! setting of the screens: what goes to customers keeps the business's language.

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};

#[test]
fn a_press_is_kept_and_the_messages_keep_the_business_language() {
    let mut p = Program::new(true);
    assert_eq!(p.get("/status")["chosen_language"], Value::Null);
    // Before there is a business, too.
    p.post("/language", json!({"language": "id"}));
    p.restart();
    assert_eq!(p.get("/status")["chosen_language"], "id");
    assert_eq!(p.get("/status")["mode"], "setup");

    p.set_up();
    p.post("/language", json!({"language": "id"}));
    p.restart();
    let status = p.get("/status");
    assert_eq!(status["chosen_language"], "id");
    assert_eq!(status["language"], "en", "the business keeps its language");

    p.add("Sari Contoh", 1, 1_500_000);
    let words = "remind my tenants three days before the rent is due";
    let told = p.post("/tell", json!({"words": words, "pasted": null}));
    let id = told["id"].as_str().unwrap();
    p.post(&format!("/tell/{id}"), json!({"this_is_it": true}));
    let card = p.only("approve_automation");
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    p.post("/practice/skip", json!({"to": "next_event"}));
    let card = p.only("send_messages");
    let message = card["messages"][0]["text"].as_str().unwrap();
    assert!(message.starts_with("Hello Sari Contoh"), "{message}");

    p.post("/language", json!({"language": "en"}));
    assert_eq!(p.get("/status")["chosen_language"], "en");
}

#[test]
fn a_language_that_is_not_one_of_the_two_is_refused() {
    let p = Program::new(true);
    let (status, _) = p.call_post("/language", json!({"language": "xx"}));
    assert_ne!(status, 200);
    assert_eq!(p.get("/status")["chosen_language"], Value::Null);
}
