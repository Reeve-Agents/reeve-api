//! T-PL-965, the first step: the shapes of the card of a restored Reeve are fixed (`GET /restore`,
//! `POST /restore`). A Reeve that was not put back from a copy has nothing to show and nothing to
//! answer. All names are invented.

mod common;

use common::Program;
use serde_json::json;

#[test]
fn a_reeve_that_was_not_put_back_has_no_card_and_nothing_to_answer() {
    let mut p = Program::new(true);
    p.set_up();
    let view = p.get("/restore");
    assert_eq!(view["mode"], "none");
    assert!(view["lines"].as_array().unwrap().is_empty());
    assert!(view["people"].as_array().unwrap().is_empty());
    let (status, said) = p.refused("/restore", json!({"nobody_stopped": true}));
    assert_eq!(status, 422);
    assert!(said.contains("not put back from a copy"), "{said}");
    // The same after a start, and a field nobody knows is not read.
    p.restart();
    assert_eq!(p.get("/restore")["mode"], "none");
    assert_eq!(p.refused("/restore", json!({"everything": true})).0, 400);
}
