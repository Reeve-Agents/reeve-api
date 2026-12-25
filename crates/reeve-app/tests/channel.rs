//! T-WF-961: trust counts for one way to the customers. The second practice channel exists only
//! here. Everything is earned in the practice chat; then messages travel by the other one, and no
//! message may leave that the owner was not asked about.

mod common;

use common::{Program, CODE, MONDAY};
use reeve_app::chat::Channel;
use reeve_app::plan::Both;
use reeve_control::autonomy::MESSAGE_CLEAN_RUNS as NEEDED;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;

const PEOPLE: [&str; 3] = ["K01", "K02", "K03"];
const HOURS: &str = "Buka jam berapa?";
const OPEN: &str = "Kami buka 08:00 sampai 17:00.";
const FILES: [&str; 3] = ["state.json", "receipts.jsonl", "mock-chat.jsonl"];
type Files = [Vec<u8>; 3];

fn other() -> Channel {
    Channel {
        id: "mock-two",
        name: Both::new("the second practice chat", "obrolan latihan kedua"),
    }
}

fn files(p: &Program) -> Files {
    FILES.map(|f| std::fs::read(p.folder.join(f)).unwrap_or_default())
}

fn put(files: &Files, now: u64, channel: Channel) -> Program {
    let mut p = Program::new(true);
    p.off();
    let _ = std::fs::remove_file(p.folder.join("state.previous.json"));
    for (name, bytes) in FILES.iter().zip(files) {
        std::fs::write(p.folder.join(name), bytes).unwrap();
    }
    p.clock.store(now, Ordering::SeqCst);
    p.restart_by(channel);
    p
}

fn after(p: &Program, seconds: u64) {
    p.clock.fetch_add(seconds, Ordering::SeqCst);
    p.tick();
}

fn skip(p: &Program) {
    p.post("/practice/skip", json!({"to": "next_event"}));
}

fn card(p: &Program, kind: &str) -> Option<Value> {
    p.open().into_iter().find(|c| c["kind"] == kind)
}

fn asks(p: &Program, alias: &str) -> Option<Value> {
    static IDS: AtomicUsize = AtomicUsize::new(0);
    let id = format!("c-{}", IDS.fetch_add(1, Ordering::SeqCst));
    let says = json!({"text": HOURS, "message_id": id});
    p.post(&format!("/chat/{alias}"), says);
    let mine =
        |c: &Value| c["kind"] == "customer_asks" && c["customer"]["person"]["alias"] == alias;
    p.open().into_iter().rfind(mine)
}

/// Goes on until a run asks, and gives its card.
fn next_card(p: &Program) -> Value {
    for _ in 0..40 {
        if let Some(card) = card(p, "send_messages") {
            return card;
        }
        skip(p);
    }
    panic!("no run: {:#?}", p.get("/home"));
}

fn clean_run(p: &Program) {
    let card = next_card(p);
    p.decide(&card, json!({"answer": "send"}));
    after(p, 601);
    after(p, 1);
}

fn clean_answer(p: &Program, n: usize) {
    let card = asks(p, PEOPLE[n % 3]).unwrap();
    let first = json!({"answer": "first"});
    let own = json!({"answer": "own_words", "text": OPEN});
    let before = card["customer"]["from_before"] == true;
    p.decide(&card, if before { first } else { own });
    after(p, 601);
    after(p, 1);
}

/// The owner says yes to every offer, or to every version that waits.
fn yes_to_all(p: &Program, kind: &str) -> usize {
    let mut n = 0;
    while let Some(card) = card(p, kind) {
        p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
        n += 1;
    }
    n
}

/// Three people who pay on one day. The reminders and the opening hours have both earned it, and
/// the owner said yes to both. It is Monday the 25th of a month, days before the next reminder.
fn trusted() -> (Files, u64) {
    static MADE: OnceLock<(Files, u64)> = OnceLock::new();
    MADE.get_or_init(|| {
        let p = Program::new(true);
        p.approved(&[
            ("Sari Contoh", 1, 5),
            ("Budi Contoh", 1, 5),
            ("Rina Umpama", 1, 5),
        ]);
        let fact = json!({"name": "Jam buka", "value": "08:00 sampai 17:00"});
        p.post("/facts", fact);
        for _ in 0..NEEDED {
            clean_run(&p);
        }
        // The first answer is in own words, so it is not one of the same.
        for n in 0..=NEEDED as usize {
            clean_answer(&p, n);
        }
        assert_eq!(yes_to_all(&p, "more_trust"), 2);
        assert_eq!(levels(&p), ["by_itself", "by_itself"]);
        p.post("/practice/skip", json!({"to": "day"}));
        (files(&p), p.now())
    })
    .clone()
}

fn start(channel: Channel) -> Program {
    let (made, now) = trusted();
    put(&made, now, channel)
}

fn trust(p: &Program) -> [Value; 2] {
    let view = p.get("/answers");
    let classes = view["classes"].as_array().unwrap().clone();
    let hours = classes.iter().find(|c| c["id"] == "hours").unwrap();
    let reminders = p.get("/home")["automations"][0]["trust"].clone();
    [reminders, hours["trust"].clone()]
}

fn levels(p: &Program) -> [String; 2] {
    trust(p).map(|t| t["level"].as_str().unwrap_or("off").to_string())
}

fn counts(p: &Program) -> [u64; 2] {
    trust(p).map(|t| t["clean"].as_u64().unwrap_or(0))
}

fn sent(p: &Program) -> usize {
    let all = PEOPLE.iter().flat_map(|a| p.thread(a));
    all.filter(|(from, _)| from == "business").count()
}

fn lines(p: &Program) -> Vec<Value> {
    let text = std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap();
    text.lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// The keys of what left since this receipt, and the keys the owner was asked about.
fn left_and_asked(p: &Program, from: usize) -> (BTreeSet<String>, BTreeSet<String>) {
    let (mut left, mut asked) = (BTreeSet::new(), BTreeSet::new());
    for (n, line) in lines(p).iter().enumerate() {
        let all = line.to_string();
        let text = |k: &str| {
            let v = line.pointer(&format!("/fields/{k}")).or(line.get(k));
            v.and_then(Value::as_str).unwrap_or("").to_string()
        };
        if all.contains("\"message_sent\"") && n >= from {
            assert!(all.contains("mock-two"), "another channel: {all}");
            left.insert(text("operation_id"));
        }
        if all.contains("\"message_asked\"") {
            asked.insert(text("conversation_id"));
        }
    }
    (left, asked)
}

/// The first practice chat has everything; by the second one there is nothing.
#[test]
fn by_another_channel_every_message_asks_and_the_count_starts_at_zero() {
    let mut p = start(Channel::practice());
    assert_eq!(levels(&p), ["by_itself", "by_itself"]);
    let (before, receipts) = (sent(&p), lines(&p).len());
    p.restart_by(other());
    p.tick();
    let row = p.get("/home")["automations"][0].clone();
    assert_eq!(row["state"], "waiting_for_yes", "{row}");
    assert_ne!(levels(&p)[0], "by_itself");
    assert_ne!(levels(&p)[1], "by_itself");
    let told = p.get("/home").to_string();
    assert!(
        told.contains("now go through the second practice chat"),
        "{told}"
    );
    // Without the new yes nothing leaves, and nobody can be answered by the old one.
    let asked = asks(&p, "K02").unwrap();
    let path = format!("/decisions/{}", asked["id"].as_str().unwrap());
    assert_eq!(p.refused(&path, json!({"answer": "first"})).0, 422);
    let version = p
        .open()
        .into_iter()
        .find(|c| c["kind"] == "approve_automation");
    let version = version.unwrap();
    assert!(version["about"]
        .to_string()
        .contains("the second practice chat"));
    p.decide(&version, json!({"answer": "approve", "owner_code": CODE}));
    assert_eq!(counts(&p), [0, 0]);
    assert_eq!(levels(&p), ["asks", "asks"]);
    let asked = card(&p, "customer_asks").unwrap();
    p.decide(&asked, json!({"answer": "first"}));
    after(&p, 601);
    after(&p, 1);
    assert_eq!(sent(&p), before + 1);
    // Every run and every question asks, up to the twentieth and no earlier offer.
    for n in 1..NEEDED {
        if n % 5 == 0 {
            p.restart();
        }
        clean_answer(&p, n as usize);
        clean_run(&p);
        assert!(card(&p, "more_trust").is_none(), "after {n}");
        assert_eq!(levels(&p), ["asks", "asks"], "after {n}");
    }
    assert_eq!(sent(&p), before + 1 + 4 * (NEEDED as usize - 1));
    let (left, asked) = left_and_asked(&p, receipts);
    assert_eq!(left.len(), 1 + 4 * (NEEDED as usize - 1));
    assert!(left.is_subset(&asked), "{:?}", left.difference(&asked));
    // By the new way it is earned again.
    clean_run(&p);
    clean_answer(&p, 0);
    assert_eq!(yes_to_all(&p, "more_trust"), 2);
    assert_eq!(levels(&p), ["by_itself", "by_itself"]);
}

/// Back to the first one: what was earned there once does not come back.
#[test]
fn going_back_starts_at_zero_too() {
    let mut p = start(Channel::practice());
    let before = sent(&p);
    p.restart_by(other());
    p.tick();
    assert_eq!(yes_to_all(&p, "approve_automation"), 1);
    p.restart_by(Channel::practice());
    p.tick();
    assert_eq!(p.open().len(), 1, "{:#?}", p.open());
    assert_eq!(yes_to_all(&p, "approve_automation"), 1);
    p.restart();
    assert_eq!(levels(&p), ["asks", "asks"]);
    assert_eq!(counts(&p), [0, 0]);
    assert!(asks(&p, "K01").is_some());
    next_card(&p);
    after(&p, 3_600);
    assert_eq!(sent(&p), before);
}

/// The same for a count that is only on its way.
#[test]
fn a_few_clean_ones_do_not_come_back_either() {
    let mut p = Program::new(true);
    p.approved(&[
        ("Sari Contoh", 1, 5),
        ("Budi Contoh", 1, 5),
        ("Rina Umpama", 1, 5),
    ]);
    p.post(
        "/facts",
        json!({"name": "Jam buka", "value": "08:00 sampai 17:00"}),
    );
    for n in 0..3 {
        clean_answer(&p, n);
    }
    clean_run(&p);
    clean_run(&p);
    assert_eq!(counts(&p), [2, 2]);
    for channel in [other(), Channel::practice()] {
        p.restart_by(channel);
        p.tick();
        assert_eq!(yes_to_all(&p, "approve_automation"), 1);
        assert_eq!(counts(&p), [0, 0]);
    }
}

/// The kinds of thing that can wait when the channel changes.
const WAITS: [&str; 5] = [
    "a run by itself",
    "a run on a card",
    "an answer by itself",
    "an answer of the owner",
    "a run by itself in a pause",
];

/// A program with this waiting. Gives also who still has to hear about today.
fn waiting(what: &str) -> Program {
    let p = start(Channel::practice());
    match what {
        "a run by itself" | "a run by itself in a pause" => {
            while p.get("/home")["leaving_soon"] == json!([]) {
                skip(&p);
            }
            if what.ends_with("pause") {
                p.post("/pause", json!({"on": true}));
            }
        }
        "a run on a card" => {
            let id = p.get("/home")["automations"][0]["id"].clone();
            let path = format!("/automations/{}", id.as_str().unwrap());
            p.post(&path, json!({"action": "ask_again"}));
            next_card(&p);
        }
        "an answer by itself" => assert!(asks(&p, "K02").is_none()),
        "an answer of the owner" => {
            p.post("/answer-classes/hours", json!({"action": "ask_again"}));
            let card = asks(&p, "K02").unwrap();
            p.decide(&card, json!({"answer": "first"}));
        }
        other => panic!("{other}"),
    }
    p
}

/// After the change: nothing of before leaves, the owner says yes, and whoever was waited for gets
/// their message once, by the new channel, after a card.
fn follow_up(p: &Program, what: &str, before: usize) {
    let started = lines(p).len();
    after(p, 700);
    assert_eq!(sent(p), before, "{what}: left without a yes");
    assert_eq!(yes_to_all(p, "approve_automation"), 1, "{what}");
    // The yes can come before the pause ends.
    if what.ends_with("pause") {
        p.post("/pause", json!({"on": false, "owner_code": CODE}));
    }
    p.tick();
    let kind = if what.contains("answer") {
        "customer_asks"
    } else {
        "send_messages"
    };
    let card = card(p, kind).unwrap_or_else(|| panic!("{what}: {:#?}", p.get("/home")));
    let answer = if kind == "customer_asks" {
        "first"
    } else {
        "send"
    };
    p.decide(&card, json!({ "answer": answer }));
    after(p, 601);
    after(p, 601);
    let one = if kind == "customer_asks" { 1 } else { 3 };
    assert_eq!(sent(p), before + one, "{what}");
    assert!(p.open().is_empty(), "{what}: {:#?}", p.open());
    let (left, asked) = left_and_asked(p, started);
    assert!(left.is_subset(&asked), "{what}");
    assert_eq!(p.get("/receipts")["adds_up"], true);
}

#[test]
fn what_waits_when_the_channel_changes_asks_again_and_goes_once() {
    trusted();
    std::thread::scope(|s| {
        for what in WAITS {
            s.spawn(move || {
                let mut p = waiting(what);
                let before = sent(&p);
                p.restart_by(other());
                p.tick();
                follow_up(&p, what, before);
            });
        }
    });
}

/// Another try on the same day: there and back, and there again.
#[test]
fn there_and_back_on_one_day_loses_nothing() {
    let mut p = waiting("a run by itself");
    let before = sent(&p);
    p.restart_by(other());
    p.tick();
    p.restart_by(Channel::practice());
    p.tick();
    assert_eq!(yes_to_all(&p, "approve_automation"), 1);
    p.tick();
    let card = card(&p, "send_messages").unwrap();
    assert_eq!(card["messages"].as_array().unwrap().len(), 3);
    p.decide(&card, json!({"answer": "send"}));
    after(&p, 601);
    assert_eq!(sent(&p), before + 3);
}

/// There and back again and again on one day, with a yes and a card each time: the reminder of that
/// day is asked every time, and goes once.
#[test]
fn there_and_back_many_times_on_one_day_asks_every_time() {
    let mut p = waiting("a run by itself");
    let before = sent(&p);
    for n in 0..5 {
        let channel = if n % 2 == 0 {
            other()
        } else {
            Channel::practice()
        };
        p.restart_by(channel);
        p.tick();
        assert_eq!(yes_to_all(&p, "approve_automation"), 1, "{n}");
        p.tick();
        let card = card(&p, "send_messages").unwrap_or_else(|| panic!("{n}: nothing is asked"));
        assert_eq!(card["messages"].as_array().unwrap().len(), 3, "{n}");
        // Once with the messages on their way, too.
        if n == 2 {
            p.decide(&card, json!({"answer": "send"}));
        }
        assert_eq!(sent(&p), before, "{n}");
    }
    let card = card(&p, "send_messages").unwrap();
    p.decide(&card, json!({"answer": "send"}));
    after(&p, 601);
    after(&p, 86_400);
    assert_eq!(sent(&p), before + 3);
}

/// While no automation is on there is nobody to answer, and what a kind of question earned stands
/// still. It starts at zero all the same.
#[test]
fn a_kind_of_question_starts_at_zero_while_no_automation_is_on() {
    let mut p = start(Channel::practice());
    let id = p.get("/home")["automations"][0]["id"].clone();
    let path = format!("/automations/{}", id.as_str().unwrap());
    p.post(&path, json!({"action": "stop"}));
    for channel in [other(), Channel::practice()] {
        p.restart_by(channel);
        p.tick();
    }
    assert!(p.open().is_empty(), "{:#?}", p.open());
    let words = "remind my tenants three days before the rent is due";
    let told = p.post("/tell", json!({"words": words, "pasted": null}));
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    p.post(&path, json!({"this_is_it": true}));
    assert_eq!(yes_to_all(&p, "approve_automation"), 1);
    assert_eq!((&*levels(&p)[1], counts(&p)[1]), ("asks", 0));
    assert!(asks(&p, "K02").is_some());
}

/// Every state that was on the disk while this happens, with the number of receipts it knows.
/// `None` when the watcher missed one: a crash made from an older state and newer receipts never
/// happened. Each save counts the revision up by one, so a gap shows the miss.
fn kept_on_the_way(
    p: &mut Program,
    act: impl FnOnce(&mut Program),
) -> Option<Vec<(usize, Vec<u8>)>> {
    let path = p.folder.join("state.json");
    let first = std::fs::read(&path).unwrap();
    let done = AtomicBool::new(false);
    std::thread::scope(|s| {
        let watcher = s.spawn(|| {
            let mut all = vec![first];
            loop {
                // Looks once more after the end.
                let last = done.load(Ordering::SeqCst);
                if let Ok(now) = std::fs::read(&path) {
                    if all.last() != Some(&now) {
                        all.push(now);
                    }
                }
                if last {
                    return all;
                }
            }
        });
        act(p);
        done.store(true, Ordering::SeqCst);
        let known = |state: &Vec<u8>| {
            let label = state.split(|b| *b == b'\n').next().unwrap();
            let label: Value = serde_json::from_slice(label).unwrap();
            label["receipts"].as_u64().unwrap() as usize
        };
        let all = watcher.join().unwrap();
        let revision = |state: &Vec<u8>| {
            let saved = state.split(|b| *b == b'\n').nth(1).unwrap();
            let saved: Value = serde_json::from_slice(saved).unwrap();
            saved["revision"].as_u64().unwrap()
        };
        let seen_all = all
            .windows(2)
            .all(|w| revision(&w[1]) == revision(&w[0]) + 1);
        seen_all.then(|| all.into_iter().map(|s| (known(&s), s)).collect())
    })
}

/// The program ends after every receipt of the change, with the state that was on the disk then, and
/// starts again by the new channel. Once more with the state of before for all of them, as when the
/// newest one cannot be read: then something may be lost, but nothing leaves without a question.
#[test]
fn a_crash_after_any_receipt_of_the_change_gives_no_more_freedom_and_loses_nothing() {
    trusted();
    let places = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for what in WAITS {
            let places = &places;
            s.spawn(move || {
                // A busy machine can keep the watcher from a write. Then the change is made again.
                let (p, chat, old, states) = (0..20)
                    .find_map(|_| {
                        let mut p = waiting(what);
                        let chat = files(&p)[2].clone();
                        let old = lines(&p).len();
                        let states = kept_on_the_way(&mut p, |p| {
                            p.restart_by(other());
                            p.tick();
                        })?;
                        Some((p, chat, old, states))
                    })
                    .unwrap_or_else(|| panic!("{what}: a write was missed 20 times"));
                // Before, what is owed, the change, and after it.
                assert!(states.len() >= 4, "{what}: {}", states.len());
                let new = files(&p)[1].clone();
                let ends = new.iter().enumerate().filter(|(_, b)| **b == b'\n');
                let ends: Vec<usize> = ends.map(|(end, _)| end).collect();
                let mut mine = Vec::new();
                for (n, (from, state)) in states.iter().enumerate() {
                    let until = states.get(n + 1).map_or(ends.len(), |(next, _)| *next);
                    for count in old.max(*from)..=until {
                        let cut = new[..=ends[count - 1]].to_vec();
                        mine.push((what, true, [state.clone(), cut, chat.clone()], p.now()));
                    }
                }
                for end in &ends[old..] {
                    let first = states[0].1.clone();
                    let cut = [first, new[..=*end].to_vec(), chat.clone()];
                    mine.push((what, false, cut, p.now()));
                }
                places.lock().unwrap().extend(mine);
            });
        }
    });
    assert!(places.lock().unwrap().len() >= 80);
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| loop {
                let Some((what, whole, cut, now)) = places.lock().unwrap().pop() else {
                    return;
                };
                let p = put(&cut, now, other());
                let (before, started) = (sent(&p), lines(&p).len());
                p.tick();
                assert_ne!(p.get("/status")["mode"], "stopped", "{what}");
                assert!(levels(&p).iter().all(|l| l != "by_itself"), "{what}");
                if whole {
                    follow_up(&p, what, before);
                    continue;
                }
                if what.ends_with("pause") {
                    p.post("/pause", json!({"on": false, "owner_code": CODE}));
                }
                after(&p, 700);
                assert_eq!(sent(&p), before, "{what}: left without a yes");
                yes_to_all(&p, "approve_automation");
                after(&p, 700);
                assert_eq!(sent(&p), before, "{what}: left without a yes");
                let (left, _) = left_and_asked(&p, started);
                assert!(left.is_empty());
            });
        }
    });
}

/// A new business starts by the channel it has, without a word about a change.
#[test]
fn a_new_business_starts_by_its_channel() {
    let mut p = Program::new(true);
    p.off();
    std::fs::remove_dir_all(&p.folder).unwrap();
    p.restart_by(other());
    assert_eq!(p.now(), MONDAY);
    p.approved(&[("Sari Contoh", 1, 5)]);
    clean_run(&p);
    assert_eq!(p.thread("K01").len(), 1);
    assert!(!p.get("/home").to_string().contains("now go through"));
    let (left, asked) = left_and_asked(&p, 0);
    assert_eq!(left.len(), 1, "{:?}", lines(&p));
    assert!(
        left.is_subset(&asked),
        "{}",
        std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap()
    );
}

// ---- T-VF-956: what was past its time, or could not be written, when the channel changed ----

/// The same as above for what had passed its ten minutes without leaving: held by a pause, or not
/// written to the chat. Nothing of it goes without a yes, and nobody is forgotten.
#[test]
fn what_is_past_its_time_when_the_channel_changes_is_asked_again_too() {
    trusted();
    std::thread::scope(|s| {
        for what in WAITS {
            for how in ["held", "not written"] {
                s.spawn(move || {
                    if what.ends_with("pause") {
                        return;
                    }
                    let mut p = waiting(what);
                    let before = sent(&p);
                    let chat = p.folder.join("mock-chat.jsonl");
                    let mode = |bits: u32| {
                        use std::os::unix::fs::PermissionsExt;
                        std::fs::set_permissions(&chat, std::fs::Permissions::from_mode(bits))
                            .unwrap();
                    };
                    if what.ends_with("card") {
                        return;
                    }
                    if how == "held" {
                        p.post("/pause", json!({"on": true}));
                        after(&p, 1_200);
                    } else {
                        mode(0o444);
                        after(&p, 601);
                        mode(0o644);
                    }
                    assert_eq!(sent(&p), before, "{what}, {how}");
                    p.restart_by(other());
                    if how == "held" {
                        p.post("/pause", json!({"on": false, "owner_code": CODE}));
                    }
                    p.tick();
                    let place = format!("{what}, {how}");
                    follow_up(&p, what, before);
                    let _ = place;
                });
            }
        }
    });
}

/// Nobody knows if a message by the old channel arrived. After the change the owner says "send it
/// again": it was approved for the old way, so it does not go by the new one without a new yes.
#[test]
fn send_again_after_the_channel_changed_does_not_go_without_a_yes() {
    let mut p = waiting("a run by itself");
    let before = files(&p);
    after(&p, 601);
    let all = files(&p);
    let receipts = String::from_utf8(all[1].clone()).unwrap();
    let mut end = before[1].len();
    for line in receipts[end..].split_inclusive('\n') {
        end += line.len();
        if line.contains("send_started") {
            break;
        }
    }
    let cut = [before[0].clone(), all[1][..end].to_vec(), before[2].clone()];
    let now = p.now();
    p.off();
    let mut q = put(&cut, now, Channel::practice());
    q.tick();
    let was = sent(&q);
    q.restart_by(other());
    q.tick();
    let unsure = card(&q, "not_sure_it_arrived").expect("asked about it");
    let said = q.decide(&unsure, json!({"answer": "send_again"}));
    // No time is promised for what will not go.
    let said = said["message"].as_str().unwrap().to_string();
    assert!(said.starts_with("It will not go out: "), "{said}");
    let started = lines(&q).len();
    after(&q, 700);
    after(&q, 700);
    let (left, asked) = left_and_asked(&q, started);
    assert!(left.is_subset(&asked), "went without a yes");
    assert_eq!(sent(&q), was);
}
