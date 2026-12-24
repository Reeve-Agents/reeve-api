//! Found by the walk of T-VF-952 in a browser: "let me know when flour is running low" said to a
//! program whose stock list is still empty. The list is asked for first; when the rows are there,
//! the notice is for every row that is low, not for flour. With the list filled before the words,
//! the named item is the one that is watched (`tell_wave2::a_named_item_is_the_one_that_is_watched...`).

mod common;

use common::{Program, CODE};
use serde_json::json;

#[test]
fn a_named_item_is_still_the_only_one_watched_when_the_list_is_filled_afterwards() {
    let p = Program::new(true);
    p.set_up();
    let words = "let me know when flour is running low";
    let told = p.post("/tell", json!({"words": words, "pasted": null}));
    assert_eq!(told["step"], "needs_list", "{told:#}");
    let flour = json!({"name": "Flour", "number": 8, "unit": "kg", "limit": 10});
    let sugar = json!({"name": "Sugar", "number": 1, "unit": "kg", "limit": 5});
    p.post("/lists/stock", flour);
    p.post("/lists/stock", sugar);
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    // The screen says "I added it", and then "yes, this is it".
    p.post(&path, json!({"go_on": true}));
    let told = p.post(&path, json!({"this_is_it": true}));
    let open = p.open();
    let card = open.iter().find(|c| c["id"] == told["decision"]).unwrap();
    p.decide(card, json!({"answer": "approve", "owner_code": CODE}));
    p.post("/practice/skip", json!({"to": "next_event"}));
    let note = p.only("for_you");
    let text = note["messages"][0]["text"].as_str().unwrap();
    assert!(text.contains("Flour"), "{text}");
    assert!(
        !text.contains("Sugar"),
        "the owner named flour only: {text}"
    );
}
