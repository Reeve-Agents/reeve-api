//! T-UX-751 (INC-10): the desk shows at most three things, always in the same order, and says it
//! when nobody looked. Synthetic names and sums only.

mod common;

use common::Program;
use reeve_app::api::{DeskKind, DeskThing};
use reeve_app::desk::{lay, Rank, Thing};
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

fn thing(rank: Rank, by: u64, id: String) -> Thing {
    Thing {
        rank,
        by,
        shown: DeskThing {
            id,
            kind: DeskKind::Decision,
            title: String::new(),
            line: String::new(),
        },
    }
}

#[test]
fn two_hundred_shuffled_lists_give_the_same_desk_and_never_hide_what_ends_first() {
    let mut seed = 751_u64;
    let mut dice = |n: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % n
    };
    for round in 0..200 {
        let mut all = Vec::new();
        let counts = [
            (Rank::Money, dice(2)),
            (Rank::Sent, dice(2)),
            (Rank::EndsToday, dice(4)),
            (Rank::EndsLater, dice(3)),
            (Rank::MayBeWrong, dice(3)),
            (Rank::Proposal, dice(3)),
        ];
        for (rank, n) in counts {
            for k in 0..n {
                // Some are equal in their moment too.
                all.push(thing(rank, dice(2) as u64, format!("{rank:?}-{k}")));
            }
        }
        let wanted = lay(all.clone());
        for _ in 0..3 {
            for i in (1..all.len()).rev() {
                all.swap(i, dice(i + 1));
            }
            assert_eq!(lay(all.clone()), wanted, "round {round}");
        }
        let shown = &wanted.shown;
        let key = |t: &Thing| (t.rank, t.by, t.shown.id.clone());
        assert!(shown.windows(2).all(|w| key(&w[0]) < key(&w[1])));
        assert_eq!(shown.len(), all.len().min(3), "round {round}: no place stays empty");
        assert_eq!(wanted.today + wanted.can_wait + shown.len(), all.len());
        // What ends first today is there, and the hidden ones of today are counted as such.
        let today: Vec<&Thing> = all.iter().filter(|t| t.rank == Rank::EndsToday).collect();
        let on: Vec<&Thing> = shown.iter().filter(|t| t.rank == Rank::EndsToday).collect();
        assert_eq!(wanted.today, today.len() - on.len());
        if let Some(first) = today.iter().min_by_key(|t| key(t)) {
            assert_eq!(on.first(), Some(first), "round {round}");
        }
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
            .ends_with("A message can be prepared for 1."),
        "{line}"
    );
}

#[test]
fn texts_that_wait_for_an_answer_are_one_line_for_three_days() {
    let p = program("Rina Contoh, foto, 1,5jt, 1\nBudi Contoh, trip, 350rb, 1\nKopi Tiga, video, 500rb, 1\nDewi Contoh, sewa, 900rb, 1");
    on_day(&p, 2);
    opened(&p, 2, &["K02", "K03", "K04", "K01"]);
    let one = |p: &Program| p.get("/desk")["things"][0].clone();
    assert_eq!(ids(&p.get("/desk")), ["hand"]);
    assert_eq!(
        one(&p),
        json!({"id": "hand", "kind": "hand", "title": "4 messages: did you send them?",
            "line": "To Budi Contoh, Kopi Tiga, Dewi Contoh and 1 more. Reeve cannot see it."})
    );
    let (_, id) = p.call(
        reeve_app::web::Method::Get,
        "/desk",
        reeve_app::api::Tongue::Id,
        Value::Null,
    );
    assert_eq!(id["things"][0]["title"], "4 pesan: sudah dikirim?");
    for n in 1..=3 {
        p.post(&format!("/hand/hand-{n}/answer"), json!({"answer": "sent"}));
    }
    assert_eq!(one(&p)["id"], "hand-4");
    assert_eq!(one(&p)["title"], "Did you send the message to Rina Contoh?");
    // On the fourth day it is not asked here any more. The list says that it is not known.
    for (day, asked) in [(4, true), (5, false)] {
        on_day(&p, day);
        assert_eq!(ids(&p.get("/desk")).contains(&"hand-4"), asked, "day {day}");
    }
    let text = p.get("/promises")["rows"][0]["text"].clone();
    assert_eq!(text["words"], "Opened on Tuesday 2 March, not known if sent");
}

/// Friday 08:00: money is late, two texts wait for an answer, a reminder waits for a yes until
/// Saturday, and what customers asked on Thursday ends on this day.
#[test]
fn a_question_that_ends_today_is_never_behind_can_wait() {
    let friday = common::MONDAY + 4 * DAY - 3_600;
    for (asked, more) in [
        (0, Value::Null),
        (1, json!("1 more can wait")),
        (2, json!("2 more, 1 of them today")),
        (3, json!("3 more, 2 of them today")),
    ] {
        let mut p = Program::new(false);
        p.approved(&[("Sari Contoh", 1, 1_500_000)]);
        let people = ["K02", "K03", "K04"];
        for (n, name) in ["Rina Contoh", "Budi Contoh", "Kopi Tiga"].iter().enumerate() {
            p.post("/promises", json!({"name": name, "what": "foto", "kind": "service", "amount": 500_000, "due": "2027-01-27"}));
            let phone = json!({"phone": format!("0812-0000-01{n:02}")});
            p.post(&format!("/people/{}", people[n]), phone);
        }
        p.post(
            "/people-agreed",
            json!({"aliases": people, "how": "contract", "words": null}),
        );
        for (n, k) in people[..asked].iter().enumerate() {
            // Thursday at ten, eleven and twelve: the last one is the first in the list of people.
            p.wait(friday - DAY + (2 + n as u64) * 3_600 - p.now());
            p.says(people[asked - 1 - n], &format!("Berapa harga paket {k}?"));
        }
        p.wait(friday - p.now());
        p.post("/came-in", json!({"day": "2027-01-29", "came": []}));
        for k in ["K02", "K03"] {
            let made = p.post("/promise-text", json!({ "person": k }));
            let id = made["id"].as_str().unwrap();
            p.post(&format!("/hand/{id}/open"), json!({"again": false}));
        }
        let open = p.get("/decisions")["open"].as_array().unwrap().clone();
        assert_eq!(open.len(), asked + 1, "{open:#?}");
        let first = open.iter().min_by_key(|d| d["deadline"]["at"].as_u64()).unwrap();
        let desk = p.get("/desk");
        let first = first["id"].as_str().unwrap();
        assert_eq!(ids(&desk), ["promises", "hand", first], "{desk:#}");
        assert_eq!(desk["more_text"], more);
        // In the restart nothing of it is lost.
        p.restart();
        assert_eq!(ids(&p.get("/desk")), ids(&desk));
    }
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

/// The ways to start are only of parts that are built, and the desk is theirs while nothing is
/// written down.
#[test]
fn an_empty_reeve_shows_the_starts_and_each_one_opens_something_that_is_there() {
    let p = Program::new(true);
    p.set_up();
    let desk = p.get("/desk");
    assert_eq!(desk["first"], true, "{desk}");
    let ids: Vec<&str> = desk["starts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["owed", "bill", "remind", "own"]);
    // What each one opens reads: "Not in yet", the bills, and the box for a wish with its sentences.
    for path in ["/promises", "/bills", "/tell"] {
        p.get(path);
    }
    assert!(!p.get("/ready")["sentences"].as_array().unwrap().is_empty());
    p.post("/bills", json!({"text": "Supplier: Toko Makmur\nNumber: M-0412\nDate: 2027-01-20\nDue: 2027-02-03\nFlour; 4 sack; 350.000"}));
    let after = p.get("/desk");
    assert_eq!(after["first"], Value::Null, "{after}");
    assert_eq!(after["starts"].as_array().unwrap().len(), 4);
}
