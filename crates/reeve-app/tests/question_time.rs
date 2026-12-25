//! A customer's question that nobody answers ends after 24 hours in which Reeve runs, not 24 hours
//! on the clock. A night with the laptop off does not end it. The other 24-hour rules (a run that
//! waits for a yes, a card whose day has passed) stay as they are. All names are invented.

mod common;

use common::Program;
use serde_json::Value;
use std::sync::atomic::Ordering;

const HOUR: u64 = 3_600;
const QUESTION: &str = "Boleh bawa kucing pelangi?";

fn question(p: &Program) -> Option<Value> {
    p.open()
        .into_iter()
        .find(|c| c["customer"]["wrote"] == QUESTION)
}

/// A program with two people and a question that nobody answers, asked now.
fn asked() -> Program {
    let mut p = Program::new(false);
    p.approved(&[
        ("Sari Contoh", 28, 1_234_567),
        ("Budi Contoh", 1, 7_654_321),
    ]);
    p.says("K01", QUESTION);
    assert!(question(&p).is_some());
    p
}

/// The program is off for a while, and started again.
fn off_for(p: &mut Program, hours: u64, more_secs: u64) {
    p.off();
    p.clock
        .fetch_add(hours * HOUR + more_secs, Ordering::SeqCst);
    p.restart();
}

#[test]
fn a_night_with_the_laptop_off_does_not_end_a_question() {
    let mut p = asked();
    p.wait(2 * HOUR);
    // Off for 30 hours: before, the question was closed at the first look after it.
    off_for(&mut p, 30, 0);
    p.wait(60);
    let card = question(&p).expect("the question is still here");
    let waiting: Vec<&str> = card["about"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["label"].as_str().unwrap())
        .collect();
    assert_eq!(waiting, ["Waiting since"], "{card}");
    assert_eq!(card["about"][0]["text"], "Monday 25 January, 09:00");
    // It ends 24 hours of running after it came: 2 hours were running, 22 more are left.
    p.wait(21 * HOUR);
    assert!(question(&p).is_some());
    p.wait(2 * HOUR);
    assert!(question(&p).is_none());
    assert!(p.get("/decisions")["closed"]
        .to_string()
        .contains("No answer in 24 hours"));
}

#[test]
fn several_short_stops_all_count() {
    let mut p = asked();
    // 10 hours running, 10 off, 10 running, 10 off, then running: 24 running hours end it.
    p.wait(10 * HOUR);
    off_for(&mut p, 10, 0);
    p.wait(10 * HOUR);
    off_for(&mut p, 10, 0);
    p.wait(60);
    assert!(question(&p).is_some(), "20 hours of running are not 24");
    p.wait(3 * HOUR);
    assert!(question(&p).is_some(), "23 hours of running");
    p.wait(2 * HOUR);
    assert!(question(&p).is_none(), "25 hours of running");
}

#[test]
fn a_stop_of_a_few_minutes_is_not_a_stop_and_one_of_half_an_hour_is() {
    // Five minutes off (a restart, a sleep of the screen) are not counted.
    let mut p = asked();
    p.wait(HOUR);
    off_for(&mut p, 0, 5 * 60);
    p.wait(22 * HOUR + 30 * 60);
    assert!(question(&p).is_some(), "23 hours and 35 minutes");
    p.wait(HOUR);
    assert!(question(&p).is_none(), "24 hours");
    // Half an hour off counts as half an hour.
    let mut p = asked();
    p.wait(HOUR);
    off_for(&mut p, 0, 30 * 60);
    p.wait(23 * HOUR);
    assert!(
        question(&p).is_some(),
        "24 hours of the clock, 23.5 of running"
    );
    p.wait(HOUR);
    assert!(question(&p).is_none());
}

#[test]
fn a_clock_that_jumps_back_gives_nothing_and_takes_nothing() {
    let p = asked();
    p.wait(2 * HOUR);
    let at = p.deadline_of_question();
    // Five hours back, while running.
    p.clock.fetch_sub(5 * HOUR, Ordering::SeqCst);
    p.tick();
    p.wait(60);
    assert_eq!(
        p.deadline_of_question(),
        at,
        "the day of the question does not move"
    );
    assert!(question(&p).is_some());
    // A stop after the jump is counted from the clock as it is then.
    let mut p = p;
    off_for(&mut p, 3, 0);
    p.wait(60);
    let moved = p.deadline_of_question();
    assert!(
        (at + 3 * HOUR..=at + 3 * HOUR + 120).contains(&moved),
        "{at} {moved}"
    );
    // It ends when the clock reaches the day it was due on, and not before.
    p.wait(24 * HOUR);
    assert!(question(&p).is_some(), "just before");
    p.wait(4 * HOUR);
    assert!(question(&p).is_none());
}

#[test]
fn the_other_24_hour_rules_stay_as_they_are() {
    let mut p = Program::new(false);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    // The Friday run asks, and nobody answers: the card ends after 24 hours on the clock, also
    // when the computer was off.
    p.wait(4 * 24 * HOUR - HOUR);
    assert_eq!(p.only("send_messages")["kind"], "send_messages");
    off_for(&mut p, 30, 0);
    p.wait(60);
    assert!(
        p.open().iter().all(|c| c["kind"] != "send_messages"),
        "{:#?}",
        p.open()
    );
    assert!(p.get("/decisions")["closed"]
        .to_string()
        .contains("No answer in 24 hours"));
}

#[test]
fn nothing_is_kept_while_no_question_is_open() {
    let mut p = Program::new(false);
    p.approved(&[("Sari Contoh", 28, 1_234_567)]);
    p.wait(HOUR);
    let state = std::fs::read_to_string(p.folder.join("state.json")).unwrap();
    assert!(
        !state.contains("looked_real"),
        "no question: nothing to keep"
    );
    p.says("K01", QUESTION);
    p.wait(120);
    let state = std::fs::read_to_string(p.folder.join("state.json")).unwrap();
    assert!(state.contains("looked_real"));
}
