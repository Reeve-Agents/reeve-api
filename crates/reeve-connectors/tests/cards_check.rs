//! T-CN-755, second PR: the check of a card. A card without any one of the 15 parts is refused by the
//! name of the part, and each part has its own rule and its own test. The cards are invented.

use reeve_connectors::cards::check::{judge, judge_file, parse_day, Refusal, Verdict, TERMS_DAYS};
use reeve_connectors::cards::{FIELDS, PARTS};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("cards/examples")
}

/// The clock of these tests: the day the example cards were written.
fn today() -> i64 {
    parse_day("2026-12-26").unwrap()
}

fn card(id: &str) -> Value {
    let text = std::fs::read_to_string(folder().join(format!("{id}.json"))).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn shop() -> Value {
    card("invented-key-shop")
}

fn file() -> Value {
    card("invented-payout-file")
}

fn judged(v: &Value) -> Verdict {
    judge(&v.to_string(), Some(&folder()), today())
}

fn refusals(v: &Value) -> Vec<Refusal> {
    judged(v).refusals
}

/// Refused, and by this part: at least one refusal of it, and the words that say why.
fn refused_by(v: &Value, part: &str, words: &str) {
    let all = refusals(v);
    let found = all.iter().any(|r| r.part == part && r.why.contains(words));
    assert!(found, "{part} / {words}: {all:?}");
}

/// Good as it is, or the refusals say why not.
fn good(v: &Value) {
    let all = refusals(v);
    assert!(all.is_empty(), "{all:?}");
}

fn changed(mut v: Value, f: impl FnOnce(&mut Value)) -> Value {
    f(&mut v);
    v
}

#[test]
fn both_example_cards_are_good_and_may_read_and_change() {
    for v in [shop(), file()] {
        let verdict = judged(&v);
        assert!(verdict.accepted(), "{:?}", verdict.refusals);
        assert!(verdict.reading);
        assert!(verdict.notes.is_empty(), "{:?}", verdict.notes);
    }
    // The shop has a change; the file does not and its card can say so: it has nothing to change.
    assert!(judged(&shop()).changing);
}

#[test]
fn a_card_without_any_one_of_the_15_parts_is_refused_by_its_name() {
    for field in FIELDS {
        let v = changed(shop(), |v| {
            v.as_object_mut().unwrap().remove(field);
        });
        let part = PARTS
            .iter()
            .find(|p| p.split('/').any(|f| f == field))
            .unwrap();
        // `money` and `speed` are left out by a place that has no figures or no calls: this place
        // has both, so a card without them is refused, by name.
        refused_by(&v, part, &format!("`{field}`"));
        let verdict = judged(&v);
        assert!(!verdict.accepted() && !verdict.reading && !verdict.changing);
    }
    // Every part was tried, once each.
    let tried: Vec<&str> = PARTS.iter().flat_map(|p| p.split('/')).collect();
    assert_eq!(tried, FIELDS);
}

#[test]
fn a_part_of_the_wrong_form_is_refused_by_its_name_and_a_stranger_by_the_word_card() {
    for (field, wrong, part) in [
        ("right", json!("me"), "right"),
        ("way", json!([]), "way"),
        ("asks", json!({}), "asks"),
        ("read", json!(1), "read"),
        ("change", json!("none"), "change"),
        ("count", json!([1]), "count"),
        ("money", json!(5), "money"),
        ("usual", json!(null), "usual"),
        ("speed", json!("fast"), "speed"),
        ("cost", json!({}), "cost"),
        ("terms", json!(7), "terms"),
        ("gone", json!(7), "gone"),
        ("recorded", json!([]), "recorded"),
        ("words", json!({}), "words"),
        ("version", json!("1"), "id/version/lane"),
        ("lane", json!(9), "id/version/lane"),
        ("id", json!(3), "id/version/lane"),
    ] {
        let v = changed(shop(), |v| v[field] = wrong);
        refused_by(&v, part, &format!("`{field}`"));
    }
    let v = changed(shop(), |v| v["surprise"] = json!(1));
    refused_by(&v, "card", "`surprise` is not a part");
    // Not a card at all.
    let bad = judge("[1, 2]", None, today());
    assert_eq!(bad.refusals[0].part, "card");
    let bad = judge("{ not json", None, today());
    assert_eq!(bad.refusals[0].part, "card");
}

#[test]
fn id_has_the_form_of_a_name_of_a_folder() {
    for bad in [
        "", "Shop", "1shop", "a b", "a_b", "a--b", "shop-", "../x", "é",
    ] {
        let v = changed(shop(), |v| v["id"] = json!(bad));
        refused_by(&v, PARTS[0], "`id`");
    }
    let long = format!("a{}", "b".repeat(64));
    refused_by(
        &changed(shop(), |v| v["id"] = json!(long)),
        PARTS[0],
        "`id`",
    );
    let v = changed(shop(), |v| v["id"] = json!("another-place-2"));
    // The folder of its recorded answers is not there under this name.
    refused_by(&v, "recorded", "not in the folder");
}

#[test]
fn version_starts_at_one() {
    refused_by(
        &changed(shop(), |v| v["version"] = json!(0)),
        PARTS[0],
        "`version` starts at 1",
    );
    good(&changed(shop(), |v| v["version"] = json!(7)));
}

#[test]
fn lane_one_is_a_file_or_by_hand_and_lane_three_without_a_price_stays_off() {
    refused_by(
        &changed(shop(), |v| v["lane"] = json!(1)),
        PARTS[0],
        "`lane` 1",
    );
    good(&changed(file(), |v| v["lane"] = json!(1)));
    // Lane 3 and no price found: a good card that reads nothing yet.
    let off = changed(shop(), |v| {
        v["lane"] = json!(3);
        v["cost"] = json!({"kind": "no_price_found"});
    });
    let verdict = judged(&off);
    assert!(verdict.accepted());
    assert!(!verdict.reading && !verdict.changing);
    assert!(verdict.notes.iter().any(|n| n.contains("stays off")));
    // With a price it may read.
    let on = changed(off, |v| v["cost"] = json!({"kind": "free"}));
    assert!(judged(&on).reading);
}

#[test]
fn right_has_both_sentences() {
    for field in ["who", "proof"] {
        let v = changed(shop(), |v| v["right"][field] = json!("  "));
        refused_by(&v, "right", "`who` and `proof`");
    }
}

#[test]
fn way_has_a_form_for_a_file_and_whole_https_hosts_for_the_rest() {
    refused_by(
        &changed(file(), |v| {
            v["way"].as_object_mut().unwrap().remove("form");
        }),
        "way",
        "`form`",
    );
    refused_by(
        &changed(shop(), |v| v["way"]["form"] = json!("csv")),
        "way",
        "only a file",
    );
    refused_by(
        &changed(shop(), |v| v["way"]["addresses"] = json!([])),
        "way",
        "which addresses",
    );
    refused_by(
        &changed(file(), |v| {
            v["way"]["addresses"] = json!(["https://shop.example.invalid"]);
        }),
        "way",
        "call no address",
    );
    // A demand has a name, once.
    refused_by(
        &changed(shop(), |v| {
            v["way"]["demands"][0]["id"] = json!("Read Only")
        }),
        "way",
        "demand",
    );
}

#[test]
fn an_address_with_a_wildcard_or_without_https_is_refused() {
    for (bad, words) in [
        ("http://shop.example.invalid", "https://"),
        ("ftp://shop.example.invalid", "https://"),
        ("shop.example.invalid", "https://"),
        ("https://*.example.invalid", "wildcard"),
        ("https://shop.*.invalid", "wildcard"),
        ("https://shop.example.invalid/*", "wildcard"),
        ("https://shop.example.invalid/api", "whole host"),
        ("https://shop.example.invalid?x=1", "whole host"),
        ("https://user@shop.example.invalid", "user"),
        ("https://localhost", "lower case host"),
        ("https://Shop.Example.invalid", "lower case host"),
        ("https://-shop.example.invalid", "lower case host"),
        ("https://shop..example.invalid", "lower case host"),
        ("https://shop.example.invalid:port", "port"),
        ("https://", "lower case host"),
    ] {
        let v = changed(shop(), |v| v["way"]["addresses"] = json!([bad]));
        refused_by(&v, "way", words);
    }
    // One bad one among good ones is enough.
    let v = changed(shop(), |v| {
        v["way"]["addresses"] = json!([
            "https://shop.example.invalid",
            "http://other.example.invalid"
        ]);
    });
    refused_by(&v, "way", "https://");
    for good_one in [
        "https://shop.example.invalid",
        "https://shop.example.invalid/",
        "https://api.shop.example.invalid:8443",
    ] {
        good(&changed(shop(), |v| {
            v["way"]["addresses"] = json!([good_one])
        }));
    }
}

#[test]
fn asks_has_a_question_for_each_demand_and_none_for_what_is_not_one() {
    refused_by(
        &changed(shop(), |v| v["asks"] = json!([])),
        "asks",
        "`read-only-key` has no question",
    );
    refused_by(
        &changed(shop(), |v| v["asks"][0]["settles"] = json!(["another"])),
        "asks",
        "no demand of the place",
    );
    refused_by(
        &changed(shop(), |v| v["asks"][0]["answers"] = json!(["Yes"])),
        "asks",
        "two answers",
    );
    refused_by(
        &changed(shop(), |v| v["asks"][0]["question"] = json!("")),
        "asks",
        "two answers",
    );
    // A demand that a place does not have needs no question.
    good(&changed(file(), |_| {}));
}

#[test]
fn read_refuses_a_field_that_can_hold_a_person_unless_it_is_dropped() {
    refused_by(
        &changed(shop(), |v| {
            v["read"][0]["keep"][4]["kind"] = json!("person")
        }),
        "read",
        "can hold a person",
    );
    for name in [
        "customer_name",
        "customerName",
        "buyer",
        "phone",
        "recipient_phone",
        "email",
        "shipping-address",
        "note",
        "Nama",
        "alamat_pembeli",
        "username",
    ] {
        let v = changed(shop(), |v| {
            v["read"][0]["keep"][4] = json!({"name": name, "kind": "text"});
        });
        refused_by(&v, "read", "can hold a person");
    }
    // The same fields dropped are the way it should be, and a field that only looks alike is kept.
    for name in [
        "status",
        "order_number",
        "payment_fee",
        "named_total_x",
        "hpp",
        "Shipping Fee Paid by Buyer",
        "Refund Amount to Buyer",
        "Total Paid by Customer",
        "Product Name",
        "Shipping Provider Name",
        "Warehouse Name",
        "Nama Produk",
    ] {
        good(&changed(shop(), |v| {
            v["read"][0]["keep"][4] = json!({"name": name, "kind": "text"});
        }));
    }
    refused_by(
        &changed(shop(), |v| v["read"][0]["drop"] = json!(["status"])),
        "read",
        "both kept and dropped",
    );
    refused_by(
        &changed(shop(), |v| v["read"][0]["keep"] = json!([])),
        "read",
        "keeps no field",
    );
    refused_by(
        &changed(shop(), |v| v["read"][0]["thing"] = json!("Orders!")),
        "read",
        "name that is not one",
    );
}

#[test]
fn change_has_a_way_back_or_says_why_not_and_a_limit_and_a_file_changes_nothing() {
    refused_by(
        &changed(shop(), |v| v["change"][0]["back"] = json!({"undo": " "})),
        "change",
        "way back",
    );
    refused_by(
        &changed(shop(), |v| v["change"][0]["back"] = json!({"none": "no"})),
        "change",
        "says that there is none and why",
    );
    // Said, with a reason: good, once the sentence has its words.
    let v = changed(shop(), |v| {
        v["change"][0]["back"] =
            json!({"none": "A price that was sent cannot be called back by Reeve."});
        v["words"][6]["en"] = json!("A price that was sent cannot be called back by Reeve.");
    });
    good(&v);
    refused_by(
        &changed(shop(), |v| v["change"][0]["limits"] = json!({})),
        "change",
        "no limit",
    );
    for limits in [
        json!({"step_percent": 0}),
        json!({"step_percent": 101}),
        json!({"per_day": 0}),
    ] {
        refused_by(
            &changed(shop(), |v| v["change"][0]["limits"] = limits),
            "change",
            "1 to 100",
        );
    }
    let again = changed(shop(), |v| {
        let one = v["change"][0].clone();
        v["change"].as_array_mut().unwrap().push(one);
    });
    refused_by(&again, "change", "is twice");
    let by_file = changed(file(), |v| {
        v["change"] = shop()["change"].clone();
    });
    refused_by(&by_file, "change", "a file cannot change");
}

#[test]
fn count_has_a_field_that_is_unique_and_one_that_is_newer_and_both_are_kept() {
    refused_by(
        &changed(shop(), |v| v["count"]["unique"] = json!([])),
        "count",
        "at least one field",
    );
    refused_by(
        &changed(shop(), |v| v["count"]["newer"] = json!("")),
        "count",
        "`newer` is a field",
    );
    refused_by(
        &changed(shop(), |v| v["count"]["unique"] = json!(["never_read"])),
        "count",
        "not a kept field",
    );
    refused_by(
        &changed(shop(), |v| v["count"]["newer"] = json!("customer_email")),
        "count",
        "not a kept field",
    );
}

#[test]
fn money_is_needed_by_a_place_that_keeps_a_figure_and_may_be_left_out_by_one_that_does_not() {
    refused_by(
        &changed(shop(), |v| {
            v.as_object_mut().unwrap().remove("money");
        }),
        "money",
        "unit",
    );
    // A place that keeps no figure needs no money part.
    let none = changed(shop(), |v| {
        v.as_object_mut().unwrap().remove("money");
        v["read"][0]["keep"] = json!([
            {"name": "order_number", "kind": "id"},
            {"name": "created_on", "kind": "day"},
            {"name": "status", "kind": "text"}
        ]);
        v["read"][0]["drop"] = json!(["total", "payment_fee"]);
        // The deduction sentence is not in the card any more.
        v["words"].as_array_mut().unwrap().remove(7);
    });
    good(&none);
    let twice = changed(shop(), |v| {
        let one = v["money"]["deductions"][0].clone();
        v["money"]["deductions"].as_array_mut().unwrap().push(one);
    });
    refused_by(&twice, "money", "once");
    refused_by(
        &changed(shop(), |v| v["money"]["deductions"][0]["field"] = json!("")),
        "money",
        "a field and a name",
    );
}

#[test]
fn usual_keeps_the_jump_of_the_middle_price_from_one_to_five() {
    for factor in [0, 6, 100] {
        let v = changed(shop(), |v| {
            v["usual"]["middle_price_factor"] = json!(factor)
        });
        refused_by(&v, "usual", "1 to 5");
    }
    for factor in [1, 3, 5] {
        good(&changed(shop(), |v| {
            v["usual"]["middle_price_factor"] = json!(factor)
        }));
    }
    refused_by(
        &changed(shop(), |v| v["usual"]["version_field"] = json!(" ")),
        "usual",
        "`version_field`",
    );
    // Not set is not a refusal.
    good(&changed(shop(), |v| {
        v["usual"] = json!({"columns": "exact"});
    }));
}

#[test]
fn speed_is_needed_by_a_place_that_calls_and_refused_for_one_that_does_not() {
    refused_by(
        &changed(shop(), |v| {
            v.as_object_mut().unwrap().remove("speed");
        }),
        "speed",
        "how fast",
    );
    refused_by(
        &changed(file(), |v| v["speed"] = shop()["speed"].clone()),
        "speed",
        "no calls",
    );
    for speed in [
        json!({"calls_per_minute": 0, "when_too_much": "stop"}),
        json!({"calls_per_minute": 10, "calls_per_day": 0, "when_too_much": "stop"}),
        json!({"calls_per_minute": 10, "calls_per_day": 5, "when_too_much": "stop"}),
    ] {
        refused_by(
            &changed(shop(), |v| v["speed"] = speed),
            "speed",
            "at least one call",
        );
    }
}

#[test]
fn cost_says_a_price_or_that_none_was_found() {
    refused_by(
        &changed(shop(), |v| v["cost"] = json!({"kind": "rupiah"})),
        "cost",
        "no price was found",
    );
    for cost in [
        json!({"kind": "free"}),
        json!({"kind": "no_price_found"}),
        json!({"kind": "rupiah", "per_call": 25}),
        json!({"kind": "rupiah", "per_month": 100_000}),
    ] {
        good(&changed(shop(), |v| v["cost"] = cost));
    }
    // A price that is not a whole number of rupiah is not read.
    for bad in [
        json!({"kind": "rupiah", "per_call": 0.5}),
        json!({"kind": "rupiah", "per_month": -1}),
    ] {
        refused_by(&changed(shop(), |v| v["cost"] = bad), "cost", "`cost`");
    }
}

#[test]
fn terms_have_an_https_link_a_day_that_has_come_and_a_rule() {
    refused_by(
        &changed(shop(), |v| {
            v["terms"]["link"] = json!("http://example.invalid/terms")
        }),
        "terms",
        "https://",
    );
    refused_by(
        &changed(shop(), |v| {
            v["terms"]["link"] = json!("https://*.example.invalid/terms")
        }),
        "terms",
        "wildcard",
    );
    good(&changed(shop(), |v| {
        v["terms"]["link"] = json!("https://example.invalid/legal/terms?lang=en");
    }));
    for bad in [
        "2026-13-01",
        "2026-02-30",
        "26-12-25",
        "2026/12/25",
        "yesterday",
        "",
    ] {
        refused_by(
            &changed(shop(), |v| v["terms"]["read_on"] = json!(bad)),
            "terms",
            "YYYY-MM-DD",
        );
    }
    refused_by(
        &changed(shop(), |v| v["terms"]["read_on"] = json!("2027-03-01")),
        "terms",
        "has not come",
    );
    refused_by(
        &changed(shop(), |v| v["terms"]["rule"] = json!("")),
        "terms",
        "`rule`",
    );
}

#[test]
fn terms_older_than_90_days_stop_changes_and_not_reading_by_the_clock_it_is_given() {
    let v = shop();
    let read_on = parse_day("2026-12-25").unwrap();
    let verdict = |day: i64| judge(&v.to_string(), Some(&folder()), day);
    // 90 days old: all is as it was. 91 days: reading goes on, no change is made, the card is due.
    let last = verdict(read_on + TERMS_DAYS);
    assert!(last.accepted() && last.reading && last.changing);
    assert!(last.notes.iter().any(|n| n.contains("are 90 days old")));
    let old = verdict(read_on + TERMS_DAYS + 1);
    assert!(old.accepted(), "{:?}", old.refusals);
    assert!(old.reading);
    assert!(!old.changing);
    assert!(old.notes.iter().any(|n| n.contains("card is due")));
    // Years later it is the same: it reads, it does not change, nothing is refused by itself.
    let later = verdict(read_on + 1_000);
    assert!(later.accepted() && later.reading && !later.changing);
    // The same card on an earlier clock: still good.
    assert!(verdict(read_on).changing);
}

#[test]
fn gone_says_what_stays() {
    refused_by(
        &changed(shop(), |v| v["gone"] = json!("  ")),
        "gone",
        "what stays",
    );
}

#[test]
fn recorded_has_each_kind_and_its_files_are_in_the_folder_of_the_card() {
    for kind in ["good", "empty", "broken", "repeated", "late", "hostile"] {
        let v = changed(shop(), |v| v["recorded"][kind] = json!([]));
        refused_by(&v, "recorded", &format!("`{kind}` has no recorded answer"));
        // A name of another kind is not of this one.
        let v = changed(shop(), |v| v["recorded"][kind] = json!(["other-1.json"]));
        refused_by(&v, "recorded", &format!("starts with `{kind}-`"));
    }
    for bad in ["good-../x.json", "good-/x.json", "good-\\x.json", ""] {
        let v = changed(shop(), |v| v["recorded"]["good"] = json!([bad]));
        refused_by(&v, "recorded", "plain file name");
    }
    refused_by(
        &changed(shop(), |v| {
            v["recorded"]["good"] = json!(["good-1.json", "good-1.json"])
        }),
        "recorded",
        "used once",
    );
    // A file that is not there. Without the folder it is not looked at.
    let v = changed(shop(), |v| v["recorded"]["late"] = json!(["late-9.json"]));
    refused_by(&v, "recorded", "not in the folder `invented-key-shop`");
    assert!(judge(&v.to_string(), None, today()).accepted());
}

#[test]
fn words_have_every_sentence_in_both_languages_and_no_other() {
    // One language is missing.
    let v = changed(shop(), |v| v["words"][0]["id"] = json!(""));
    refused_by(&v, "words", "no Indonesian of its own");
    let v = changed(shop(), |v| {
        let en = v["words"][0]["en"].clone();
        v["words"][0]["id"] = en;
    });
    refused_by(&v, "words", "no Indonesian of its own");
    // A sentence without words.
    let v = changed(shop(), |v| {
        v["words"].as_array_mut().unwrap().remove(0);
    });
    refused_by(&v, "words", "has no Indonesian");
    // Words for a sentence that the card does not have, and a sentence twice.
    let v = changed(shop(), |v| {
        v["words"]
            .as_array_mut()
            .unwrap()
            .push(json!({"en": "Hello", "id": "Halo"}));
    });
    refused_by(&v, "words", "no sentence of the card");
    let v = changed(shop(), |v| {
        let one = v["words"][0].clone();
        v["words"].as_array_mut().unwrap().push(one);
    });
    refused_by(&v, "words", "is twice");
}

#[test]
fn a_card_file_is_named_after_its_card_and_its_recorded_answers_lie_beside_it() {
    let dir = std::env::temp_dir().join(format!("reeve-cards-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let copy = |name: &str| {
        let path = dir.join(name);
        std::fs::write(&path, shop().to_string()).unwrap();
        path
    };
    // The recorded answers are not beside this copy.
    let verdict = judge_file(&copy("invented-key-shop.json"), today());
    assert!(!verdict.accepted());
    assert!(verdict.refusals.iter().all(|r| r.part == "recorded"));
    // Put beside it, it is good; under another name it is refused by `id/version/lane`.
    let from = folder().join("invented-key-shop");
    let to = dir.join("invented-key-shop");
    std::fs::create_dir_all(&to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
    }
    assert!(judge_file(&dir.join("invented-key-shop.json"), today()).accepted());
    let other = copy("another-name.json");
    let verdict = judge_file(&other, today());
    let part = verdict
        .refusals
        .iter()
        .find(|r| r.part == PARTS[0])
        .unwrap();
    assert!(part.why.contains("is named"), "{part}");
    assert!(!verdict.reading);
    // A file that is not there.
    let missing = judge_file(Path::new("/nonexistent/x.json"), today());
    assert_eq!(missing.refusals[0].part, "card");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_real_example_files_are_read_by_the_check_exactly_as_the_types_read_them() {
    for id in ["invented-payout-file", "invented-key-shop"] {
        let path = folder().join(format!("{id}.json"));
        let verdict = judge_file(&path, today());
        assert!(verdict.accepted(), "{id}: {:?}", verdict.refusals);
        assert_eq!(verdict.card.unwrap().id, id);
    }
}
