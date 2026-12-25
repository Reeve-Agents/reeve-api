//! T-VF-980: the channel by hand, attacked. Each test here fails when one rule of `hand.rs` (or of
//! who may use the channel) is broken on purpose and the tests of the channel did not notice.

mod common;

use common::{Program, CODE};
use hmac::{Hmac, Mac};
use reeve_app::chat::Channel;
use serde_json::{json, Value};
use sha2::Sha256;
use std::sync::atomic::Ordering;

const DAY: u64 = 86_400;
const NUMBER: &str = "0812-0000-0011";
const DIGITS: &str = "6281200000011";

/// A business of two people with a rent due on the fifth, whose reminder has been approved for
/// the channel by hand. Sari has a number; Budi has none.
fn business(practice: bool) -> Program {
    business_of(practice, &[])
}

/// The same, with more people on the list when the reminder is approved: whoever comes later is
/// not in what was approved. Their codes are K03 and on.
fn business_of(practice: bool, more: &[(&str, u8, u64)]) -> Program {
    let mut p = Program::new(practice);
    p.restart_by(Channel::by_hand());
    let mut all = vec![("Sari Contoh", 5, 1_500_000), ("Budi Contoh", 5, 1_100_000)];
    all.extend_from_slice(more);
    p.approved(&all);
    p.post("/people/K01", json!({"phone": NUMBER}));
    p
}

/// Goes to the run, says yes, and lets the ten minutes pass. A practice business skips ahead; the
/// other one has the clock of the test.
fn run_and_yes(p: &Program) {
    let practice = p.get("/status")["practice"].as_bool().unwrap_or(false);
    let find = || p.open().into_iter().find(|c| c["kind"] == "send_messages");
    let card = if practice {
        let mut card = None;
        for _ in 0..40 {
            card = find();
            if card.is_some() {
                break;
            }
            p.post("/practice/skip", json!({"to": "next_event"}));
        }
        card.unwrap_or_else(|| panic!("no run: {:#?}", p.get("/home")))
    } else {
        let at = p.get("/home")["automations"][0]["next_run"]["at"]
            .as_u64()
            .unwrap();
        p.clock.store(at, Ordering::SeqCst);
        p.tick();
        find().unwrap_or_else(|| panic!("no run: {:#?}", p.get("/home")))
    };
    p.decide(&card, json!({"answer": "send"}));
    p.clock.fetch_add(11 * 60, Ordering::SeqCst);
    p.tick();
    if practice {
        p.post("/practice/skip", json!({"to": "next_event"}));
    }
}

fn hand(p: &Program) -> Value {
    p.get("/hand")
}

/// Everything in the folder but the state, which keeps the number on the list, as it must.
fn files(p: &Program) -> String {
    let mut all = String::new();
    for f in std::fs::read_dir(&p.folder).unwrap() {
        let f = f.unwrap();
        if f.file_name().to_string_lossy().starts_with("state") {
            continue;
        }
        all.push_str(&f.file_name().to_string_lossy());
        all.push('\n');
        all.push_str(&String::from_utf8_lossy(
            &std::fs::read(f.path()).unwrap_or_default(),
        ));
    }
    all
}

fn message(p: &Program, who: &str) -> Value {
    let all = hand(p)["messages"].as_array().unwrap().clone();
    all.into_iter()
        .find(|m| m["person"] == who)
        .unwrap_or_else(|| panic!("no message for {who}"))
}

fn open(p: &Program, m: &Value, again: bool) -> (u16, Value) {
    let id = m["id"].as_str().unwrap();
    p.call_post(&format!("/hand/{id}/open"), json!({ "again": again }))
}

fn answer(p: &Program, m: &Value, answer: &str) {
    let id = m["id"].as_str().unwrap();
    p.post(&format!("/hand/{id}/answer"), json!({ "answer": answer }));
}

/// The owner pressed and said she sent Sari's reminder.
fn sent(p: &Program) -> Value {
    let m = message(p, "K01");
    assert_eq!(open(p, &m, false).0, 200);
    answer(p, &m, "sent");
    m
}

fn came_in(p: &Program, m: &Value) {
    let id = m["id"].as_str().unwrap();
    p.post(&format!("/hand/{id}/came-in"), json!({ "paid": true }));
}

#[test]
fn a_permission_taken_back_after_the_yes_closes_the_button() {
    let p = business(false);
    run_and_yes(&p);
    assert_eq!(message(&p, "K01")["can_open"], true);
    p.post("/people/K01", json!({"not_agreed": true}));
    let m = message(&p, "K01");
    assert_eq!(m["can_open"], false, "{m}");
    assert_eq!(open(&p, &m, false).0, 422);
}

#[test]
fn words_that_may_mean_stop_from_the_same_number_close_the_button() {
    let mut p = business_of(false, &[("Ayu Contoh", 5, 900_000)]);
    p.post("/people/K03", json!({"phone": NUMBER}));
    run_and_yes(&p);
    p.says("K03", "tolong berhenti kirim ya");
    p.tick();
    let m = message(&p, "K01");
    assert_eq!(m["can_open"], false, "{m}");
    assert_eq!(open(&p, &m, false).0, 422);
}

#[test]
fn money_that_comes_in_after_fourteen_days_is_not_counted_for_the_message() {
    let p = business(false);
    run_and_yes(&p);
    let m = sent(&p);
    p.clock.fetch_add(15 * DAY, Ordering::SeqCst);
    came_in(&p, &m);
    let follow = hand(&p)["follow"].clone();
    assert_eq!(follow["came_in"].as_array().unwrap().len(), 0, "{follow}");
    assert_eq!(
        follow["still_open"].as_array().unwrap().len(),
        0,
        "{follow}"
    );
}

#[test]
fn whoever_is_marked_paid_on_the_list_is_not_still_open_after_a_message() {
    let p = business(false);
    run_and_yes(&p);
    sent(&p);
    assert_eq!(
        hand(&p)["follow"]["still_open"].as_array().unwrap().len(),
        1
    );
    p.post("/people/K01", json!({"paid": true}));
    let follow = hand(&p)["follow"].clone();
    assert_eq!(
        follow["still_open"].as_array().unwrap().len(),
        0,
        "{follow}"
    );
}

#[test]
fn money_said_to_have_come_in_is_marked_paid_on_the_list() {
    let p = business(false);
    run_and_yes(&p);
    let m = sent(&p);
    // Four days on, the date of the message is the last due date.
    let paid = || p.get("/people")["people"][0]["last_paid"].clone();
    p.clock.fetch_add(4 * DAY, Ordering::SeqCst);
    assert_eq!(paid(), false);
    came_in(&p, &m);
    assert_eq!(paid(), true);
}

/// The program ends after the state has the message and before the receipt that it left the outbox:
/// the state one step back and the last receipt not written. The next run finds the message there
/// and does not make it a second time.
#[test]
fn a_program_that_ends_before_a_message_has_left_makes_it_once() {
    let mut p = business(false);
    run_and_yes(&p);
    let file = p.folder.join("receipts.jsonl");
    let receipts = std::fs::read_to_string(&file).unwrap();
    let mut lines: Vec<&str> = receipts.lines().collect();
    let last = lines.pop().unwrap();
    assert!(last.contains("by_hand"), "{last}");
    std::fs::write(&file, format!("{}\n", lines.join("\n"))).unwrap();
    std::fs::copy(
        p.folder.join("state.previous.json"),
        p.folder.join("state.json"),
    )
    .unwrap();
    p.restart_by(Channel::by_hand());
    p.tick();
    let after = hand(&p)["messages"].as_array().unwrap().clone();
    assert_eq!(after.len(), 2, "{after:?}");
}

/// The program ends after the receipt of a message that left the outbox and before the state after
/// it was written: the state one step back. The message is there once, not lost and not twice.
#[test]
fn a_program_that_ends_while_messages_leave_keeps_each_one_once() {
    let mut p = business(false);
    run_and_yes(&p);
    let before = hand(&p)["messages"].as_array().unwrap().len();
    std::fs::copy(
        p.folder.join("state.previous.json"),
        p.folder.join("state.json"),
    )
    .unwrap();
    p.restart_by(Channel::by_hand());
    p.tick();
    let after = hand(&p)["messages"].as_array().unwrap().clone();
    assert_eq!(after.len(), before, "{after:?}");
    let mut who: Vec<&str> = after
        .iter()
        .map(|m| m["person"].as_str().unwrap())
        .collect();
    who.sort_unstable();
    assert_eq!(who, ["K01", "K02"]);
}

#[test]
fn a_message_by_hand_is_never_a_clean_run() {
    let p = business(true);
    for _ in 0..12 {
        for card in p.open().iter().filter(|c| c["kind"] == "send_messages") {
            p.decide(card, json!({"answer": "send"}));
        }
        p.post("/practice/skip", json!({"to": "next_event"}));
        for m in hand(&p)["messages"].as_array().unwrap() {
            if m["state"] == "ready" && m["can_open"] == true {
                open(&p, m, false);
                answer(&p, m, "sent");
            }
        }
    }
    assert!(!hand(&p)["messages"].as_array().unwrap().is_empty());
    let trust = p.get("/home")["automations"][0]["trust"].clone();
    assert_eq!(trust["clean"], 0, "{trust}");
}

/// The owner writes her own words, and with the emoji in them they are more than a link carries.
#[test]
fn a_plan_whose_text_does_not_fit_a_link_is_refused_when_it_is_drafted() {
    let mut p = Program::new(false);
    p.restart_by(Channel::by_hand());
    p.set_up();
    p.add("Sari Contoh", 5, 1_500_000);
    let told = p.post(
        "/tell",
        json!({"words": "remind my tenants three days before the rent is due", "pasted": null}),
    );
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    let message = format!(
        "Hello {{name}}, {{amount}} is due on {{due_date}}. {} (Made with AI assistance)",
        "\u{1F600}".repeat(130)
    );
    let changed = p.call_post(&path, json!({"change": {"message": message}}));
    let (status, why) = p.call_post(&path, json!({"this_is_it": true}));
    assert_ne!(status, 200, "{changed:?} {why}");
    assert!(
        why.to_string().contains("too long for a WhatsApp link"),
        "{changed:?} {why}"
    );
    assert!(p.open().iter().all(|c| c["kind"] != "approve_automation"));
}

/// Own words close to what a link carries, and then the line about STOP under the first message.
/// Refusing it at the draft is right; if it gets further, the press refuses it. No link too long.
#[test]
fn a_text_that_is_too_long_with_the_stop_line_under_it_never_becomes_a_link() {
    let mut p = Program::new(false);
    p.restart_by(Channel::by_hand());
    p.set_up();
    p.add("Sari Contoh", 5, 1_500_000);
    p.post("/people/K01", json!({"phone": NUMBER}));
    let told = p.post(
        "/tell",
        json!({"words": "remind my tenants three days before the rent is due", "pasted": null}),
    );
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    let own = format!(
        "Hello {{name}}, {{amount}} is due on {{due_date}}. {} (Made with AI assistance)",
        "\u{1F600}".repeat(110)
    );
    p.post(&path, json!({"change": {"message": own}}));
    if p.call_post(&path, json!({"this_is_it": true})).0 != 200 {
        return;
    }
    let card = p.only("approve_automation");
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    run_and_yes(&p);
    let m = message(&p, "K01");
    let (status, body) = open(&p, &m, false);
    assert_eq!(status, 422, "{body}");
    assert!(body.to_string().contains("too long"), "{body}");
}

/// The draft of own words with this many emoji: a program that asked for it, the answer, and where it
/// stands. 12 bytes of a link each.
fn draft_with(emojis: usize) -> (Program, u16, Value) {
    let mut p = Program::new(false);
    p.restart_by(Channel::by_hand());
    p.set_up();
    p.add("Sari Contoh", 5, 1_500_000);
    p.post("/people/K01", json!({"phone": NUMBER}));
    let told = p.post(
        "/tell",
        json!({"words": "remind my tenants three days before the rent is due", "pasted": null}),
    );
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    let own = format!(
        "Hello {{name}}, {{amount}} is due on {{due_date}}. {} (Made with AI assistance)",
        "\u{1F600}".repeat(emojis)
    );
    p.post(&path, json!({"change": {"message": own}}));
    let (status, body) = p.call_post(&path, json!({"this_is_it": true}));
    (p, status, body)
}

/// Own words that fit a link without the line about STOP and not with it are refused when they are
/// drafted. The longest that is accepted opens at the button, also for a new address.
#[test]
fn the_draft_measures_the_text_with_the_stop_line_and_the_longest_one_opens() {
    let refused_at = (60..140)
        .find(|n| draft_with(*n).1 != 200)
        .expect("some length is too long");
    let (body_words, _) = {
        let (_, _, body) = draft_with(refused_at);
        (body["error"]["message"].as_str().unwrap().to_string(), ())
    };
    assert!(
        body_words.contains("line about STOP") && body_words.contains("Shorten your words"),
        "{body_words}"
    );
    let (p, status, body) = draft_with(refused_at - 1);
    assert_eq!(status, 200, "{body}");
    let card = p.only("approve_automation");
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    run_and_yes(&p);
    let m = message(&p, "K01");
    let text = m["text"].as_str().unwrap().to_string();
    let (without, stop) = text.rsplit_once('\n').expect("the line about STOP is under the text");
    assert!(stop.contains("STOP"), "{stop}");
    assert_eq!(open(&p, &m, false).0, 200, "the longest one that was accepted opens");
    // One more emoji fits a link without the line, and with it it does not: that is what was refused.
    let one_more = format!("{without}{}", "\u{1F600}");
    assert!(reeve_app::hand::fits_a_link(&one_more));
    assert!(!reeve_app::hand::fits_a_link(&format!("{one_more}\n{stop}")));
}

/// Own words for a customer's question go in a link too: too long is said on the card, where the owner
/// can write it shorter.
#[test]
fn an_own_answer_that_is_too_long_for_a_link_is_refused_on_its_card() {
    let mut p = business(true);
    p.says("K01", "Buka jam berapa ya kak?");
    let open = p.open();
    let card = open.iter().find(|c| c["kind"] == "customer_asks").unwrap().clone();
    let path = format!("/decisions/{}", card["id"].as_str().unwrap());
    let long = "\u{1F600}".repeat(130);
    let (status, said) = p.call_post(&path, json!({"answer": "own_words", "text": long}));
    assert_eq!(status, 422, "{said}");
    let words = said["error"]["message"].as_str().unwrap();
    assert!(words.contains("too long for a WhatsApp link") && words.contains("Write it shorter"), "{words}");
    let (status, said) = p.call_post(&path, json!({"answer": "own_words", "text": "Kami buka jam 8."}));
    assert_eq!(status, 200, "{said}");
}

/// The number is on the list and nowhere else; the name and the words of the message are in the
/// state and in no other file, also after a restart between the press and the answer.
#[test]
fn no_receipt_and_no_other_file_has_the_number_the_name_or_the_words() {
    let mut p = business(false);
    run_and_yes(&p);
    let m = message(&p, "K01");
    let text = m["text"].as_str().unwrap().to_string();
    assert_eq!(open(&p, &m, false).0, 200);
    p.restart_by(Channel::by_hand());
    answer(&p, &m, "sent");
    p.clock.fetch_add(4 * DAY, Ordering::SeqCst);
    came_in(&p, &m);
    let seen = format!("{}{}", files(&p), p.get("/receipts"));
    for number in [DIGITS, "81200000011", NUMBER, "wa.me"] {
        assert!(!seen.contains(number), "{number}");
    }
    assert!(!seen.contains("Sari"), "the name");
    let words: Vec<&str> = text.split_whitespace().collect();
    for ten in words.windows(10) {
        assert!(!seen.contains(&ten.join(" ")), "{ten:?}");
    }
}

/// Words that may mean stop come in the ten minutes: the message stays where the owner has not
/// said yet, and becomes one to send by hand after her "go on".
#[test]
fn words_that_may_mean_stop_in_the_ten_minutes_keep_the_message_back() {
    let mut p = business(false);
    let at = p.get("/home")["automations"][0]["next_run"]["at"]
        .as_u64()
        .unwrap();
    p.clock.store(at, Ordering::SeqCst);
    p.tick();
    let card = p.only("send_messages");
    p.decide(&card, json!({"answer": "send"}));
    p.says("K01", "tolong berhenti kirim ya");
    p.clock.fetch_add(11 * 60, Ordering::SeqCst);
    p.tick();
    let held = |p: &Program| {
        !hand(p)["messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["person"] == "K01")
    };
    assert!(held(&p), "{}", hand(&p));
    let ask = p.only("customer_asks");
    p.decide(&ask, json!({"answer": "go_on"}));
    p.tick();
    assert!(!held(&p), "{}", hand(&p));
}

/// The clock of the computer goes back a day: what was closed for its day stays closed.
#[test]
fn a_clock_set_back_does_not_open_what_was_closed_for_its_day() {
    let p = business(false);
    run_and_yes(&p);
    let m = message(&p, "K01");
    p.clock.fetch_add(DAY, Ordering::SeqCst);
    p.tick();
    assert_eq!(message(&p, "K01")["state"], "closed");
    p.clock.fetch_sub(DAY, Ordering::SeqCst);
    assert_eq!(open(&p, &m, false).0, 422);
    assert_eq!(message(&p, "K01")["can_open"], false);
}

/// She sent it, opened it once more and said "later". The next day nothing is asked about that
/// person again: they may have it already.
#[test]
fn what_was_sent_once_is_not_asked_again_the_next_day() {
    let p = business(false);
    run_and_yes(&p);
    let m = sent(&p);
    assert_eq!(open(&p, &m, true).0, 200);
    answer(&p, &m, "later");
    p.clock.fetch_add(DAY, Ordering::SeqCst);
    p.tick();
    let asked: Vec<String> = p
        .open()
        .iter()
        .filter(|c| c["kind"] == "send_messages")
        .flat_map(|c| c["messages"].as_array().unwrap().clone())
        .map(|m| m["to"]["alias"].as_str().unwrap().to_string())
        .collect();
    assert!(!asked.iter().any(|a| a == "K01"), "{asked:?}");
}

/// Another Reeve has taken over from the copies: this one opens nothing any more.
#[test]
fn a_reeve_that_was_taken_over_opens_no_message() {
    let p = business(false);
    run_and_yes(&p);
    let folder = std::env::temp_dir().join(format!("reeve-hand-marker-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    p.post("/backup", json!({"folder": folder.to_string_lossy()}));
    let code = p.post("/backup", json!({"make_code": true}))["code"].clone();
    p.post("/backup", json!({ "typed_back": code }));
    let text = std::fs::read_to_string(p.folder.join("state.json")).unwrap();
    let state: Value = serde_json::from_str(text.lines().nth(1).unwrap()).unwrap();
    let lineage = state["backup"]["lineage"].as_str().unwrap();
    let key = state["chat_key"].as_str().unwrap();
    let at = p.clock.load(Ordering::SeqCst);
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).unwrap();
    mac.update(format!("reeve-current\n{lineage}\n1\n{at}").as_bytes());
    let mac: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let marker = json!({"lineage": lineage, "epoch": 1, "at": at, "mac": mac});
    std::fs::write(folder.join("reeve-current"), marker.to_string()).unwrap();
    p.wait(120);
    assert_eq!(p.get("/backup")["mode"], "retired");
    let m = message(&p, "K01");
    assert_eq!(m["can_open"], false, "{m}");
    assert_eq!(open(&p, &m, false).0, 422);
    let _ = std::fs::remove_dir_all(&folder);
}
