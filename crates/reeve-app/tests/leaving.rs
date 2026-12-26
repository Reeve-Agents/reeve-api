//! T-PL-955: right before a message leaves, Reeve asks once more if it is still true, whatever held
//! it: its ten minutes, a pause, the program being off, or a program that ended half way.

mod common;

use common::{Program, CODE, MONDAY};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

const HOUR: u64 = 3_600;
const DAY: u64 = 24 * HOUR;
/// Friday 29 January, 08:00: three days before the first of February.
const FRIDAY: u64 = MONDAY + 4 * DAY - HOUR;

/// What keeps a message from leaving.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Hold {
    TenMinutes,
    /// Paused for this long.
    Pause(u64),
    /// The program is off for this long.
    Off(u64),
    /// The program ended before it could save the yes, and was off for this long.
    Crash(u64),
}

const HOLDS: [Hold; 9] = [
    Hold::TenMinutes,
    Hold::Pause(2 * HOUR),
    Hold::Off(2 * HOUR),
    Hold::Crash(2 * HOUR),
    Hold::Pause(20 * HOUR),
    Hold::Pause(30 * HOUR),
    Hold::Off(30 * HOUR),
    Hold::Pause(7 * DAY),
    Hold::Off(7 * DAY),
];

impl Hold {
    fn long(self) -> u64 {
        match self {
            Hold::TenMinutes => 0,
            Hold::Pause(s) | Hold::Off(s) | Hold::Crash(s) => s,
        }
    }
}

/// What can happen meanwhile, and a word of the reason the owner then reads.
const CHANGES: [(&str, &str); 9] = [
    ("nothing", ""),
    ("paid", "they have paid"),
    ("removed", "off your list"),
    ("amount", "has changed"),
    ("due day", "has changed"),
    ("name", "has changed"),
    ("stop", "STOP"),
    ("automation stopped", "stopped or changed"),
    ("may mean stop", ""),
];

/// Does it, and says whether Reeve let it happen.
fn change(p: &mut Program, what: &str) -> bool {
    let person = |body: Value| p.call_post("/people/K01", body).0 == 200;
    match what {
        "nothing" => true,
        "paid" => {
            // After the first of February that date is the last one.
            let key = if p.now() < MONDAY + 8 * DAY - 9 * HOUR {
                "paid"
            } else {
                "last_paid"
            };
            person(json!({key: true}))
        }
        "removed" => person(json!({"remove": true})),
        "amount" => person(json!({"amount": 900_000})),
        "due day" => person(json!({"due_day": 9})),
        "name" => person(json!({"name": "Sari Baru"})),
        "stop" => {
            p.says("K01", "STOP");
            true
        }
        "may mean stop" => {
            p.says("K01", "tolong jangan kirim pesan lagi ya");
            true
        }
        "automation stopped" => {
            let id = p.get("/home")["automations"][0]["id"].clone();
            let path = format!("/automations/{}", id.as_str().unwrap());
            p.post(&path, json!({"action": "stop"}));
            true
        }
        other => panic!("{other}"),
    }
}

fn lines(p: &Program) -> String {
    let home = p.get("/home");
    let all = ["attention", "activity"].map(|k| home[k].as_array().unwrap().clone());
    let all = all.iter().flatten();
    let all: Vec<&str> = all.map(|l| l["text"].as_str().unwrap()).collect();
    all.join("\n")
}

fn pause(p: &Program, on: bool) {
    p.post("/pause", json!({"on": on, "owner_code": CODE}));
}

/// One message to K01 (Sari) and one to K02 (Budi), approved, held, and meanwhile something changes
/// about Sari. Budi's message is still true every time.
fn held(hold: Hold, what: &str) -> Option<Program> {
    let mut p = Program::new(false);
    p.approved(&[("Sari Contoh", 1, 1_500_000), ("Budi Contoh", 1, 800_000)]);
    p.wait(FRIDAY - p.now());
    let card = p.only("send_messages");
    let state = p.folder.join("state.json");
    let before = std::fs::read(&state).unwrap();
    p.decide(&card, json!({"answer": "send"}));
    if let Hold::Pause(_) = hold {
        pause(&p, true);
    }
    if let Hold::Crash(_) = hold {
        p.off();
        std::fs::write(&state, before).unwrap();
    }
    let later = p.now() + hold.long();
    if matches!(hold, Hold::Off(_)) {
        p.off();
    }
    p.clock.store(later, Ordering::SeqCst);
    p.restart();
    let place = format!("{hold:?}, {what}");
    assert_ne!(p.get("/status")["mode"], "stopped", "{place}");
    let done = change(&mut p, what);
    // While it can still be taken back, Reeve asks the owner to do that first.
    if !done {
        assert!(
            p.now() < FRIDAY + 600 || matches!(hold, Hold::Crash(_)),
            "{place}"
        );
        return None;
    }
    p.restart();
    if let Hold::Pause(_) = hold {
        assert!(p.thread("K02").is_empty(), "{place}");
        pause(&p, false);
    }
    p.tick();
    Some(p)
}

fn got(p: &Program, alias: &str) -> usize {
    p.thread(alias)
        .iter()
        .filter(|(from, _)| from == "business")
        .count()
}

fn check(hold: Hold, what: &str, reason: &str) {
    let place = format!("{hold:?}, {what}");
    let Some(p) = held(hold, what) else { return };
    // The first of February is over: the text says "is due on 1 February".
    let past = hold.long() > 3 * DAY;
    let late = !past && hold.long() >= 16 * HOUR;
    let everyone_off = what == "automation stopped";
    // The same reminder with other words: asked again, and it needs a yes of its own.
    let new_words = !past && ["amount", "name"].contains(&what);
    let after = |p: &Program| {
        p.tick();
        p.clock.fetch_add(601, Ordering::SeqCst);
        p.tick();
    };
    after(&p);
    if let Hold::Crash(_) = hold {
        // The yes was in the receipts, but its message was lost with the state: asked again.
        for card in p.open() {
            if card["kind"] == "send_messages" {
                p.decide(&card, json!({"answer": "send"}));
            }
        }
        after(&p);
    }
    if late {
        assert_eq!(
            got(&p, "K01") + got(&p, "K02"),
            0,
            "{place}: left without a new yes"
        );
        let open = p.open();
        let card = open.iter().find(|c| c["kind"] == "send_messages");
        assert_eq!(card.is_none(), everyone_off, "{place}: {open:#?}");
        if let Some(card) = card {
            let to: Vec<&str> = card["messages"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| m["to"]["alias"].as_str().unwrap())
                .collect();
            let both = what == "nothing" || new_words;
            assert_eq!(to.contains(&"K01"), both, "{place}");
            assert!(to.contains(&"K02"), "{place}");
            let about = card["about"].to_string();
            assert!(about.contains("could not leave on its day"), "{place}");
            assert_eq!(about.contains("with the new message"), new_words, "{place}");
            p.decide(card, json!({"answer": "send"}));
            after(&p);
            if hold.long() == 20 * HOUR {
                // It is four in the morning: this yes is for eight o'clock.
                assert_eq!(got(&p, "K02"), 0, "{place}: in the night");
                p.wait(4 * HOUR);
            }
        }
    }
    let new_yes = new_words && (late || matches!(hold, Hold::Crash(_)));
    let sari = usize::from((what == "nothing" && !past) || new_yes);
    if new_yes {
        let word = if what == "name" {
            "Sari Baru"
        } else {
            "Rp900,000"
        };
        let old = |(from, text): &(String, String)| from == "business" && !text.contains(word);
        assert!(!p.thread("K01").iter().any(old), "{place}: the old words");
    }
    assert_eq!(got(&p, "K01"), sari, "{place}: {}", lines(&p));
    let budi = usize::from(!everyone_off && !past);
    assert_eq!(got(&p, "K02"), budi, "{place}: {}", lines(&p));
    let told = lines(&p);
    if past && !everyone_off {
        assert!(
            told.contains("Budi Contoh was not sent: the date in it has passed"),
            "{place}: {told}"
        );
    }
    // Taken back at once where it still could be; otherwise the reason is on the day.
    if !matches!(hold, Hold::TenMinutes | Hold::Crash(_)) && !reason.is_empty() {
        let over = past
            && told
                .matches("was not sent: the date in it has passed")
                .count()
                == 2;
        assert!(told.contains(reason) || over, "{place}: {told}");
        let receipts = p.get("/receipts");
        let all = receipts["receipts"].as_array().unwrap().iter();
        let ended = all.filter(|r| r["text"].as_str().unwrap().contains("was not sent:"));
        assert!(ended.count() >= 1, "{place}");
    }
    let receipts = p.get("/receipts");
    assert_eq!(receipts["adds_up"], true, "{place}");
    let codes = receipts["receipts"].as_array().unwrap().iter();
    for r in codes {
        assert!(!r["text"].as_str().unwrap().contains('_'), "{place}: {r}");
    }
    // Nothing of it comes back later.
    let (a, b) = (got(&p, "K01"), got(&p, "K02"));
    for _ in 0..4 {
        p.clock.fetch_add(12 * HOUR, Ordering::SeqCst);
        p.tick();
    }
    assert_eq!(
        (got(&p, "K01"), got(&p, "K02")),
        (a, b),
        "{place}: came later"
    );
}

#[test]
fn whatever_held_it_only_what_is_still_true_leaves() {
    std::thread::scope(|s| {
        for hold in HOLDS {
            s.spawn(move || {
                for (what, reason) in CHANGES {
                    check(hold, what, reason);
                }
            });
        }
    });
}

/// A yes holds until the end of the day on which the message was to leave. That is when the hours for
/// messages are over, with a quarter of an hour for what was queued just before.
#[test]
fn a_yes_ends_with_the_day_the_message_was_to_leave_on() {
    let end = 12 * HOUR + 900;
    let p = held(Hold::Pause(end), "nothing").unwrap();
    assert_eq!((got(&p, "K01"), got(&p, "K02")), (1, 1), "at 20:15");
    let p = held(Hold::Pause(end + 1), "nothing").unwrap();
    assert_eq!((got(&p, "K01"), got(&p, "K02")), (0, 0), "one second later");
    let card = p.only("send_messages");
    assert_eq!(card["messages"].as_array().unwrap().len(), 2);
    // Held once more: the second yes is for the second day, and the third for the third.
    p.decide(&card, json!({"answer": "send"}));
    pause(&p, true);
    p.wait(DAY);
    pause(&p, false);
    p.tick();
    let card = p.only("send_messages");
    p.decide(&card, json!({"answer": "send"}));
    p.wait(601);
    assert_eq!((got(&p, "K01"), got(&p, "K02")), (0, 0), "in the night");
    p.wait(12 * HOUR);
    assert_eq!((got(&p, "K01"), got(&p, "K02")), (1, 1));
}

/// The day counts on which it was to leave, not the day of the yes: this one was for the morning.
#[test]
fn a_yes_just_before_midnight_leaves_in_the_morning() {
    let p = Program::new(false);
    p.approved(&[("Sari Contoh", 1, 5)]);
    p.wait(FRIDAY + 16 * HOUR - 300 - p.now());
    p.decide(&p.only("send_messages"), json!({"answer": "send"}));
    p.wait(601);
    assert_eq!(got(&p, "K01"), 0);
    p.wait(8 * HOUR);
    assert_eq!(got(&p, "K01"), 1);
    assert!(p.open().is_empty());
}

/// KEP-26 stays as it is: words that may mean stop hold the message, and "no, go on" lets it leave.
#[test]
fn go_on_lets_a_held_message_leave_when_it_is_still_true() {
    let p = held(Hold::Pause(2 * HOUR), "may mean stop").unwrap();
    assert_eq!(got(&p, "K01"), 0);
    let card = p.only("customer_asks");
    p.decide(&card, json!({"answer": "go_on"}));
    p.tick();
    assert_eq!(got(&p, "K01"), 1);
}

/// A pause held the message of the version before this one: it was approved with other words around
/// it, so it does not leave. (Whether the new one asks for the same date is up to the replacing.)
#[test]
fn a_held_message_of_an_older_version_does_not_leave() {
    let p = Program::new(false);
    p.approved(&[("Sari Contoh", 1, 5)]);
    p.wait(FRIDAY - p.now());
    p.decide(&p.only("send_messages"), json!({"answer": "send"}));
    pause(&p, true);
    p.wait(2 * HOUR);
    p.add("Budi Contoh", 20, 5);
    let id = p.get("/home")["automations"][0]["id"].clone();
    let path = format!("/automations/{}", id.as_str().unwrap());
    p.post(&path, json!({"action": "include_everyone"}));
    let card = p.only("approve_automation");
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    pause(&p, false);
    p.tick();
    assert_eq!(got(&p, "K01"), 0);
    let told = lines(&p);
    assert!(told.contains("stopped or changed"), "{told}");
}
