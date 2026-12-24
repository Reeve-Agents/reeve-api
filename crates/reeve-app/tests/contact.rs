//! T-PL-966: an address and a permission for each person, through the program's own routes. Only the
//! owner writes them, a changed address is seen first, and no receipt carries an address.

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};

fn house() -> Program {
    let p = Program::new(true);
    p.set_up();
    p
}

/// Somebody who has no permission yet.
fn add(p: &Program, name: &str, due_day: u8, amount: u64) {
    let new = json!({"name": name, "due_day": due_day, "amount": amount});
    p.post("/people", new);
}

fn person(p: &Program, n: usize) -> Value {
    p.get("/people")["people"][n].clone()
}

fn no_address_in(p: &Program) {
    let receipts = p.get("/receipts");
    assert_eq!(receipts["adds_up"], true);
    let receipts = receipts.to_string();
    for part in ["812-0000", "8120000", "contoh.example"] {
        assert!(!receipts.contains(part), "{part} {receipts}");
    }
}

#[test]
fn an_address_and_a_permission_are_kept_and_stay_out_of_the_receipts() {
    let mut p = house();
    let new = json!({"name": "Sari Contoh", "due_day": 1, "amount": 1_500_000,
        "phone": "+62 812 0000 0011", "email": "Sari@Contoh.Example",
        "agreed": {"how": "other", "words": "she asked me at the gate"}});
    p.post("/people", new);
    add(&p, "Budi Contoh", 5, 1_000_000);
    p.restart();
    let sari = person(&p, 0);
    assert_eq!(sari["phone"], "0812-0000-0011");
    assert_eq!(sari["email"], "sari@contoh.example");
    assert_eq!(sari["agreed"]["how"], "other");
    let text = sari["permission_text"].as_str().unwrap();
    assert!(
        text.starts_with("Agreed: she asked me at the gate."),
        "{text}"
    );
    assert_eq!(person(&p, 1)["agreed"], Value::Null);
    no_address_in(&p);
    let receipts = p.get("/receipts").to_string();
    assert!(receipts.contains("agreed to messages (K01)"), "{receipts}");
    assert!(!receipts.contains("gate"), "{receipts}");
}

#[test]
fn a_changed_address_is_seen_old_and_new_before_it_counts() {
    let p = house();
    add(&p, "Sari Contoh", 1, 1_500_000);
    // The first one is no change of anything.
    let first = p.post("/people/K01", json!({"phone": "081200000011"}));
    assert_eq!(first["check"], json!([]));

    let change = json!({"phone": "0812-0000-0013", "amount": 2_000_000});
    let asked = p.post("/people/K01", change.clone());
    assert_eq!(
        asked["check"],
        json!([{"label": "Phone", "before": "0812-0000-0011", "after": "0812-0000-0013"}])
    );
    assert_eq!(person(&p, 0)["phone"], "0812-0000-0011");
    assert_eq!(person(&p, 0)["amount"], 1_500_000, "nothing of it is taken");

    let mut seen = change;
    seen["seen"] = json!(true);
    assert_eq!(p.post("/people/K01", seen)["check"], json!([]));
    assert_eq!(person(&p, 0)["phone"], "0812-0000-0013");
    // Taking it off is a change too.
    assert_eq!(
        p.post("/people/K01", json!({"phone": ""}))["check"][0]["after"],
        ""
    );
    no_address_in(&p);
}

#[test]
fn what_has_no_form_is_refused_and_nothing_of_the_step_stays() {
    let p = house();
    add(&p, "Sari Contoh", 1, 1_500_000);
    for body in [
        json!({"phone": "812"}),
        json!({"email": "sari"}),
        json!({"agreed": {"how": "other", "words": " "}}),
        json!({"agreed": {"how": "said_so", "words": null}, "not_agreed": true}),
    ] {
        let (status, answer) = p.call_post("/people/K01", body.clone());
        assert_ne!(status, 200, "{body} {answer}");
    }
    let new = json!({"name": "Budi Contoh", "due_day": 5, "amount": 5, "phone": "1500000"});
    assert_ne!(p.call_post("/people", new).0, 200);
    assert_eq!(p.get("/people")["people"].as_array().unwrap().len(), 1);
    assert_eq!(person(&p, 0)["agreed"], Value::Null);
}

#[test]
fn they_all_agreed_is_one_press_and_can_be_taken_back() {
    let mut p = house();
    add(&p, "Sari Contoh", 1, 1_500_000);
    add(&p, "Budi Contoh", 5, 1_000_000);
    let unknown = json!({"aliases": ["K01", "K09"], "how": "contract", "words": null});
    assert_ne!(p.call_post("/people-agreed", unknown).0, 200);
    assert_eq!(person(&p, 0)["agreed"], Value::Null, "all or none");

    let all = json!({"aliases": ["K01", "K02"], "how": "contract", "words": null});
    let done = p.post("/people-agreed", all.clone());
    assert_eq!(done["message"], "Written down for 2.");
    assert_eq!(
        p.post("/people-agreed", all)["message"],
        "Written down for 0."
    );
    p.restart();
    assert_eq!(person(&p, 1)["agreed"]["how"], "contract");

    p.post("/people/K02", json!({"not_agreed": true}));
    assert_eq!(person(&p, 1)["agreed"], Value::Null);
    let receipts = p.get("/receipts").to_string();
    assert!(
        receipts.contains("took a permission back (K02)"),
        "{receipts}"
    );
}

#[test]
fn a_waiting_message_holds_the_address_it_was_shown_with() {
    let p = house();
    add(&p, "Sari Contoh", 1, 1_500_000);
    p.post("/people/K01", json!({"phone": "081200000011"}));
    let words = "remind my tenants three days before the rent is due";
    let told = p.post("/tell", json!({"words": words, "pasted": null}));
    let id = told["id"].as_str().unwrap();
    p.post(&format!("/tell/{id}"), json!({"this_is_it": true}));
    let card = p.only("approve_automation");
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    p.post("/practice/skip", json!({"to": "next_event"}));
    p.only("send_messages");
    let change = json!({"phone": "081200000013", "seen": true});
    let (status, answer) = p.call_post("/people/K01", change);
    assert_ne!(status, 200, "{answer}");
    assert_eq!(person(&p, 0)["phone"], "0812-0000-0011");
}

#[test]
fn a_pasted_list_is_asked_once_and_a_line_never_writes_a_permission() {
    let p = house();
    let text = "Budi Contoh, 5, 1.500.000, 0812-0000-0012\nRina Umpama, 12, 1,5jt";
    let agreed = json!({"how": "said_so", "words": null});
    let add = json!({"text": text, "chosen": {}, "add": true, "agreed": agreed});
    assert_eq!(p.post("/people-lines", add)["added"], 2);
    for n in 0..2 {
        assert_eq!(person(&p, n)["agreed"]["how"], "said_so");
    }
    // Words in a line are only words.
    let text = "Tono Contoh, 3, 900rb, they agreed";
    let add = json!({"text": text, "chosen": {}, "add": true});
    assert_eq!(p.post("/people-lines", add)["added"], 0);
    no_address_in(&p);
}
