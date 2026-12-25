//! T-CN-755, third PR: the receipts of accepted cards. A card has its id, version and hash in
//! `accepted.json`; a new hash with an old version is refused. The cards are invented.

use reeve_connectors::cards::accepted::{
    accept, accept_folder, card_hash, check, compare, Accepted, Receipt, ACCEPTED,
};
use reeve_connectors::cards::check::parse_day;
use reeve_connectors::cards::Card;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn cards() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("cards")
}

fn today() -> i64 {
    parse_day("2026-12-26").unwrap()
}

fn card(id: &str) -> Card {
    let text =
        std::fs::read_to_string(cards().join("examples").join(format!("{id}.json"))).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn receipt(c: &Card) -> Receipt {
    Receipt {
        id: c.id.clone(),
        version: c.version,
        hash: card_hash(c),
    }
}

fn accepted(list: &[&Card]) -> Accepted {
    let mut all: Vec<Receipt> = list.iter().map(|c| receipt(c)).collect();
    all.sort_by(|a, b| a.id.cmp(&b.id));
    Accepted { cards: all }
}

fn why(list: &[reeve_connectors::cards::check::Refusal]) -> String {
    list.iter()
        .map(|r| r.to_string())
        .collect::<Vec<_>>()
        .join(" | ")
}

#[test]
fn the_hash_is_over_the_canonical_form_and_the_same_for_the_same_card() {
    let shop = card("invented-key-shop");
    let hash = card_hash(&shop);
    assert_eq!(hash.len(), 64);
    assert_eq!(hash, card_hash(&shop.clone()));
    // The order of the fields in the file does not matter, the card does.
    let text = std::fs::read_to_string(cards().join("examples/invented-key-shop.json")).unwrap();
    let mut value: Value = serde_json::from_str(&text).unwrap();
    let reversed: serde_json::Map<String, Value> = value
        .as_object()
        .unwrap()
        .iter()
        .rev()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let again: Card = serde_json::from_value(Value::Object(reversed)).unwrap();
    assert_eq!(card_hash(&again), hash);
    // Any change of the card is another hash: a letter, a number, a list entry.
    value["gone"] = json!("Changed.");
    let other: Card = serde_json::from_value(value).unwrap();
    assert_ne!(card_hash(&other), hash);
    let mut more = shop.clone();
    more.speed.as_mut().unwrap().calls_per_minute += 1;
    assert_ne!(card_hash(&more), hash);
    let mut less = shop.clone();
    less.words.pop();
    assert_ne!(card_hash(&less), hash);
    // Frozen: when the canonical form of a card changes, every receipt does, and that is a decision.
    assert_eq!(
        hash, "928375d8de1d8eef71758086c98d8ffac7383ec9408cf15be6bf05e9c5763b84",
        "the hash of the invented shop"
    );
}

#[test]
fn what_is_as_it_was_accepted_is_not_refused() {
    let (shop, file) = (card("invented-key-shop"), card("invented-payout-file"));
    let list = accepted(&[&shop, &file]);
    assert_eq!(compare(&[shop, file], &list), Vec::new());
    assert_eq!(compare(&[], &Accepted::default()), Vec::new());
}

#[test]
fn a_new_hash_with_an_old_version_is_refused() {
    let shop = card("invented-key-shop");
    let list = accepted(&[&shop]);
    let mut changed = shop.clone();
    changed.gone = "Something else stays.".into();
    let said = why(&compare(std::slice::from_ref(&changed), &list));
    assert!(said.contains("still 1"), "{said}");
    // Accepting it is refused too, and gives nothing.
    let refused = accept(std::slice::from_ref(&changed), &list).unwrap_err();
    assert!(why(&refused).contains("version goes up"));
    // With a new version the receipt can be written, and until then the card is refused.
    changed.version = 2;
    let said = why(&compare(std::slice::from_ref(&changed), &list));
    assert!(said.contains("run `accept`"), "{said}");
    let now = accept(std::slice::from_ref(&changed), &list).unwrap();
    assert_eq!(now.cards, vec![receipt(&changed)]);
    assert_eq!(compare(&[changed], &now), Vec::new());
}

#[test]
fn a_version_that_goes_down_is_refused() {
    let shop = card("invented-key-shop");
    let mut two = shop.clone();
    two.version = 2;
    let list = accepted(&[&two]);
    let said = why(&compare(std::slice::from_ref(&shop), &list));
    assert!(said.contains("went down, from 2 to 1"), "{said}");
    assert!(accept(&[shop], &list).is_err());
}

#[test]
fn a_card_without_a_receipt_and_a_receipt_without_a_card_are_refused() {
    let (shop, file) = (card("invented-key-shop"), card("invented-payout-file"));
    let said = why(&compare(std::slice::from_ref(&shop), &Accepted::default()));
    assert!(said.contains("has no receipt"), "{said}");
    let said = why(&compare(&[], &accepted(&[&file])));
    assert!(
        said.contains("invented-payout-file") && said.contains("no card"),
        "{said}"
    );
    // Accepting writes the new one and takes out the one that is gone.
    let now = accept(std::slice::from_ref(&shop), &accepted(&[&file])).unwrap();
    assert_eq!(now.cards, vec![receipt(&shop)]);
}

#[test]
fn the_file_of_receipts_is_read_strictly_and_written_in_order() {
    let (shop, file) = (card("invented-key-shop"), card("invented-payout-file"));
    let list = accepted(&[&shop, &file]);
    let text = list.text();
    assert!(text.ends_with("}\n"));
    assert_eq!(Accepted::read(&text).unwrap(), list);
    // Written again it is the same bytes.
    assert_eq!(Accepted::read(&text).unwrap().text(), text);
    let one = receipt(&shop);
    let bad = |cards: Value| Accepted::read(&json!({"cards": cards}).to_string());
    assert!(bad(json!([one, one])).is_err());
    assert!(bad(json!([receipt(&file), receipt(&shop)])).is_err());
    assert!(bad(json!([receipt(&shop), receipt(&file)])).is_ok());
    assert!(bad(json!([{"id": "a", "version": 0, "hash": one.hash}])).is_err());
    assert!(bad(json!([{"id": "a", "version": 1, "hash": "abc"}])).is_err());
    assert!(bad(json!([{"id": "a", "version": 1, "hash": one.hash.to_uppercase()}])).is_err());
    assert!(bad(json!([{"id": "a", "version": 1, "hash": one.hash, "x": 1}])).is_err());
    assert!(Accepted::read("{}").is_err());
    assert!(Accepted::read("{ not json").is_err());
}

/// A folder of cards of its own: the cards in it, with their recorded answers, and the examples.
fn folder(name: &str, with: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("reeve-cards-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("examples")).unwrap();
    for id in ["invented-key-shop", "invented-payout-file"] {
        copy_card(&cards().join("examples"), &dir.join("examples"), id);
    }
    for id in with {
        copy_card(&cards().join("examples"), &dir, id);
    }
    std::fs::write(dir.join(ACCEPTED), "{\n  \"cards\": []\n}\n").unwrap();
    dir
}

fn copy_card(from: &Path, to: &Path, id: &str) {
    std::fs::copy(
        from.join(format!("{id}.json")),
        to.join(format!("{id}.json")),
    )
    .unwrap();
    std::fs::create_dir_all(to.join(id)).unwrap();
    for entry in std::fs::read_dir(from.join(id)).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), to.join(id).join(entry.file_name())).unwrap();
    }
}

fn text(report: &reeve_connectors::cards::accepted::Report) -> String {
    report.lines.join("\n")
}

#[test]
fn the_folder_of_the_repository_is_good_and_as_accepted() {
    let report = check(&cards(), today());
    assert!(report.ok, "{}", text(&report));
    assert!(text(&report).contains("examples/invented-key-shop.json: a good invented card"));
}

#[test]
fn a_card_goes_from_new_to_accepted_to_changed_and_back_by_the_rules() {
    let dir = folder("walk", &["invented-key-shop"]);
    // New: refused until it is accepted.
    let report = check(&dir, today());
    assert!(
        !report.ok && text(&report).contains("has no receipt"),
        "{}",
        text(&report)
    );
    // Accepted: the receipt is written, and the check is good.
    let report = accept_folder(&dir, today());
    assert!(report.ok, "{}", text(&report));
    let written = std::fs::read_to_string(dir.join(ACCEPTED)).unwrap();
    let list = Accepted::read(&written).unwrap();
    assert_eq!(list.cards, vec![receipt(&card("invented-key-shop"))]);
    assert!(check(&dir, today()).ok);
    // A second `accept` changes nothing.
    assert!(text(&accept_folder(&dir, today())).contains("nothing changed"));
    assert_eq!(
        std::fs::read_to_string(dir.join(ACCEPTED)).unwrap(),
        written
    );

    // A change without a new version: the check fails and `accept` writes nothing.
    let path = dir.join("invented-key-shop.json");
    let mut value: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    value["gone"] = json!("A new sentence about what stays.");
    value["words"].as_array_mut().unwrap().last_mut().unwrap()["en"] =
        json!("A new sentence about what stays.");
    std::fs::write(&path, serde_json::to_string_pretty(&value).unwrap()).unwrap();
    let report = check(&dir, today());
    assert!(
        !report.ok && text(&report).contains("version goes up"),
        "{}",
        text(&report)
    );
    let report = accept_folder(&dir, today());
    assert!(!report.ok && text(&report).contains("nothing was written"));
    assert_eq!(
        std::fs::read_to_string(dir.join(ACCEPTED)).unwrap(),
        written
    );

    // With a new version it is refused until the receipt is written, then good.
    value["version"] = json!(2);
    std::fs::write(&path, serde_json::to_string_pretty(&value).unwrap()).unwrap();
    assert!(text(&check(&dir, today())).contains("run `accept`"));
    assert!(accept_folder(&dir, today()).ok);
    assert!(check(&dir, today()).ok);
    // A version that goes down is refused.
    value["version"] = json!(1);
    std::fs::write(&path, serde_json::to_string_pretty(&value).unwrap()).unwrap();
    assert!(text(&check(&dir, today())).contains("went down"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_broken_card_fails_the_check_by_the_name_of_its_part_and_is_never_accepted() {
    let dir = folder("broken", &["invented-key-shop"]);
    let path = dir.join("invented-key-shop.json");
    let mut value: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    value.as_object_mut().unwrap().remove("terms");
    std::fs::write(&path, value.to_string()).unwrap();
    let report = check(&dir, today());
    assert!(!report.ok);
    assert!(
        text(&report).contains("terms: `terms` is missing"),
        "{}",
        text(&report)
    );
    let report = accept_folder(&dir, today());
    assert!(!report.ok && text(&report).contains("nothing was written"));
    assert_eq!(
        std::fs::read_to_string(dir.join(ACCEPTED)).unwrap(),
        "{\n  \"cards\": []\n}\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_invented_card_that_is_broken_fails_the_check_too() {
    let dir = folder("example", &[]);
    let path = dir.join("examples/invented-payout-file.json");
    let mut value: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    value["way"]["addresses"] = json!(["http://shop.example.invalid"]);
    std::fs::write(&path, value.to_string()).unwrap();
    let report = check(&dir, today());
    assert!(!report.ok, "{}", text(&report));
    assert!(text(&report).contains("examples/invented-payout-file.json"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn old_terms_are_a_line_of_information_and_never_fail_the_check() {
    let dir = folder("old", &["invented-key-shop"]);
    assert!(accept_folder(&dir, today()).ok);
    // A hundred days later the same files still pass, with a line that says the card is due.
    let later = today() + 100;
    let report = check(&dir, later);
    assert!(report.ok, "{}", text(&report));
    assert!(text(&report).contains("info  invented-key-shop.json: the terms were read"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_or_broken_file_of_receipts_fails() {
    let dir = folder("receipts", &[]);
    std::fs::remove_file(dir.join(ACCEPTED)).unwrap();
    assert!(!check(&dir, today()).ok);
    std::fs::write(dir.join(ACCEPTED), "{ nope").unwrap();
    let report = check(&dir, today());
    assert!(!report.ok && text(&report).contains(ACCEPTED));
    // `accept` does not write over a file it cannot read.
    assert!(!accept_folder(&dir, today()).ok);
    assert_eq!(
        std::fs::read_to_string(dir.join(ACCEPTED)).unwrap(),
        "{ nope"
    );
    assert!(!check(Path::new("/nonexistent/cards"), today()).ok);
    let _ = std::fs::remove_dir_all(&dir);
}
