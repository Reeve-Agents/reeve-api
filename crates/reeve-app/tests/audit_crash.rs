//! T-VF-951, attacks on the check right before leaving (#380): the program ends between any two
//! writes of the step that asks again, or that ends a message.

mod common;

use common::{Program, MONDAY};
use serde_json::json;
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;

const DAY: u64 = 86_400;
const FRIDAY: u64 = MONDAY + 4 * DAY - 3_600;
const FILES: [&str; 3] = ["state.json", "receipts.jsonl", "mock-chat.jsonl"];

fn files(folder: &Path) -> [Vec<u8>; 3] {
    FILES.map(|f| fs::read(folder.join(f)).unwrap_or_default())
}

/// A program on these files, as it finds them after a crash.
fn after_a_crash(files: &[Vec<u8>; 3], now: u64) -> Program {
    let mut p = Program::new(false);
    p.off();
    let _ = fs::remove_file(p.folder.join("state.previous.json"));
    for (name, bytes) in FILES.iter().zip(files) {
        if !bytes.is_empty() {
            fs::write(p.folder.join(name), bytes).unwrap();
        }
    }
    p.clock.store(now, Ordering::SeqCst);
    p.restart();
    p
}

/// Two messages with a yes, the program off before they could leave, on again `later`. Every
/// state the next step can be cut off in: the state file of before, the receipts part way.
fn cuts(later: u64) -> Vec<(usize, [Vec<u8>; 3])> {
    let mut p = Program::new(false);
    p.approved(&[("Sari Contoh", 1, 1_500_000), ("Budi Contoh", 1, 1_250_000)]);
    p.wait(FRIDAY - p.now());
    let card = p.only("send_messages");
    p.decide(&card, json!({"answer": "send"}));
    p.off();
    p.clock.store(FRIDAY + later, Ordering::SeqCst);
    p.restart();
    let before = files(&p.folder);
    p.tick();
    let after = files(&p.folder);
    let old = before[1].len();
    let ends = after[1][old..].iter().enumerate();
    let ends = ends.filter(|(_, b)| **b == b'\n').map(|(i, _)| old + i + 1);
    let cuts: Vec<_> = std::iter::once(old)
        .chain(ends)
        .map(|end| {
            let cut = [
                before[0].clone(),
                after[1][..end].to_vec(),
                before[2].clone(),
            ];
            (end - old, cut)
        })
        .collect();
    assert!(cuts.len() > 2, "nothing was written");
    cuts
}

fn got(p: &Program, alias: &str) -> usize {
    p.thread(alias)
        .iter()
        .filter(|(from, _)| from == "business")
        .count()
}

/// The owner says "send" to whatever asks to send, and waits.
fn say_yes_to_all(p: &Program) {
    for _ in 0..3 {
        p.tick();
        for card in p.open() {
            if card["kind"] == "send_messages" {
                p.decide(&card, json!({"answer": "send"}));
            }
        }
        p.wait(900);
    }
}

#[test]
fn a_crash_while_asking_again_neither_repeats_nor_loses_a_message() {
    let mut bad = Vec::new();
    for (place, cut) in cuts(DAY) {
        // Back at once, a day later, or two days later.
        for off in [0, DAY, 2 * DAY] {
            let p = after_a_crash(&cut, FRIDAY + DAY + off);
            assert_ne!(p.get("/status")["mode"], "stopped", "{place}");
            say_yes_to_all(&p);
            let sent = (got(&p, "K01"), got(&p, "K02"));
            if sent != (1, 1) {
                let told = p.get("/home")["attention"].clone();
                bad.push(format!(
                    "cut at byte {place}, off {off}: sent {sent:?}, {told}"
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_crash_while_ending_a_message_still_tells_the_owner() {
    let mut bad = Vec::new();
    for (place, cut) in cuts(7 * DAY) {
        let p = after_a_crash(&cut, FRIDAY + 7 * DAY);
        say_yes_to_all(&p);
        assert_eq!((got(&p, "K01"), got(&p, "K02")), (0, 0), "{place}");
        let told = p.get("/home")["attention"].to_string();
        for name in ["Sari Contoh", "Budi Contoh"] {
            if !told.contains(&format!("The message to {name} was not sent")) {
                bad.push(format!("cut at byte {place}: nothing about {name}: {told}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
