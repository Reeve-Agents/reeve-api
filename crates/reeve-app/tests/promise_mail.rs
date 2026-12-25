//! T-CN-751 (INC-10): the same text by email, for a person who prefers it. Practice only. Only the
//! fake mail server on this computer is ever spoken to; no name, address or text is in a receipt.
//! Synthetic names, numbers and sums only.

mod common;

use common::Program;
use reeve_connectors::fake_smtp::{FakeSmtpServer, SmtpBehavior};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

const DAY: u64 = 86_400;
/// Monday 1 March 2027, 09:00 in Jakarta.
const FIRST: u64 = 1_803_866_400;
const EMAIL: &str = "rina.contoh@example.org";

fn on_day(p: &Program, day: u64) {
    p.clock.store(FIRST + (day - 1) * DAY, Ordering::SeqCst);
}

/// Rina owes since 1 March; she has a phone and an email, and agreed. Day 2, and the owner has said
/// that nothing came in yet.
fn story(server: Option<&FakeSmtpServer>) -> Program {
    let mut p = Program::new(true);
    p.mail = server.map(FakeSmtpServer::url);
    p.restart();
    p.set_up();
    on_day(&p, 1);
    let done = p.post(
        "/promise-lines",
        json!({"text": "Rina Contoh, foto nikah, 1.500.000, 1", "kind": "service", "add": true}),
    );
    assert_eq!(done["added"], 1, "{done}");
    p.post(
        "/people/K01",
        json!({"phone": "0812-0000-0100", "email": EMAIL}),
    );
    p.post(
        "/people-agreed",
        json!({"aliases": ["K01"], "how": "contract", "words": null}),
    );
    on_day(&p, 2);
    p.post("/came-in", json!({"day": "2027-03-02", "came": []}));
    p
}

fn by_email(p: &Program) {
    let done = p.post("/people/K01", json!({"way": "email"}));
    assert_eq!(done["message"], "Changed.", "{done}");
}

fn text(p: &Program) -> String {
    p.post("/promise-text", json!({"person": "K01"}))["id"]
        .as_str()
        .unwrap()
        .into()
}

fn row(p: &Program, id: &str) -> Value {
    let all = p.get("/hand")["messages"].as_array().unwrap().clone();
    all.into_iter().find(|m| m["id"] == id).unwrap()
}

fn after(p: &Program, secs: u64) {
    p.clock.fetch_add(secs, Ordering::SeqCst);
    p.tick();
}

#[test]
fn a_person_with_both_ways_gets_one_text_by_the_way_the_owner_chose() {
    let server = FakeSmtpServer::start(vec![SmtpBehavior::Accept, SmtpBehavior::Accept]).unwrap();
    let p = story(Some(&server));
    by_email(&p);
    assert_eq!(p.get("/people")["people"][0]["way"], "email");
    let id = text(&p);
    // No link for a person who gets email.
    let (status, _) = p.call_post(&format!("/hand/{id}/open"), json!({"again": false}));
    assert_ne!(status, 200);
    // The button is there; for this person it starts the mail.
    assert_eq!(row(&p, &id)["can_open"], true);
    let sent = p.post(&format!("/hand/{id}/email"), json!({}));
    assert!(sent["says"].as_str().unwrap().contains("09:10"), "{sent}");
    assert_eq!(row(&p, &id)["mail"], "waiting");
    assert_eq!(row(&p, &id)["can_open"], false);
    // Ten minutes first: nothing reaches the server before, and it can be taken back until then.
    after(&p, 599);
    assert!(server.sessions().is_empty());
    after(&p, 1);
    let sessions = server.sessions();
    assert_eq!(sessions.len(), 1, "{sessions:?}");
    assert_eq!(sessions[0].rcpt_to, vec![EMAIL.to_string()]);
    assert_eq!(row(&p, &id)["mail"], "sent");
    assert_eq!(row(&p, &id)["state"], "sent");
    assert!(row(&p, &id)["question"].is_null());
    // Said again and again, nothing more leaves; and nobody else makes a second text.
    after(&p, 3_600);
    p.tick();
    assert_eq!(server.sessions().len(), 1);
    let (status, _) = p.call_post("/promise-text", json!({"person": "K01"}));
    assert_ne!(status, 200, "one reminder for each person, whatever the way");
    let (status, _) = p.call_post(&format!("/hand/{id}/email"), json!({}));
    assert_ne!(status, 200);
}

#[test]
fn changing_the_way_in_the_middle_does_not_send_again() {
    // Sent by email, then the way is chat: no second text, by email or by link, within three days.
    let server = FakeSmtpServer::start(vec![SmtpBehavior::Accept]).unwrap();
    let p = story(Some(&server));
    by_email(&p);
    let id = text(&p);
    p.post(&format!("/hand/{id}/email"), json!({}));
    after(&p, 600);
    assert_eq!(server.sessions().len(), 1);
    p.post("/people/K01", json!({"way": "chat"}));
    let (status, _) = p.call_post("/promise-text", json!({"person": "K01"}));
    assert_ne!(status, 200);
    let (status, _) = p.call_post(&format!("/hand/{id}/open"), json!({"again": false}));
    assert_ne!(status, 200, "it was handed over already");
    assert_eq!(server.sessions().len(), 1);
}

#[test]
fn a_text_that_waits_for_its_mail_does_not_go_when_the_way_is_chat_again() {
    let server = FakeSmtpServer::start(vec![SmtpBehavior::Accept]).unwrap();
    let p = story(Some(&server));
    by_email(&p);
    let id = text(&p);
    p.post(&format!("/hand/{id}/email"), json!({}));
    p.post("/people/K01", json!({"way": "chat"}));
    after(&p, 600);
    assert!(server.sessions().is_empty());
    assert!(row(&p, &id)["mail"].is_null());
    let home = p.get("/home")["attention"].to_string();
    assert!(home.contains("did not go"), "{home}");
    // The owner can now open it by hand, and a second one by email is refused after that.
    let opened = p.post(&format!("/hand/{id}/open"), json!({"again": false}));
    assert!(opened["practice"].is_object(), "{opened}");
    by_email(&p);
    let (status, _) = p.call_post(&format!("/hand/{id}/email"), json!({}));
    assert_ne!(status, 200);
    after(&p, 3_600);
    assert!(server.sessions().is_empty());
}

#[test]
fn a_text_opened_by_chat_is_not_sent_again_by_email() {
    let server = FakeSmtpServer::start(vec![SmtpBehavior::Accept]).unwrap();
    let p = story(Some(&server));
    let id = text(&p);
    p.post(&format!("/hand/{id}/open"), json!({"again": false}));
    by_email(&p);
    let (status, _) = p.call_post(&format!("/hand/{id}/email"), json!({}));
    assert_ne!(status, 200);
    let (status, _) = p.call_post("/promise-text", json!({"person": "K01"}));
    assert_ne!(status, 200);
    after(&p, 3_600);
    assert!(server.sessions().is_empty());
}

#[test]
fn it_can_be_taken_back_until_it_goes() {
    let server = FakeSmtpServer::start(vec![SmtpBehavior::Accept]).unwrap();
    let p = story(Some(&server));
    by_email(&p);
    let id = text(&p);
    p.post(&format!("/hand/{id}/email"), json!({}));
    after(&p, 300);
    p.post(&format!("/hand/{id}/email-undo"), json!({}));
    assert!(row(&p, &id)["mail"].is_null());
    after(&p, 3_600);
    assert!(server.sessions().is_empty(), "nothing was ever sent");
    let (status, _) = p.call_post(&format!("/hand/{id}/email-undo"), json!({}));
    assert_ne!(status, 200);
    // Pressed again, it waits ten minutes again.
    p.post(&format!("/hand/{id}/email"), json!({}));
    after(&p, 600);
    assert_eq!(server.sessions().len(), 1);
}

#[test]
fn it_is_looked_at_again_when_it_goes_and_money_that_came_in_stops_it() {
    let server = FakeSmtpServer::start(vec![SmtpBehavior::Accept]).unwrap();
    let p = story(Some(&server));
    by_email(&p);
    let id = text(&p);
    p.post(&format!("/hand/{id}/email"), json!({}));
    p.post("/promises/promise-1", json!({"came": 1_500_000}));
    after(&p, 600);
    assert!(server.sessions().is_empty());
    assert!(row(&p, &id)["mail"].is_null());
}

#[test]
fn a_restart_between_the_press_and_the_mail_keeps_it_and_sends_once() {
    let server = FakeSmtpServer::start(vec![SmtpBehavior::Accept, SmtpBehavior::Accept]).unwrap();
    let mut p = story(Some(&server));
    by_email(&p);
    let id = text(&p);
    p.post(&format!("/hand/{id}/email"), json!({}));
    p.restart();
    assert_eq!(row(&p, &id)["mail"], "waiting");
    after(&p, 600);
    p.restart();
    after(&p, 60);
    assert_eq!(server.sessions().len(), 1);
    assert_eq!(row(&p, &id)["mail"], "sent");
}

#[test]
fn a_server_that_does_not_answer_is_not_known_and_not_tried_again() {
    let server = FakeSmtpServer::start(vec![SmtpBehavior::DropAfterData, SmtpBehavior::Accept]).unwrap();
    let p = story(Some(&server));
    by_email(&p);
    let id = text(&p);
    p.post(&format!("/hand/{id}/email"), json!({}));
    after(&p, 600);
    after(&p, 3_600);
    assert_eq!(server.sessions().len(), 1, "never tried again");
    assert_eq!(row(&p, &id)["mail"], "unknown");
    // The owner says what she finds, as for a text by hand.
    p.post(&format!("/hand/{id}/answer"), json!({"answer": "sent"}));
    assert_eq!(row(&p, &id)["state"], "sent");
}

#[test]
fn a_server_that_is_not_on_this_computer_is_never_called() {
    let mut p = Program::new(true);
    p.mail = Some("smtp://mail.example.org:25".into());
    p.restart();
    p.set_up();
    on_day(&p, 1);
    p.post(
        "/promise-lines",
        json!({"text": "Rina Contoh, foto nikah, 1.500.000, 1", "kind": "service", "add": true}),
    );
    p.post("/people/K01", json!({"phone": "0812-0000-0100", "email": EMAIL}));
    p.post("/people-agreed", json!({"aliases": ["K01"], "how": "contract", "words": null}));
    on_day(&p, 2);
    p.post("/came-in", json!({"day": "2027-03-02", "came": []}));
    by_email(&p);
    let id = text(&p);
    p.post(&format!("/hand/{id}/email"), json!({}));
    after(&p, 600);
    assert!(row(&p, &id)["mail"].is_null());
    let home = p.get("/home")["attention"].to_string();
    assert!(home.contains("was refused"), "{home}");
}

#[test]
fn without_a_server_the_mail_is_kept_in_the_practice_file_and_no_receipt_names_anybody() {
    let p = story(None);
    by_email(&p);
    let id = text(&p);
    p.post(&format!("/hand/{id}/email"), json!({}));
    after(&p, 600);
    assert_eq!(row(&p, &id)["mail"], "sent");
    let file = std::fs::read_to_string(p.folder.join("practice-mail.jsonl")).unwrap();
    assert_eq!(file.lines().count(), 1);
    assert!(file.contains(EMAIL) && file.contains("foto nikah"), "{file}");
    let receipts = std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap();
    for hidden in [EMAIL, "Rina", "foto nikah", "1.500.000", "1500000", "0812"] {
        assert!(!receipts.contains(hidden), "{hidden} is in a receipt");
    }
    assert!(receipts.contains("hand_mail_staged") && receipts.contains("hand_mail_handed_over"));
}

#[test]
fn a_way_needs_a_valid_address_and_email_goes_out_in_practice_only() {
    let p = story(None);
    // Nobody without an address.
    p.post("/people/K01", json!({"email": "", "seen": true}));
    assert!(p.get("/people")["people"][0]["email"].is_null());
    let (status, _) = p.call_post("/people/K01", json!({"way": "email"}));
    assert_ne!(status, 200);
    assert!(p.get("/people")["people"][0].get("way").is_none());
    // A business workspace sends nothing by email yet.
    let b = Program::new(false);
    b.set_up();
    b.clock.store(FIRST, Ordering::SeqCst);
    b.post(
        "/promise-lines",
        json!({"text": "Rina Contoh, foto nikah, 1.500.000, 1", "kind": "service", "add": true}),
    );
    b.post("/people/K01", json!({"phone": "0812-0000-0100", "email": EMAIL}));
    b.post("/people-agreed", json!({"aliases": ["K01"], "how": "contract", "words": null}));
    on_day(&b, 2);
    b.post("/came-in", json!({"day": "2027-03-02", "came": []}));
    b.post("/people/K01", json!({"way": "email"}));
    let id = text(&b);
    let (status, said) = b.call_post(&format!("/hand/{id}/email"), json!({}));
    assert_ne!(status, 200, "{said}");
    assert!(said["error"]["message"].as_str().unwrap().contains("practice only"), "{said}");
}

/// Two entries with one address, both by email: the ten minutes of the first are enough.
#[test]
fn br_032_two_entries_with_one_email_get_one_mail() {
    let server = FakeSmtpServer::start(vec![SmtpBehavior::Accept, SmtpBehavior::Accept]).unwrap();
    let mut p = story(Some(&server));
    by_email(&p);
    p.post(
        "/promises",
        json!({"name": "Kantor Rina", "what": "album", "kind": "service", "amount": 400_000, "due": "2027-03-01"}),
    );
    p.post("/people/K02", json!({"phone": "0812-0000-0200", "email": EMAIL}));
    p.post("/people/K02", json!({"way": "email"}));
    p.post(
        "/people-agreed",
        json!({"aliases": ["K02"], "how": "contract", "words": null}),
    );
    let one = text(&p);
    let two = p.post("/promise-text", json!({"person": "K02"}))["id"].clone();
    let two = two.as_str().unwrap();
    p.post(&format!("/hand/{one}/email"), json!({}));
    let why = "Rina Contoh has the same number or email and just got a text. The next one can go from Friday 5 March.";
    for minutes in [0, 10] {
        after(&p, minutes * 60);
        assert_eq!(p.refused(&format!("/hand/{two}/email"), json!({})).1, why);
        assert_eq!(p.refused("/promise-text", json!({"person": "K02"})).1, why);
        p.restart();
    }
    assert_eq!(server.sessions().len(), 1);
}
