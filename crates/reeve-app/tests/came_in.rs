//! T-WF-750 (INC-10): "has it come in?" is asked before anybody is written to again, and without
//! an answer no text is prepared. Synthetic names and sums only.

mod common;

use common::Program;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

const DAY: u64 = 86_400;
/// Monday 1 March 2027, 09:00 in Jakarta.
const FIRST: u64 = 1_803_866_400;

fn at(p: &Program, day: u64, hour: u64) {
    let t = FIRST + (day - 1) * DAY + hour * 3_600 - 9 * 3_600;
    p.clock.store(t, Ordering::SeqCst);
}

/// Rina owes two things, due on the 1st and the 9th. Kopi Tiga one, due on the 3rd.
fn program() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(FIRST, Ordering::SeqCst);
    for (name, what, amount, day) in [
        ("Rina Contoh", "foto nikah", 1_500_000, 1),
        ("Kopi Tiga", "video", 500_000, 3),
    ] {
        p.post("/promises", json!({"name": name, "what": what, "kind": "service", "amount": amount, "due": format!("2027-03-0{day}")}));
    }
    p.post("/promises", json!({"person": "K01", "what": "album", "kind": "service", "amount": 400_000, "due": "2027-03-09"}));
    p
}

/// Who is asked about, and for whom a text may be prepared.
fn day(p: &Program) -> (Vec<String>, Vec<String>) {
    let all = p.get("/promises");
    let codes = |v: &Value| -> Vec<String> {
        let all = v.as_array().into_iter().flatten();
        all.map(|x| x["person"].as_str().or(x.as_str()).unwrap().to_string())
            .collect()
    };
    (codes(&all["ask"]["people"]), codes(&all["texts"]["people"]))
}

fn none() -> Vec<String> {
    Vec::new()
}

fn answer(p: &Program, day: u32, came: &[&str]) -> Value {
    p.post(
        "/came-in",
        json!({"day": format!("2027-03-{day:02}"), "came": came}),
    )
}

#[test]
fn br_033_without_an_answer_there_is_no_text_on_that_day_and_on_the_next() {
    let mut p = program();
    // On the due day itself nothing is late yet.
    assert_eq!(day(&p), (none(), none()));
    assert_eq!(p.get("/promises")["ask"], Value::Null);
    at(&p, 2, 9);
    assert_eq!(day(&p), (vec!["K01".into()], none()));
    let why = p.get("/promises")["texts"]["why_not"].clone();
    assert_eq!(
        why,
        "Reeve has prepared no message, because it does not know yet who has paid."
    );
    at(&p, 4, 9);
    p.restart();
    assert_eq!(day(&p), (vec!["K01".into(), "K02".into()], none()));
    assert_eq!(
        answer(&p, 4, &[])["message"],
        "Written down: nothing of it came in yet."
    );
    // Answered once: not asked again on this day, also after a restart, and texts are possible.
    p.restart();
    assert_eq!(day(&p), (none(), vec!["K01".into(), "K02".into()]));
    p.refused("/came-in", json!({"day": "2027-03-04", "came": []}));
    // The next day the answer of yesterday is worth nothing.
    at(&p, 5, 0);
    assert_eq!(day(&p), (vec!["K01".into(), "K02".into()], none()));
}

#[test]
fn a_press_writes_down_what_is_due_and_nothing_else() {
    let p = program();
    at(&p, 4, 9);
    let ask = p.get("/promises")["ask"].clone();
    assert_eq!(
        (&ask["people"][0]["open"], &ask["people"][0]["about"]),
        (&json!(1_500_000), &json!("foto nikah"))
    );
    let done = answer(&p, 4, &["K01"]);
    assert_eq!(
        done["message"],
        "Rp1,500,000 came in. You can take it back for ten minutes."
    );
    // The album is due on the 9th and stays open.
    assert_eq!(p.get("/promises")["open"], 900_000);
    assert_eq!(day(&p), (none(), vec!["K02".into()]));
    // A wrong press: taken back, it is open, and the money is not counted.
    p.post("/promises/promise-1", json!({"take_back": 1}));
    assert_eq!(day(&p), (none(), vec!["K01".into(), "K02".into()]));
    at(&p, 10, 9);
    let ask = p.get("/promises")["ask"].clone();
    assert_eq!(
        (&ask["people"][0]["open"], &ask["people"][0]["about"]),
        (&json!(1_900_000), &json!("foto nikah, album"))
    );
    answer(&p, 10, &["K01", "K02"]);
    assert_eq!(p.get("/promises")["open"], 0);
}

#[test]
fn br_033_a_named_day_blocks_until_it_is_over_and_a_dispute_until_it_is_decided() {
    let p = program();
    at(&p, 4, 9);
    p.post("/promises/promise-1", json!({"promised": "2027-03-06"}));
    p.post("/promises/promise-2", json!({"disputed": true}));
    assert_eq!(day(&p), (none(), none()));
    for d in [5, 6] {
        at(&p, d, 9);
        assert_eq!(day(&p), (none(), none()), "day {d}");
    }
    at(&p, 7, 9);
    assert_eq!(day(&p), (vec!["K01".into()], none()));
    p.post("/promises/promise-2", json!({"disputed": false}));
    assert_eq!(day(&p).0.len(), 2);
    p.post("/promises/promise-2", json!({"given_up": true}));
    assert_eq!(day(&p).0.len(), 1);
    // A part that came is not all of it.
    p.post("/promises/promise-1", json!({"came": 500_000}));
    assert_eq!(p.get("/promises")["ask"]["people"][0]["open"], 1_000_000);
}

#[test]
fn at_night_and_after_a_turn_of_the_clock_there_is_no_text() {
    let p = program();
    at(&p, 4, 9);
    answer(&p, 4, &[]);
    assert_eq!(day(&p).1.len(), 2);
    for hour in [0, 7, 21, 23] {
        at(&p, 4, hour);
        assert_eq!(day(&p), (none(), none()), "{hour}");
    }
    let why = p.get("/promises")["texts"]["why_not"].clone();
    assert!(
        why.as_str().unwrap().contains("outside your hours"),
        "{why}"
    );
    // Back to the day before: that day was not answered.
    at(&p, 3, 9);
    assert_eq!(day(&p), (vec!["K01".into()], none()));
    // A question of another day is not answered by this press.
    p.refused("/came-in", json!({"day": "2027-03-04", "came": []}));
    at(&p, 40, 9);
    assert_eq!(day(&p).1, none());
}

#[test]
fn an_answer_that_fits_only_in_part_writes_nothing() {
    let p = program();
    at(&p, 4, 9);
    let before = p.get("/promises");
    for came in [json!(["K01", "K09"]), json!(["K02", "K01", "K03"])] {
        p.refused("/came-in", json!({"day": "2027-03-04", "came": came}));
    }
    assert_eq!(p.get("/promises"), before);
    let receipts = || std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap();
    assert!(!receipts().contains("money_came"));
    // Paid in the meantime: the press on the old list is refused.
    p.post("/promises/promise-1", json!({"came": 1_500_000}));
    p.refused("/came-in", json!({"day": "2027-03-04", "came": ["K01"]}));
    answer(&p, 4, &[]);
    assert!(receipts().contains("came_in_answered"));
    assert!(!receipts().contains("Rina"));
}
