//! The auditor's check of T-UX-751, the desk (by somebody who did not build it). All names and sums
//! are invented.

mod common;

use common::Program;
use reeve_app::api::{DeskKind, DeskThing};
use reeve_app::desk::{lay, Rank, Thing};
use serde_json::json;
use std::sync::atomic::Ordering;

const DAY: u64 = 86_400;
/// Monday 1 March 2027, 09:00 in Jakarta.
const FIRST: u64 = 1_803_866_400;

fn owing() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(FIRST, Ordering::SeqCst);
    p.tick();
    p.post(
        "/promise-lines",
        json!({"text": "Rina Contoh, foto nikah, 1.500.000, 1", "kind": "service", "add": true}),
    );
    p.post(
        "/people/K01",
        json!({"phone": "0812-0000-0101", "seen": true}),
    );
    p.post(
        "/people-agreed",
        json!({"aliases": ["K01"], "how": "contract", "words": null}),
    );
    p
}

/// The rule of the desk, written again: money, "did you send it?" and the first that ends today have
/// a place each, the free places go on in the order, and three at most are shown.
fn wanted(all: &[(Rank, u64, String)]) -> Vec<String> {
    let mut sorted = all.to_vec();
    sorted.sort();
    let mut shown: Vec<(Rank, u64, String)> = Vec::new();
    for rank in [Rank::Money, Rank::Sent, Rank::EndsToday] {
        shown.extend(sorted.iter().find(|t| t.0 == rank).cloned());
    }
    for one in &sorted {
        if shown.len() < 3 && one.0 >= Rank::EndsToday && !shown.contains(one) {
            shown.push(one.clone());
        }
    }
    shown.sort();
    shown.into_iter().map(|t| t.2).collect()
}

#[test]
fn two_hundred_shuffled_inputs_give_the_order_of_the_rule() {
    let mut seed = 7_u64;
    let mut dice = |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (seed >> 33) % n
    };
    let ranks = [
        Rank::Money,
        Rank::Sent,
        Rank::EndsToday,
        Rank::EndsLater,
        Rank::MayBeWrong,
        Rank::Proposal,
    ];
    for round in 0..200 {
        let all: Vec<(Rank, u64, String)> = (0..dice(9))
            .map(|n| (ranks[dice(6) as usize], dice(3), format!("thing-{n}")))
            .collect();
        let things = all.iter().rev().map(|(rank, by, id)| Thing {
            rank: *rank,
            by: *by,
            shown: DeskThing {
                id: id.clone(),
                kind: DeskKind::Decision,
                title: String::new(),
                line: String::new(),
            },
        });
        let laid = lay(things.collect());
        let got: Vec<String> = laid.shown.iter().map(|t| t.shown.id.clone()).collect();
        assert_eq!(got, wanted(&all), "round {round}: {all:?}");
        let hidden = all.len() - got.len();
        assert_eq!(laid.today + laid.can_wait, hidden, "round {round}");
    }
}

#[test]
fn nothing_is_one_line_two_days_off_are_said_and_the_figure_is_that_of_came_after() {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(FIRST, Ordering::SeqCst);
    p.tick();
    p.add("Budi Contoh", 20, 800_000);
    let desk = p.get("/desk");
    assert!(desk["nothing"].is_string(), "{desk}");
    assert_eq!(desk["things"], json!([]));

    let p = owing();
    p.clock.store(FIRST + DAY, Ordering::SeqCst);
    p.post("/came-in", json!({"day": "2027-03-02", "came": []}));
    let made = p.post("/promise-text", json!({"person": "K01"}));
    let id = made["id"].as_str().unwrap().to_string();
    p.post(&format!("/hand/{id}/open"), json!({"again": false}));
    p.post(&format!("/hand/{id}/answer"), json!({"answer": "sent"}));
    let row = p.get("/promises")["rows"][0]["id"].as_str().unwrap().to_string();
    p.post(&format!("/promises/{row}"), json!({"came": 500_000}));
    let after = p.get("/came-after")["after"].clone();
    assert_eq!(after, 500_000);
    assert_eq!(p.get("/desk")["after"], after);
    assert!(p.get("/desk")["away"].is_null());
    // Three days without a look.
    p.clock.store(FIRST + 5 * DAY, Ordering::SeqCst);
    p.tick();
    let desk = p.get("/desk");
    assert!(desk["away"].is_string(), "{desk}");
}

#[test]
fn four_things_show_three_and_one_more() {
    let mut p = owing();
    p.clock.store(FIRST + 2 * DAY, Ordering::SeqCst);
    p.add("Sari Contoh", 1, 100_000);
    p.add("Tono Contoh", 1, 100_000);
    p.add("Wati Contoh", 1, 100_000);
    for k in ["K02", "K03", "K04"] {
        p.says(k, "Apakah kamar di lantai dua masih kosong kak?");
    }
    let open = p.open();
    let desk = p.get("/desk");
    assert_eq!(open.len(), 3, "{open:#?}");
    assert_eq!(desk["things"].as_array().unwrap().len(), 3, "{desk:#}");
    assert_eq!(desk["more"], 1, "{desk:#}");
    assert!(desk["more_text"].as_str().unwrap().starts_with("1 more"), "{desk:#}");
}
