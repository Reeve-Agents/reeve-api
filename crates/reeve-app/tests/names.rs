//! T-PL-954: no name can stop Reeve. A receipt may never hold a name, so a name that looks like one
//! of its own words is refused, and every other name goes the whole way.

mod common;

use common::{Program, CODE, MONDAY};
use reeve_app::names::is_own_word;
use serde_json::json;

const DAY: u64 = 86_400;

#[test]
fn a_name_that_looks_like_a_code_or_an_own_word_is_refused_in_plain_words() {
    let p = Program::new(false);
    p.set_up();
    let odd = [
        "K01",
        "k01",
        "K 01",
        "K-01",
        "k_1",
        "rent",
        "Sent",
        "OWNER",
        "S",
        "7",
        "2027",
        "29T08",
        "Rent Reminders",
        "sent (K02)",
        "...",
    ];
    for name in odd {
        for (path, row) in [
            ("/people", json!({"name": name, "due_day": 1, "amount": 5})),
            ("/lists/pay", json!({"name": name, "number": 5})),
        ] {
            let (status, why) = p.refused(path, row);
            assert_eq!(status, 422, "{path} {name}");
            assert!(why.contains("name"), "{why}");
        }
    }
    // The same when a good name is changed into one.
    p.add("Sari Contoh", 1, 5);
    assert_eq!(p.refused("/people/K01", json!({"name": "K01"})).0, 422);
    p.post("/lists/pay", json!({"name": "Sari Contoh", "number": 5}));
    let change = json!({"name": "sent"});
    assert_eq!(p.refused("/lists/pay/pay-1", change).0, 422);
    // Things in stock are not people: their names are nobody's secret.
    p.post("/lists/stock", json!({"name": "K01", "number": 5}));
}

/// From the list to the chat, with names as owners write them.
#[test]
fn every_other_name_goes_the_whole_way() {
    let names = [
        "Kamar K01",
        "A12",
        "Kamar 5",
        "Sent Mahesa",
        "Bu Rent",
        "Al",
        "Owner Contoh",
        "I Gede",
        "K01 Contoh",
        "Nur 2",
    ];
    let mut p = Program::new(false);
    let people: Vec<(&str, u8, u64)> = names.iter().map(|n| (*n, 1, 5)).collect();
    p.approved(&people);
    for name in names {
        p.post("/lists/pay", json!({"name": name, "number": 5}));
    }
    p.wait(MONDAY + 4 * DAY - 3_600 - p.now());
    let card = p.only("send_messages");
    p.decide(&card, json!({"answer": "send"}));
    p.wait(601);
    assert_eq!(p.get("/status")["mode"], "running");
    for n in 1..=names.len() {
        assert_eq!(p.thread(&format!("K{n:02}")).len(), 1, "{}", names[n - 1]);
    }
    p.says("K02", "Can I pay later?");
    p.decide(&p.only("customer_asks"), json!({"answer": "first"}));
    p.wait(601);
    assert_eq!(p.thread("K02").len(), 3);
    assert_eq!(p.get("/home")["attention"], json!([]));
}

/// Every word in the receipts of a busy month is one a person cannot be called. A new kind of
/// receipt with a new word fails here.
#[test]
fn every_word_of_the_receipts_is_known() {
    let mut p = Program::new(false);
    p.approved(&[("Sari Contoh", 1, 5), ("Budi Contoh", 3, 5)]);
    for day in 1..70 {
        p.wait((MONDAY + day * DAY - 3_600).saturating_sub(p.now()));
        for card in p.open() {
            let answer = match (card["kind"].as_str().unwrap(), day % 3) {
                ("send_messages", 0) => "dont_send",
                ("send_messages", _) => "send",
                ("customer_asks", _) if card["id"].as_str().unwrap().starts_with("stop-") => {
                    "go_on"
                }
                ("customer_asks", 0) => "no_reply",
                ("customer_asks", _) => "first",
                (other, _) => panic!("{other}"),
            };
            p.decide(&card, json!({"answer": answer}));
            if let Some(leaving) = p.get("/home")["leaving_soon"].get(0) {
                if day % 2 == 0 {
                    p.post(
                        &format!("/undo/{}", leaving["id"].as_str().unwrap()),
                        json!({}),
                    );
                }
            }
        }
        p.wait(700);
        let said = match day {
            6 | 20 | 21 => "Can I pay later?",
            8 => "tolong berhenti kirim",
            12 => "STOP",
            14 => "START",
            22 => "ok",
            _ => continue,
        };
        p.says("K01", said);
        if day == 20 {
            // Nobody answers this one.
            p.wait(DAY / 2);
            p.post("/pause", json!({"on": true}));
            p.wait(DAY);
            p.post("/pause", json!({"on": false, "owner_code": CODE}));
        }
    }
    let words = p.words_in_receipts();
    assert!(words.len() > 40, "{words:?}");
    let unknown: Vec<&String> = words.iter().filter(|w| !is_own_word(w)).collect();
    assert!(unknown.is_empty(), "add to names.rs: {unknown:?}");
}
