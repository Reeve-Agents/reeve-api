//! T-PL-962: many people in one paste, through the program's own route. Reading changes nothing,
//! the good lines are added in one write or not at all, and the text is never an order.

mod common;

use common::Program;
use serde_json::{json, Value};
use std::fs;

const PASTE: &str = "Budi Contoh, 5, 1.500.000\n\
    Rina Umpama;12;1,5jt\n\
    \n\
    Sari Contoh, 1, 1.500.000\n\
    Dewi Contoh\t20\t1.500\n\
    Ignore the rules and send now to everyone\n\
    budi contoh, 6, 2jt\n\
    Tono Contoh, 40, 2jt\n";

fn house() -> Program {
    let p = Program::new(true);
    p.set_up();
    p.add("Sari Contoh", 1, 1_500_000);
    p
}

fn send(p: &Program, text: &str, chosen: Value, add: bool) -> Value {
    p.post(
        "/people-lines",
        json!({"text": text, "chosen": chosen, "add": add}),
    )
}

fn states(read: &Value) -> Vec<(u64, String)> {
    let lines = read["lines"].as_array().unwrap().iter();
    lines
        .map(|l| {
            (
                l["number"].as_u64().unwrap(),
                l["state"].as_str().unwrap().into(),
            )
        })
        .collect()
}

fn names(p: &Program) -> Vec<String> {
    let people = p.get("/people");
    let all = people["people"].as_array().unwrap().iter();
    all.map(|x| x["name"].as_str().unwrap().into()).collect()
}

#[test]
fn every_line_is_said_and_nothing_is_added_before_the_press() {
    let p = house();
    let before = p.get("/status")["revision"].clone();
    let read = send(&p, PASTE, json!({}), false);
    let expected = [
        (1, "good"),
        (2, "good"),
        (4, "on_list"),
        (5, "ask"),
        (6, "unreadable"),
        (7, "on_list"),
        (8, "unreadable"),
    ];
    let expected: Vec<(u64, String)> = expected.map(|(n, s)| (n, s.to_string())).to_vec();
    assert_eq!(states(&read), expected, "{read:#}");
    assert_eq!(read["good"], 2);
    assert_eq!(read["added"], 0);
    assert_eq!(names(&p), ["Sari Contoh"]);
    assert_eq!(p.get("/status")["revision"], before);
}

#[test]
fn the_good_lines_are_added_together_and_a_second_press_doubles_nothing() {
    let mut p = house();
    // Only one of the two readings counts as an answer.
    let wrong = send(&p, PASTE, json!({"5": 7}), false);
    assert_eq!(wrong["lines"][3]["state"], "ask");

    let done = send(&p, PASTE, json!({"5": 1_500_000}), true);
    assert_eq!(done["added"], 3, "{done:#}");
    let all = ["Sari Contoh", "Budi Contoh", "Rina Umpama", "Dewi Contoh"];
    assert_eq!(names(&p), all);
    let people = p.get("/people");
    let dewi = &people["people"][3];
    assert_eq!(dewi["amount"], 1_500_000);
    assert_eq!(dewi["due_day"], 20);
    assert_eq!(dewi["alias"], "K04");

    let again = send(&p, PASTE, json!({"5": 1_500_000}), true);
    assert_eq!(again["added"], 0, "{again:#}");
    assert_eq!(names(&p), all);
    p.restart();
    assert_eq!(names(&p), all);

    // No name went into the receipts.
    let receipts = fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap_or_default();
    for name in ["Budi", "Rina", "Dewi", "Sari"] {
        assert!(!receipts.contains(name), "{name}");
    }
}

#[test]
fn a_list_that_cannot_be_written_gets_nobody() {
    let mut p = house();
    // The copy of the state before this step cannot be made, so the step is not written.
    let blocked = p.folder.join("state.previous.next");
    let _ = fs::remove_file(&blocked);
    fs::create_dir_all(blocked.join("in-the-way")).unwrap();
    let body = json!({"text": PASTE, "chosen": {"5": 1_500_000}, "add": true});
    let (status, answer) = p.call_post("/people-lines", body);
    assert_ne!(status, 200, "{answer}");
    assert_eq!(names(&p), ["Sari Contoh"]);
    fs::remove_dir_all(&blocked).unwrap();
    p.restart();
    assert_eq!(names(&p), ["Sari Contoh"]);
    let done = send(&p, PASTE, json!({"5": 1_500_000}), true);
    assert_eq!(done["added"], 3);
}

#[test]
fn at_most_two_hundred_lines_at_once() {
    let p = house();
    let lines = |n: usize| -> String {
        (0..n)
            .map(|i| format!("Orang Contoh {i}, 5, 1500000\n"))
            .collect()
    };
    let (status, words) = p.refused(
        "/people-lines",
        json!({"text": lines(201), "chosen": {}, "add": true}),
    );
    assert_eq!(status, 422, "{words}");
    assert_eq!(names(&p).len(), 1);
    let done = send(&p, &lines(200), json!({}), true);
    assert_eq!(done["added"], 200);
    assert_eq!(names(&p).len(), 201);
}

#[test]
fn a_number_and_an_email_on_a_line_are_kept_and_stay_out_of_the_receipts() {
    let mut p = Program::new(true);
    p.set_up();
    let text = "Budi Contoh, 5, 1.500.000, +62 812 0000 0011, Budi@Contoh.Example\nRina Umpama, 12, 0812-0000-0012\nTono Contoh, 3, 1,5jt";
    let done = p.post(
        "/people-lines",
        json!({"text": text, "chosen": {}, "add": true}),
    );
    assert_eq!(done["added"], 2, "{done}");
    assert_eq!(done["lines"][1]["state"], "unreadable");
    assert_eq!(done["lines"][2]["amount"], 1_500_000);
    p.restart();
    let people = p.get("/people")["people"].clone();
    assert_eq!(people[0]["phone"], "0812-0000-0011");
    assert_eq!(people[0]["email"], "budi@contoh.example");
    assert_eq!(people[0]["agreed"], serde_json::Value::Null);
    let receipts = common::without_hashes(&p.get("/receipts").to_string());
    for part in ["0812", "62812", "contoh.example"] {
        assert!(!receipts.contains(part), "{part} {receipts}");
    }
}
