//! T-UX-751 (INC-10): the desk shows at most three things, always in the same order, and says it
//! when nobody looked. Synthetic names and sums only.

mod common;

use common::Program;
use reeve_app::api::{DeskKind, DeskThing};
use reeve_app::desk::{in_order, Rank, Thing};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

const DAY: u64 = 86_400;
/// Monday 1 March 2027, 09:00 in Jakarta.
const FIRST: u64 = 1_803_866_400;

fn on_day(p: &Program, day: u64) {
    p.clock.store(FIRST + (day - 1) * DAY, Ordering::SeqCst);
}

/// A program with these lines on the list, and people who may be written to.
fn program(lines: &str) -> Program {
    let p = Program::new(false);
    p.set_up();
    on_day(&p, 1);
    p.tick();
    let n = lines.lines().count();
    let done = p.post(
        "/promise-lines",
        json!({"text": lines, "kind": "service", "add": true}),
    );
    assert_eq!(done["added"], n);
    let people: Vec<String> = (1..=n).map(|k| format!("K{k:02}")).collect();
    for (n, k) in people.iter().enumerate() {
        p.post(
            &format!("/people/{k}"),
            json!({"phone": format!("0812-0000-01{n:02}")}),
        );
    }
    p.post(
        "/people-agreed",
        json!({"aliases": people, "how": "contract", "words": null}),
    );
    p
}

fn ids(desk: &Value) -> Vec<&str> {
    let things = desk["things"].as_array().unwrap().iter();
    things.map(|x| x["id"].as_str().unwrap()).collect()
}

/// Opens a text for each of them and answers nothing.
fn opened(p: &Program, day: u32, people: &[&str]) {
    p.post(
        "/came-in",
        json!({"day": format!("2027-03-{day:02}"), "came": []}),
    );
    for k in people {
        let made = p.post("/promise-text", json!({ "person": k }));
        let id = made["id"].as_str().unwrap();
        p.post(&format!("/hand/{id}/open"), json!({"again": false}));
    }
}

#[test]
fn two_hundred_shuffled_lists_give_the_same_desk() {
    let ranks = [
        Rank::Proposal,
        Rank::Money,
        Rank::EndsToday,
        Rank::MayBeWrong,
    ];
    let thing = |n: usize| Thing {
        rank: ranks[n % 4],
        // Many are equal in rank and amount, and some also in the day.
        amount: (n as u64 / 8 % 3) * 100_000,
        by: (n as u64 / 4) % 2,
        shown: DeskThing {
            id: format!("thing-{n:02}"),
            kind: DeskKind::Decision,
            title: String::new(),
            line: String::new(),
        },
    };
    let all: Vec<Thing> = (0..40).map(thing).collect();
    let wanted = in_order(all.clone());
    let key = |t: &Thing| (t.rank, u64::MAX - t.amount, t.by, t.shown.id.clone());
    assert!(wanted.windows(2).all(|w| key(&w[0]) < key(&w[1])));
    assert_eq!(wanted[0].rank, Rank::Money);
    let mut seed = 751_u64;
    for round in 0..200 {
        let mut shuffled = all.clone();
        for i in (1..shuffled.len()).rev() {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            shuffled.swap(i, (seed >> 33) as usize % (i + 1));
        }
        assert_eq!(in_order(shuffled), wanted, "round {round}");
    }
}

#[test]
fn nothing_is_one_line_and_money_is_the_first_thing() {
    let p = program("Rina Contoh, foto nikah, 1,5jt, 1\nKopi Tiga, video, 500rb, 3");
    let desk = p.get("/desk");
    assert_eq!(desk["nothing"], "Nothing needs you. Looked at 09:00.");
    assert_eq!(
        (&desk["things"], &desk["more_text"]),
        (&json!([]), &Value::Null)
    );
    assert_eq!(desk["after_text"], Value::Null);
    on_day(&p, 2);
    let desk = p.get("/desk");
    assert_eq!(ids(&desk), ["promises"]);
    assert_eq!(
        desk["things"][0]["line"],
        "Rp1,500,000 from 1 person. The oldest is 1 day late. Has any of this come in?"
    );
    assert_eq!(desk["nothing"], Value::Null);
    p.post("/came-in", json!({"day": "2027-03-02", "came": []}));
    let line = p.get("/desk")["things"][0]["line"].clone();
    assert!(
        line.as_str()
            .unwrap()
            .ends_with("A text can be prepared for 1."),
        "{line}"
    );
}

#[test]
fn four_things_show_three_and_one_more() {
    let p = program("Rina Contoh, foto, 1,5jt, 1\nBudi Contoh, trip, 350rb, 1\nKopi Tiga, video, 500rb, 1\nDewi Contoh, sewa, 900rb, 1");
    on_day(&p, 2);
    opened(&p, 2, &["K02", "K03", "K04", "K01"]);
    let desk = p.get("/desk");
    // The highest amount first, whatever order they were made in.
    assert_eq!(ids(&desk), ["hand-4", "hand-3", "hand-2"]);
    assert_eq!(
        (&desk["more"], &desk["more_text"]),
        (&json!(1), &json!("1 more can wait"))
    );
    assert_eq!(
        desk["things"][0]["title"],
        "Did you send the text to Rina Contoh?"
    );
    p.post("/hand/hand-4/answer", json!({"answer": "sent"}));
    let desk = p.get("/desk");
    assert_eq!((ids(&desk).len(), &desk["more"]), (3, &json!(0)));
}

#[test]
fn after_two_days_off_the_first_line_says_so_for_a_day() {
    let mut p = program("Rina Contoh, foto, 1,5jt, 1");
    assert_eq!(p.get("/desk")["away"], Value::Null);
    p.off();
    on_day(&p, 2);
    p.restart();
    p.tick();
    assert_eq!(p.get("/desk")["away"], Value::Null, "one day is not long");
    p.off();
    on_day(&p, 5);
    p.restart();
    p.tick();
    assert_eq!(
        p.get("/desk")["away"],
        "Reeve was off and has not looked since Tuesday 2 March. It looks again now."
    );
    p.restart();
    p.tick();
    assert!(p.get("/desk")["away"].is_string());
    on_day(&p, 6);
    p.tick();
    assert_eq!(p.get("/desk")["away"], Value::Null);
}

#[test]
fn the_sum_after_texts_is_the_one_of_its_own_page() {
    let p = program("Rina Contoh, foto, 1,5jt, 1");
    on_day(&p, 2);
    opened(&p, 2, &["K01"]);
    p.post("/hand/hand-1/answer", json!({"answer": "sent"}));
    p.post("/promises/promise-1", json!({"came": 400_000}));
    let (desk, page) = (p.get("/desk"), p.get("/came-after"));
    assert_eq!(desk["after"], 400_000);
    assert_eq!(
        (&desk["after"], &desk["after_text"]),
        (&page["after"], &page["after_text"])
    );
}
