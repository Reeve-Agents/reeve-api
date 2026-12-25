//! T-PL-969, the first step: the shapes of the erase of one customer are fixed (`GET /erase/{alias}`,
//! `POST /erase/{alias}`), and the card says what goes and what stays. All names are invented.

mod common;

use common::Program;
use reeve_app::api::Tongue;
use reeve_app::web::Method;
use serde_json::{json, Value};

#[test]
fn the_card_says_what_goes_what_stays_and_what_the_copies_do() {
    let mut p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000), ("Budi Contoh", 1, 1_250_000)]);
    p.says("K01", "Boleh bayar tanggal 5?");
    let view = p.get("/erase/K01");
    assert_eq!(view["person"]["alias"], "K01");
    assert_eq!(view["person"]["name"], "Sari Contoh");
    assert_eq!(view["needs_code"], true);
    assert!(view["blocked"].is_null());
    let goes = view["goes"].to_string();
    assert!(goes.contains("1 line of the chat"), "{goes}");
    assert!(goes.contains("taken back"), "{goes}");
    let stays = view["stays"].to_string();
    assert!(
        stays.contains("without a name or a number") && stays.contains("STOP"),
        "{stays}"
    );
    assert!(view["copies"].as_str().unwrap().contains("at most 8 weeks"));
    // Nothing is switched on yet, and nothing changes.
    let before = p.get("/people")["people"].clone();
    let (status, said) = p.refused("/erase/K01", json!({"owner_code": "482915"}));
    assert_eq!(status, 422);
    assert!(said.contains("not switched on"), "{said}");
    assert_eq!(p.get("/people")["people"], before);
    // Somebody who is not there, and a field nobody knows.
    assert_eq!(
        p.call(Method::Get, "/erase/K99", Tongue::En, Value::Null).0,
        404
    );
    assert_eq!(p.refused("/erase/K01", json!({"everything": true})).0, 400);
    p.restart();
    assert_eq!(p.get("/erase/K01")["person"]["name"], "Sari Contoh");
}

#[test]
fn money_that_has_not_come_in_blocks_it() {
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    p.post(
        "/promises",
        json!({"person": "K01", "what": "deposit", "kind": "service", "amount": 300_000, "due": "2027-03-10"}),
    );
    let view = p.get("/erase/K01");
    assert!(
        view["blocked"]
            .as_str()
            .unwrap()
            .contains("has not come in"),
        "{view}"
    );
}
