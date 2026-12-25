//! T-CN-755, first PR: the names and the types of the 15 parts of a card, frozen with two invented
//! example cards. The check that says whether a card is good is the second PR.

use reeve_connectors::cards::{Card, Cost, Lane, WayBack, FIELDS, PARTS};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("cards/examples")
}

fn text(id: &str) -> String {
    std::fs::read_to_string(folder().join(format!("{id}.json"))).unwrap()
}

const EXAMPLES: [&str; 2] = ["invented-payout-file", "invented-key-shop"];

fn card(id: &str) -> Card {
    serde_json::from_str(&text(id)).unwrap_or_else(|e| panic!("{id}: {e}"))
}

#[test]
fn the_card_has_fifteen_parts_and_the_example_cards_are_read_as_they_are_written() {
    assert_eq!(PARTS.len(), 15);
    for id in EXAMPLES {
        let read = card(id);
        assert_eq!(read.id, id);
        // Written again, a card is the same card, field for field: no field is lost or renamed.
        let again: Value = serde_json::to_value(&read).unwrap();
        let file: Value = serde_json::from_str(&text(id)).unwrap();
        assert_eq!(again, file, "{id}");
    }
}

#[test]
fn the_names_of_the_fields_are_the_ones_that_were_frozen() {
    // A card that has every part, also the ones that a file place does not need.
    let shop: Value = serde_json::from_str(&text("invented-key-shop")).unwrap();
    let names: Vec<&str> = shop
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut frozen: Vec<&str> = FIELDS.to_vec();
    frozen.sort_unstable();
    let mut have = names.clone();
    have.sort_unstable();
    assert_eq!(have, frozen);
    // `FIELDS` is in the order of the file and of `places.md`.
    assert_eq!(
        FIELDS,
        [
            "id", "version", "lane", "right", "way", "asks", "read", "change", "count", "money",
            "usual", "speed", "cost", "terms", "gone", "recorded", "words"
        ]
    );
    // The parts that stand for each field: `id`, `version`, `lane` are one part.
    let fields: BTreeSet<&str> = FIELDS.iter().copied().collect();
    for part in PARTS {
        for name in part.split('/') {
            assert!(fields.contains(name), "{part}");
        }
    }
    assert_eq!(
        PARTS.iter().flat_map(|p| p.split('/')).count(),
        FIELDS.len()
    );
}

#[test]
fn every_part_that_a_place_must_have_is_named_when_it_is_missing_and_money_and_speed_may_be_left_out(
) {
    let shop: Value = serde_json::from_str(&text("invented-key-shop")).unwrap();
    for field in FIELDS {
        let mut one = shop.clone();
        one.as_object_mut().unwrap().remove(field);
        let got = serde_json::from_value::<Card>(one);
        if matches!(field, "money" | "speed") {
            // A place with no figures and one with no calls: the check decides in the next PR.
            assert!(got.is_ok(), "{field}");
        } else {
            let why = got.expect_err(field).to_string();
            assert!(why.contains(&format!("`{field}`")), "{field}: {why}");
        }
    }
}

#[test]
fn a_field_that_nobody_knows_is_refused_at_every_level() {
    let shop: Value = serde_json::from_str(&text("invented-key-shop")).unwrap();
    for path in [
        "",
        "/right",
        "/way",
        "/way/demands/0",
        "/asks/0",
        "/read/0",
        "/read/0/keep/0",
        "/change/0",
        "/change/0/limits",
        "/count",
        "/money",
        "/money/deductions/0",
        "/usual",
        "/speed",
        "/cost",
        "/terms",
        "/recorded",
        "/words/0",
    ] {
        let mut changed = shop.clone();
        let at = if path.is_empty() {
            &mut changed
        } else {
            changed.pointer_mut(path).unwrap()
        };
        at.as_object_mut()
            .unwrap()
            .insert("surprise".into(), json!(1));
        let why = serde_json::from_value::<Card>(changed)
            .expect_err(path)
            .to_string();
        assert!(why.contains("unknown field `surprise`"), "{path}: {why}");
    }
}

#[test]
fn id_version_and_lane_are_three_fields_with_a_test_each() {
    let shop: Value = serde_json::from_str(&text("invented-key-shop")).unwrap();
    let with = |field: &str, value: Value| {
        let mut one = shop.clone();
        one[field] = value;
        serde_json::from_value::<Card>(one)
    };
    // id: a string.
    assert!(with("id", json!(7)).is_err());
    assert_eq!(
        with("id", json!("another-place")).unwrap().id,
        "another-place"
    );
    // version: a whole number from 0; a text or a fraction or a negative is not one.
    for bad in [json!("1"), json!(1.5), json!(-1), json!(null)] {
        assert!(with("version", bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(with("version", json!(7)).unwrap().version, 7);
    // lane: the number 1, 2, 3 or 4 and nothing else.
    for (n, lane) in [
        (1, Lane::YourFiles),
        (2, Lane::YourPlaces),
        (3, Lane::DataOfOthers),
        (4, Lane::PromisesToOutsiders),
    ] {
        assert_eq!(with("lane", json!(n)).unwrap().lane, lane);
        assert_eq!(serde_json::to_value(lane).unwrap(), json!(n));
    }
    for bad in [
        json!(0),
        json!(5),
        json!(255),
        json!("1"),
        json!("files"),
        json!(-1),
        json!(2.5),
    ] {
        assert!(with("lane", bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn the_kinds_of_cost_and_of_the_way_back_are_what_the_map_says() {
    let mut shop: Value = serde_json::from_str(&text("invented-key-shop")).unwrap();
    assert_eq!(card("invented-payout-file").cost, Cost::Free);
    assert_eq!(
        card("invented-key-shop").cost,
        Cost::Rupiah {
            per_call: None,
            per_month: Some(0)
        }
    );
    for (cost, want) in [
        (json!({"kind": "no_price_found"}), Cost::NoPriceFound),
        (
            json!({"kind": "rupiah", "per_call": 25, "per_month": 100_000}),
            Cost::Rupiah {
                per_call: Some(25),
                per_month: Some(100_000),
            },
        ),
    ] {
        shop["cost"] = cost;
        assert_eq!(
            serde_json::from_value::<Card>(shop.clone()).unwrap().cost,
            want
        );
    }
    // A cost of nothing written is not a cost.
    shop["cost"] = json!({});
    assert!(serde_json::from_value::<Card>(shop.clone()).is_err());
    shop["cost"] = json!({"kind": "free"});
    // A change has its way back, or says that there is none and why.
    shop["change"][0]["back"] = json!({"none": "A price that was sent cannot be called back."});
    assert!(matches!(
        &serde_json::from_value::<Card>(shop.clone()).unwrap().change[0].back,
        WayBack::None(_)
    ));
    shop["change"][0]["back"] = json!({});
    assert!(serde_json::from_value::<Card>(shop.clone()).is_err());
    // A file card counts by rows, a shop by orders: `places.md` asks for it.
    assert_eq!(
        serde_json::to_value(card("invented-payout-file").count.by).unwrap(),
        json!("rows")
    );
    assert_eq!(
        serde_json::to_value(card("invented-key-shop").count.by).unwrap(),
        json!("orders")
    );
}

#[test]
fn every_sentence_of_an_example_has_both_languages() {
    for id in EXAMPLES {
        let c = card(id);
        let words: Vec<(&str, &str)> = c
            .words
            .iter()
            .map(|w| (w.en.as_str(), w.id.as_str()))
            .collect();
        for sentence in c.sentences() {
            let found = words.iter().find(|(en, _)| *en == sentence);
            let (en, idn) = found.unwrap_or_else(|| panic!("{id}: no words for {sentence:?}"));
            assert!(!idn.trim().is_empty() && idn != en, "{id}: {sentence:?}");
        }
        // No sentence twice, and none that the card does not have.
        let sentences: BTreeSet<&str> = c.sentences().into_iter().collect();
        assert_eq!(c.sentences().len(), sentences.len());
        assert_eq!(
            words.len(),
            sentences.len(),
            "{id}: words that no part uses"
        );
        // No dash in a sentence.
        assert!(c
            .words
            .iter()
            .all(|w| !w.en.contains('\u{2014}') && !w.id.contains('\u{2014}')));
    }
}

#[test]
fn the_recorded_answers_lie_in_a_folder_with_the_name_of_the_card() {
    for id in EXAMPLES {
        let c = card(id);
        let kinds = [
            ("good", &c.recorded.good),
            ("empty", &c.recorded.empty),
            ("broken", &c.recorded.broken),
            ("repeated", &c.recorded.repeated),
            ("late", &c.recorded.late),
            ("hostile", &c.recorded.hostile),
        ];
        for (kind, files) in kinds {
            assert!(!files.is_empty(), "{id}: no {kind} answer");
            for file in files {
                let path = folder().join(&c.id).join(file);
                assert!(path.is_file(), "{}", path.display());
                assert!(file.starts_with(kind), "{file} is not a {kind} answer");
            }
        }
        // Only what the card names is in the folder.
        let named: BTreeSet<String> = kinds.iter().flat_map(|(_, f)| f.iter().cloned()).collect();
        let there: BTreeSet<String> = std::fs::read_dir(folder().join(&c.id))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(named, there, "{id}");
    }
}

#[test]
fn the_example_cards_hold_nothing_of_a_real_person_or_place() {
    for id in EXAMPLES {
        let all = text(id);
        // Addresses are of the form that never exists, and no field that holds a person is kept.
        for line in all.lines().filter(|l| l.contains("https://")) {
            assert!(line.contains(".invalid"), "{line}");
        }
        let c = card(id);
        for read in &c.read {
            assert!(read
                .keep
                .iter()
                .all(|k| k.kind != reeve_connectors::cards::KeptKind::Person));
            assert!(read.drop.iter().any(|d| d.contains("phone")));
        }
    }
}
