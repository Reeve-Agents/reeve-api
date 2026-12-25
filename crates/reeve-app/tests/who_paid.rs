//! T-WF-962: before a reminder about money leaves by itself, the owner is asked who has paid.

mod common;

use common::{Program, CODE, MONDAY};
use reeve_app::api::Tongue;
use reeve_app::web::Method;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::OnceLock;

const MINUTE: u64 = 60;
const HOUR: u64 = 3_600;
const DAY: u64 = 24 * HOUR;

/// The files of a business with three people, all due on the first, whose reminders go by themselves.
/// Practised with the practice clock; the time of the program when they were taken.
fn files() -> &'static (Vec<(String, Vec<u8>)>, u64) {
    static FILES: OnceLock<(Vec<(String, Vec<u8>)>, u64)> = OnceLock::new();
    FILES.get_or_init(|| {
        let p = Program::new(true);
        p.approved(&[
            ("Sari Contoh", 1, 1_234_567),
            ("Budi Contoh", 1, 2_345_678),
            ("Rina Umpama", 1, 3_456_789),
        ]);
        let next = || p.post("/practice/skip", json!({"to": "next_event"}));
        for _ in 0..200 {
            let open = p.open();
            if let Some(card) = open.iter().find(|c| c["kind"] == "more_trust") {
                p.decide(card, json!({"answer": "approve", "owner_code": CODE}));
                break;
            }
            for card in open.iter().filter(|c| c["kind"] == "send_messages") {
                p.decide(card, json!({"answer": "send"}));
            }
            next();
        }
        assert_eq!(
            p.get("/home")["automations"][0]["trust"]["level"],
            "by_itself"
        );
        let all = std::fs::read_dir(&p.folder).unwrap().map(|f| f.unwrap());
        let all = all.map(|f| {
            let name = f.file_name().into_string().unwrap();
            (name, std::fs::read(f.path()).unwrap())
        });
        (all.collect(), now(&p))
    })
}

fn now(p: &Program) -> u64 {
    p.get("/status")["now"]["at"].as_u64().unwrap()
}

/// That business, some days before the next run. The clock of the test is the only one that moves.
fn business() -> Program {
    let mut p = Program::new(true);
    p.off();
    let (all, at) = files();
    for (name, text) in all {
        std::fs::write(p.folder.join(name), text).unwrap();
    }
    p.restart();
    // What the practice clock is ahead stays the same.
    assert!(now(&p) >= *at - DAY, "{MONDAY}");
    p
}

/// 00:00 of the next day with a run.
fn day_of_run(p: &Program) -> u64 {
    let at = p.get("/home")["automations"][0]["next_run"]["at"]
        .as_u64()
        .unwrap();
    assert_eq!((at + 7 * HOUR) % DAY, 10 * HOUR, "the day says ten o'clock");
    at - 10 * HOUR
}

/// Goes there as a program that stays on: a look each quarter of an hour. The weeks before are
/// passed at once.
fn stay_until(p: &Program, at: u64) {
    let mut left = at - now(p);
    while left > 0 {
        let step = match left > 2 * DAY {
            true => left - 3 * HOUR,
            false => left.min(15 * MINUTE),
        };
        p.clock.fetch_add(step, Ordering::SeqCst);
        p.tick();
        left -= step;
    }
}

fn off_until(p: &mut Program, at: u64) {
    let away = at - now(p);
    p.off();
    p.clock.fetch_add(away, Ordering::SeqCst);
    p.restart();
    p.tick();
}

fn card(p: &Program, kind: &str) -> Option<Value> {
    p.open().into_iter().find(|c| c["kind"] == kind)
}

fn leaving(p: &Program) -> Vec<String> {
    let home = p.get("/home");
    let all = home["leaving_soon"].as_array().unwrap().iter();
    let mut all: Vec<String> = all
        .map(|l| l["to"]["alias"].as_str().unwrap().into())
        .collect();
    all.sort();
    all
}

fn got(p: &Program, alias: &str) -> usize {
    let all = p.thread(alias).into_iter();
    all.filter(|(from, _)| from == "business").count()
}

fn counts(p: &Program) -> [usize; 3] {
    ["K01", "K02", "K03"].map(|a| got(p, a))
}

fn paid(p: &Program, card: &Value, alias: &str) -> Value {
    p.decide(card, json!({"answer": "paid", "paid": [alias]}))
}

#[test]
fn an_owner_who_opens_reeve_at_eight_has_two_hours_and_says_it_with_one_press() {
    let p = business();
    let before = counts(&p);
    let day = day_of_run(&p);
    stay_until(&p, day + 8 * HOUR - MINUTE);
    assert!(card(&p, "who_paid").is_none());
    stay_until(&p, day + 8 * HOUR);
    let asked = card(&p, "who_paid").unwrap();
    assert_eq!(asked["deadline"]["at"], day + 10 * HOUR);
    assert_eq!(
        asked["question"],
        "Rent reminders: has one of these paid since yesterday?"
    );
    let rows = asked["unpaid"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["name"], "Sari Contoh");
    assert!(
        rows[0]["text"]
            .as_str()
            .unwrap()
            .starts_with("Rp1,234,567, due "),
        "{rows:?}"
    );
    assert_eq!(
        p.house().outside().count,
        1,
        "the icon says that something waits"
    );
    paid(&p, &asked, "K01");
    // The card stays for the others, and only their names are on it.
    let again = card(&p, "who_paid").unwrap();
    assert_eq!(
        (
            again["id"].clone(),
            again["unpaid"].as_array().unwrap().len()
        ),
        (asked["id"].clone(), 2)
    );
    stay_until(&p, day + 10 * HOUR - MINUTE);
    assert_eq!((leaving(&p), counts(&p)), (vec![], before));
    stay_until(&p, day + 10 * HOUR);
    assert_eq!(leaving(&p), ["K02", "K03"]);
    assert!(card(&p, "who_paid").is_none());
    stay_until(&p, day + 11 * HOUR);
    assert_eq!(counts(&p), [before[0], before[1] + 1, before[2] + 1]);
    // Once for each run: not again that day.
    stay_until(&p, day + DAY + 9 * HOUR);
    assert!(card(&p, "who_paid").is_none());
    let line = "You were asked who has paid, before a run by itself";
    let view = p.get("/receipts");
    let all = view["receipts"].as_array().unwrap().iter();
    assert_eq!(all.filter(|r| r["text"] == line).count(), 1);
}

#[test]
fn nobody_else_is_an_answer_and_does_not_make_it_earlier_than_ten() {
    let p = business();
    let day = day_of_run(&p);
    let before = counts(&p);
    stay_until(&p, day + 8 * HOUR);
    let asked = card(&p, "who_paid").unwrap();
    let said = p.decide(&asked, json!({"answer": "nobody_else"}));
    assert!(
        said["message"]
            .as_str()
            .unwrap()
            .starts_with("The reminders go at 10:00."),
        "{said}"
    );
    assert!(card(&p, "who_paid").is_none());
    stay_until(&p, day + 10 * HOUR - MINUTE);
    assert!(leaving(&p).is_empty());
    stay_until(&p, day + 11 * HOUR);
    assert_eq!(counts(&p), before.map(|n| n + 1));
    let id = asked["id"].as_str().unwrap();
    let (status, _) = p.refused(
        &format!("/decisions/{id}"),
        json!({"answer": "nobody_else"}),
    );
    assert_eq!(status, 409);
}

#[test]
fn when_everybody_has_paid_nothing_goes() {
    let p = business();
    let day = day_of_run(&p);
    let before = counts(&p);
    stay_until(&p, day + 8 * HOUR);
    let asked = card(&p, "who_paid").unwrap();
    p.decide(
        &asked,
        json!({"answer": "paid", "paid": ["K01", "K02", "K03"]}),
    );
    assert!(p.open().is_empty());
    stay_until(&p, day + DAY);
    assert_eq!((leaving(&p), counts(&p)), (vec![], before));
    assert!(p.open().is_empty());
}

/// Off in the morning, asleep in the morning, off again after the question: the owner always has an
/// hour in which Reeve runs, and nobody who paid is reminded.
#[test]
fn time_in_which_reeve_was_off_is_no_time_to_answer() {
    // Opened at noon.
    let mut p = business();
    let day = day_of_run(&p);
    let before = counts(&p);
    off_until(&mut p, day + 12 * HOUR);
    assert_eq!(
        card(&p, "who_paid").unwrap()["deadline"]["at"],
        day + 13 * HOUR
    );
    assert!(leaving(&p).is_empty());
    stay_until(&p, day + 13 * HOUR);
    assert_eq!(leaving(&p).len(), 3);

    // The question came at eight, and then the laptop was closed: asleep, or off.
    for asleep in [true, false] {
        let mut p = business();
        stay_until(&p, day + 8 * HOUR);
        let asked = card(&p, "who_paid").unwrap();
        if asleep {
            p.clock.fetch_add(6 * HOUR, Ordering::SeqCst);
            p.tick();
        } else {
            off_until(&mut p, day + 14 * HOUR);
        }
        assert!(leaving(&p).is_empty(), "asleep {asleep}");
        let again = card(&p, "who_paid").unwrap();
        assert_eq!(again["id"], asked["id"]);
        assert_eq!(again["deadline"]["at"], day + 15 * HOUR);
        paid(&p, &again, "K03");
        stay_until(&p, day + 16 * HOUR);
        assert_eq!(counts(&p), [before[0] + 1, before[1] + 1, before[2]]);
    }
}

#[test]
fn an_hour_that_would_end_in_the_night_makes_a_card_with_the_same_press() {
    let mut p = business();
    let day = day_of_run(&p);
    let before = counts(&p);
    off_until(&mut p, day + 19 * HOUR + 10 * MINUTE);
    assert!(leaving(&p).is_empty());
    assert!(card(&p, "who_paid").is_none());
    let run = p.only("send_messages");
    assert_eq!(run["unpaid"].as_array().unwrap().len(), 3);
    paid(&p, &run, "K02");
    let run = p.only("send_messages");
    assert_eq!(run["messages"].as_array().unwrap().len(), 2);
    assert_eq!(run["unpaid"].as_array().unwrap().len(), 2);
    p.decide(&run, json!({"answer": "send"}));
    stay_until(&p, day + 20 * HOUR);
    assert_eq!(counts(&p), [before[0] + 1, before[1], before[2] + 1]);
    assert_eq!(
        p.get("/home")["automations"][0]["trust"]["level"],
        "by_itself"
    );
}

#[test]
fn a_pause_in_the_morning_gives_the_hour_back() {
    let p = business();
    let day = day_of_run(&p);
    stay_until(&p, day + 8 * HOUR);
    let pause = |on: bool| p.post("/pause", json!({"on": on, "owner_code": CODE}));
    pause(true);
    stay_until(&p, day + 11 * HOUR);
    assert!(leaving(&p).is_empty());
    // Also while it is paused the owner can say it.
    paid(&p, &card(&p, "who_paid").unwrap(), "K01");
    pause(false);
    p.tick();
    assert_eq!(
        card(&p, "who_paid").unwrap()["deadline"]["at"],
        day + 12 * HOUR
    );
    stay_until(&p, day + 12 * HOUR);
    assert_eq!(leaving(&p), ["K02", "K03"]);
}

/// The chat could not be written, so the run is tried again. Meanwhile somebody paid.
#[test]
fn a_run_that_is_tried_again_leaves_out_who_paid_since() {
    use std::os::unix::fs::PermissionsExt;
    let p = business();
    let day = day_of_run(&p);
    let before = counts(&p);
    let chat = p.folder.join("mock-chat.jsonl");
    let mode = |bits: u32| {
        std::fs::set_permissions(&chat, std::fs::Permissions::from_mode(bits)).unwrap();
    };
    stay_until(&p, day + 10 * HOUR);
    mode(0o444);
    stay_until(&p, day + 10 * HOUR + 11 * MINUTE);
    mode(0o644);
    assert_eq!(counts(&p), before, "the first try failed");
    p.post("/people/K01", json!({"paid": true}));
    stay_until(&p, day + 12 * HOUR);
    assert_eq!(counts(&p), [before[0], before[1] + 1, before[2] + 1]);
}

/// Marked too late for the question: in the ten minutes, and while the program was off in them.
#[test]
fn whoever_is_marked_later_is_taken_back_also_after_a_restart() {
    let mut p = business();
    let day = day_of_run(&p);
    let before = counts(&p);
    stay_until(&p, day + 10 * HOUR);
    assert_eq!(leaving(&p).len(), 3);
    p.post("/people/K01", json!({"paid": true}));
    assert_eq!(leaving(&p), ["K02", "K03"]);
    // The program ends inside the ten minutes and comes back after them.
    off_until(&mut p, day + 10 * HOUR + 5 * MINUTE);
    p.post("/people/K02", json!({"paid": true}));
    stay_until(&p, day + 11 * HOUR);
    assert_eq!(counts(&p), [before[0], before[1], before[2] + 1]);
    assert!(card(&p, "who_paid").is_none(), "the run has started");
    p.restart();
    stay_until(&p, day + DAY);
    assert_eq!(counts(&p), [before[0], before[1], before[2] + 1]);
}

/// The program ends at any look between the question and the run. Nobody gets two, and nothing goes
/// that did not have its hour.
#[test]
fn a_program_that_ends_at_any_moment_asks_once_more_at_most() {
    for minutes in [0, 1, 59, 90, 119, 120, 121, 135] {
        let mut p = business();
        let day = day_of_run(&p);
        let before = counts(&p);
        stay_until(&p, day + 8 * HOUR);
        stay_until(&p, day + 8 * HOUR + minutes * MINUTE);
        let gone = !leaving(&p).is_empty() || counts(&p) != before;
        assert_eq!(gone, minutes >= 120, "{minutes}");
        p.restart();
        p.tick();
        if !gone {
            assert!(leaving(&p).is_empty(), "{minutes}");
            let ends = card(&p, "who_paid").unwrap()["deadline"]["at"]
                .as_u64()
                .unwrap();
            assert_eq!(ends, (day + 10 * HOUR).max(now(&p) + HOUR), "{minutes}");
        }
        stay_until(&p, day + DAY);
        assert_eq!(counts(&p), before.map(|n| n + 1), "{minutes}");
    }
}

#[test]
fn a_run_that_asks_has_the_press_beside_each_person_and_no_question_before_it() {
    let p = Program::new(false);
    p.approved(&[("Sari Contoh", 1, 1_234_567), ("Budi Contoh", 1, 2_345_678)]);
    p.wait(4 * DAY - HOUR);
    let run = p.only("send_messages");
    assert_eq!(
        run["unpaid"][1]["text"],
        "Rp2,345,678, due Monday 1 February"
    );
    let said = paid(&p, &run, "K01");
    assert_eq!(
        said["message"],
        "Marked as paid. No reminder for this date."
    );
    assert_eq!(p.get("/people")["people"][0]["paid"], true);
    let run = p.only("send_messages");
    assert_eq!(run["messages"][0]["to"]["alias"], "K02");
    // Somebody who is not on the card any more, or nobody at all.
    let path = format!("/decisions/{}", run["id"].as_str().unwrap());
    assert_eq!(
        p.refused(&path, json!({"answer": "paid", "paid": ["K01"]}))
            .0,
        409
    );
    assert_eq!(p.refused(&path, json!({"answer": "paid"})).0, 422);
    paid(&p, &run, "K02");
    assert!(p.open().is_empty());
    p.wait(DAY);
    assert_eq!((got(&p, "K01"), got(&p, "K02")), (0, 0));
}

#[test]
fn the_offer_and_the_day_say_ten_o_clock() {
    let p = business();
    for (t, does, asks) in [
        (Tongue::En, "at 10:00", "Asks you that morning who has paid"),
        (
            Tongue::Id,
            "pukul 10:00",
            "Pagi harinya bertanya siapa yang sudah bayar",
        ),
    ] {
        let (_, home) = p.call(Method::Get, "/home", t, Value::Null);
        let lines = home["automations"][0]["does"].to_string();
        assert!(lines.contains(does) && lines.contains(asks), "{lines}");
    }
    let stops = p.house().stands_still().unwrap().en;
    assert!(stops.ends_with(", 10:00."), "{stops}");
}
