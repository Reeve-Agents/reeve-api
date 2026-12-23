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

/// The chat files that can lie beside these new receipts. A message of the business is written
/// after "sending started" and before "sent"; one of a customer before its first receipt.
fn chats(receipts: &[u8], before: &[u8], after: &[u8]) -> Vec<Vec<u8>> {
    let count = |what: &str| String::from_utf8_lossy(receipts).matches(what).count();
    let new = &after[before.len()..];
    let ends = new.iter().enumerate().filter(|(_, b)| **b == b'\n');
    let ends: Vec<usize> = std::iter::once(0).chain(ends.map(|(i, _)| i + 1)).collect();
    let from_customer = new.windows(17).any(|w| w == b"\"from\":\"customer\"");
    let possible = match from_customer {
        true if receipts.is_empty() => 0..=1,
        true => 1..=1,
        false => count("\"message_sent\"")..=count("\"send_started\""),
    };
    let lines = possible.filter_map(|n| ends.get(n));
    lines
        .map(|end| after[..before.len() + end].to_vec())
        .collect()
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
    let receipts = p.get("/receipts");
    assert_eq!(receipts["adds_up"], true, "{place}");
    let runs = receipts["receipts"].as_array().unwrap().iter();
    let runs = runs.filter(|r| r["text"] == "A run started").count();
    assert_eq!(runs, 1, "{place}");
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
        let before = files(&p.folder);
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
            for chat in chats(&after[1][old..end], &before[2], &after[2]) {
                let place = format!("step {step}, receipts {end}, chat {}", chat.len());
                let cut = [before[0].clone(), after[1][..end].to_vec(), chat];
                places.push((place, cut, p.now()));
            }
        }
        step += 1;
    }
    check_the_day(&p, "no crash");
    assert!(places.len() > 30, "{}", places.len());
    let threads: Vec<_> = places
        .chunks(places.len().div_ceil(4))
        .map(|some| {
            let some = some.to_vec();
            std::thread::spawn(move || {
                for (place, cut, now) in some {
                    let mut p = Program::new(false);
                    p.off();
                    put(&p.folder, &cut);
                    p.clock.store(now, std::sync::atomic::Ordering::SeqCst);
                    p.restart();
                    assert_ne!(p.get("/status")["mode"], "stopped", "{place}");
                    p.tick();
                    let mut seen = Vec::new();
                    for _ in 0..40 {
                        let (open, home) = (p.open(), p.get("/home"));
                        seen.push(format!(
                            "{} open {:?} leaving {} attention {}",
                            p.now() - MONDAY,
                            open.iter().map(|o| o["kind"].clone()).collect::<Vec<_>>(),
                            home["leaving_soon"].as_array().unwrap().len(),
                            home["attention"]
                        ));
                        if !go_on(&mut p) {
                            break;
                        }
                    }
                    let place = format!("{place}\n{}", seen.join("\n"));
                    check_the_day(&p, &place);
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
}
