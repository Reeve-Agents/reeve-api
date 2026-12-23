//! T-PL-955, T-PL-956: from an empty folder to an answered customer, and after a restart
//! everything is still there.

mod common;

use common::{Program, CODE, MONDAY};
use serde_json::{json, Value};

const DAY: u64 = 86_400;

/// Every step of the owner and the customer in the plan's own words.
fn day(p: &mut Program, step: usize) {
    let words = "remind my tenants three days before the rent is due";
    match step {
        0 => p.set_up(),
        1 => {
            let told = p.post("/tell", json!({"words": words, "pasted": null}));
            assert_eq!(told["step"], "needs_people");
            assert_eq!(p.refused("/tell/tell-1", json!({"go_on": true})).0, 422);
        }
        2 => {
            assert_eq!(p.add("Sari Contoh", 1, 1_500_000), "K01");
        }
        3 => {
            // One person is there, and the owner is still adding.
            assert_eq!(p.get("/tell")["current"]["step"], "needs_people");
            assert_eq!(p.add("Budi Contoh", 1, 1_250_000), "K02");
        }
        4 => {
            let told = p.post("/tell/tell-1", json!({"go_on": true}));
            assert_eq!(told["step"], "proposal");
            assert_eq!(told["proposal"]["days_before"], 3);
            assert_eq!(
                told["proposal"]["first_run"]["text"],
                "Friday 29 January, 08:00"
            );
        }
        5 => {
            p.post("/tell/tell-1", json!({"this_is_it": true}));
        }
        6 => {
            let card = p.only("approve_automation");
            assert_eq!(card["needs_code"], true);
            p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
        }
        // Friday 08:00: the run starts and asks.
        7 => p.wait(MONDAY + 4 * DAY - 3_600 - p.now()),
        8 => {
            let card = p.only("send_messages");
            assert_eq!(card["messages"].as_array().unwrap().len(), 2);
            p.decide(&card, json!({"answer": "send", "leave_out": ["K02"]}));
        }
        9 => p.wait(600),
        10 => {
            p.says("K01", "Can I pay on the 5th?");
        }
        11 => {
            let card = p.only("customer_asks");
            assert_eq!(card["customer"]["wrote"], "Can I pay on the 5th?");
            p.decide(
                &card,
                json!({"answer": "own_words", "text": "Yes, that is fine."}),
            );
        }
        12 => p.wait(600),
        _ => unreachable!(),
    }
}
const STEPS: usize = 13;

/// Everything a screen can show, without the revision: a restart may save once more.
fn seen(p: &Program) -> Value {
    let mut all = json!({});
    for room in [
        "status",
        "home",
        "tell",
        "people",
        "decisions",
        "chat",
        "receipts",
    ] {
        let mut v = p.get(&format!("/{room}"));
        v.as_object_mut().unwrap().remove("revision");
        if room == "receipts" {
            // The keys and hashes of two folders differ. The words do not.
            for r in v["receipts"].as_array_mut().unwrap() {
                r["fingerprint"] = Value::Null;
            }
        }
        all[room] = v;
    }
    all
}

#[test]
fn from_empty_to_an_answered_customer() {
    let mut p = Program::new(false);
    assert_eq!(p.get("/status")["mode"], "setup");
    // The state is there before the first receipt: receipts without one would stop Reeve.
    assert!(p.folder.join("state.json").exists());
    for step in 0..STEPS {
        day(&mut p, step);
    }
    let sari = p.thread("K01");
    assert_eq!(sari.len(), 3, "{sari:#?}");
    assert_eq!(sari[0].1, "Hello Sari Contoh, your rent of Rp1,500,000 is due on 1 February 2027. Please reply here if you have a question. (Made with AI assistance)");
    assert_eq!(sari[1], ("customer".into(), "Can I pay on the 5th?".into()));
    assert_eq!(sari[2].1, "Yes, that is fine. (Made with AI assistance)");
    assert!(p.thread("K02").is_empty(), "left out");
    assert!(p.open().is_empty());
    let receipts = p.get("/receipts");
    assert_eq!(receipts["adds_up"], true);
    // Every receipt has words of its own: no code of the program shows through.
    for r in receipts["receipts"].as_array().unwrap() {
        assert!(!r["text"].as_str().unwrap().contains('_'), "{r}");
    }
}

#[test]
fn the_same_day_with_a_restart_at_every_step() {
    let mut calm = Program::new(false);
    let mut restarted: Vec<Program> = (0..STEPS).map(|_| Program::new(false)).collect();
    for step in 0..STEPS {
        day(&mut calm, step);
        for (n, p) in restarted.iter_mut().enumerate() {
            // One program for each place of the restart, and the last one restarts every time.
            if n == step || n == STEPS - 1 {
                p.restart();
            }
            day(p, step);
            assert_eq!(seen(p), seen(&calm), "restart {n}, step {step}");
        }
    }
}
