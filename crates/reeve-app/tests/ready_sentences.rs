//! T-UX-960: the sentences the program offers to start from all work. In both languages each one
//! ends in a proposal, or asks for the people or the list it needs: never in "not possible" and
//! never in a question about what was meant.

mod common;

use common::Program;
use reeve_app::api::Tongue;
use reeve_app::web::Method;
use serde_json::{json, Value};

fn sentences(t: Tongue) -> Vec<String> {
    let program = Program::new(true);
    let (status, body) = program.call(Method::Get, "/ready", t, Value::Null);
    assert_eq!(status, 200, "{body}");
    let all = body["sentences"].as_array().unwrap();
    all.iter().map(|s| s.as_str().unwrap().into()).collect()
}

fn told(program: &Program, words: &str, t: Tongue) -> Value {
    let body = json!({"words": words, "pasted": null});
    let (status, told) = program.call(Method::Post, "/tell", t, body);
    assert_eq!(status, 200, "{words}: {told}");
    told
}

#[test]
fn every_sentence_ends_in_a_proposal_or_asks_for_a_list() {
    for t in [Tongue::En, Tongue::Id] {
        let all = sentences(t);
        assert!((4..=6).contains(&all.len()), "{}", all.len());
        for words in all {
            // A house where nothing is written down yet.
            let empty = Program::new(true);
            empty.set_up();
            let step = told(&empty, &words, t)["step"].clone();
            assert!(
                ["proposal", "needs_people", "needs_list"].contains(&step.as_str().unwrap()),
                "{words}: {step}"
            );
            // With people and both lists written down, every one is a proposal.
            let full = Program::new(true);
            full.set_up();
            full.add("Sari", 5, 1_500_000);
            full.post(
                "/lists/stock",
                json!({"name": "Flour", "number": 3, "unit": "kg", "limit": 5}),
            );
            full.post("/lists/pay", json!({"name": "Budi", "number": 2_000_000}));
            let answer = told(&full, &words, t);
            assert_eq!(answer["step"], "proposal", "{words}: {answer:#}");
        }
    }
}

/// A sentence with two wishes: once the first is approved or dropped, the second is still there, as
/// words for the box, until the owner says something else.
#[test]
fn the_second_wish_waits_until_the_first_is_settled() {
    let words = "Put our payday promo on the page on the 25th of every month and remind me every Monday to order gas";
    let second = "remind me every Monday to order gas";
    let rest = |p: &Program| p.get("/tell")["rest"].clone();

    let program = Program::new(true);
    program.set_up();
    let tell = |words: &str| program.post("/tell", json!({"words": words, "pasted": null}));
    let first = tell(words);
    assert_eq!(first["step"], "proposal", "{first:#}");
    assert_eq!(
        rest(&program),
        Value::Null,
        "the note says it while the first is open"
    );

    // Dropped.
    let id = first["id"].as_str().unwrap().to_string();
    program.post(&format!("/tell/{id}"), json!({"drop": true}));
    assert_eq!(rest(&program), second);
    // Kept over a restart, and gone with the next words.
    let mut program = program;
    program.restart();
    assert_eq!(rest(&program), second);
    let tell = |words: &str| program.post("/tell", json!({"words": words, "pasted": null}));

    // Approved.
    let again = tell(words);
    assert_eq!(rest(&program), Value::Null);
    let id = again["id"].as_str().unwrap().to_string();
    program.post(&format!("/tell/{id}"), json!({"this_is_it": true}));
    let card = program.only("approve_automation");
    program.decide(
        &card,
        json!({"answer": "approve", "owner_code": common::CODE}),
    );
    assert_eq!(rest(&program), second);

    // One wish alone leaves nothing.
    tell(second);
    let id = program.get("/tell")["current"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    program.post(&format!("/tell/{id}"), json!({"drop": true}));
    assert_eq!(rest(&program), Value::Null);
}
