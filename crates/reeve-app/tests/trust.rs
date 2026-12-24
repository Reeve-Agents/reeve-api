//! T-WF-958: the clean runs of one approved version, on the running program with the practice clock.

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};

const NAMES: [&str; 5] = [
    "Sari Contoh",
    "Budi Contoh",
    "Rina Umpama",
    "Tono Misal",
    "Dewi Misal",
];

/// Rent reminders for five people, due on five days: a run on each of five days a month.
fn program() -> Program {
    let p = Program::new(true);
    let people: Vec<(&str, u8, u64)> = NAMES.iter().zip(1..).map(|(n, d)| (*n, d, 5)).collect();
    p.approved(&people);
    p
}

fn skip(p: &Program) {
    p.post("/practice/skip", json!({"to": "next_event"}));
}

/// Goes on until a run asks, and gives its card.
fn next_card(p: &Program) -> Value {
    for _ in 0..40 {
        if let Some(card) = p.open().into_iter().find(|c| c["kind"] == "send_messages") {
            return card;
        }
        skip(p);
    }
    panic!("no run: {:#?}", p.get("/home"));
}

/// One run with a yes, until its message is sent.
fn clean_run(p: &Program) {
    let card = next_card(p);
    p.decide(&card, json!({"answer": "send"}));
    skip(p);
    assert_eq!(p.get("/home")["leaving_soon"], json!([]));
}

fn trusts(p: &Program) -> Vec<Value> {
    let home = p.get("/home");
    let all = home["automations"].as_array().unwrap().iter();
    all.map(|a| a["trust"].clone()).collect()
}

fn clean(p: &Program) -> u64 {
    trusts(p)[0]["clean"].as_u64().unwrap()
}

fn told(p: &Program, words: &str) -> String {
    let told = p.post("/tell", json!({"words": words, "pasted": null}));
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    let told = p.post(&path, json!({"this_is_it": true}));
    told["decision"]
        .as_str()
        .unwrap_or_else(|| panic!("{told:#}"))
        .into()
}

fn say_yes(p: &Program, id: &str) {
    p.post(
        &format!("/decisions/{id}"),
        json!({"answer": "approve", "owner_code": CODE}),
    );
}

#[test]
fn each_clean_run_counts_once_and_the_count_is_in_the_receipts() {
    let mut p = program();
    assert_eq!(trusts(&p)[0]["text"], "0 of 20 clean runs");
    for n in 1..=7 {
        clean_run(&p);
        assert_eq!(clean(&p), n);
        p.restart();
        p.tick();
        assert_eq!(clean(&p), n, "after a restart");
    }
    let trust = &trusts(&p)[0];
    assert_eq!(
        *trust,
        json!({"level": "asks", "clean": 7, "needed": 20, "text": "7 of 20 clean runs", "can_step_back": false})
    );
    // Nothing but the count changes: the next run asks as always.
    let card = next_card(&p);
    assert_eq!(card["options"][0]["answer"], "send");
}

/// What the owner or a customer can do in the middle of a run, and what it does to the count.
#[test]
fn what_starts_the_count_again_and_what_does_not() {
    let again = [
        "undo",
        "no",
        "leave out",
        "STOP",
        "complaint",
        "refund",
        "anger",
        "yes, stop",
    ];
    let stays = [
        "no answer",
        "paid",
        "removed",
        "question",
        "go on",
        "owner's own answer undone",
    ];
    std::thread::scope(|s| {
        for (what, left) in again
            .map(|w| (w, 0))
            .into_iter()
            .chain(stays.map(|w| (w, 2)))
        {
            s.spawn(move || {
                let mut p = program();
                clean_run(&p);
                clean_run(&p);
                let card = next_card(&p);
                let to = card["messages"][0]["to"]["alias"]
                    .as_str()
                    .unwrap()
                    .to_string();
                let send = |p: &Program| p.decide(&card, json!({"answer": "send"}));
                let leaving = |p: &Program| {
                    p.get("/home")["leaving_soon"][0]["id"]
                        .as_str()
                        .unwrap()
                        .to_string()
                };
                match what {
                    "undo" => {
                        send(&p);
                        let id = leaving(&p);
                        p.post(&format!("/undo/{id}"), json!({}));
                    }
                    "no" => _ = p.decide(&card, json!({"answer": "dont_send"})),
                    "leave out" => {
                        _ = p.decide(&card, json!({"answer": "send", "leave_out": [to]}))
                    }
                    "STOP" => {
                        send(&p);
                        p.says(&to, "stop");
                    }
                    "complaint" => {
                        send(&p);
                        p.says(&to, "Saya kecewa dengan pesan ini");
                    }
                    "refund" => {
                        send(&p);
                        p.says(&to, "can I get a refund?");
                    }
                    "anger" => {
                        send(&p);
                        p.says(&to, "WHY DO YOU WRITE TO ME AGAIN");
                    }
                    "yes, stop" | "go on" => {
                        p.says(&to, "tolong jangan kirim pesan lagi ya");
                        let open = p.open();
                        let ask = open.iter().find(|c| c["kind"] == "customer_asks").unwrap();
                        let answer = if what == "go on" {
                            "go_on"
                        } else {
                            "they_stop"
                        };
                        p.decide(ask, json!({"answer": answer}));
                    }
                    "no answer" => {
                        p.post("/practice/skip", json!({"to": "day"}));
                        p.post("/practice/skip", json!({"to": "day"}));
                    }
                    "paid" => _ = p.post(&format!("/people/{to}"), json!({"paid": true})),
                    "removed" => _ = p.post(&format!("/people/{to}"), json!({"remove": true})),
                    "question" => {
                        p.says(&to, "is parking included?");
                    }
                    "owner's own answer undone" => {
                        p.says(&to, "is parking included?");
                        let open = p.open();
                        let ask = open.iter().find(|c| c["kind"] == "customer_asks").unwrap();
                        p.decide(ask, json!({"answer": "own_words", "text": "Yes, it is."}));
                        let id = leaving(&p);
                        p.post(&format!("/undo/{id}"), json!({}));
                    }
                    other => panic!("{other}"),
                }
                assert_eq!(clean(&p), left, "{what}");
                p.restart();
                p.tick();
                assert_eq!(clean(&p), left, "{what}, after a restart");
                let receipts = p.get("/receipts");
                for r in receipts["receipts"].as_array().unwrap() {
                    assert!(!r["text"].as_str().unwrap().contains('_'), "{r}");
                }
            });
        }
    });
}

/// The rest of a run that went wrong does not count, and the next one is the first again.
#[test]
fn a_run_that_went_wrong_does_not_count_itself() {
    let p = Program::new(true);
    let people: Vec<(&str, u8, u64)> = NAMES.iter().map(|n| (*n, 1, 5)).collect();
    p.approved(&people);
    let card = next_card(&p);
    p.decide(&card, json!({"answer": "send", "leave_out": ["K02"]}));
    skip(&p);
    assert_eq!(p.thread("K01").len(), 1);
    assert_eq!(clean(&p), 0);
    clean_run(&p);
    assert_eq!(clean(&p), 1);
}

/// All of it was sent, but somebody complained before it was over; and one of five was not needed
/// any more: neither is a clean run.
#[test]
fn a_run_counts_only_when_all_of_it_went_well() {
    for complaint in [true, false] {
        let mut p = Program::new(true);
        let people: Vec<(&str, u8, u64)> = NAMES.iter().map(|n| (*n, 1, 5)).collect();
        p.approved(&people);
        let card = next_card(&p);
        p.decide(&card, json!({"answer": "send"}));
        if complaint {
            p.says("K01", "I am disappointed");
        } else {
            p.post("/people/K01", json!({"paid": true}));
        }
        skip(&p);
        let sent = NAMES.len() - usize::from(!complaint);
        let got = (1..=5).filter(|n| !p.thread(&format!("K0{n}")).is_empty());
        assert_eq!(got.count(), sent);
        assert_eq!(p.get("/home")["leaving_soon"], json!([]));
        assert_eq!(clean(&p), 0, "complaint: {complaint}");
    }
}

#[test]
fn a_changed_version_starts_at_zero() {
    let p = program();
    clean_run(&p);
    clean_run(&p);
    p.add("Wati Misal", 9, 5);
    let id = p.get("/home")["automations"][0]["id"].clone();
    let path = format!("/automations/{}", id.as_str().unwrap());
    p.post(&path, json!({"action": "include_everyone"}));
    assert_eq!(clean(&p), 2, "nothing is approved yet");
    let open = p.open();
    say_yes(&p, open[0]["id"].as_str().unwrap());
    assert_eq!(clean(&p), 0);
    clean_run(&p);
    assert_eq!(clean(&p), 1);
}

#[test]
fn two_automations_do_not_share_a_count() {
    let p = program();
    let id = told(&p, "remind my customers two days before the invoice is due");
    say_yes(&p, &id);
    let count = |p: &Program| {
        let all = trusts(p);
        (
            all[0]["clean"].as_u64().unwrap(),
            all[1]["clean"].as_u64().unwrap(),
        )
    };
    let mut runs = 0;
    while count(&p).0.min(count(&p).1) < 2 {
        clean_run(&p);
        runs += 1;
        let (rent, invoice) = count(&p);
        assert_eq!(rent + invoice, runs);
    }
    // A no to one of them leaves the other alone.
    let before = count(&p);
    let card = next_card(&p);
    p.decide(&card, json!({"answer": "dont_send"}));
    let after = count(&p);
    assert!(
        after == (0, before.1) || after == (before.0, 0),
        "{before:?} {after:?}"
    );
}

/// The program ends after each receipt of a run, with the state from before or after it.
#[test]
fn a_crash_after_any_receipt_counts_the_run_once() {
    let p = program();
    clean_run(&p);
    let card = next_card(&p);
    let state = std::fs::read(p.folder.join("state.json")).unwrap();
    let old = std::fs::read(p.folder.join("receipts.jsonl"))
        .unwrap()
        .len();
    p.decide(&card, json!({"answer": "send"}));
    let yes = std::fs::read(p.folder.join("state.json")).unwrap();
    let said = std::fs::read(p.folder.join("receipts.jsonl"))
        .unwrap()
        .len();
    skip(&p);
    assert_eq!(clean(&p), 2);
    let now = std::fs::read(p.folder.join("state.json")).unwrap();
    let receipts = std::fs::read(p.folder.join("receipts.jsonl")).unwrap();
    let ends = (old..receipts.len()).filter(|i| receipts[*i] == b'\n');
    let mut places = 0;
    for end in ends {
        // A state that is newer than its receipts is refused, and that is tested elsewhere.
        for (which, state, from) in [
            ("before the yes", &state, old),
            ("after the yes", &yes, said),
            ("now", &now, receipts.len()),
        ] {
            if end + 1 < from {
                continue;
            }
            let mut q = Program::new(true);
            q.off();
            let _ = std::fs::remove_file(q.folder.join("state.previous.json"));
            std::fs::write(q.folder.join("state.json"), state).unwrap();
            std::fs::write(q.folder.join("receipts.jsonl"), &receipts[..=end]).unwrap();
            std::fs::copy(
                p.folder.join("mock-chat.jsonl"),
                q.folder.join("mock-chat.jsonl"),
            )
            .unwrap();
            q.restart();
            q.tick();
            for _ in 0..3 {
                for card in q.open() {
                    let answer = match card["kind"].as_str().unwrap() {
                        "send_messages" => "send",
                        "not_sure_it_arrived" => "it_was_sent",
                        other => panic!("{other}"),
                    };
                    q.decide(&card, json!({"answer": answer}));
                }
                q.clock.fetch_add(601, std::sync::atomic::Ordering::SeqCst);
                q.tick();
            }
            let place = format!("{which}, {end}");
            assert_eq!(clean(&q), 2, "{place}");
            places += 1;
        }
    }
    assert!(places >= 5, "{places}");
}

/// Found by Worker 3: the day said "On" while nothing could run, and an approval listed somebody who
/// wrote STOP as if they would get it.
#[test]
fn the_day_and_the_approval_say_who_and_what_does_not_run() {
    let mut p = program();
    let state = |p: &Program| p.get("/home")["automations"][0]["state_text"].clone();
    assert_eq!(state(&p), "On");
    p.post("/pause", json!({"on": true, "owner_code": null}));
    assert_eq!(state(&p), "On, but Reeve is paused");
    p.post("/pause", json!({"on": false, "owner_code": CODE}));
    p.says("K02", "STOP");
    p.add("Wati Misal", 9, 5);
    let id = p.get("/home")["automations"][0]["id"].clone();
    let path = format!("/automations/{}", id.as_str().unwrap());
    p.post(&path, json!({"action": "include_everyone"}));
    let card = p.only("approve_automation");
    let about = card["about"].to_string();
    assert!(
        about.contains("Budi Contoh (wrote STOP, gets nothing)"),
        "{about}"
    );
    assert!(about.contains("Sari Contoh, "), "{about}");
}
