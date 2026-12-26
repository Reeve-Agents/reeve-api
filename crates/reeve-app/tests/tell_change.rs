//! T-WF-953: change a proposal, or ask for another version of an approved automation. On the real
//! program, through its routes. A wrong change is refused and changes nothing; a right one gives a
//! different version that needs its own yes; the approved one keeps running meanwhile.
//! Every name and amount is invented.

mod common;

use common::{Program, CODE, MONDAY};
use serde_json::{json, Value};

const DAY: u64 = 86_400;

fn proposal(p: &Program, people: &[(&str, u8, u64)]) -> (Value, String) {
    p.set_up();
    for (name, day, amount) in people {
        p.add(name, *day, *amount);
    }
    let told = p.post(
        "/tell",
        json!({"words": "remind my tenants three days before the rent is due", "pasted": null}),
    );
    assert_eq!(told["step"], "proposal");
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    (told, path)
}

fn both() -> Vec<(&'static str, u8, u64)> {
    vec![("Sari Contoh", 1, 1_500_000), ("Budi Contoh", 1, 1_250_000)]
}

#[test]
fn a_wrong_change_is_refused_and_changes_nothing() {
    let p = Program::new(false);
    let (_, path) = proposal(&p, &both());
    let before = p.get("/tell");
    for (what, change) in [
        // A figure and a link of the owner's own are not refused any more: they are asked about, once
        // (tell_figures). A claim that BR-012 refuses stays refused.
        (
            "a health claim next to a figure",
            json!({"message": "Pay Rp 9.999.000, this cures everything, 100% aman (Made with AI assistance)"}),
        ),
        (
            "a place Reeve does not know",
            json!({"message": "Hello {name}, pay {amount} {unknown}. (Made with AI assistance)"}),
        ),
        (
            "no AI line",
            json!({"message": "Hello {name}, your rent {amount} is due {due_date}."}),
        ),
        ("an empty text", json!({"message": "   "})),
        (
            "a text that is too long",
            json!({"message": format!("{} (Made with AI assistance)", "x".repeat(700))}),
        ),
        ("before 08:00", json!({"time": "07:59"})),
        ("a minute too late", json!({"time": "19:51"})),
        ("in the night", json!({"time": "23:59"})),
        ("a time that is not a time", json!({"time": "24:00"})),
        ("a time written loosely", json!({"time": "8:30"})),
        ("more than 28 days", json!({"days_before": 29})),
        (
            "somebody who is not on the list",
            json!({"people": ["K99"]}),
        ),
        (
            "a list with one who is not",
            json!({"people": ["K01", "K99"]}),
        ),
        ("nobody", json!({"people": []})),
    ] {
        let (status, why) = p.refused(&path, json!({"change": change}));
        // A person who is not on the list is "the list changed" (409); the rest cannot be accepted (422).
        let expected = if what.contains("not on the list") || what.contains("one who is not") {
            409
        } else {
            422
        };
        assert_eq!(status, expected, "{what}: {why}");
        assert!(!why.is_empty(), "{what}");
        assert_eq!(p.get("/tell"), before, "{what} changed something");
    }
}

#[test]
fn a_right_change_gives_another_proposal_and_another_version() {
    let p = Program::new(false);
    let (told, path) = proposal(&p, &both());
    assert_eq!(told["proposal"]["days_before"], 3);
    let told = p.post(
        &path,
        json!({"change": {"days_before": 5, "time": "09:30", "people": ["K01"],
            "message": "Hello {name}, your rent {amount} is due {due_date}. (Made with AI assistance)"}}),
    );
    let proposal = &told["proposal"];
    assert_eq!(proposal["days_before"], 5);
    assert_eq!(proposal["time"], "09:30");
    assert_eq!(proposal["people"].as_array().unwrap().len(), 1);
    assert!(proposal["message_example"]
        .as_str()
        .unwrap()
        .contains("Sari Contoh"));
    assert!(proposal["message_example"]
        .as_str()
        .unwrap()
        .starts_with("Hello Sari Contoh, your rent Rp1,500,000"));
    assert_eq!(told["step"], "proposal", "a change approves nothing");
    assert!(p.open().is_empty(), "and opens no card");
    // The days and the time that are the edges are allowed.
    for ok in [
        json!({"days_before": 0}),
        json!({"days_before": 28}),
        json!({"time": "08:00"}),
        json!({"time": "19:50"}),
    ] {
        p.post(&path, json!({"change": ok}));
    }
    // One yes for the version as it stands now.
    p.post(
        &path,
        json!({"change": {"days_before": 5, "time": "09:30"}}),
    );
    p.post(&path, json!({"this_is_it": true}));
    let card = p.only("approve_automation");
    let text = card.to_string();
    assert!(text.contains("09:30") || text.contains('5'), "{text}");
}

#[test]
fn two_changes_make_two_versions_with_two_different_cards() {
    let a = Program::new(false);
    let (_, path) = proposal(&a, &both());
    a.post(&path, json!({"change": {"days_before": 2}}));
    a.post(&path, json!({"this_is_it": true}));
    let card_a = a.only("approve_automation");
    let b = Program::new(false);
    let (_, path) = proposal(&b, &both());
    b.post(&path, json!({"change": {"days_before": 4}}));
    b.post(&path, json!({"this_is_it": true}));
    let card_b = b.only("approve_automation");
    let what = |card: &Value| card["about"][0]["text"].as_str().unwrap().to_string();
    assert!(
        what(&card_a).starts_with("Two days before"),
        "{}",
        what(&card_a)
    );
    assert!(
        what(&card_b).starts_with("Four days before"),
        "{}",
        what(&card_b)
    );
    assert_ne!(
        card_a["impact"], card_b["impact"],
        "the first run is another day"
    );
    assert_ne!(card_a["id"], card_b["id"], "the card names its version");
    assert_eq!(card_a["needs_code"], true);
}

#[test]
fn nothing_can_be_changed_while_the_card_is_open_and_taking_it_back_frees_it() {
    let p = Program::new(false);
    let (_, path) = proposal(&p, &both());
    p.post(&path, json!({"this_is_it": true}));
    let (status, _) = p.refused(&path, json!({"change": {"days_before": 1}}));
    assert_eq!(status, 409);
    // Asking twice is one card.
    p.refused(&path, json!({"this_is_it": true}));
    assert_eq!(p.open().len(), 1);
    p.post(&path, json!({"drop": true}));
    assert!(p.open().is_empty(), "the card went with the words");
}

#[test]
fn another_version_of_an_approved_automation_runs_only_after_its_own_yes() {
    let p = Program::new(false);
    p.approved(&[("Sari Contoh", 1, 1_500_000), ("Budi Contoh", 1, 1_250_000)]);
    // Late on Thursday the owner tells Reeve a changed wish: five days before, another text.
    p.wait(MONDAY + 3 * DAY + 3 * 3_600 - p.now());
    let told = p.post(
        "/tell",
        json!({"words": "remind my tenants five days before the rent is due", "pasted": null}),
    );
    // The same kind for the same people: one plain question first (T-WF-953).
    assert_eq!(told["step"], "question");
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    let told = p.post(&path, json!({"answer": "keep_both"}));
    assert_eq!(told["step"], "proposal");
    let notes = told["proposal"]["notes"].to_string();
    assert!(notes.contains("It runs next to"), "{notes}");
    p.post(&path, json!({"change": {"message": "Dear {name}, your rent {amount} falls on {due_date}. (Made with AI assistance)"}}));
    p.post(&path, json!({"this_is_it": true}));
    let card = p.only("approve_automation");
    assert_eq!(card["needs_code"], true);
    // Not yet approved: the old one is on, the new one waits, and a run on the old one's day is the old text.
    let automations = p.get("/home")["automations"].as_array().unwrap().clone();
    assert_eq!(automations.len(), 2);
    let old = automations
        .iter()
        .find(|a| a["id"] == "rent-reminders")
        .unwrap();
    let new = automations
        .iter()
        .find(|a| a["id"] != "rent-reminders")
        .unwrap();
    assert_eq!(old["state"], "on");
    assert_eq!(new["state"], "waiting_for_yes");
    // The old one's first run: Friday 29 January 08:00, three days before 1 February.
    p.wait(MONDAY + 4 * DAY - 3_600 - p.now());
    let run = p
        .open()
        .into_iter()
        .find(|c| c["kind"] == "send_messages")
        .expect("the approved one runs");
    for m in run["messages"].as_array().unwrap() {
        let text = m["text"].as_str().unwrap();
        assert!(text.starts_with("Hello "), "the old text: {text}");
        assert!(
            !text.contains("falls on"),
            "the new text must wait for its own yes: {text}"
        );
    }
    // The new version has not been sent anywhere: its card is still waiting for the owner code.
    let waiting = p
        .open()
        .into_iter()
        .filter(|c| c["kind"] == "approve_automation")
        .count();
    assert_eq!(waiting, 1);
    // A wrong or missing code approves nothing.
    let card = p
        .open()
        .into_iter()
        .find(|c| c["kind"] == "approve_automation")
        .unwrap();
    let (status, _) = p.refused(
        &format!("/decisions/{}", card["id"].as_str().unwrap()),
        json!({"answer": "approve", "owner_code": "000000"}),
    );
    assert_eq!(status, 403);
    assert_eq!(
        p.get("/home")["automations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|a| a["state"] == "on")
            .count(),
        1
    );
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    assert_eq!(
        p.get("/home")["automations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|a| a["state"] == "on")
            .count(),
        2
    );
}

#[test]
fn a_person_added_later_gets_nothing_until_the_changed_version_is_approved() {
    let p = Program::new(false);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    let newcomer = p.add("Rina Contoh", 1, 1_400_000);
    let home = p.get("/home");
    let rent = &home["automations"][0];
    assert!(rent["people"]
        .as_array()
        .unwrap()
        .iter()
        .all(|a| a != newcomer.as_str()));
    assert!(rent["not_included"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a == newcomer.as_str()));
    // Include everyone: a new version with a card of its own; the old list still runs until the yes.
    p.post(
        "/automations/rent-reminders",
        json!({"action": "include_everyone"}),
    );
    let card = p.only("approve_automation");
    assert_eq!(card["needs_code"], true);
    let home = p.get("/home");
    assert!(home["automations"][0]["not_included"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a == newcomer.as_str()));
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    let home = p.get("/home");
    assert!(home["automations"][0]["people"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a == newcomer.as_str()));
}
