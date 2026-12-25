//! T-WF-953: a reminder that is changed on its own sending day. The old version is taken back with
//! the owner's yes, and the new one takes over the due dates the old one had not finished: its own
//! card, with the new text, at its new time, or at once when that time is past. Nobody gets the
//! message twice, and nobody who was left out or refused by hand gets it at all. "Taken back
//! because it was replaced" is not a "no" from the owner.
//!
//! Every name, text and amount is invented.

mod common;

use common::{Program, CODE, MONDAY};
use serde_json::{json, Value};

const DAY: u64 = 86_400;
const FRIDAY_8: u64 = MONDAY + 4 * DAY - 3_600;
const WORDS: &str = "remind my tenants three days before the rent is due";
const NEW: &str = "Dear {name}, your rent {amount} falls on {due_date}. (Made with AI assistance)";

fn people() -> Vec<(&'static str, u8, u64)> {
    vec![("Sari Contoh", 1, 1_500_000), ("Budi Contoh", 1, 1_250_000)]
}

/// The owner tells the same wish again with a change, answers "replace", and says yes. Returns the
/// approval card as it was shown.
fn replace(p: &Program, change: Value) -> Value {
    let told = p.post("/tell", json!({"words": WORDS, "pasted": null}));
    assert_eq!(told["step"], "question", "{told:#}");
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    p.post(&path, json!({"answer": "replace"}));
    p.post(&path, json!({"change": change}));
    p.post(&path, json!({"this_is_it": true}));
    let card = p
        .open()
        .into_iter()
        .find(|c| c["kind"] == "approve_automation")
        .unwrap();
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    card
}

fn cards(p: &Program) -> Vec<Value> {
    p.open()
        .into_iter()
        .filter(|c| c["kind"] == "send_messages")
        .collect()
}

/// Who the cards that ask to send are for.
fn to_send(p: &Program) -> Vec<String> {
    let mut who = Vec::new();
    for card in cards(p) {
        for m in card["messages"].as_array().unwrap() {
            who.push(m["to"]["alias"].as_str().unwrap().to_string());
        }
    }
    who.sort();
    who
}

/// What the business has said to this person, oldest first.
fn said(p: &Program, alias: &str) -> Vec<String> {
    p.thread(alias)
        .into_iter()
        .filter(|(from, _)| from == "business")
        .map(|(_, text)| text)
        .collect()
}

fn send_all(p: &Program) {
    for card in cards(p) {
        p.decide(&card, json!({"answer": "send"}));
    }
    p.wait(1_200);
}

/// The text of a card, as the owner reads it.
fn card_text(card: &Value) -> String {
    card["messages"][0]["text"].as_str().unwrap().to_string()
}

/// Each person got one message, and it is the new text.
fn once_with_the_new_text(p: &Program, who: &[&str]) {
    for alias in who {
        let all = said(p, alias);
        assert_eq!(all.len(), 1, "{alias}: {all:?}");
        assert!(all[0].contains("falls on"), "{alias}: {}", all[0]);
    }
}

fn receipts(p: &Program) -> Vec<String> {
    let all = p.get("/receipts");
    let all = all["receipts"].as_array().unwrap();
    all.iter()
        .map(|r| r["text"].as_str().unwrap().to_string())
        .collect()
}

fn on_a_friday() -> Program {
    let p = Program::new(false);
    p.approved(&people());
    p.wait(FRIDAY_8 - p.now());
    p
}

#[test]
fn a_card_that_is_open_is_replaced_by_one_with_the_new_text_at_the_new_time() {
    let p = on_a_friday();
    assert_eq!(to_send(&p), ["K01", "K02"]);
    p.wait(1_800);
    let approval = replace(&p, json!({"time": "10:00", "message": NEW}));
    // The card says what happens today, and does not call it a "no".
    let about = approval["about"].to_string();
    assert!(
        about.contains("Today's reminder goes out with the new message"),
        "{about}"
    );
    assert!(!about.contains("means no"), "{about}");
    assert!(to_send(&p).is_empty(), "the old card went with the yes");
    // At 10:00 the new one asks, with the new text.
    p.wait(2 * 3_600);
    assert_eq!(to_send(&p), ["K01", "K02"]);
    assert!(card_text(&cards(&p)[0]).contains("falls on"));
    send_all(&p);
    once_with_the_new_text(&p, &["K01", "K02"]);
    // Taking the old card back is not the owner's "no".
    let all = receipts(&p);
    assert!(
        !all.iter().any(|t| t == "You said no to a message"),
        "{all:#?}"
    );
    assert!(
        all.iter().any(|t| t.contains("took its place")),
        "its own receipt: {all:#?}"
    );
}

#[test]
fn a_message_in_its_ten_minutes_is_replaced_and_the_new_one_goes_out_once() {
    let p = on_a_friday();
    send_all_but_wait(&p);
    p.wait(180);
    let approval = replace(&p, json!({"time": "10:00", "message": NEW}));
    let about = approval["about"].to_string();
    assert!(
        about.contains("Today's reminder goes out with the new message"),
        "{about}"
    );
    p.wait(3_600);
    for who in ["K01", "K02"] {
        assert_eq!(said(&p, who).len(), 0, "{who}: the old text must not leave");
    }
    p.wait(2 * 3_600);
    assert_eq!(to_send(&p), ["K01", "K02"]);
    send_all(&p);
    once_with_the_new_text(&p, &["K01", "K02"]);
}

fn send_all_but_wait(p: &Program) {
    for card in cards(p) {
        p.decide(&card, json!({"answer": "send"}));
    }
}

#[test]
fn who_got_it_or_was_left_out_by_hand_does_not_get_it_again() {
    let p = on_a_friday();
    // Sari gets it, Budi is left out by hand.
    let card = cards(&p).remove(0);
    p.decide(&card, json!({"answer": "send", "leave_out": ["K02"]}));
    p.wait(1_200);
    assert_eq!(said(&p, "K01").len(), 1);
    replace(&p, json!({"time": "10:00", "message": NEW}));
    p.wait(3 * 3_600);
    assert!(to_send(&p).is_empty(), "{:#?}", p.open());
    send_all(&p);
    assert_eq!(said(&p, "K01").len(), 1, "Sari got it once");
    assert!(
        said(&p, "K01")[0].starts_with("Hello"),
        "and it is the old text"
    );
    assert_eq!(said(&p, "K02").len(), 0, "Budi was left out by hand");
}

#[test]
fn one_who_got_it_and_one_whose_card_is_open_are_each_asked_about_once() {
    let mut p = Program::new(false);
    // Budi's rent is due a day later: his reminder is the next day. Sari's is today.
    p.approved(&[("Sari Contoh", 1, 1_500_000), ("Budi Contoh", 2, 1_250_000)]);
    p.wait(FRIDAY_8 - p.now());
    assert_eq!(to_send(&p), ["K01"]);
    send_all(&p);
    assert_eq!(said(&p, "K01").len(), 1);
    p.wait(DAY);
    assert_eq!(to_send(&p), ["K02"]);
    // The change comes with Budi's card open and Sari long since done.
    replace(&p, json!({"time": "10:00", "message": NEW}));
    p.wait(3 * 3_600);
    assert_eq!(to_send(&p), ["K02"], "only Budi, with the new text");
    send_all(&p);
    assert_eq!(said(&p, "K01").len(), 1);
    assert_eq!(said(&p, "K02").len(), 1);
    assert!(said(&p, "K02")[0].contains("falls on"));
    let _ = &mut p;
}

#[test]
fn a_new_time_that_is_already_past_asks_at_once() {
    let p = on_a_friday();
    p.wait(3 * 3_600);
    assert_eq!(to_send(&p), ["K01", "K02"]);
    // It is 11:00 and the owner wants the reminder at 09:00.
    let approval = replace(&p, json!({"time": "09:00", "message": NEW}));
    let about = approval["about"].to_string();
    assert!(
        about.contains("at once") || about.contains("Today's reminder"),
        "{about}"
    );
    p.wait(60);
    assert_eq!(
        to_send(&p),
        ["K01", "K02"],
        "asked at once, with the new text"
    );
    assert!(card_text(&cards(&p)[0]).contains("falls on"));
    send_all(&p);
    once_with_the_new_text(&p, &["K01", "K02"]);
}

#[test]
fn a_longer_lead_whose_day_is_behind_us_still_asks_today() {
    let p = on_a_friday();
    // Five days before 1 February was Wednesday: it is Friday.
    let approval = replace(&p, json!({"days_before": 5, "message": NEW}));
    let about = approval["about"].to_string();
    assert!(
        about.contains("Today's reminder goes out with the new message"),
        "{about}"
    );
    // The approval does not name a time that will not happen.
    let impact = approval["impact"].to_string();
    assert!(!impact.contains("Friday 29 January"), "{impact}");
    p.wait(60);
    assert_eq!(to_send(&p), ["K01", "K02"]);
    send_all(&p);
    once_with_the_new_text(&p, &["K01", "K02"]);
    // The next one is the next month's, five days before, and not the day after.
    p.wait(DAY);
    assert!(to_send(&p).is_empty());
    assert_eq!(said(&p, "K01").len(), 1);
}

#[test]
fn nothing_that_can_go_out_is_not_promised() {
    let p = on_a_friday();
    send_all(&p);
    for who in ["K01", "K02"] {
        assert_eq!(said(&p, who).len(), 1);
    }
    // Both got it. The change must not promise a message for today.
    let approval = replace(&p, json!({"time": "10:00", "message": NEW}));
    let about = approval["about"].to_string();
    assert!(
        !about.contains("Today's reminder goes out with the new message"),
        "{about}"
    );
    let impact = approval["impact"].to_string();
    assert!(!impact.contains("Friday 29 January"), "{impact}");
    p.wait(6 * 3_600);
    assert!(to_send(&p).is_empty());
    for who in ["K01", "K02"] {
        assert_eq!(said(&p, who).len(), 1, "{who}");
    }
}

#[test]
fn two_changes_on_one_day_leave_one_message_with_the_last_text() {
    let p = on_a_friday();
    p.wait(1_800);
    replace(&p, json!({"time": "10:00", "message": NEW}));
    p.wait(3_600);
    replace(
        &p,
        json!({"time": "11:00", "message": "Hi {name}, rent {amount} is on {due_date} for sure. (Made with AI assistance)"}),
    );
    p.wait(2 * 3_600);
    assert_eq!(to_send(&p), ["K01", "K02"], "{:#?}", p.open());
    assert!(card_text(&cards(&p)[0]).contains("for sure"));
    // Changed once more with the card open: the third text.
    replace(
        &p,
        json!({"time": "11:30", "message": "Rent {amount}, {name}: due {due_date} for real. (Made with AI assistance)"}),
    );
    assert!(to_send(&p).is_empty());
    p.wait(1_800);
    assert_eq!(to_send(&p), ["K01", "K02"]);
    assert!(card_text(&cards(&p)[0]).contains("for real"));
    send_all(&p);
    for who in ["K01", "K02"] {
        let all = said(&p, who);
        assert_eq!(all.len(), 1, "{who}: {all:?}");
        assert!(all[0].contains("for real"), "{who}: {}", all[0]);
    }
}

#[test]
fn a_message_held_by_a_pause_past_its_time_is_asked_again_by_the_new_version() {
    let p = on_a_friday();
    send_all_but_wait(&p);
    p.wait(300);
    p.post("/pause", json!({"on": true}));
    p.wait(1_200);
    // Its ten minutes are over, and it is held.
    replace(&p, json!({"time": "10:00", "message": NEW}));
    p.post("/pause", json!({"on": false, "owner_code": CODE}));
    p.wait(3 * 3_600);
    for who in ["K01", "K02"] {
        assert!(
            said(&p, who).is_empty(),
            "{who}: the old one must not leave"
        );
    }
    assert_eq!(to_send(&p), ["K01", "K02"], "{:#?}", p.open());
    send_all(&p);
    once_with_the_new_text(&p, &["K01", "K02"]);
}

#[test]
fn a_weekly_post_changed_on_its_day_is_posted_once_with_the_new_text() {
    let p = Program::new(false);
    p.set_up();
    let told = p.post(
        "/tell",
        json!({"words": "post our cake promo on my page every Friday", "pasted": null}),
    );
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    p.post(&path, json!({"this_is_it": true}));
    let card = p
        .open()
        .into_iter()
        .find(|c| c["kind"] == "approve_automation")
        .unwrap();
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    p.wait(FRIDAY_8 - p.now());
    let asked = cards(&p);
    assert_eq!(asked.len(), 1);
    // Changed with the card open.
    let told = p.post(
        "/tell",
        json!({"words": "post our cake promo on my page every Friday", "pasted": null}),
    );
    assert_eq!(told["step"], "question", "{told:#}");
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    p.post(&path, json!({"answer": "replace"}));
    p.post(
        &path,
        json!({"change": {"time": "10:00", "message": "New cakes this week! (Made with AI assistance)"}}),
    );
    p.post(&path, json!({"this_is_it": true}));
    let card = p
        .open()
        .into_iter()
        .find(|c| c["kind"] == "approve_automation")
        .unwrap();
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    assert!(cards(&p).is_empty());
    p.wait(2 * 3_600 + 60);
    let asked = cards(&p);
    assert_eq!(asked.len(), 1, "{:#?}", p.open());
    assert!(card_text(&asked[0]).contains("New cakes"));
    p.decide(&asked[0], json!({"answer": "send"}));
    p.wait(1_200);
    let posts = p.get("/page")["posts"].as_array().unwrap().clone();
    assert_eq!(posts.len(), 1, "{posts:#?}");
    assert!(posts[0]["text"].as_str().unwrap().contains("New cakes"));
}

#[test]
fn a_late_reminder_changed_on_its_day_asks_again_with_the_new_text() {
    let p = Program::new(false);
    p.set_up();
    for (name, day, amount) in people() {
        p.add(name, day, amount);
    }
    let told = p.post(
        "/tell",
        json!({"words": "remind my tenants two days after the rent was due", "pasted": null}),
    );
    assert_eq!(told["step"], "proposal", "{told:#}");
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    p.post(&path, json!({"this_is_it": true}));
    let card = p
        .open()
        .into_iter()
        .find(|c| c["kind"] == "approve_automation")
        .unwrap();
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    // 1 February is a Monday: two days after is Wednesday 3 February, 08:00.
    p.wait(MONDAY + 9 * DAY - 3_600 - p.now());
    assert_eq!(to_send(&p), ["K01", "K02"]);
    let told = p.post(
        "/tell",
        json!({"words": "remind my tenants two days after the rent was due", "pasted": null}),
    );
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    p.post(&path, json!({"answer": "replace"}));
    p.post(
        &path,
        json!({"change": {"time": "10:00", "message": "Dear {name}, rent {amount} of {due_date} is still open. (Made with AI assistance)"}}),
    );
    p.post(&path, json!({"this_is_it": true}));
    let card = p
        .open()
        .into_iter()
        .find(|c| c["kind"] == "approve_automation")
        .unwrap();
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    p.wait(2 * 3_600 + 60);
    assert_eq!(to_send(&p), ["K01", "K02"]);
    assert!(card_text(&cards(&p)[0]).contains("still open"));
    send_all(&p);
    for who in ["K01", "K02"] {
        let all = said(&p, who);
        assert_eq!(all.len(), 1, "{who}: {all:?}");
        assert!(all[0].contains("still open"), "{who}: {}", all[0]);
    }
}

// ---- the program ends between any two writes ----

const FILES: [&str; 3] = ["state.json", "receipts.jsonl", "mock-chat.jsonl"];
type Files = [Vec<u8>; 3];

fn files(folder: &std::path::Path) -> Files {
    FILES.map(|f| std::fs::read(folder.join(f)).unwrap_or_default())
}

fn put(folder: &std::path::Path, files: &Files) {
    let _ = std::fs::remove_file(folder.join("state.previous.json"));
    for (name, bytes) in FILES.iter().zip(files) {
        if bytes.is_empty() {
            let _ = std::fs::remove_file(folder.join(name));
        } else {
            std::fs::write(folder.join(name), bytes).unwrap();
        }
    }
}

fn ends(bytes: &[u8], from: usize) -> Vec<usize> {
    let lines = bytes[from..].iter().enumerate();
    let ends = lines
        .filter(|(_, b)| **b == b'\n')
        .map(|(i, _)| from + i + 1);
    std::iter::once(from).chain(ends).collect()
}

/// From wherever it is, as an owner who wants the new text: say yes when asked, let the day come,
/// send what is asked. Then every person has one message, and it is the new one.
fn finish(p: &mut Program, place: &str) {
    for _ in 0..16 {
        let open = p.open();
        if let Some(card) = open.iter().find(|c| c["kind"] == "approve_automation") {
            p.decide(card, json!({"answer": "approve", "owner_code": CODE}));
            continue;
        }
        if let Some(card) = open.iter().find(|c| c["kind"] == "send_messages") {
            p.decide(card, json!({"answer": "send"}));
            p.wait(1_200);
            continue;
        }
        if p.now() < FRIDAY_8 + 4 * 3_600 {
            p.wait(FRIDAY_8 + 4 * 3_600 - p.now());
            continue;
        }
        break;
    }
    p.wait(DAY);
    for who in ["K01", "K02"] {
        let all = said(p, who);
        assert_eq!(all.len(), 1, "{place}: {who}: {all:?}");
        assert!(all[0].contains("falls on"), "{place}: {who}: {}", all[0]);
    }
    assert_eq!(p.get("/receipts")["adds_up"], true, "{place}");
}

fn crash_everywhere(sent_first: bool) {
    let p = on_a_friday();
    if sent_first {
        send_all_but_wait(&p);
        p.wait(180);
    }
    let told = p.post("/tell", json!({"words": WORDS, "pasted": null}));
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    p.post(&path, json!({"answer": "replace"}));
    p.post(&path, json!({"change": {"time": "10:00", "message": NEW}}));
    p.post(&path, json!({"this_is_it": true}));
    let card = p
        .open()
        .into_iter()
        .find(|c| c["kind"] == "approve_automation")
        .unwrap();
    let before = files(&p.folder);
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    let yes = files(&p.folder);
    // The next looks of the program: the day goes on until the new card is open.
    p.wait(2 * 3_600 + 60);
    let after = files(&p.folder);
    let now = p.now();
    let mut places = Vec::new();
    // The state of the yes is saved before the old cards are taken back, so the old state goes
    // with the receipts of the yes only up to there.
    let first_back = yes[1][before[1].len()..]
        .windows(8)
        .position(|w| w == b"replaced")
        .map_or(yes[1].len(), |at| {
            let line_start = yes[1][..before[1].len() + at]
                .iter()
                .rposition(|b| *b == b'\n')
                .map_or(0, |i| i + 1);
            line_start
        });
    for end in ends(&yes[1], before[1].len())
        .into_iter()
        .filter(|e| *e <= first_back)
    {
        let cut = [before[0].clone(), yes[1][..end].to_vec(), before[2].clone()];
        places.push((
            format!("sent {sent_first}, old state, receipts {end}"),
            cut,
            p.now() - (2 * 3_600 + 60),
        ));
    }
    for end in ends(&after[1], yes[1].len()) {
        let cut = [yes[0].clone(), after[1][..end].to_vec(), after[2].clone()];
        places.push((
            format!("sent {sent_first}, new state, receipts {end}"),
            cut,
            now,
        ));
    }
    places.push((
        format!("sent {sent_first}, the day as it went"),
        after.clone(),
        now,
    ));
    assert!(places.len() > 6, "{}", places.len());
    for (place, cut, at) in places {
        let mut q = Program::new(false);
        q.off();
        put(&q.folder, &cut);
        q.clock.store(at, std::sync::atomic::Ordering::SeqCst);
        q.restart();
        assert_ne!(q.get("/status")["mode"], "stopped", "{place}");
        q.tick();
        finish(&mut q, &place);
    }
}

#[test]
fn a_program_that_ends_between_any_two_writes_of_the_change_loses_no_date_and_sends_none_twice() {
    crash_everywhere(false);
}

#[test]
fn the_same_when_the_old_message_was_in_its_ten_minutes() {
    crash_everywhere(true);
}
