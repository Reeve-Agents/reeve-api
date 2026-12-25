//! One question decides if a message may leave a person's business, for every way out and for every
//! reason. The table is `Way::ALL` times `REASONS`. A way that is not in it fails
//! `every_way_out_is_in_the_table`.

mod common;

use common::{Program, CODE, MONDAY};
use reeve_app::chat::Channel;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

const HOUR: u64 = 3_600;
const DAY: u64 = 24 * HOUR;
/// Friday 29 January, 08:00: three days before the first of February.
const FRIDAY: u64 = MONDAY + 4 * DAY - HOUR;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    /// Reeve sends it.
    Outbox,
    /// The owner presses the button. The text to copy and the link come from this press.
    Button,
    /// The same press, for the text to one person about what they owe. No automation is in it.
    OneText,
    /// The same text for a person who gets email: the press starts ten minutes, then it is asked
    /// once more and handed to the mail server (practice only).
    Mail,
}

impl Way {
    const ALL: [Way; 4] = [Way::Outbox, Way::Button, Way::OneText, Way::Mail];

    fn channel(self) -> Channel {
        match self {
            Way::Outbox => Channel::practice(),
            Way::Button | Way::OneText | Way::Mail => Channel::by_hand(),
        }
    }

    /// Tries to let the message to Sari leave, and says whether it did.
    fn leaves(self, p: &Program) -> bool {
        p.tick();
        match self {
            Way::Outbox => p.thread("K01").iter().any(|(from, _)| from == "business"),
            Way::Button | Way::OneText => match first(p) {
                Some(m) => opens(p, &m),
                None => false,
            },
            Way::Mail => match first(p) {
                Some(m) => {
                    let before = mails(p);
                    // Pressed, then ten minutes, then it is asked again and goes.
                    let pressed = opens(p, &m);
                    if pressed {
                        p.wait(11 * 60);
                    }
                    pressed && mails(p) > before
                }
                None => false,
            },
        }
    }
}

/// What comes back to the owner by itself afterwards.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Then {
    Nothing,
    /// The same words for a new day.
    Same,
    /// The words of now.
    New(&'static str),
}

/// What happens after the yes, a word of the reason, and what Reeve asks after it.
const REASONS: [(&str, &str, Then); 16] = [
    ("paid", "paid", Then::Nothing),
    ("amount", "changed", Then::New("Rp900,000")),
    ("name", "changed", Then::New("Sari Baru")),
    ("due day", "changed", Then::Nothing),
    ("removed", "list", Then::Nothing),
    ("stop", "wrote STOP", Then::Nothing),
    ("may mean stop", "", Then::Nothing),
    ("somebody with this number may mean stop", "may mean stop", Then::Nothing),
    ("this number got a text", "just got a message for Sari Kantor", Then::Nothing),
    ("permission taken back", "permission", Then::Nothing),
    ("automation stopped", "stopped or changed", Then::Nothing),
    ("automation replaced", "stopped or changed", Then::Nothing),
    ("paused", "", Then::Nothing),
    ("night", "", Then::Nothing),
    ("next day", "", Then::Same),
    ("sixty days", "passed", Then::Nothing),
];

fn hand(p: &Program) -> Vec<Value> {
    p.get("/hand")["messages"].as_array().unwrap().clone()
}

/// The first message to Sari by hand.
fn first(p: &Program) -> Option<Value> {
    hand(p).into_iter().find(|m| m["person"] == "K01")
}

/// How many mails were handed over in this practice workspace.
fn mails(p: &Program) -> usize {
    std::fs::read_to_string(p.folder.join("practice-mail.jsonl")).map_or(0, |t| t.lines().count())
}

fn opens(p: &Program, m: &Value) -> bool {
    // A person who gets email has no link: the same press starts the mail.
    if p.get("/people")["people"][0]["way"] == "email" {
        let path = format!("/hand/{}/email", m["id"].as_str().unwrap());
        let (status, got) = p.call_post(&path, json!({}));
        let can = m["can_open"].as_bool().unwrap();
        assert_eq!(status == 200, can, "the list and the press differ: {m} {got}");
        assert!(!got.to_string().contains("wa.me"), "{got}");
        return can;
    }
    let path = format!("/hand/{}/open", m["id"].as_str().unwrap());
    let (status, got) = p.call_post(&path, json!({"again": true}));
    let can = m["can_open"].as_bool().unwrap();
    assert_eq!(status == 200, can, "the list and the press differ: {m} {got}");
    assert_eq!(got["link"].is_string(), can, "{got}");
    if !can {
        assert!(!got.to_string().contains("wa.me"), "{got}");
    }
    can
}

fn lines(p: &Program) -> String {
    let home = p.get("/home");
    let all = ["attention", "activity"].map(|k| home[k].as_array().unwrap().clone());
    let all: Vec<&str> = all.iter().flatten().filter_map(|l| l["text"].as_str()).collect();
    all.join("\n")
}

fn pause(p: &Program, on: bool) {
    p.post("/pause", json!({"on": on, "owner_code": CODE}));
}

/// A reminder to Sari (K01) and Budi (K02) has its yes and is due. In the outbox a pause holds it,
/// so that something can happen before it leaves.
fn approved(way: Way) -> Program {
    if way == Way::OneText {
        return one_text();
    }
    if way == Way::Mail {
        return mail_text();
    }
    let mut p = Program::new(false);
    p.restart_by(way.channel());
    p.approved(&[("Sari Contoh", 1, 1_500_000), ("Budi Contoh", 1, 800_000)]);
    for (k, n) in [("K01", "0812-0000-0011"), ("K02", "0812-0000-0012")] {
        p.post(&format!("/people/{k}"), json!({ "phone": n }));
    }
    p.wait(FRIDAY - p.now());
    p.decide(&p.only("send_messages"), json!({"answer": "send"}));
    if way == Way::Outbox {
        pause(&p, true);
    }
    p.wait(11 * 60);
    p
}

/// Sari owes a sum since the day before, and the owner has a text for her.
fn one_text() -> Program {
    let mut p = Program::new(false);
    p.restart_by(Channel::by_hand());
    p.set_up();
    p.add("Sari Contoh", 20, 5);
    p.wait(FRIDAY - p.now());
    let owes = json!({"person": "K01", "what": "album", "kind": "service", "amount": 1_500_000, "due": "2027-01-28"});
    p.post("/promises", owes);
    p.post("/people/K01", json!({"phone": "0812-0000-0011"}));
    let agreed = json!({"aliases": ["K01"], "how": "contract", "words": null});
    p.post("/people-agreed", agreed);
    p.post("/came-in", json!({"day": "2027-01-29", "came": []}));
    p.post("/promise-text", json!({"person": "K01"}));
    p
}

/// The same text for Sari, who gets email. Practice only, so that nothing leaves this computer.
fn mail_text() -> Program {
    let mut p = Program::new(true);
    p.restart_by(Channel::by_hand());
    p.set_up();
    p.add("Sari Contoh", 20, 5);
    p.wait(FRIDAY - p.now());
    let owes = json!({"person": "K01", "what": "album", "kind": "service", "amount": 1_500_000, "due": "2027-01-28"});
    p.post("/promises", owes);
    p.post("/people/K01", json!({"phone": "0812-0000-0011", "email": "sari.contoh@example.org"}));
    p.post("/people/K01", json!({"way": "email"}));
    let agreed = json!({"aliases": ["K01"], "how": "contract", "words": null});
    p.post("/people-agreed", agreed);
    p.post("/came-in", json!({"day": "2027-01-29", "came": []}));
    p.post("/promise-text", json!({"person": "K01"}));
    p
}

/// The same reasons, where the list of what people owe is the one that says it.
fn happens_to_the_list(p: &mut Program, what: &str) {
    let list = |p: &Program, body: Value| p.post("/promises/promise-1", body);
    match what {
        "paid" => drop(list(p, json!({"came": 1_500_000}))),
        "amount" => drop(list(p, json!({"amount": 900_000}))),
        "due day" => drop(list(p, json!({"due": "2027-01-27"}))),
        "somebody with this number may mean stop" => {
            p.add("Sari Kantor", 20, 5);
            p.post("/people/K02", json!({"phone": "0812-0000-0011"}));
            p.says("K02", "tolong berhenti kirim ya");
        }
        "this number got a text" => {
            p.add("Sari Kantor", 20, 5);
            p.post("/people/K02", json!({"phone": "0812-0000-0011"}));
            p.post("/people-agreed", json!({"aliases": ["K02"], "how": "contract", "words": null}));
            let owes = json!({"person": "K02", "what": "meja", "kind": "service", "amount": 90_000, "due": "2027-01-28"});
            p.post("/promises", owes);
            let made = p.post("/promise-text", json!({"person": "K02"}));
            let path = format!("/hand/{}/open", made["id"].as_str().unwrap());
            p.post(&path, json!({"again": false}));
        }
        _ => happens(p, what),
    }
}

fn happens(p: &mut Program, what: &str) {
    let person = |body: Value| p.post("/people/K01", body);
    let automation = |p: &Program, action: &str| {
        let id = p.get("/home")["automations"][0]["id"].clone();
        let path = format!("/automations/{}", id.as_str().unwrap());
        p.post(&path, json!({ "action": action }));
    };
    let later = |s: u64| p.clock.fetch_add(s, Ordering::SeqCst);
    match what {
        "nothing" | "paused" => {}
        "paid" => drop(person(json!({"paid": true}))),
        "amount" => drop(person(json!({"amount": 900_000}))),
        "name" => drop(person(json!({"name": "Sari Baru"}))),
        "due day" => drop(person(json!({"due_day": 9}))),
        "removed" => drop(person(json!({"remove": true}))),
        "permission taken back" => drop(person(json!({"not_agreed": true}))),
        "stop" => drop(p.says("K01", "STOP")),
        "may mean stop" => drop(p.says("K01", "tolong berhenti kirim ya")),
        "somebody with this number may mean stop" => {
            p.add("Sari Kantor", 20, 5);
            p.post("/people/K03", json!({"phone": "0812-0000-0011"}));
            p.says("K03", "tolong berhenti kirim ya");
        }
        "automation stopped" => automation(p, "stop"),
        "automation replaced" => {
            p.add("Tono Contoh", 20, 5);
            automation(p, "include_everyone");
            let card = p.only("approve_automation");
            p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
        }
        "night" => drop(later(13 * HOUR)),
        "next day" => drop(later(DAY)),
        "sixty days" => drop(later(60 * DAY)),
        other => panic!("{other}"),
    }
}

/// The messages to Sari about the first of February that wait for a yes.
fn asked(p: &Program) -> Vec<String> {
    let open = p.open();
    let cards = open.iter().filter(|c| c["kind"] == "send_messages");
    let all = cards.flat_map(|c| c["messages"].as_array().unwrap().clone());
    all.filter(|m| m["to"]["alias"] == "K01")
        .map(|m| m["text"].as_str().unwrap().to_string())
        .filter(|text| text.contains("1 February"))
        .collect()
}

#[test]
fn no_way_lets_a_message_leave_that_should_not() {
    std::thread::scope(|s| {
        for way in Way::ALL {
            s.spawn(move || {
                let mut p = approved(way);
                happens(&mut p, "nothing");
                if way == Way::Outbox {
                    pause(&p, false);
                }
                assert!(way.leaves(&p), "{way:?}: a good message stays");
            });
            for row in REASONS {
                s.spawn(move || one(way, row));
            }
        }
    });
}

fn one(way: Way, (what, reason, then): (&str, &str, Then)) {
    let place = format!("{way:?}, {what}");
    let mut p = approved(way);
    if way != Way::Outbox {
        assert_eq!(first(&p).unwrap()["can_open"], true, "{place}");
    }
    let (reason, then) = match (way, what) {
        // No automation made it, and somebody who owes is not taken off the list.
        (Way::OneText | Way::Mail, "automation stopped" | "automation replaced" | "removed") => return,
        // What an automation sends about a month is held back on its own list (`month_due.rs`).
        (Way::Outbox | Way::Button, "this number got a text") => return,
        // The owner makes a new one, after today's answer to "has it come in?".
        (Way::OneText | Way::Mail, "next day") => ("another day", Then::Nothing),
        // Meanwhile the rent of the next months is due from her too.
        (Way::OneText | Way::Mail, "sixty days") => ("changed", Then::Nothing),
        (Way::OneText | Way::Mail, _) => (reason, Then::Nothing),
        _ => (reason, then),
    };
    match way {
        Way::OneText | Way::Mail => happens_to_the_list(&mut p, what),
        _ => happens(&mut p, what),
    }
    // Before the program looks at anything again: the press alone has to notice.
    if way != Way::Outbox {
        if what == "paused" {
            pause(&p, true);
        }
        assert!(!opens(&p, &first(&p).unwrap()), "{place}: opened at once");
    } else if what != "paused" {
        pause(&p, false);
    }
    assert!(!way.leaves(&p), "{place}");
    p.restart();
    assert!(!way.leaves(&p), "{place}: after a restart");
    if what == "paused" {
        pause(&p, false);
        assert!(way.leaves(&p), "{place}: it was only held");
        return;
    }
    let why = match way {
        Way::Outbox => lines(&p),
        Way::Button | Way::OneText | Way::Mail => {
            first(&p).unwrap()["why_not"].as_str().unwrap().into()
        }
    };
    assert!(why.contains(reason), "{place}: {why}");
    // In the night the outbox asks for the morning, and the button waits for it.
    let then = if (way, what) == (Way::Outbox, "night") {
        Then::Same
    } else {
        then
    };
    let again = asked(&p);
    match then {
        Then::Nothing => assert_eq!(again.len(), 0, "{place}: {again:?}"),
        Then::Same => assert_eq!(again.len(), 1, "{place}"),
        Then::New(words) => {
            assert_eq!(again.len(), 1, "{place}");
            assert!(again[0].contains(words), "{place}: {again:?}");
        }
    }
    assert_eq!(p.get("/receipts")["adds_up"], true, "{place}");
    if then == Then::Nothing || what == "night" {
        return;
    }
    // Only after a new yes, and then the new words.
    p.decide(&p.only("send_messages"), json!({"answer": "send"}));
    p.wait(11 * 60);
    match way {
        Way::Outbox => {
            let thread = p.thread("K01");
            let got: Vec<_> = thread.iter().filter(|(f, _)| f == "business").collect();
            assert_eq!(got.len(), 1, "{place}");
            assert!(got[0].1.starts_with(&again[0]), "{place}");
        }
        Way::OneText | Way::Mail => unreachable!("nothing comes back by itself"),
        Way::Button => {
            let all: Vec<Value> = hand(&p).into_iter().filter(|m| m["person"] == "K01").collect();
            assert_eq!(all.len(), 2, "{place}");
            assert_eq!(all[0]["state"], "closed", "{place}: {}", all[0]);
            assert!(!opens(&p, &all[0]) && opens(&p, &all[1]), "{place}");
            assert!(all[1]["text"].as_str().unwrap().starts_with(&again[0]));
        }
    }
}

/// A message leaves this program where it is given to a connector, or where a link is made. Whoever
/// adds another place adds it to the table above, and then here. Both ways by hand make their link in
/// one place.
#[test]
fn every_way_out_is_in_the_table() {
    let marks = ["wa.me/", "dispatch_due", "mailto:", "smtp", "sms:", "hand_over"];
    let mut found = Vec::new();
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut folders = vec![src];
    while let Some(folder) = folders.pop() {
        for f in std::fs::read_dir(folder).unwrap() {
            let path = f.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            for line in std::fs::read_to_string(&path).unwrap_or_default().lines() {
                let line = line.trim().to_lowercase();
                if line.starts_with("//") || line.starts_with("use ") {
                    continue;
                }
                let of = marks.iter().filter(|m| line.contains(**m));
                found.extend(of.map(|m| format!("{name} {m}")));
            }
        }
    }
    found.sort();
    assert_eq!(
        found,
        ["core.rs dispatch_due", "hand.rs wa.me/", "hand_mail.rs hand_over"]
    );
}

fn press(p: &Program, answer: &str) {
    let id = first(p).unwrap()["id"].as_str().unwrap().to_string();
    p.post(&format!("/hand/{id}/open"), json!({"again": true}));
    if !answer.is_empty() {
        p.post(&format!("/hand/{id}/answer"), json!({ "answer": answer }));
    }
}

fn say(p: &Program, answer: &str) -> String {
    let id = first(p).unwrap()["id"].as_str().unwrap().to_string();
    let said = p.post(&format!("/hand/{id}/answer"), json!({ "answer": answer }));
    said["message"].as_str().unwrap().into()
}

#[test]
fn one_that_was_opened_stays_not_known_when_it_is_closed() {
    let mut p = approved(Way::Button);
    press(&p, "");
    happens(&mut p, "paid");
    p.tick();
    p.restart();
    let m = first(&p).unwrap();
    assert_eq!((m["state"].as_str(), m["can_open"].as_bool()), (Some("opened"), Some(false)));
    assert!(m["state_words"].as_str().unwrap().contains("Not known if you sent it"), "{m}");
    assert!(m["warns"].as_str().unwrap().contains("may be out"), "{m}");
    assert_eq!(m["question"], "Did you send it?");
    assert_eq!(m["why_not"], "Sari Contoh has paid.");
    let told = lines(&p);
    let line = "The message to Sari Contoh is closed. Sari Contoh has paid. You opened it on 29 January. It may be out already.";
    assert_eq!(told.matches(line).count(), 1, "{told}");
    // She can still say what happened, and then it is a closed one.
    assert!(say(&p, "later").contains("its button is gone"));
    let m = first(&p).unwrap();
    assert_eq!(m["state"], "closed");
    assert_eq!(m["state_words"], "Closed on 29 January. Sari Contoh has paid.");
    assert_eq!(p.get("/hand")["open"], 1, "only Budi's");
}

#[test]
fn new_words_are_asked_only_when_the_old_ones_are_surely_not_out() {
    for (answer, asks) in [("sent", 0), ("not_sent", 1), ("later", 1)] {
        let mut p = approved(Way::Button);
        press(&p, "");
        happens(&mut p, "amount");
        p.tick();
        assert_eq!(asked(&p).len(), 0, "not known yet");
        say(&p, answer);
        p.tick();
        assert_eq!(asked(&p).len(), asks, "{answer}");
        // Once: also after the owner's no, and after a restart.
        if asks == 1 {
            p.decide(&p.only("send_messages"), json!({"answer": "dont_send"}));
        }
        p.restart();
        p.tick();
        assert_eq!(asked(&p).len(), 0, "{answer}");
    }
    // "Not sent" is not asked again on the next day; "later" is.
    for (answer, asks) in [("not_sent", 0), ("later", 1)] {
        let mut p = approved(Way::Button);
        press(&p, answer);
        happens(&mut p, "next day");
        p.tick();
        assert_eq!(asked(&p).len(), asks, "{answer}");
    }
}

#[test]
fn a_program_that_ends_before_it_kept_the_new_card_asks_once() {
    let mut p = approved(Way::Button);
    let state = p.folder.join("state.json");
    happens(&mut p, "amount");
    let before = std::fs::read(&state).unwrap();
    p.tick();
    assert_eq!(asked(&p).len(), 1);
    p.off();
    std::fs::write(&state, before).unwrap();
    p.restart();
    p.tick();
    assert_eq!(asked(&p).len(), 1);
    assert_eq!(first(&p).unwrap()["state"], "closed");
}

#[test]
fn what_was_said_about_a_day_stays_when_it_is_opened_again() {
    let p = approved(Way::Button);
    press(&p, "sent");
    let owed = |p: &Program| p.get("/hand")["follow"]["still_open"].as_array().unwrap().len();
    assert_eq!(owed(&p), 1);
    // One more press, and no answer: the money is still open.
    press(&p, "");
    assert_eq!(owed(&p), 1);
    let m = first(&p).unwrap();
    let words = m["state_words"].as_str().unwrap();
    assert!(words.starts_with("You say you sent it on 29 January. Opened again"), "{words}");
    say(&p, "not_sent");
    assert_eq!(owed(&p), 1);
    // It came in: no more button, and the money stays counted.
    p.clock.fetch_add(3 * DAY, Ordering::SeqCst);
    let m = first(&p).unwrap();
    assert!(m["asks_came_in"].is_string(), "{m}");
    let id = m["id"].as_str().unwrap().to_string();
    p.post(&format!("/hand/{id}/came-in"), json!({"paid": true}));
    assert_eq!(p.refused(&format!("/hand/{id}/open"), json!({"again": true})).0, 422);
    let follow = p.get("/hand")["follow"].clone();
    assert_eq!(follow["came_in"][0]["sent_on"], "2027-01-29");
    assert_eq!(follow["came_in"][0]["amount"], 1_500_000);
    assert_eq!(owed(&p), 0);
    // The owner takes "paid" back on the list: it is open again and not counted as come in.
    p.post("/people/K01", json!({"paid": false}));
    assert_eq!(p.get("/hand")["follow"]["came_in"].as_array().unwrap().len(), 0);
    assert_eq!(owed(&p), 1);
}

/// A message kept by a Reeve that did not write down where it came from: its day is over.
#[test]
fn a_message_of_an_older_reeve_can_be_read_and_has_no_origin() {
    let old = json!({"id": "hand-1", "person": "K01", "text": "Halo", "due": "2027-02-01", "amount": 5,
        "about": [], "key": "k", "state": "ready", "opened_at": null, "answered_at": null,
        "came_in_at": null, "presses": 0});
    let kept: reeve_app::hand::HandKept = serde_json::from_value(old).unwrap();
    assert_eq!((kept.from, kept.closed, kept.ready_at), (None, None, 0));
}
