//! A customer who asked something is not left without an answer because the business changed: the
//! question opens again when its answer did not leave (T-CN-955).

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};

const HOURS: &str = "Buka jam berapa?";
const OPEN: &str = "Kami buka 08:00 sampai 17:00.";
const NEW: &str = "Kami buka 09:00 sampai 17:00.";
/// Two questions at once are never kept, so these words are nowhere but in the message.
const TWO: &str = "Buka jam berapa? Dan boleh bawa kucing?";

fn program() -> Program {
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 20, 5), ("Budi Contoh", 20, 5)]);
    p.post(
        "/facts",
        json!({"name": "Jam buka", "value": "08:00 sampai 17:00"}),
    );
    p
}

fn after(p: &Program, seconds: u64) {
    p.clock.fetch_add(seconds, Ordering::SeqCst);
    p.tick();
}

fn says(p: &Program, text: &str) {
    static IDS: AtomicUsize = AtomicUsize::new(0);
    let id = format!("r-{}", IDS.fetch_add(1, Ordering::SeqCst));
    p.post("/chat/K01", json!({"text": text, "message_id": id}));
}

/// K01 asks this, and the owner answers in own words. The answer is in its ten minutes.
fn answered(p: &Program, question: &str, answer: &str) {
    says(p, question);
    let card = p.only("customer_asks");
    p.decide(&card, json!({"answer": "own_words", "text": answer}));
    assert!(asked(p).is_none());
}

fn asked(p: &Program) -> Option<Value> {
    p.open().into_iter().find(|c| c["kind"] == "customer_asks")
}

fn first(card: &Value) -> String {
    card["customer"]["suggestions"][0].as_str().unwrap().into()
}

fn got(p: &Program) -> Vec<String> {
    let all = p.thread("K01").into_iter();
    all.filter(|(from, _)| from == "business")
        .map(|(_, text)| text)
        .collect()
}

fn hours(p: &Program, value: &str) {
    p.post("/facts/fact-1", json!({"value": value}));
}

fn automation(p: &Program, action: &str) {
    let id = p.get("/home")["automations"][0]["id"].clone();
    let path = format!("/automations/{}", id.as_str().unwrap());
    p.post(&path, json!({"action": action}));
}

/// Kept or not: the first button has the owner's words with the fact as it is now.
#[test]
fn a_changed_fact_opens_the_question_again_with_the_new_words() {
    for question in [HOURS, TWO] {
        let mut p = program();
        answered(&p, question, OPEN);
        hours(&p, "09:00 sampai 17:00");
        assert_eq!(p.get("/home")["leaving_soon"], json!([]), "{question}");
        p.restart();
        let card = asked(&p).unwrap();
        assert_eq!(card["customer"]["wrote"], question);
        assert!(first(&card).starts_with(NEW), "{card:#}");
        assert_eq!(card["options"][0]["label"], "Answer with these words");
        // Changed once more while it is open: always what is so now.
        hours(&p, "10:00 sampai 17:00");
        assert!(
            first(&asked(&p).unwrap()).contains("10:00 sampai 17:00"),
            "{question}"
        );
        let shown = asked(&p).unwrap();
        hours(&p, "09:00 sampai 17:00");
        // A screen that still shows ten o'clock may not send nine.
        let path = format!("/decisions/{}", shown["id"].as_str().unwrap());
        assert_eq!(p.refused(&path, json!({"answer": "first"})).0, 409);
        p.decide(&asked(&p).unwrap(), json!({"answer": "first"}));
        // Answered: the old card says so too.
        assert_eq!(p.refused(&path, json!({"answer": "second"})).0, 409);
        after(&p, 599);
        assert!(got(&p).is_empty(), "{question}");
        after(&p, 2);
        let said = got(&p);
        assert!(said.len() == 1 && said[0].starts_with(NEW), "{said:?}");
        assert!(p.open().is_empty(), "{:#?}", p.open());
        let receipts = p.get("/receipts");
        assert_eq!(receipts["adds_up"], true);
        let receipts = receipts["receipts"].to_string();
        assert!(receipts.contains("An answer was not sent: the answer or a fact in it has changed"));
        assert!(!receipts.contains("You said no"), "{receipts}");
        let lines = p.get("/home").to_string();
        assert!(
            lines.contains("The question of Sari Contoh is open again"),
            "{lines}"
        );
    }
}

/// Nobody can say what is right now: open again, with the usual two answers.
#[test]
fn a_removed_fact_opens_the_question_without_the_old_words() {
    for question in [HOURS, TWO] {
        let p = program();
        answered(&p, question, OPEN);
        p.post("/facts/fact-1", json!({"remove": true}));
        let card = asked(&p).unwrap();
        assert!(!card.to_string().contains("08:00"), "{card:#}");
        assert!(first(&card).starts_with("Thank you for your message."));
        p.decide(&card, json!({"answer": "first"}));
        after(&p, 601);
        assert_eq!(got(&p).len(), 1, "{question}");
    }
}

#[test]
fn a_replaced_or_stopped_automation_does_not_swallow_an_answer() {
    // Replaced: the same words are one press away.
    let p = program();
    answered(&p, TWO, OPEN);
    let words = "remind my tenants three days before the rent is due";
    let told = p.post("/tell", json!({"words": words, "pasted": null}));
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    p.post(&path, json!({"answer": "replace"}));
    p.post(&path, json!({"change": {"time": "10:00"}}));
    p.post(&path, json!({"this_is_it": true}));
    let card = p.only("approve_automation");
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    p.tick();
    let card = asked(&p).unwrap();
    assert!(first(&card).starts_with(OPEN), "{card:#}");
    p.decide(&card, json!({"answer": "first"}));
    after(&p, 601);
    assert_eq!(got(&p).len(), 1);
    // Stopped: Reeve may not write to them any more, and the card says so.
    let p = program();
    answered(&p, TWO, OPEN);
    automation(&p, "stop");
    let card = asked(&p).unwrap();
    assert!(card["reason"]
        .as_str()
        .unwrap()
        .contains("Reeve may not write to them"));
    after(&p, 601);
    assert!(got(&p).is_empty());
}

/// Held by a pause until the next day, the answer is a card. The fact changes then.
#[test]
fn an_answer_on_a_card_ends_with_its_fact_too() {
    let p = program();
    answered(&p, TWO, OPEN);
    p.post("/pause", json!({"on": true}));
    after(&p, 24 * 3_600);
    p.post("/pause", json!({"on": false, "owner_code": CODE}));
    p.tick();
    p.only("send_messages");
    hours(&p, "09:00 sampai 17:00");
    let open = p.open();
    assert!(
        !open.iter().any(|c| c["kind"] == "send_messages"),
        "{open:#?}"
    );
    let card = asked(&p).unwrap();
    assert!(first(&card).starts_with(NEW), "{card:#}");
    p.decide(&card, json!({"answer": "first"}));
    after(&p, 601);
    let said = got(&p);
    assert!(said.len() == 1 && said[0].starts_with(NEW), "{said:?}");
}

/// The owner takes the words back, not the question. Three answers on one day are three messages, and
/// only the last one leaves.
#[test]
fn an_undone_answer_can_be_given_again_on_the_same_day() {
    let p = program();
    answered(&p, TWO, OPEN);
    for text in ["Kami buka pagi.", "Kami buka pagi, kucing boleh."] {
        let id = p.get("/home")["leaving_soon"][0]["id"].clone();
        let path = format!("/undo/{}", id.as_str().unwrap());
        let (_, said) = p.call_post(&path, json!({}));
        assert_eq!(
            said["message"],
            "Taken back. The question of Sari Contoh is open again."
        );
        let card = asked(&p).unwrap();
        assert!(!card["customer"]["suggestions"]
            .to_string()
            .contains("Kami buka"));
        after(&p, 30);
        p.decide(&card, json!({"answer": "own_words", "text": text}));
    }
    after(&p, 601);
    let said = got(&p);
    assert!(
        said.len() == 1 && said[0].contains("kucing boleh"),
        "{said:?}"
    );
}

/// Nobody is asked about somebody who said stop or is off the list, about a question the owner
/// closed, or once more after a day without an answer.
#[test]
fn what_is_really_over_stays_closed() {
    for what in ["STOP", "STOP in a pause", "removed", "closed", "a day"] {
        let mut p = program();
        answered(&p, TWO, OPEN);
        match what {
            "STOP" => says(&p, "STOP"),
            // Past its ten minutes, so it ends when it would leave.
            "STOP in a pause" => {
                p.post("/pause", json!({"on": true}));
                after(&p, 3_600);
                says(&p, "STOP");
                p.post("/pause", json!({"on": false, "owner_code": CODE}));
                p.tick();
            }
            "removed" => _ = p.post("/people/K01", json!({"remove": true})),
            _ => {
                hours(&p, "09:00 sampai 17:00");
                let card = asked(&p).unwrap();
                if what == "closed" {
                    p.decide(&card, json!({"answer": "no_reply"}));
                } else {
                    after(&p, 24 * 3_600);
                }
            }
        }
        for _ in 0..2 {
            assert_eq!(asked(&p), None, "{what}");
            after(&p, 601);
            hours(&p, "11:00 sampai 17:00");
            p.restart();
        }
        assert!(got(&p).is_empty(), "{what}");
    }
}

/// The program ends after every receipt of the change and of the new answer. The question is open or
/// its answer is on its way: never neither, and never two answers.
#[test]
fn a_crash_after_any_receipt_neither_loses_the_question_nor_answers_twice() {
    const FILES: [&str; 3] = ["state.json", "receipts.jsonl", "mock-chat.jsonl"];
    let files = |p: &Program| FILES.map(|f| std::fs::read(p.folder.join(f)).unwrap_or_default());
    type Step = (&'static str, fn(&Program));
    let steps: [Step; 5] = [
        ("fact", |p| hours(p, "09:00 sampai 17:00")),
        ("answer", |p| {
            p.decide(&asked(p).unwrap(), json!({"answer": "first"}));
        }),
        ("undo", |p| {
            let id = p.get("/home")["leaving_soon"][0]["id"].clone();
            p.post(&format!("/undo/{}", id.as_str().unwrap()), json!({}));
        }),
        ("answer again", |p| {
            let card = asked(p).unwrap();
            p.decide(
                &card,
                json!({"answer": "own_words", "text": "Kami buka pagi."}),
            );
        }),
        ("stop", |p| automation(p, "stop")),
    ];
    let p = program();
    answered(&p, TWO, OPEN);
    let mut places = Vec::new();
    for (what, step) in steps {
        let before = files(&p);
        step(&p);
        let now = files(&p);
        for end in before[1].len()..now[1].len() {
            if now[1][end] == b'\n' {
                let cut = [before[0].clone(), now[1][..=end].to_vec(), now[2].clone()];
                places.push((what, cut, p.now()));
            }
        }
    }
    assert!(places.len() >= 12, "{}", places.len());
    std::thread::scope(|s| {
        for (what, cut, now) in places {
            s.spawn(move || {
                let mut q = Program::new(true);
                q.off();
                let _ = std::fs::remove_file(q.folder.join("state.previous.json"));
                for (name, bytes) in FILES.iter().zip(&cut) {
                    std::fs::write(q.folder.join(name), bytes).unwrap();
                }
                q.clock.store(now, Ordering::SeqCst);
                q.restart();
                assert_ne!(q.get("/status")["mode"], "stopped", "{what}");
                q.tick();
                for _ in 0..3 {
                    for card in q.open() {
                        let answer = match card["kind"].as_str().unwrap() {
                            "customer_asks" if card["can_write"] == true => {
                                json!({"answer": "own_words", "text": "Kami buka siang."})
                            }
                            "customer_asks" => return,
                            "send_messages" => json!({"answer": "send"}),
                            "look_at_answer" => continue,
                            other => panic!("{what}: {other}"),
                        };
                        q.decide(&card, answer);
                    }
                    after(&q, 601);
                }
                assert_eq!(got(&q).len(), 1, "{what}: {:#}", q.get("/home"));
                assert_eq!(q.get("/receipts")["adds_up"], true);
            });
        }
    });
}
