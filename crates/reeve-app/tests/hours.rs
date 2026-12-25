//! T-PL-963: nothing that Reeve starts reaches a customer in the night, whatever held it.

mod common;

use common::{Program, CODE, MONDAY};
use reeve_receipts::sha256_hex;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};

const HOUR: u64 = 3_600;
const DAY: u64 = 24 * HOUR;
/// Friday 29 January, 00:00 in Jakarta. Reminders for the first of February are made at 08:00.
const FRIDAY: u64 = MONDAY + 4 * DAY - 9 * HOUR;

fn hour_of(at: u64) -> u64 {
    (at + 7 * HOUR) % DAY / 60
}

fn business(p: &Program, alias: &str) -> Vec<String> {
    let all = p.thread(alias).into_iter();
    all.filter(|(from, _)| from == "business")
        .map(|(_, text)| text)
        .collect()
}

fn go_to(p: &Program, at: u64) {
    p.clock.store(at, Ordering::SeqCst);
    p.tick();
}

fn says(p: &Program, text: &str) {
    static IDS: AtomicUsize = AtomicUsize::new(0);
    let id = format!("h-{}", IDS.fetch_add(1, Ordering::SeqCst));
    p.post("/chat/K01", json!({"text": text, "message_id": id}));
}

fn pause(p: &Program, on: bool) {
    p.post("/pause", json!({"on": on, "owner_code": CODE}));
}

/// Goes on minute by minute over two days, says yes when asked, and gives the moment the message
/// left.
fn when_it_left(p: &Program) -> Option<u64> {
    let end = p.now() + 2 * DAY;
    while p.now() < end {
        for card in p.open() {
            if card["kind"] == "send_messages" {
                p.decide(&card, json!({"answer": "send"}));
            }
        }
        if !business(p, "K01").is_empty() {
            return Some(p.now());
        }
        go_to(p, p.now() + 5 * 60);
    }
    None
}

/// Every way a message is held, ended at every hour of the day.
#[test]
fn whatever_holds_it_and_whenever_that_ends_nothing_leaves_in_the_night() {
    std::thread::scope(|s| {
        for how in ["late yes", "pause", "off", "crash", "go on"] {
            for hour in 8..32 {
                s.spawn(move || {
                    let place = format!("{how}, until {hour}:00");
                    let mut p = Program::new(false);
                    p.approved(&[("Sari Contoh", 1, 5)]);
                    go_to(&p, FRIDAY + 8 * HOUR);
                    let card = p.only("send_messages");
                    let end = FRIDAY + hour * HOUR + 60;
                    let state = p.folder.join("state.json");
                    let before = std::fs::read(&state).unwrap();
                    if how != "late yes" {
                        p.decide(&card, json!({"answer": "send"}));
                    }
                    match how {
                        "late yes" => go_to(&p, end),
                        "pause" => {
                            pause(&p, true);
                            go_to(&p, end);
                            pause(&p, false);
                        }
                        "off" | "crash" => {
                            p.off();
                            if how == "crash" {
                                std::fs::write(&state, before).unwrap();
                            }
                            p.clock.store(end, Ordering::SeqCst);
                            p.restart();
                        }
                        _ => {
                            says(&p, "tolong jangan kirim pesan lagi ya");
                            go_to(&p, end);
                            p.decide(&p.only("customer_asks"), json!({"answer": "go_on"}));
                        }
                    }
                    p.tick();
                    let left = when_it_left(&p).unwrap_or_else(|| panic!("{place}: never"));
                    let minute = hour_of(left);
                    assert!((480..=1_215).contains(&minute), "{place}: {minute}");
                    assert_eq!(business(&p, "K01").len(), 1, "{place}");
                    // In the day nothing waits longer than its ten minutes.
                    if hour < 20 {
                        assert!(left <= end + 1_200, "{place}: {}", left - end);
                    } else if hour > 20 {
                        // At 20:01 the ten minutes of a yes from before may still end.
                        assert_eq!(left / DAY, (FRIDAY + 32 * HOUR) / DAY, "{place}");
                    }
                });
            }
        }
    });
}

/// The two sides of the last minute: a yes at 20:00 finishes its ten minutes, a yes one second later
/// is for the morning, and the owner reads that before and after.
#[test]
fn a_yes_at_the_last_minute_leaves_and_one_second_later_waits() {
    for (late, leaves) in [(0, true), (1, false)] {
        let mut p = Program::new(false);
        p.approved(&[("Sari Contoh", 1, 5)]);
        go_to(&p, FRIDAY + 20 * HOUR + late);
        let card = p.only("send_messages");
        assert_eq!(card.to_string().contains("in the night"), !leaves);
        let path = format!("/decisions/{}", card["id"].as_str().unwrap());
        let (_, said) = p.call_post(&path, json!({"answer": "send"}));
        let when = if leaves {
            "at 20:10"
        } else {
            "in the morning, Saturday 30 January, 08:00"
        };
        assert_eq!(
            said["message"],
            format!("1 message will go out {when}. You can take it back until then.")
        );
        p.restart();
        go_to(&p, p.now() + 600);
        assert_eq!(business(&p, "K01").len(), usize::from(leaves));
        // It is on the day with its time, and one press takes it back.
        let waiting = p.get("/home")["leaving_soon"].as_array().unwrap().clone();
        assert_eq!(waiting.len(), usize::from(!leaves));
        if let Some(waiting) = waiting.first() {
            assert_eq!(waiting["leaves"]["text"], "Saturday 30 January, 08:00");
            go_to(&p, FRIDAY + 32 * HOUR - 1);
            assert!(business(&p, "K01").is_empty());
            go_to(&p, FRIDAY + 32 * HOUR);
            assert_eq!(business(&p, "K01").len(), 1);
        }
    }
}

/// What is not true any more in the morning does not leave.
#[test]
fn what_waits_for_the_morning_is_looked_at_again() {
    let p = Program::new(false);
    p.approved(&[("Sari Contoh", 1, 5)]);
    go_to(&p, FRIDAY + 22 * HOUR);
    p.decide(&p.only("send_messages"), json!({"answer": "send"}));
    p.post("/people/K01", json!({"paid": true}));
    go_to(&p, FRIDAY + 33 * HOUR);
    assert!(business(&p, "K01").is_empty());
    assert_eq!(p.get("/home")["leaving_soon"], json!([]));
}

#[test]
fn the_owner_answers_a_customer_at_any_hour() {
    let p = Program::new(false);
    p.approved(&[("Sari Contoh", 20, 5)]);
    go_to(&p, FRIDAY + 23 * HOUR);
    says(&p, "is parking included?");
    let card = p.only("customer_asks");
    p.decide(&card, json!({"answer": "own_words", "text": "Yes, it is."}));
    go_to(&p, p.now() + 600);
    assert_eq!(business(&p, "K01").len(), 1);
}

fn told(p: &Program, words: &str) -> (Value, String) {
    let told = p.post("/tell", json!({"words": words, "pasted": null}));
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    (told, path)
}

/// Setting one up in the night: one question, with the nearest good time first.
#[test]
fn a_time_in_the_night_is_asked_about_when_it_is_set_up() {
    for (words, place) in [
        (
            "remind my tenants three days before the rent is due at 23:45",
            "chat",
        ),
        (
            "post \"New cakes this week\" on the page every monday at 23:45",
            "page",
        ),
    ] {
        let p = Program::new(false);
        p.set_up();
        p.add("Sari Contoh", 1, 5);
        let (view, path) = told(&p, words);
        assert_eq!(view["step"], "question", "{words}: {view:#}");
        let question = &view["question"];
        assert!(question["question"]
            .as_str()
            .unwrap()
            .starts_with("23:45 is too late or too early"));
        assert_eq!(
            question["options"][0],
            json!({"answer": "19:50", "label": "19:50", "recommended": true})
        );
        assert_eq!(p.refused(&path, json!({"answer": "23:45"})).0, 422);
        assert_eq!(p.refused(&path, json!({"this_is_it": true})).0, 422);
        let view = p.post(&path, json!({"answer": "19:50"}));
        assert_eq!(
            (&view["step"], &view["proposal"]["time"]),
            (&json!("proposal"), &json!("19:50"))
        );
        assert_eq!(view["proposal"]["place"], place);
        let (code, no) = p.refused(&path, json!({"change": {"time": "19:51"}}));
        assert_eq!(code, 422);
        assert!(no.to_string().contains("from 08:00 to 19:50"), "{no}");
    }
    // A note for the owner alone may come at any hour from 08:00.
    let p = Program::new(false);
    p.set_up();
    p.add("Sari Contoh", 1, 5);
    let (view, _) = told(&p, "tell me every monday at 21:30 to call the baker");
    assert_eq!(view["step"], "proposal", "{view:#}");
    assert_eq!(view["proposal"]["time"], "21:30");
}

/// Changes the saved state of a program that is off, with its checksum.
fn with_hours(p: &mut Program, until: u16) {
    p.off();
    let path = p.folder.join("state.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let (label, state) = text.split_once('\n').unwrap();
    let mut label: Value = serde_json::from_str(label).unwrap();
    let mut state: Value = serde_json::from_str(state).unwrap();
    state["hours"] = json!({"from": 480, "until": until});
    let state = state.to_string();
    label["sha256"] = json!(sha256_hex(state.as_bytes()));
    std::fs::write(&path, format!("{label}\n{state}\n")).unwrap();
    p.restart();
}

/// An automation from before the rule runs at 23:45. The owner is asked once for a better time, and it
/// never goes silent.
#[test]
fn one_that_runs_in_the_night_already_asks_once_for_a_better_time() {
    for yes in [true, false] {
        let mut p = Program::new(false);
        p.set_up();
        p.add("Sari Contoh", 1, 5);
        with_hours(&mut p, 1_439);
        let words = "remind my tenants three days before the rent is due at 23:45";
        let (_, path) = told(&p, words);
        // 23:59 less ten minutes.
        p.post(&path, json!({"this_is_it": true}));
        let card = p.only("approve_automation");
        p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
        with_hours(&mut p, 1_200);
        p.tick();
        let card = p.only("approve_automation");
        assert_eq!(card["about"][0]["label"], "New time");
        let line =
            "Rent reminders runs at 23:45, and Reeve sends nothing to customers after 20:00.";
        assert!(p.get("/home")["attention"].to_string().contains(line));
        if yes {
            p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
            go_to(&p, FRIDAY + 19 * HOUR + 50 * 60);
            p.decide(&p.only("send_messages"), json!({"answer": "send"}));
            go_to(&p, p.now() + 600);
            assert_eq!(business(&p, "K01").len(), 1);
            continue;
        }
        p.decide(&card, json!({"answer": "not_yet"}));
        p.restart();
        for _ in 0..3 {
            p.wait(DAY / 2);
            assert!(p.open().is_empty(), "asked once: {:#?}", p.open());
        }
        // The old one goes on: it asks in the night, and its message leaves in the morning.
        go_to(&p, FRIDAY + 23 * HOUR + 45 * 60);
        p.decide(&p.only("send_messages"), json!({"answer": "send"}));
        go_to(&p, p.now() + 600);
        assert!(business(&p, "K01").is_empty());
        go_to(&p, FRIDAY + 32 * HOUR);
        assert_eq!(business(&p, "K01").len(), 1);
    }
}

// ---- T-VF-956: more ways into the night ----

/// A yes during the day, the program could not write to the chat until late at night.
#[test]
fn a_try_again_in_the_night_does_not_leave() {
    let p = Program::new(false);
    p.approved(&[("Sari Contoh", 1, 5)]);
    go_to(&p, FRIDAY + 19 * HOUR);
    let card = p.only("send_messages");
    p.decide(&card, json!({"answer": "send"}));
    let chat = p.folder.join("mock-chat.jsonl");
    std::fs::write(&chat, "").ok();
    let mode = |bits: u32| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&chat, std::fs::Permissions::from_mode(bits)).unwrap();
    };
    mode(0o444);
    go_to(&p, FRIDAY + 19 * HOUR + 700);
    mode(0o644);
    assert!(business(&p, "K01").is_empty());
    go_to(&p, FRIDAY + 23 * HOUR);
    assert!(business(&p, "K01").is_empty());
    let left = when_it_left(&p).expect("in the morning");
    assert!((480..=1_215).contains(&hour_of(left)), "{}", hour_of(left));
}

/// The program ended while it was sending. The owner says "send again" at 23:00.
#[test]
fn send_again_in_the_night_waits_for_the_morning() {
    let mut p = Program::new(false);
    p.approved(&[("Sari Contoh", 1, 5)]);
    go_to(&p, FRIDAY + 19 * HOUR);
    let card = p.only("send_messages");
    p.decide(&card, json!({"answer": "send"}));
    let files = ["state.json", "receipts.jsonl"].map(|f| p.folder.join(f));
    let state = std::fs::read(&files[0]).unwrap();
    go_to(&p, FRIDAY + 19 * HOUR + 700);
    p.off();
    let receipts = std::fs::read_to_string(&files[1]).unwrap();
    let mut end = 0;
    for line in receipts.split_inclusive('\n') {
        end += line.len();
        if line.contains("send_started") {
            break;
        }
    }
    std::fs::write(&files[0], state).unwrap();
    std::fs::write(&files[1], &receipts[..end]).unwrap();
    std::fs::write(p.folder.join("mock-chat.jsonl"), "").unwrap();
    let _ = std::fs::remove_file(p.folder.join("state.previous.json"));
    p.clock.store(FRIDAY + 23 * HOUR, Ordering::SeqCst);
    p.restart();
    p.tick();
    let card = p.only("not_sure_it_arrived");
    p.decide(&card, json!({"answer": "send_again"}));
    go_to(&p, FRIDAY + 23 * HOUR + 1_000);
    assert!(business(&p, "K01").is_empty());
    let left = when_it_left(&p).expect("in the morning");
    assert!((480..=1_215).contains(&hour_of(left)), "{}", hour_of(left));
    assert_eq!(business(&p, "K01").len(), 1);
}
