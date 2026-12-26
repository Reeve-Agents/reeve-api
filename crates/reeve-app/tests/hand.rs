//! T-CN-980: the channel by hand. What is approved waits for the owner's hands; the link is made at
//! the press and is nowhere else; "sent" is only what the owner says.

mod common;

use common::Program;
use reeve_app::api::Tongue;
use reeve_app::chat::Channel;
use reeve_app::web::Method;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

const HOUR: u64 = 3_600;
const DAY: u64 = 24 * HOUR;
const NUMBER: &str = "0812-0000-0011";
const DIGITS: &str = "6281200000011";

fn now(p: &Program) -> u64 {
    p.get("/status")["now"]["at"].as_u64().unwrap()
}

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

#[test]
fn after_the_yes_nothing_is_sent_and_each_person_has_one_message_to_open() {
    let p = business(false);
    assert_eq!(hand(&p)["messages"].as_array().unwrap().len(), 0);
    run_and_yes(&p);
    let h = hand(&p);
    let all = h["messages"].as_array().unwrap();
    assert_eq!(all.len(), 2, "{h}");
    let sari = all.iter().find(|m| m["person"] == "K01").unwrap();
    assert_eq!(
        (sari["state"].as_str(), sari["can_open"].as_bool()),
        (Some("ready"), Some(true))
    );
    assert!(sari["text"].as_str().unwrap().contains("Sari Contoh"));
    let budi = all.iter().find(|m| m["person"] == "K02").unwrap();
    assert_eq!(budi["can_open"], false);
    assert!(
        budi["why_not"]
            .as_str()
            .unwrap()
            .contains("no valid phone number"),
        "{budi}"
    );
    // Nobody got anything by Reeve: no chat message, no "sent" receipt, and no link anywhere.
    assert!(p.thread("K01").iter().all(|(from, _)| from != "business"));
    let seen = files(&p);
    assert!(!seen.contains("message_sent"), "a send receipt was made");
    assert!(!seen.contains("wa.me") && !seen.contains(DIGITS));
    assert_eq!(h["open"], 2);
}

/// The run of 26 December 2026 that was red without a fault: "0812" stood in a random hash.
#[test]
fn a_hash_is_no_phone_number_and_a_phone_number_is_no_hash() {
    let hash = "96fab584213ff963c33e3cc3b76c9b2a0812d2e3c5681de90bc43872a6e07367";
    let line = |to: &str| format!("{{\"prev\":\"{hash}\",\"run_id\":\"hand-767c46b80384db15\",\"to\":\"{to}\"}}");
    let kept = common::without_hashes(&line("K01"));
    assert_eq!(kept, r#"{"prev":"","run_id":"hand-","to":"K01"}"#);
    for phone in ["081200000001", "6281200000001", "0812-0000-0001"] {
        assert!(common::without_hashes(&line(phone)).contains(phone));
    }
}

#[test]
fn the_press_makes_the_link_once_and_it_is_kept_nowhere() {
    let mut p = business(false);
    run_and_yes(&p);
    let id = hand(&p)["messages"][0]["id"].as_str().unwrap().to_string();
    let opened = p.post(&format!("/hand/{id}/open"), json!({"again": false}));
    let link = opened["link"].as_str().unwrap();
    assert!(
        link.starts_with(&format!("https://wa.me/{DIGITS}?text=")),
        "{link}"
    );
    assert_eq!(link.matches('&').count(), 0);
    assert!(!link.contains(' ') && !link.contains('\n'));
    assert_eq!(opened["practice"], Value::Null);
    assert_eq!(opened["question"], "Did you send it?");
    let m = hand(&p)["messages"][0].clone();
    assert_eq!(m["state"], "opened");
    assert!(m["state_words"]
        .as_str()
        .unwrap()
        .contains("Not known if you sent it"));
    // A second press warns, and needs a second yes.
    let (status, why) = p.refused(&format!("/hand/{id}/open"), json!({"again": false}));
    assert_eq!(status, 409, "{why}");
    assert!(why.contains("may be out already"), "{why}");
    p.post(&format!("/hand/{id}/open"), json!({"again": true}));
    // The link is not in the state, the receipts or any file, also after a restart.
    p.restart();
    let seen = files(&p);
    assert!(!seen.contains("wa.me") && !seen.contains(DIGITS) && !seen.contains("8120000"));
    // The link is in no part of the state either.
    for f in ["state.json", "state.previous.json"] {
        let state = std::fs::read_to_string(p.folder.join(f)).unwrap_or_default();
        assert!(!state.contains("wa.me") && !state.contains("%20"), "{f}");
    }
    // The receipts say what the owner did, with no name, no number and no text.
    let receipts = std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap();
    let receipts = common::without_hashes(&receipts);
    let opened_lines: Vec<&str> = receipts
        .lines()
        .filter(|l| l.contains("hand_opened"))
        .collect();
    assert_eq!(opened_lines.len(), 2);
    for l in opened_lines {
        assert!(
            !l.contains("Sari") && !l.contains("Rp1") && !l.contains("0812") && !l.contains("rent"),
            "{l}"
        );
    }
}

fn first_id(p: &Program) -> String {
    let h = hand(p);
    let all = h["messages"].as_array().unwrap();
    all.iter().find(|m| m["person"] == "K01").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn what_the_owner_says_is_all_that_is_known_and_not_answered_is_not_known() {
    let mut p = business(false);
    run_and_yes(&p);
    let id = first_id(&p);
    // Not pressed: nothing to answer.
    let (status, why) = p.refused(&format!("/hand/{id}/answer"), json!({"answer": "sent"}));
    assert_eq!(status, 422, "{why}");
    p.post(&format!("/hand/{id}/open"), json!({"again": false}));
    // A restart between the press and the answer: still opened, still not known.
    p.restart();
    let m = hand(&p)["messages"][0].clone();
    assert_eq!(m["state"], "opened", "{m}");
    assert!(m["asks_came_in"].is_null());
    let said = p.post(&format!("/hand/{id}/answer"), json!({"answer": "sent"}));
    let words = said["message"].as_str().unwrap();
    assert!(
        words.contains("you say you sent it") && words.contains("cannot see whether it arrived"),
        "{words}"
    );
    assert!(!words.contains("Reeve sent"));
    let m = hand(&p)["messages"][0].clone();
    assert_eq!(m["state"], "sent");
    assert!(m["state_words"]
        .as_str()
        .unwrap()
        .starts_with("You say you sent it on"));
    // Answered once.
    let (status, _) = p.refused(&format!("/hand/{id}/answer"), json!({"answer": "not_sent"}));
    assert_eq!(status, 422);
    // The receipts say what she said, with no name, number or text.
    let receipts = std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap();
    assert_eq!(receipts.matches("hand_said_sent").count(), 1);
    assert!(!receipts.contains("Reeve sent") && !receipts.contains("message_sent"));
    // Not sent and later give the button back.
    let id2 = hand(&p)["messages"][1]["id"].as_str().unwrap().to_string();
    assert_eq!(hand(&p)["messages"][1]["can_open"], false);
    assert_ne!(id2, id);
}

#[test]
fn not_sent_and_later_keep_the_button_and_a_second_press_after_sent_warns() {
    let p = business(false);
    run_and_yes(&p);
    let id = first_id(&p);
    for answer in ["not_sent", "later"] {
        p.post(&format!("/hand/{id}/open"), json!({"again": false}));
        p.post(&format!("/hand/{id}/answer"), json!({"answer": answer}));
        let m = hand(&p)["messages"][0].clone();
        assert_eq!(m["can_open"], true, "{m}");
        assert!(m["warns"].is_null(), "{m}");
    }
    p.post(&format!("/hand/{id}/open"), json!({"again": false}));
    p.post(&format!("/hand/{id}/answer"), json!({"answer": "sent"}));
    let m = hand(&p)["messages"][0].clone();
    assert!(
        m["warns"]
            .as_str()
            .unwrap()
            .contains("It may be out already"),
        "{m}"
    );
    let (status, _) = p.refused(&format!("/hand/{id}/open"), json!({"again": false}));
    assert_eq!(status, 409);
}

#[test]
fn a_stop_between_the_yes_and_the_press_closes_the_button() {
    let mut p = business(false);
    run_and_yes(&p);
    let id = first_id(&p);
    assert_eq!(hand(&p)["messages"][0]["can_open"], true);
    p.says("K01", "STOP");
    p.tick();
    let m = hand(&p)["messages"][0].clone();
    assert_eq!(m["can_open"], false, "{m}");
    let (status, why) = p.refused(&format!("/hand/{id}/open"), json!({"again": false}));
    assert_eq!(status, 422);
    assert!(why.contains("STOP") || why.contains("stop"), "{why}");
    assert!(!why.contains(DIGITS) && !why.contains(NUMBER));
}

#[test]
fn nothing_opens_in_the_night_and_the_hours_are_said() {
    let p = business(false);
    run_and_yes(&p);
    let id = first_id(&p);
    // 21:30 the same day.
    let at = now(&p);
    let night = at - (at + 7 * HOUR) % DAY + 21 * HOUR + 30 * 60;
    p.clock.store(night, Ordering::SeqCst);
    let m = hand(&p)["messages"][0].clone();
    assert_eq!(m["can_open"], false, "{m}");
    assert!(
        m["why_not"]
            .as_str()
            .unwrap()
            .contains("from 08:00 to 20:00"),
        "{m}"
    );
    let (status, _) = p.refused(&format!("/hand/{id}/open"), json!({"again": false}));
    assert_eq!(status, 422);
}

#[test]
fn a_number_changed_after_the_yes_is_the_number_of_the_link() {
    let p = business(false);
    run_and_yes(&p);
    let id = first_id(&p);
    p.post(
        "/people/K01",
        json!({"phone": "0813-0000-0022", "seen": true}),
    );
    let opened = p.post(&format!("/hand/{id}/open"), json!({"again": false}));
    assert!(opened["link"]
        .as_str()
        .unwrap()
        .starts_with("https://wa.me/6281300000022?text="));
    // A number without a valid form gives no button.
    let p = business(false);
    run_and_yes(&p);
    let m = hand(&p)["messages"][1].clone();
    assert_eq!(m["can_open"], false);
}

#[test]
fn a_hostile_name_and_text_are_only_text_in_the_link() {
    let names = [
        "Ani&text=EVIL",
        "Ani\nBaris dua",
        "Ani \u{1F600} %26 ?x=1",
        "Ani #frag/../..",
        "Ani <b>x</b>",
    ];
    let more: Vec<(&str, u8, u64)> = names.iter().map(|n| (*n, 5, 900_000)).collect();
    let p = business_of(false, &more);
    let (mut opened_any, mut added) = (false, 0);
    for n in 0..names.len() {
        let k = format!("K{:02}", n + 3);
        let phone = format!("+62 812 0000 01{n:02}");
        let (status, _) = p.call_post(&format!("/people/{k}"), json!({"phone": phone}));
        added += usize::from(status == 200);
    }
    run_and_yes(&p);
    let h = hand(&p);
    for m in h["messages"].as_array().unwrap() {
        if m["can_open"] != true {
            continue;
        }
        let opened = p.post(
            &format!("/hand/{}/open", m["id"].as_str().unwrap()),
            json!({"again": false}),
        );
        let link = opened["link"].as_str().unwrap();
        let (head, text) = link.split_once("?text=").unwrap();
        assert!(head.starts_with("https://wa.me/62812"), "{head}");
        assert!(
            !text.contains(['&', '?', ' ', '\n', '#', '<', '/']),
            "{link}"
        );
        assert_eq!(link.matches("?text=").count(), 1);
        // What a phone would show again is what was approved.
        let b = text.as_bytes();
        let (mut out, mut i) = (Vec::new(), 0);
        while i < b.len() {
            if b[i] == b'%' {
                out.push(u8::from_str_radix(&text[i + 1..i + 3], 16).unwrap());
                i += 3;
            } else {
                out.push(b[i]);
                i += 1;
            }
        }
        assert_eq!(String::from_utf8(out).unwrap(), m["text"].as_str().unwrap());
        opened_any = true;
    }
    // The names are taken (a name is only words) and what they carry is only text in the link.
    assert!(added == 5 && opened_any, "{added}");
}

#[test]
fn in_practice_nothing_opens_outside_and_there_is_no_link() {
    let p = business(true);
    run_and_yes(&p);
    let id = first_id(&p);
    let opened = p.post(&format!("/hand/{id}/open"), json!({"again": false}));
    assert_eq!(opened["link"], Value::Null);
    let page = &opened["practice"];
    assert_eq!(page["to"], "Sari Contoh");
    assert!(page["says"]
        .as_str()
        .unwrap()
        .contains("nothing was opened outside Reeve"));
    assert!(!files(&p).contains("wa.me"));
}

#[test]
fn a_text_too_long_for_a_link_is_refused() {
    assert!(reeve_app::hand::fits_a_link(&"a".repeat(1_500)));
    assert!(!reeve_app::hand::fits_a_link(&"a".repeat(1_501)));
    // An emoji or a line break counts for what it takes in a link: 12 bytes of one.
    assert!(!reeve_app::hand::fits_a_link(&"😀".repeat(126)));
    assert!(reeve_app::hand::fits_a_link(&"😀".repeat(125)));
}

#[test]
fn the_money_comes_in_some_days_later_and_the_list_still_open_counts_it() {
    let p = business(false);
    run_and_yes(&p);
    let id = first_id(&p);
    // Not before she said sent.
    let (status, _) = p.refused(&format!("/hand/{id}/came-in"), json!({"paid": true}));
    assert_eq!(status, 422);
    p.post(&format!("/hand/{id}/open"), json!({"again": false}));
    p.post(&format!("/hand/{id}/answer"), json!({"answer": "sent"}));
    let h = hand(&p);
    assert_eq!(h["follow"]["still_open"].as_array().unwrap().len(), 1);
    assert_eq!(
        h["follow"]["still_open_text"],
        "Rp1,500,000 is still open for 1 person."
    );
    assert!(h["messages"][0]["asks_came_in"].is_null());
    // Three days later the question comes.
    p.clock.fetch_add(3 * DAY, Ordering::SeqCst);
    let m = hand(&p)["messages"][0].clone();
    assert_eq!(m["asks_came_in"], "Has Sari Contoh paid since you sent it?");
    p.post(&format!("/hand/{id}/came-in"), json!({"paid": false}));
    assert!(hand(&p)["messages"][0]["asks_came_in"].is_null());
    p.clock.fetch_add(3 * DAY, Ordering::SeqCst);
    assert!(hand(&p)["messages"][0]["asks_came_in"].is_string());
    p.post(&format!("/hand/{id}/came-in"), json!({"paid": true}));
    let h = hand(&p);
    assert_eq!(h["follow"]["still_open"].as_array().unwrap().len(), 0);
    assert_eq!(
        h["follow"]["came_in_text"],
        "Rp1,500,000 came in within 14 days after a message, from 1 person."
    );
    let (status, _) = p.refused(&format!("/hand/{id}/came-in"), json!({"paid": true}));
    assert_eq!(status, 422);
}

#[test]
fn what_goes_by_hand_never_earns_trust_however_many_runs_are_clean() {
    let p = business(true);
    for _ in 0..120 {
        let open = p.open();
        assert!(
            open.iter().all(|c| c["kind"] != "more_trust"),
            "an offer to go by itself: {open:#?}"
        );
        for card in open.iter().filter(|c| c["kind"] == "send_messages") {
            p.decide(card, json!({"answer": "send"}));
        }
        p.post("/practice/skip", json!({"to": "next_event"}));
    }
    let trust = p.get("/home")["automations"][0]["trust"].clone();
    assert_ne!(trust["level"], "by_itself", "{trust}");
    assert!(!hand(&p)["messages"].as_array().unwrap().is_empty());
}

#[test]
fn numbers_in_every_way_of_writing_make_the_same_kind_of_link_and_a_bad_one_is_no_button() {
    let cases = [
        ("0812 0000 0044", "6281200000044"),
        ("+62 812-0000-0045", "6281200000045"),
        ("+62 0812 0000 0046", "6281200000046"),
        ("+1 415 555 0132", "14155550132"),
        ("00 44 20 7946 0958", "442079460958"),
    ];
    let people = [
        ("Tamu 0", 5, 800_000),
        ("Tamu 1", 5, 800_000),
        ("Tamu 2", 5, 800_000),
        ("Tamu 3", 5, 800_000),
        ("Tamu 4", 5, 800_000),
        ("Tamu bad", 5, 800_000),
    ];
    let p = business_of(false, &people);
    let aliases: Vec<String> = (0..5).map(|n| format!("K{:02}", n + 3)).collect();
    for (k, (said, _)) in aliases.iter().zip(cases) {
        p.post(&format!("/people/{k}"), json!({"phone": said}));
    }
    // Not a number: not taken.
    let bad = "K08".to_string();
    for said in ["08abc", "0812", "+99", "<script>", "812-0000-0011 ext 5"] {
        let (status, _) = p.call_post(&format!("/people/{bad}"), json!({"phone": said}));
        assert_ne!(status, 200, "{said} was taken as a number");
    }
    run_and_yes(&p);
    let h = hand(&p);
    for (k, (_, digits)) in aliases.iter().zip(cases) {
        let m = h["messages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["person"] == k.as_str())
            .unwrap()
            .clone();
        let opened = p.post(
            &format!("/hand/{}/open", m["id"].as_str().unwrap()),
            json!({"again": false}),
        );
        assert!(
            opened["link"]
                .as_str()
                .unwrap()
                .starts_with(&format!("https://wa.me/{digits}?text=")),
            "{digits}: {opened}"
        );
    }
    let m = h["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["person"] == bad.as_str())
        .unwrap()
        .clone();
    assert_eq!(m["can_open"], false);
    assert!(m["why_not"]
        .as_str()
        .unwrap()
        .contains("no valid phone number"));
}

#[test]
fn a_later_press_and_not_sent_do_not_take_back_that_it_was_said_once() {
    let p = business(false);
    run_and_yes(&p);
    let id = first_id(&p);
    p.post(&format!("/hand/{id}/open"), json!({"again": false}));
    p.post(&format!("/hand/{id}/answer"), json!({"answer": "sent"}));
    p.clock.fetch_add(60, Ordering::SeqCst);
    p.post(&format!("/hand/{id}/open"), json!({"again": true}));
    p.post(&format!("/hand/{id}/answer"), json!({"answer": "not_sent"}));
    let text = std::fs::read_to_string(p.folder.join("state.json")).unwrap();
    let state: Value =
        serde_json::from_str(text.lines().filter(|l| !l.is_empty()).nth(1).unwrap()).unwrap();
    let kept = &state["hand"]["messages"][0];
    assert_eq!(kept["state"], "not_sent");
    assert!(kept["sent_at"].as_u64().is_some(), "{kept}");
    assert!(kept["sent_at"].as_u64() < kept["opened_at"].as_u64());
}

/// The yes does not say that anything goes out, and counts only who can be opened.
#[test]
fn the_yes_says_what_will_be_ready_and_what_cannot_be_opened() {
    let p = business(true);
    let mut card = None;
    for _ in 0..40 {
        card = p.open().into_iter().find(|c| c["kind"] == "send_messages");
        if card.is_some() {
            break;
        }
        p.post("/practice/skip", json!({"to": "next_event"}));
    }
    let done = p.decide(&card.expect("no run"), json!({"answer": "send"}));
    let said = done["message"].as_str().unwrap();
    assert!(!said.contains("go out"), "{said}");
    assert!(
        said.starts_with("1 message will be ready ")
            && said.contains(" for you to send in WhatsApp."),
        "{said}"
    );
    assert!(
        said.ends_with("1 cannot be opened yet: the list of messages to send says why."),
        "{said}"
    );
}

// ---- what the program says on this channel (T-UX-980) --------------------------------------

/// Words that would say that Reeve sends by itself, or that something has been sent.
const SAYS_IT_GOES: [&str; 13] = [
    "gets exactly",
    "get exactly",
    "menerima persis",
    "send these",
    "send this message?",
    "will go out",
    "goes out",
    "go out",
    "will leave",
    " sent",
    "akan dikirim",
    "akan terkirim",
    "terkirim",
];

/// Sentences that may hold such a word: the owner's own act, a doubt, or what Reeve cannot see.
const HONEST: [&str; 13] = [
    "you sent",
    "you say you sent",
    "if you sent it",
    "whether it was sent",
    "did you send",
    "may be out already",
    "not known if you",
    "terkirim atau",
    "apakah terkirim",
    "apakah pesan terkirim",
    "mungkin sudah terkirim",
    "dikirim sendiri",
    "sent by hand",
];

fn every_text(v: &Value, into: &mut std::collections::BTreeSet<String>) {
    match v {
        Value::String(s) => {
            into.insert(s.clone());
        }
        Value::Array(a) => a.iter().for_each(|v| every_text(v, into)),
        Value::Object(o) => o.values().for_each(|v| every_text(v, into)),
        _ => {}
    }
}

/// One walk through the channel by hand, in one language: everything the program said.
fn all_that_is_said(t: Tongue) -> std::collections::BTreeSet<String> {
    let mut said = std::collections::BTreeSet::new();
    let mut p = Program::new(true);
    p.restart_by(Channel::by_hand());
    p.set_up();
    p.add("Sari Contoh", 5, 1_500_000);
    p.add("Budi Contoh", 5, 1_100_000);
    p.post("/people/K01", json!({"phone": NUMBER}));
    let mut read = |p: &Program| {
        for path in ["/status", "/home", "/decisions", "/desk", "/hand", "/people", "/receipts", "/promises"] {
            let (status, body) = p.call(Method::Get, path, t, Value::Null);
            assert_eq!(status, 200, "{path}: {body}");
            every_text(&body, &mut said);
        }
    };
    let mut answers = std::collections::BTreeSet::new();
    let mut press = |p: &Program, path: &str, body: Value| {
        let (status, got) = p.call(Method::Post, path, t, body);
        assert_eq!(status, 200, "{path}: {got}");
        every_text(&got, &mut answers);
        got
    };
    let words = "remind my tenants three days before the rent is due";
    let told = press(&p, "/tell", json!({"words": words, "pasted": null}));
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    press(&p, &path, json!({"this_is_it": true}));
    read(&p);
    let approval = p.only("approve_automation");
    let path = format!("/decisions/{}", approval["id"].as_str().unwrap());
    press(&p, &path, json!({"answer": "approve", "owner_code": common::CODE}));
    read(&p);
    let mut card = None;
    for _ in 0..40 {
        card = p.open().into_iter().find(|c| c["kind"] == "send_messages");
        if card.is_some() {
            break;
        }
        press(&p, "/practice/skip", json!({"to": "next_event"}));
    }
    read(&p);
    let card = card.expect("no run");
    let path = format!("/decisions/{}", card["id"].as_str().unwrap());
    press(&p, &path, json!({"answer": "send"}));
    read(&p);
    press(&p, "/pause", json!({"on": true, "owner_code": null}));
    read(&p);
    press(&p, "/pause", json!({"on": false, "owner_code": common::CODE}));
    read(&p);
    press(&p, "/practice/skip", json!({"to": "next_event"}));
    read(&p);
    let id = p.get("/hand")["messages"][0]["id"].as_str().unwrap().to_string();
    press(&p, &format!("/hand/{id}/open"), json!({"again": false}));
    read(&p);
    press(&p, &format!("/hand/{id}/answer"), json!({"answer": "later"}));
    read(&p);
    said.extend(answers);
    said
}

/// The same channel at night, and a yes while paused: a real business whose clock the test moves.
fn said_at_night_and_paused(t: Tongue) -> std::collections::BTreeSet<String> {
    let mut said = std::collections::BTreeSet::new();
    let p = business(false);
    let at = p.get("/home")["automations"][0]["next_run"]["at"]
        .as_u64()
        .unwrap();
    p.clock.store(at, Ordering::SeqCst);
    p.tick();
    let card = p.only("send_messages");
    // Ten in the evening of the same day.
    p.clock.fetch_add(14 * HOUR, Ordering::SeqCst);
    p.tick();
    let (_, open) = p.call(Method::Get, "/decisions", t, Value::Null);
    every_text(&open, &mut said);
    p.post("/pause", json!({"on": true}));
    let path = format!("/decisions/{}", card["id"].as_str().unwrap());
    let (status, got) = p.call(Method::Post, &path, t, json!({"answer": "send"}));
    assert_eq!(status, 200, "{got}");
    every_text(&got, &mut said);
    // The walk really saw the night's card and the yes while paused.
    if t == Tongue::En {
        let seen = |words: &str| said.iter().any(|s| s.contains(words));
        assert!(seen("in the night"), "{said:#?}");
        assert!(seen("Reeve is paused, so nothing is prepared now."), "{said:#?}");
    }
    said
}

#[test]
fn nothing_said_on_the_channel_by_hand_says_that_it_goes_by_itself() {
    let mut wrong = Vec::new();
    for t in [Tongue::En, Tongue::Id] {
        let mut every = all_that_is_said(t);
        every.extend(said_at_night_and_paused(t));
        for text in every {
            let mut left = text.to_lowercase();
            for honest in HONEST {
                left = left.replace(honest, "");
            }
            if SAYS_IT_GOES.iter().any(|w| left.contains(w)) {
                wrong.push(text);
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
