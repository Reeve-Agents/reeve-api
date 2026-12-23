//! T-PL-955, T-CN-951: the program ends between any two writes of a day, and nobody gets a message
//! twice or not at all.
//!
//! The state on the disk is always the one from before the step, and the receipts go on for some
//! more lines: the hardest case, because every step saves several times in between.

mod common;

use common::{Program, CODE, MONDAY};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

const FRIDAY: u64 = MONDAY + 4 * 86_400 - 3_600;
const FILES: [&str; 3] = ["state.json", "receipts.jsonl", "mock-chat.jsonl"];

type Files = [Vec<u8>; 3];

fn files(folder: &Path) -> Files {
    FILES.map(|f| fs::read(folder.join(f)).unwrap_or_default())
}

fn put(folder: &Path, files: &Files) {
    let _ = fs::remove_file(folder.join("state.previous.json"));
    for (name, bytes) in FILES.iter().zip(files) {
        if bytes.is_empty() {
            let _ = fs::remove_file(folder.join(name));
        } else {
            fs::write(folder.join(name), bytes).unwrap();
        }
    }
}

/// Goes on from wherever it is, as an owner does who wants the same thing: look, and answer what
/// is asked. Returns false when nothing was left to do.
fn go_on(p: &mut Program) -> bool {
    if p.get("/status")["mode"] == "setup" {
        p.set_up();
        return true;
    }
    let people = p.get("/people")["people"].as_array().unwrap().len();
    if people < 2 {
        let (name, amount) = [("Sari Contoh", 1_500_000), ("Budi Contoh", 1_250_000)][people];
        p.add(name, 1, amount);
        return true;
    }
    if let Some(card) = p.open().first() {
        let answer = match card["kind"].as_str().unwrap() {
            "approve_automation" => json!({"answer": "approve", "owner_code": CODE}),
            "send_messages" => json!({"answer": "send"}),
            "customer_asks" => json!({"answer": "second"}),
            // The owner looks into the chat, as the card says.
            _ => {
                let to = card["messages"][0]["to"]["alias"].as_str().unwrap();
                let text = card["messages"][0]["text"].as_str().unwrap();
                let there = p.thread(to).iter().any(|(_, t)| t == text);
                json!({"answer": if there { "it_was_sent" } else { "send_again" }})
            }
        };
        p.decide(card, answer);
        return true;
    }
    if p.get("/home")["automations"] == json!([]) {
        let told = p.get("/tell")["current"].clone();
        if told.is_null() {
            let words = "remind my tenants three days before the rent is due";
            p.post("/tell", json!({"words": words, "pasted": null}));
        } else {
            let path = format!("/tell/{}", told["id"].as_str().unwrap());
            p.post(&path, json!({"this_is_it": true}));
        }
        return true;
    }
    if p.now() < FRIDAY {
        p.wait(FRIDAY - p.now());
        return true;
    }
    if p.get("/home")["leaving_soon"] != json!([]) {
        p.wait(600);
        return true;
    }
    if p.thread("K01").len() == 1 {
        p.says("K01", "Can I pay on the 5th?");
        return true;
    }
    false
}

/// One reminder each, one question, one answer. In this order, and nothing else.
fn check_the_day(p: &Program, place: &str) {
    let sides = |alias: &str| -> Vec<String> {
        p.thread(alias).into_iter().map(|(from, _)| from).collect()
    };
    assert_eq!(
        sides("K01"),
        ["business", "customer", "business"],
        "{place}"
    );
    assert_eq!(sides("K02"), ["business"], "{place}");
    assert_eq!(p.get("/receipts")["adds_up"], true, "{place}");
    let attention = p.get("/home")["attention"].clone();
    assert!(
        attention.as_array().unwrap().iter().all(|l: &Value| {
            let text = l["text"].as_str().unwrap();
            !text.contains("not sent") && !text.contains("not taken in")
        }),
        "{place}: {attention:#}"
    );
}

#[test]
fn a_program_that_ends_between_any_two_writes_neither_repeats_nor_loses_a_message() {
    let mut p = Program::new(false);
    let mut places = Vec::new();
    let mut step = 0;
    loop {
        let (before, at) = (files(&p.folder), p.now());
        let more = go_on(&mut p);
        let after = files(&p.folder);
        if !more {
            break;
        }
        let old = before[1].len();
        let lines = after[1][old..].iter().enumerate();
        let ends = lines
            .filter(|(_, b)| **b == b'\n')
            .map(|(i, _)| old + i + 1);
        for end in std::iter::once(old).chain(ends) {
            // The chat file is written on its own: with and without the lines of this step.
            for chat in [&before[2], &after[2]] {
                let cut = [before[0].clone(), after[1][..end].to_vec(), chat.clone()];
                places.push((
                    format!("step {step}, receipts {end}, chat {}", chat.len()),
                    cut,
                    at,
                    p.now(),
                ));
            }
        }
        step += 1;
    }
    check_the_day(&p, "no crash");
    places.dedup_by(|a, b| a.0 == b.0);
    assert!(places.len() > 40, "{}", places.len());
    let threads: Vec<_> = places
        .chunks(places.len().div_ceil(4))
        .map(|some| {
            let some = some.to_vec();
            std::thread::spawn(move || {
                for (place, cut, _, now) in some {
                    let mut p = Program::new(false);
                    p.off();
                    put(&p.folder, &cut);
                    p.clock.store(now, std::sync::atomic::Ordering::SeqCst);
                    p.restart();
                    assert_ne!(p.get("/status")["mode"], "stopped", "{place}");
                    p.tick();
                    for _ in 0..40 {
                        if !go_on(&mut p) {
                            break;
                        }
                    }
                    check_the_day(&p, &place);
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
}
