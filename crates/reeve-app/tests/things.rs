//! T-DP-756: the questions about what things cost, and what is kept of the answers. All names and sums
//! are invented.

mod common;

use common::{Program, MONDAY};
use reeve_app::api::Tongue;
use reeve_app::web::Method;
use reeve_control::book::costs::id_of;
use reeve_control::book::line::Kind;
use reeve_control::book::shares::Called;
use serde_json::{json, Value};

const DAY: u64 = 86_400;

fn at(place: &str, name: &str) -> String {
    id_of(Called { place, name })
}

fn path(name: &str) -> String {
    format!("/things/{}", at("shopee", name))
}

fn ids(list: &Value) -> Vec<&str> {
    list.as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap()).collect()
}

fn row(p: &Program, id: &str) -> Value {
    let all = p.get("/things")["things"].clone();
    let found = all.as_array().unwrap().iter().find(|r| r["id"] == id);
    found.unwrap_or_else(|| panic!("{id} is not in {all}")).clone()
}

/// A shop with three things on one place and one of them on another place too.
fn shop() -> Program {
    let mut p = Program::new(false);
    p.set_up();
    let bill = "Supplier: Toko Makmur\nNumber: M-0412\nDate: 2027-01-03\nDue: 2027-01-29\nnastar; 40 toples; 35.000; 1.400.000\nTotal: 1.400.000";
    p.post("/bills", json!({"text": bill}));
    p.read_in("tiktok", &[("NASTAR", Kind::Sale, 70_000, "2027-01-08")]);
    p.clock.fetch_add(60, std::sync::atomic::Ordering::SeqCst);
    p.read_in(
        "shopee",
        &[
            ("Kue Lapis", Kind::Sale, 300_000, "2026-12-28"),
            ("Kue Lapis", Kind::Refund, 90_000, "2027-01-12"),
            ("Nastar", Kind::Sale, 240_000, "2027-01-11"),
            ("Ongkos Hias", Kind::Sale, 50_000, "2027-01-12"),
        ],
    );
    p
}

#[test]
fn what_sells_most_is_asked_first_and_nothing_is_known_before_the_owner_says_it() {
    let empty = Program::new(false);
    empty.set_up();
    let none = empty.get("/things");
    assert_eq!((&none["questions"], &none["things"], &none["file"]), (&json!([]), &json!([]), &Value::Null));
    let p = shop();
    let page = p.get("/things");
    let order = [at("shopee", "Nastar"), at("shopee", "Kue Lapis"), at("tiktok", "NASTAR"), at("shopee", "Ongkos Hias")];
    assert_eq!(ids(&page["questions"]), order);
    assert_eq!(ids(&page["things"]), order);
    assert_eq!(page["file"]["first"], "2026-12-28", "the button for the first day of this file");
    assert_eq!(page["sold_until"], "2027-01-12");
    let words = page["questions"][1]["words"].as_str().unwrap();
    assert!(words.contains("Kue Lapis sold for Rp210,000"), "less the refund: {words}");
    let words = |n: usize| page["questions"][n]["words"].as_str().unwrap();
    assert!(words(0).starts_with("Nastar (shopee) sold for") && words(2).starts_with("NASTAR (tiktok) sold for"));
    for r in page["things"].as_array().unwrap() {
        assert_eq!((&r["state"], &r["text"]), (&json!("not_said"), &json!("not said yet")));
        assert!(!r["text"].to_string().contains("Rp0"));
    }
    // The bill is offered with its name, and nothing was filled in.
    let offer = &page["questions"][0]["offers"][0];
    assert_eq!((&offer["bill"], &offer["amount"]), (&json!("B001"), &json!(35_000)));
    assert_eq!(offer["words"], "Rp35,000 for one toples, on the bill of Toko Makmur of 3 January 2027 (40 toples)");
    assert_eq!(page["questions"][1]["offers"], json!([]));
    // The same words in another place are said to be alike, and stay two things.
    assert_eq!(page["things"][0]["like"], json!([at("tiktok", "NASTAR")]));
}

#[test]
fn a_cost_has_a_first_day_and_stays_after_a_new_start() {
    let mut p = shop();
    let said = p.post(&path("Nastar"), json!({"cost": 35_000, "from": "2027-01-01"}));
    assert_eq!(said["message"], "Written down: Rp35,000 for one, since 1 January 2027. Sales before that day stay as they were.");
    p.post(&path("Nastar"), json!({"cost": 38_000, "from": "2027-01-20"}));
    p.post(&path("Ongkos Hias"), json!({"no_cost": true, "from": "2027-01-01"}));
    p.restart();
    let nastar = row(&p, &at("shopee", "Nastar"));
    assert_eq!((&nastar["state"], &nastar["text"]), (&json!("cost"), &json!("Rp38,000")));
    let days: Vec<&Value> = nastar["costs"].as_array().unwrap().iter().map(|c| &c["from"]).collect();
    assert_eq!(days, ["2027-01-01", "2027-01-20"]);
    let service = row(&p, &at("shopee", "Ongkos Hias"));
    assert_eq!((&service["state"], &service["costs"][0]["amount"]), (&json!("no_cost"), &Value::Null));
    let ask = p.get("/things")["questions"].clone();
    assert_eq!(ids(&ask), [at("shopee", "Kue Lapis"), at("tiktok", "NASTAR")]);
    p.post(&path("Nastar"), json!({"take_back": "2027-01-20"}));
    assert_eq!(row(&p, &at("shopee", "Nastar"))["text"], "Rp35,000");
}

#[test]
fn ten_questions_for_a_file_and_ten_more_after_the_next_one() {
    let mut p = Program::new(false);
    p.set_up();
    let names: Vec<String> = (1..=15).map(|n| format!("Kue nomor {n}")).collect();
    let lines: Vec<_> = names.iter().map(|n| (n.as_str(), Kind::Sale, 50_000, "2027-01-10")).collect();
    p.read_in("shopee", &lines);
    let asked = |p: &Program| p.get("/things")["questions"].as_array().unwrap().len();
    assert_eq!(asked(&p), 10);
    p.clock.fetch_add(60, std::sync::atomic::Ordering::SeqCst);
    p.post(&path(&names[0]), json!({"cost": 5_000, "from": "2027-01-10"}));
    p.post(&path(&names[1]), json!({"unknown": true}));
    // An answer does not bring an eleventh question.
    assert_eq!(asked(&p), 8);
    p.clock.fetch_add(60, std::sync::atomic::Ordering::SeqCst);
    p.read_in("tiktok", &[("Lapis", Kind::Sale, 70_000, "2027-01-11")]);
    assert_eq!(asked(&p), 10);
}

#[test]
fn nothing_is_a_cost_only_after_one_more_question_and_unknown_is_never_nothing() {
    let p = shop();
    let zero = json!({"cost": 0, "from": "2027-01-01"});
    for (lang, words) in [(Tongue::En, "It costs you nothing?"), (Tongue::Id, "Modalnya memang Rp0?")] {
        let (status, no) = p.call(Method::Post, &path("Nastar"), lang, zero.clone());
        assert_eq!((status, &no["error"]["ask"]), (422, &json!("nothing")));
        assert!(no["error"]["message"].as_str().unwrap().starts_with(words), "{no}");
    }
    assert_eq!(row(&p, &at("shopee", "Nastar"))["state"], "not_said");
    p.post(&path("Nastar"), json!({"cost": 0, "from": "2027-01-01", "nothing": true}));
    let nastar = row(&p, &at("shopee", "Nastar"));
    assert_eq!((&nastar["state"], &nastar["costs"][0]["amount"], &nastar["text"]), (&json!("cost"), &json!(0), &json!("Rp0")));

    // "I do not know" is asked again after 30 days, not a day sooner.
    p.post(&path("Kue Lapis"), json!({"unknown": true}));
    let lapis = row(&p, &at("shopee", "Kue Lapis"));
    assert_eq!((&lapis["state"], &lapis["text"]), (&json!("unknown"), &json!("you do not know yet")));
    assert_eq!(lapis["asked_again"], "Wednesday 24 February");
    let asked = |p: &Program| ids(&p.get("/things")["questions"]).contains(&at("shopee", "Kue Lapis").as_str());
    assert!(!asked(&p));
    p.clock.store(MONDAY + 60 + 30 * DAY - 1, std::sync::atomic::Ordering::SeqCst);
    assert!(!asked(&p));
    p.clock.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    assert!(asked(&p));
}

#[test]
fn two_names_are_one_thing_only_when_the_owner_says_so() {
    let mut p = shop();
    let (here, there) = (at("shopee", "Nastar"), at("tiktok", "NASTAR"));
    p.post(&format!("/things/{here}"), json!({"cost": 35_000, "from": "2027-01-01"}));
    p.post(&format!("/things/{there}"), json!({"same_as": here}));
    p.restart();
    let one = row(&p, &here);
    assert_eq!(one["names"], json!([{"place": "shopee", "name": "Nastar"}, {"place": "tiktok", "name": "NASTAR"}]));
    assert_eq!((&one["sold"], &one["text"]), (&json!(310_000), &json!("Rp35,000")));
    assert!(!ids(&p.get("/things")["things"]).contains(&there.as_str()));
    assert_eq!(p.refused(&format!("/things/{here}"), json!({"same_as": here})).0, 422);
    let name = json!({"apart": {"place": "tiktok", "name": "NASTAR"}});
    p.post(&format!("/things/{here}"), name);
    assert_eq!(row(&p, &there)["state"], "not_said");
    assert_eq!(row(&p, &here)["text"], "Rp35,000");
}

#[test]
fn what_cannot_be_right_is_refused_and_writes_nothing() {
    let p = shop();
    let files = || ["state.json", "receipts.jsonl"].map(|f| std::fs::read(p.folder.join(f)).unwrap());
    let before = files();
    for wrong in [
        json!({}),
        json!({"cost": 5_000}),
        json!({"cost": 5_000, "from": "2027-02-30"}),
        // Tomorrow.
        json!({"cost": 5_000, "from": "2027-01-26"}),
        json!({"no_cost": true}),
        json!({"cost": 100_000_000_001_u64, "from": "2027-01-01"}),
        json!({"cost": 5_000, "from": "2027-01-01", "unknown": true}),
        json!({"cost": 5_000, "no_cost": true, "from": "2027-01-01"}),
    ] {
        assert_eq!(p.refused(&path("Nastar"), wrong.clone()).0, 422, "{wrong}");
    }
    for gone in [json!({"same_as": "thing-000000000000"}), json!({"take_back": "2027-01-01"}), json!({"apart": {"place": "x", "name": "y"}})] {
        assert_eq!(p.refused(&path("Nastar"), gone.clone()).0, 404, "{gone}");
    }
    assert_eq!(p.refused("/things/thing-000000000000", json!({"unknown": true})).0, 404);
    assert_eq!(p.call_post(&path("Nastar"), json!({"cost": -1, "from": "2027-01-01"})).0, 400);
    assert_eq!(files(), before);
}

/// A thing can carry the name of a customer: "Mug nama Sari Contoh".
#[test]
fn a_name_in_a_thing_is_in_no_receipt_and_leaves_the_state_with_an_erase() {
    let mut p = Program::new(false);
    p.set_up();
    let sari = p.add("Sari Contoh", 1, 500_000);
    p.read_in("shopee", &[("Mug nama Sari Contoh", Kind::Sale, 90_000, "2027-01-10")]);
    let id = at("shopee", "Mug nama Sari Contoh");
    p.post(&format!("/things/{id}"), json!({"cost": 30_000, "from": "2027-01-10"}));
    let receipts = std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap();
    assert!(receipts.contains("thing_cost"));
    for never in ["Mug", id.trim_start_matches("thing-")] {
        assert!(!receipts.contains(never), "{never}");
    }
    p.post(&format!("/erase/{sari}"), json!({"owner_code": common::CODE}));
    for file in ["state.json", "state.previous.json"] {
        let kept = std::fs::read_to_string(p.folder.join(file)).unwrap();
        for never in ["Sari Contoh", id.as_str()] {
            assert!(!kept.contains(never), "{file} holds {never}");
        }
    }
    // The file itself never changes, so the thing is there with its name until it is taken out.
    assert_eq!(p.get("/things")["things"].as_array().unwrap().len(), 2);
}
