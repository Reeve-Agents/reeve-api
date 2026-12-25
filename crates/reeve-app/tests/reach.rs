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

// ---- T-VF-956: attacks on what protects a real customer ----

fn with(more: Value) -> Value {
    let mut one = yes();
    for (key, value) in more.as_object().unwrap() {
        one[key] = value.clone();
    }
    one
}

fn stopped(p: &Program) -> Vec<bool> {
    let people = p.get("/people")["people"].clone();
    let people = people.as_array().unwrap().iter();
    people.map(|row| row["stopped"] == true).collect()
}

/// One email joins the first and the second entry, one number the second and the third. It is one
/// person, so one STOP stops all three.
#[test]
fn one_stop_goes_along_a_chain_of_shared_addresses() {
    let mut p = Program::new(true);
    p.set_up();
    add(
        &p,
        "Sari Contoh",
        with(json!({"email": "a@contoh.example"})),
    );
    add(
        &p,
        "Budi Contoh",
        with(json!({"email": "A@Contoh.example", "phone": "081200000011"})),
    );
    add(
        &p,
        "Rina Umpama",
        with(json!({"phone": "+62 812 0000 0011"})),
    );
    add(&p, "Tono Misal", with(json!({"phone": "081200000099"})));
    approve(&p, &told(&p));
    let card = next_card(&p);
    p.decide(&card, json!({"answer": "send"}));
    p.says("K01", "STOP");
    skip(&p);
    assert_eq!(arrived(&p).len(), 1, "{:#?}", arrived(&p));
    assert_eq!(stopped(&p), [true, true, true, false]);
}

/// Words that may mean stop came from a number. The owner writes a new number for that person and
/// only then says that they did mean stop. The old number said it, whoever else has it.
#[test]
fn a_number_changed_before_the_answer_about_stopping_stays_stopped() {
    let mut p = Program::new(true);
    p.set_up();
    add(&p, "Sari Contoh", with(json!({"phone": "081200000011"})));
    add(&p, "Budi Contoh", with(json!({"phone": "081200000022"})));
    p.says("K01", "tolong berhenti kirim");
    let ask = p.only("customer_asks");
    p.post(
        "/people/K01",
        json!({"phone": "081200000033", "seen": true}),
    );
    p.decide(&ask, json!({"answer": "they_stop"}));
    add(&p, "Rina Umpama", with(json!({"phone": "081200000011"})));
    assert_eq!(stopped(&p), [true, false, true]);
}

/// The program ended while it was sending. The permission is then taken back, and after that the
/// owner says "send it again".
#[test]
fn send_again_without_a_permission_says_so_and_sends_nothing() {
    let mut p = Program::new(true);
    p.set_up();
    let mut sari = yes();
    sari["phone"] = json!("0812-0000-0011");
    add(&p, "Sari Contoh", sari);
    approve(&p, &told(&p));
    let card = next_card(&p);
    p.decide(&card, json!({"answer": "send"}));
    let files = ["state.json", "receipts.jsonl", "mock-chat.jsonl"].map(|f| p.folder.join(f));
    let state = std::fs::read(&files[0]).unwrap();
    skip(&p);
    let receipts = std::fs::read_to_string(&files[1]).unwrap();
    let mut end = 0;
    for line in receipts.split_inclusive('\n') {
        end += line.len();
        if line.contains("send_started") {
            break;
        }
    }
    p.off();
    std::fs::write(&files[0], state).unwrap();
    std::fs::write(&files[1], &receipts[..end]).unwrap();
    std::fs::write(&files[2], "").unwrap();
    let _ = std::fs::remove_file(p.folder.join("state.previous.json"));
    p.restart();
    p.tick();
    // It may still be sent again, to the number that the card showed.
    let change = json!({"phone": "081200000013", "seen": true});
    assert_eq!(p.call_post("/people/K01", change).0, 409);
    p.post("/people/K01", json!({"not_agreed": true}));
    let card = p.only("not_sure_it_arrived");
    let said = p.decide(&card, json!({"answer": "send_again"}));
    let said = said["message"].as_str().unwrap();
    assert!(
        said.starts_with("It will not go out: no permission"),
        "{said}"
    );
    skip(&p);
    skip(&p);
    assert!(arrived(&p).is_empty());
}

/// Words that may mean stop, and the entry is taken off the list before the owner has said. A new
/// entry with the same number is held until then.
#[test]
fn a_number_taken_off_before_the_answer_about_stopping_still_holds_the_others() {
    let mut p = Program::new(true);
    p.set_up();
    add(&p, "Sari Contoh", with(json!({"phone": "081200000011"})));
    p.says("K01", "tolong berhenti kirim");
    p.post("/people/K01", json!({"remove": true}));
    add(&p, "Budi Contoh", with(json!({"phone": "081200000011"})));
    let told = p.post("/tell", json!({"words": WORDS, "pasted": null}));
    let id = told["id"].as_str().unwrap();
    p.post(&format!("/tell/{id}"), json!({"this_is_it": true}));
    let open = p.open();
    let card = open.iter().find(|c| c["kind"] == "approve_automation");
    approve(&p, card.unwrap());
    for _ in 0..40 {
        if p.open().iter().any(|c| c["kind"] == "send_messages") {
            break;
        }
        skip(&p);
    }
    for card in p.open() {
        if card["kind"] == "send_messages" {
            p.decide(&card, json!({"answer": "send"}));
        }
    }
    skip(&p);
    skip(&p);
    assert!(arrived(&p).is_empty(), "{:#?}", p.get("/home"));
}

/// A pause holds a message longer than its ten minutes. It has not left, and the card showed the
/// old number: the number changes only after the message is answered or taken back.
#[test]
fn a_number_is_not_changed_under_a_message_that_a_pause_holds() {
    let p = Program::new(true);
    p.set_up();
    let mut sari = yes();
    sari["phone"] = json!("0812-0000-0011");
    add(&p, "Sari Contoh", sari);
    approve(&p, &told(&p));
    send(&p, &next_card(&p));
    let card = next_card(&p);
    p.decide(&card, json!({"answer": "send"}));
    p.post("/pause", json!({"on": true}));
    p.clock
        .fetch_add(3_600, std::sync::atomic::Ordering::SeqCst);
    p.tick();
    let change = json!({"phone": "081200000013", "seen": true});
    let (status, said) = p.call_post("/people/K01", change);
    p.post("/pause", json!({"on": false, "owner_code": CODE}));
    p.tick();
    assert_eq!(status, 409, "{said}, then arrived: {:?}", arrived(&p));
}

/// A number that is new is not sent to by itself: the card says so and waits.
#[test]
fn what_runs_by_itself_asks_again_for_a_new_number() {
    let p = Program::new(true);
    p.set_up();
    let mut sari = yes();
    sari["phone"] = json!("0812-0000-0011");
    add(&p, "Sari Contoh", sari);
    approve(&p, &told(&p));
    for _ in 0..20 {
        let card = next_card(&p);
        send(&p, &card);
    }
    let offer = p.only("more_trust");
    approve(&p, &offer);
    let change = json!({"phone": "081200000013", "seen": true});
    p.post("/people/K01", change);
    let card = next_card(&p);
    let about = card["about"].to_string();
    assert!(about.contains("says who writes and how to stop"), "{about}");
}

/// The program could not write to the chat. The message is tried again, to the number that the
/// card showed and no other.
#[test]
fn a_number_is_not_changed_under_a_message_that_is_tried_again() {
    use std::os::unix::fs::PermissionsExt;
    let p = Program::new(true);
    p.set_up();
    let mut sari = yes();
    sari["phone"] = json!("0812-0000-0011");
    add(&p, "Sari Contoh", sari);
    approve(&p, &told(&p));
    send(&p, &next_card(&p));
    let card = next_card(&p);
    p.decide(&card, json!({"answer": "send"}));
    let chat = p.folder.join("mock-chat.jsonl");
    let mode = |bits: u32| {
        std::fs::set_permissions(&chat, std::fs::Permissions::from_mode(bits)).unwrap();
    };
    mode(0o444);
    p.clock.fetch_add(700, std::sync::atomic::Ordering::SeqCst);
    p.tick();
    mode(0o644);
    assert_eq!(arrived(&p).len(), 1);
    let change = json!({"phone": "081200000013", "seen": true});
    assert_eq!(p.call_post("/people/K01", change).0, 409);
}

/// A card that waits shows the old amount, so the amount changes only after it is answered.
#[test]
fn an_amount_is_not_changed_under_a_card_that_waits() {
    let p = Program::new(true);
    p.set_up();
    add(&p, "Sari Contoh", yes());
    approve(&p, &told(&p));
    next_card(&p);
    let change = json!({"amount": 900_000});
    assert_eq!(p.call_post("/people/K01", change).0, 409);
}

/// One number on two entries. What one of them wrote may mean stop, and the owner has not said:
/// the other one gets no answer until then.
#[test]
fn no_answer_goes_while_the_same_number_may_have_said_stop() {
    let mut p = Program::new(true);
    p.set_up();
    for name in ["Sari Contoh", "Budi Contoh"] {
        let mut new = yes();
        new["phone"] = json!("0812-0000-0011");
        add(&p, name, new);
    }
    approve(&p, &told(&p));
    p.says("K02", "Boleh bawa kucing pelangi?");
    p.says("K01", "tolong jangan kirim pesan lagi ya");
    let asks = p
        .open()
        .into_iter()
        .find(|c| c["kind"] == "customer_asks" && c["customer"]["person"]["alias"] == "K02");
    let card = asks.expect("the question of the other one");
    let options = card["options"].as_array().unwrap();
    assert_eq!(options.len(), 1, "{card}");
    let path = format!("/decisions/{}", card["id"].as_str().unwrap());
    let own = json!({"answer": "own_words", "text": "Boleh."});
    let (status, why) = p.refused(&path, own);
    assert!(why.contains("may mean stop"), "{status} {why}");
}

/// Somebody without a number: the words on the card do not say how to stop. So the first number is
/// not written under a message that waits, also not under its card. After it is answered the number
/// goes in, and the next message carries the line.
#[test]
fn a_first_number_does_not_go_under_words_that_say_no_way_to_stop() {
    let p = Program::new(true);
    p.set_up();
    add(&p, "Sari Contoh", yes());
    approve(&p, &told(&p));
    let card = next_card(&p);
    let first = json!({"phone": "081200000001"});
    let under_the_card = p.call_post("/people/K01", first.clone()).0;
    p.decide(&card, json!({"answer": "send"}));
    let in_its_ten_minutes = p.call_post("/people/K01", first.clone()).0;
    p.post("/pause", json!({"on": true}));
    p.clock
        .fetch_add(3_600, std::sync::atomic::Ordering::SeqCst);
    p.tick();
    let held = p.call_post("/people/K01", first.clone()).0;
    assert_eq!((under_the_card, in_its_ten_minutes, held), (409, 409, 409));
    p.post("/pause", json!({"on": false, "owner_code": CODE}));
    p.tick();
    p.post("/people/K01", first);
    let next = next_card(&p);
    let shown = next["messages"][0]["text"].as_str().unwrap();
    assert!(shown.ends_with(FIRST), "{shown}");
}
