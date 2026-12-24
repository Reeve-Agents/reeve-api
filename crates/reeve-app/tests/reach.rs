//! T-PL-966, T-CN-956: nothing that Reeve starts leaves without a permission, one number is one
//! person for STOP, and the first message to a new number says who writes and how to stop.

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};

const WORDS: &str = "remind my tenants three days before the rent is due";
const FIRST: &str = "This is Kost Contoh. Reply STOP if you do not want more messages.";

fn add(p: &Program, name: &str, more: Value) {
    let mut new = json!({"name": name, "due_day": 1, "amount": 1_500_000});
    for (key, value) in more.as_object().unwrap() {
        new[key] = value.clone();
    }
    p.post("/people", new);
}

fn yes() -> Value {
    json!({"agreed": {"how": "said_so", "words": null}})
}

/// The rent reminder, up to the approval card.
fn told(p: &Program) -> Value {
    let told = p.post("/tell", json!({"words": WORDS, "pasted": null}));
    let id = told["id"].as_str().unwrap();
    p.post(&format!("/tell/{id}"), json!({"this_is_it": true}));
    p.only("approve_automation")
}

fn approve(p: &Program, card: &Value) {
    p.decide(card, json!({"answer": "approve", "owner_code": CODE}));
}

fn skip(p: &Program) {
    p.post("/practice/skip", json!({"to": "next_event"}));
}

/// Goes on until a run asks.
fn next_card(p: &Program) -> Value {
    for _ in 0..40 {
        if let Some(card) = p.open().into_iter().find(|c| c["kind"] == "send_messages") {
            return card;
        }
        skip(p);
    }
    panic!("no run: {:#?}", p.get("/home"));
}

/// Yes to the card, and the ten minutes pass. Gives what arrived in the practice chat.
fn send(p: &Program, card: &Value) -> Vec<String> {
    p.decide(card, json!({"answer": "send"}));
    skip(p);
    arrived(p)
}

fn arrived(p: &Program) -> Vec<String> {
    let chat = p.get("/chat");
    let threads = chat["threads"].as_array().unwrap().iter();
    threads
        .flat_map(|t| t["messages"].as_array().unwrap().clone())
        .filter(|m| m["from"] == "business")
        .map(|m| m["text"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn without_a_permission_the_card_says_so_and_nothing_leaves_until_it_is_written() {
    let p = Program::new(true);
    p.set_up();
    add(&p, "Sari Contoh", json!({}));
    let card = told(&p);
    assert_eq!(card["reach"][0]["agreed"], false, "{card}");
    assert_eq!(card["first_words"], FIRST);
    let about = card["about"].to_string();
    assert!(
        about.contains("Sari Contoh (not agreed yet, gets nothing)"),
        "{about}"
    );
    assert!(
        card["impact"]
            .as_str()
            .unwrap()
            .contains("Nobody on this list"),
        "{card}"
    );
    let said = p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    assert!(
        said["message"]
            .as_str()
            .unwrap()
            .contains("Nobody on this list"),
        "{said}"
    );

    let card = next_card(&p);
    let line = card["reach"][0]["text"].as_str().unwrap();
    assert!(line.starts_with("Gets nothing yet"), "{line}");
    // No yes is offered, and nothing is promised.
    assert_eq!(card["question"], "Nobody here has agreed to messages yet");
    assert_eq!(card["impact"], "Nothing is sent.");
    let options = card["options"].as_array().unwrap();
    assert_eq!(options.len(), 1, "{card}");
    assert_eq!(options[0]["answer"], "dont_send");
    // A screen from before may still say send: nothing goes, and no time is promised.
    let said = p.decide(&card, json!({"answer": "send"}));
    assert_eq!(said["message"], "Nothing is sent.");
    assert_eq!(p.get("/home")["leaving_soon"], json!([]));
    assert_eq!(arrived(&p), Vec::<String>::new());
    let told = p.get("/home")["attention"].to_string();
    assert!(told.contains("no permission is written down"), "{told}");

    let all = json!({"aliases": ["K01"], "how": "contract", "words": null});
    p.post("/people-agreed", all);
    let card = next_card(&p);
    assert_eq!(card["reach"][0]["agreed"], true);
    assert_eq!(send(&p, &card).len(), 1);
}

#[test]
fn a_permission_taken_back_between_the_yes_and_the_send_stops_it() {
    let p = Program::new(true);
    p.set_up();
    add(&p, "Sari Contoh", yes());
    approve(&p, &told(&p));
    let card = next_card(&p);
    p.decide(&card, json!({"answer": "send"}));
    p.post("/people/K01", json!({"not_agreed": true}));
    skip(&p);
    assert_eq!(arrived(&p), Vec::<String>::new());
}

#[test]
fn the_first_message_to_a_number_says_who_writes_and_the_next_one_does_not() {
    let mut p = Program::new(true);
    p.set_up();
    let mut sari = yes();
    sari["phone"] = json!("0812-0000-0011");
    add(&p, "Sari Contoh", sari);
    approve(&p, &told(&p));
    let card = next_card(&p);
    let shown = card["messages"][0]["text"].as_str().unwrap().to_string();
    assert!(shown.ends_with(&format!("\n{FIRST}")), "{shown}");
    assert_eq!(card["reach"][0]["address"], "0812-0000-0011");
    assert_eq!(
        send(&p, &card),
        std::slice::from_ref(&shown),
        "letter for letter"
    );
    p.restart();
    let next = next_card(&p);
    let shown = next["messages"][0]["text"].as_str().unwrap();
    assert!(!shown.contains("Reply STOP"), "{shown}");

    // Another number is new again, and the card says it.
    send(&p, &next);
    p.post(
        "/people/K01",
        json!({"phone": "081200000013", "seen": true}),
    );
    let card = next_card(&p);
    let shown = card["messages"][0]["text"].as_str().unwrap();
    assert!(shown.ends_with(FIRST), "{shown}");
}

#[test]
fn one_number_on_two_entries_is_one_person_for_stop_also_after_a_change() {
    let mut p = Program::new(true);
    p.set_up();
    for name in ["Sari Contoh", "Budi Contoh"] {
        let mut one = yes();
        one["phone"] = json!("081200000011");
        add(&p, name, one);
    }
    let shared = p.get("/people")["people"][1]["shared_text"].to_string();
    assert!(shared.contains("Sari Contoh"), "{shared}");
    approve(&p, &told(&p));
    let card = next_card(&p);
    p.decide(&card, json!({"answer": "send"}));
    // STOP through one of them, while the other's message waits too.
    p.says("K01", "STOP");
    p.restart();
    skip(&p);
    assert_eq!(arrived(&p), Vec::<String>::new());
    let people = p.get("/people")["people"].clone();
    assert_eq!(people[1]["stopped"], true, "{people}");

    // A permission given again does not lift it, and neither does another number.
    let again = json!({"agreed": {"how": "contract", "words": null}});
    p.post("/people/K02", again);
    p.post(
        "/people/K01",
        json!({"phone": "081200000019", "seen": true}),
    );
    for n in 0..2 {
        assert_eq!(p.get("/people")["people"][n]["stopped"], true, "{n}");
    }
    // A new entry with the number the STOP came from is stopped from the start.
    p.post("/people/K02", json!({"remove": true}));
    let mut new = yes();
    new["phone"] = json!("0812-0000-0011");
    add(&p, "Rina Umpama", new);
    assert_eq!(p.get("/people")["people"][1]["stopped"], true);
    let receipts = p.get("/receipts").to_string();
    assert!(
        !receipts.contains("812-0000") && !receipts.contains("6281200"),
        "{receipts}"
    );
}

#[test]
fn what_runs_by_itself_asks_again_once_a_permission_is_gone() {
    let p = Program::new(true);
    p.set_up();
    add(&p, "Sari Contoh", yes());
    approve(&p, &told(&p));
    for _ in 0..20 {
        let card = next_card(&p);
        send(&p, &card);
    }
    let offer = p.only("more_trust");
    approve(&p, &offer);
    p.post("/people/K01", json!({"not_agreed": true}));
    let card = next_card(&p);
    let about = card["about"].to_string();
    assert!(about.contains("No permission is written down"), "{about}");
}

#[test]
fn a_card_counts_and_promises_only_those_who_can_get_it() {
    let p = Program::new(true);
    p.set_up();
    add(&p, "Sari Contoh", yes());
    add(&p, "Budi Contoh", json!({}));
    approve(&p, &told(&p));
    let card = next_card(&p);
    assert_eq!(
        card["question"],
        "Send this message? 1 person has not agreed yet."
    );
    assert!(
        card["impact"]
            .as_str()
            .unwrap()
            .starts_with("1 person gets"),
        "{card}"
    );
    assert_eq!(card["reach"][1]["gets"], false);

    // Written down while the card is open: the card changes with it.
    let all = json!({"aliases": ["K02"], "how": "said_so", "words": null});
    p.post("/people-agreed", all);
    let card = p.only("send_messages");
    assert_eq!(card["question"], "Send these 2 messages?");
    p.post("/people/K02", json!({"not_agreed": true}));

    let card = p.only("send_messages");
    let said = p.decide(&card, json!({"answer": "send"}));
    assert!(
        said["message"]
            .as_str()
            .unwrap()
            .starts_with("1 message will go out"),
        "{said}"
    );
    let soon = p.get("/home")["leaving_soon"].clone();
    assert_eq!(soon.as_array().unwrap().len(), 1, "{soon}");
    assert_eq!(soon[0]["to"]["alias"], "K01");
    let told = p.get("/home")["attention"].to_string();
    assert!(told.contains("no permission is written down"), "{told}");

    // Taken back inside the ten minutes: it is not shown as on its way.
    p.post("/people/K01", json!({"not_agreed": true}));
    assert_eq!(p.get("/home")["leaving_soon"], json!([]));
    skip(&p);
    assert_eq!(arrived(&p), Vec::<String>::new());
}
