//! T-DP-757: the questions about ads, and what is kept of the answers. All places and sums are
//! invented.

mod common;

use common::Program;
use reeve_app::api::Tongue;
use reeve_app::web::Method;
use reeve_control::book::line::Kind;
use serde_json::{json, Value};

fn shop() -> Program {
    let mut p = Program::new(false);
    p.set_up();
    p.read_in(
        "shopee",
        &[
            ("Kue Lapis", Kind::Sale, 900_000, "2026-11-20"),
            ("Kue Lapis", Kind::Sale, 700_000, "2026-12-04"),
            ("Iklan", Kind::Ad, 200_000, "2026-12-15"),
            ("Kue Lapis", Kind::Sale, 300_000, "2027-01-10"),
        ],
    );
    p
}

fn say(from: &str, to: &str, what: &str, how: Value) -> Value {
    let mut said = json!({"from": from, "to": to});
    said[what] = how;
    said
}

fn states(p: &Program) -> Vec<(String, String, bool)> {
    let all = p.get("/ads")["periods"].clone();
    let text = |v: &Value| v.as_str().unwrap().to_string();
    let all = all.as_array().unwrap().iter();
    all.map(|x| (text(&x["month"]), text(&x["text"]), x["before_ads"] == true)).collect()
}

#[test]
fn every_month_is_before_ads_until_the_owner_has_told_all_of_it() {
    let mut p = shop();
    let page = p.get("/ads");
    let asked: Vec<&Value> = page["questions"].as_array().unwrap().iter().collect();
    let months: Vec<&Value> = asked.iter().map(|q| &q["month"]).collect();
    assert_eq!(months, ["2027-01", "2026-12", "2026-11"]);
    assert_eq!((&asked[2]["from"], &asked[2]["to"]), (&json!("2026-11-20"), &json!("2026-11-30")));
    assert_eq!(asked[2]["words"], "Did you buy ads for shopee, 20 to 30 November 2026? How much, all together?");
    // The top-up in the payout is said, and is not taken for all of it.
    assert_eq!((&asked[1]["can_be_none"], &page["periods"][1]["taken"]), (&json!(false), &json!(200_000)));
    assert!(asked[1]["words"].as_str().unwrap().contains("took Rp200,000 for ads"));
    assert!(states(&p).iter().all(|(_, text, before)| *before && text == "before ads"));

    let done = p.post("/ads/shopee", say("2026-12-01", "2026-12-31", "amount", json!(500_000)));
    assert!(done["message"].as_str().unwrap().starts_with("Written down: Rp500,000 for ads, 1 to 31 December 2026."));
    p.post("/ads/shopee", say("2026-11-20", "2026-11-25", "no_ads", json!(true)));
    p.restart();
    let want = [("2027-01", "before ads", true), ("2026-12", "Rp500,000", false), ("2026-11", "before ads", true)];
    assert_eq!(states(&p), want.map(|(m, t, b)| (m.to_string(), t.to_string(), b)));
    let ask = p.get("/ads")["questions"].clone();
    assert_eq!((&ask[1]["from"], &ask[1]["to"]), (&json!("2026-11-26"), &json!("2026-11-30")));
    // One press for a shop that buys none, over all that is not told.
    p.post("/ads/shopee", say("2026-11-20", "2026-11-30", "no_ads", json!(true)));
    p.post("/ads/shopee", say("2027-01-01", "2027-01-10", "unknown", json!(true)));
    assert_eq!(p.get("/ads")["questions"], json!([]));
    assert_eq!(p.get("/ads")["periods"][0]["state"], "unknown");
    p.post("/ads/shopee", say("2026-12-01", "2026-12-31", "take_back", json!(true)));
    assert!(states(&p)[1].2);
}

#[test]
fn what_cannot_be_right_is_refused_in_words_and_writes_nothing() {
    let p = shop();
    p.post("/ads/shopee", say("2026-12-01", "2026-12-15", "amount", json!(300_000)));
    let files = || ["state.json", "receipts.jsonl"].map(|f| std::fs::read(p.folder.join(f)).unwrap());
    let before = files();
    for (body, words) in [
        (say("2027-01-01", "2027-01-10", "amount", json!(0)), "choose \"No ads\""),
        (say("2026-11-20", "2026-12-31", "amount", json!(900_000)), "for each month by itself"),
        (say("2026-12-10", "2026-12-31", "amount", json!(900_000)), "You already wrote Rp300,000 for 1 to 15 December 2026"),
        (say("2026-12-01", "2026-12-31", "amount", json!(199_999)), "already took Rp200,000 for ads"),
        (say("2027-01-10", "2027-01-01", "no_ads", json!(true)), "before the first"),
        // Tomorrow, and a day that is none.
        (say("2027-01-01", "2027-01-26", "no_ads", json!(true)), "until today"),
        (say("2027-01-01", "2027-02-30", "no_ads", json!(true)), "until today"),
        (json!({"from": "2027-01-01", "to": "2027-01-10"}), "Say one thing"),
        (json!({"from": "2027-01-01", "to": "2027-01-10", "amount": 5_000, "no_ads": true}), "Say one thing"),
    ] {
        let (status, said) = p.refused("/ads/shopee", body.clone());
        assert_eq!(status, 422, "{body}");
        assert!(said.contains(words), "{body}: {said}");
        let id = p.call(Method::Post, "/ads/shopee", Tongue::Id, body).1;
        assert_ne!(id["error"]["message"], json!(said));
    }
    assert_eq!(p.refused("/ads/lazada", say("2027-01-01", "2027-01-10", "no_ads", json!(true))).0, 404);
    assert_eq!(p.refused("/ads/shopee", say("2027-01-01", "2027-01-09", "take_back", json!(true))).0, 404);
    assert_eq!(files(), before);
}
