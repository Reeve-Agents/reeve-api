//! T-DP-758: what is left of a month, on the screen: the words, the marks, and the way down to the
//! rows. All names and sums are invented.

mod common;

use common::Program;
use reeve_control::book::costs::id_of;
use reeve_control::book::line::Kind;
use reeve_control::book::shares::Called;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn id(name: &str) -> String {
    id_of(Called { place: "shopee", name })
}

fn shop() -> Program {
    let mut p = Program::new(false);
    p.set_up();
    p.read_in(
        "shopee",
        &[
            ("Kue Lapis", Kind::Sale, 60_000, "2026-12-03"),
            ("Kue Lapis", Kind::PlatformFee, 4_600, "2026-12-03"),
            ("Nastar", Kind::Sale, 40_000, "2026-12-10"),
            ("Kotak Rapat", Kind::Sale, 9_000, "2026-12-10"),
            ("Kue Lapis", Kind::Sale, 60_000, "2027-01-05"),
        ],
    );
    let since = |n: u64| json!({"cost": n, "from": "2026-12-01"});
    p.post(&format!("/things/{}", id("Kue Lapis")), since(41_000));
    p.post(&format!("/things/{}", id("Nastar")), since(41_200));
    p
}

fn row(page: &Value, name: &str) -> Value {
    let all = page["things"].as_array().unwrap();
    all.iter().find(|r| r["name"] == name).unwrap_or_else(|| panic!("no {name}: {page}")).clone()
}

#[test]
fn unknown_is_never_nothing_a_loss_has_the_word_and_before_ads_is_beside_each() {
    let empty = Program::new(false);
    empty.set_up();
    let none = empty.get("/earned");
    assert_eq!((&none["month"], &none["total"], &none["things"]), (&Value::Null, &Value::Null, &json!([])));

    let p = shop();
    let newest = p.get("/earned");
    assert_eq!(newest["month"]["month"], "2027-01");
    let months: Vec<&Value> = newest["months"].as_array().unwrap().iter().map(|m| &m["month"]).collect();
    assert_eq!(months, ["2027-01", "2026-12"]);
    let page = p.get("/earned/2026-12");
    let lapis = row(&page, "Kue Lapis");
    assert_eq!((&lapis["left"], &lapis["each_text"], &lapis["mark"]), (&json!(14_400), &json!("Rp14,400"), &json!("sure")));
    let nastar = row(&page, "Nastar");
    assert_eq!((&nastar["left"], &nastar["text"], &nastar["loss"]), (&json!(-1_200), &json!("a loss of Rp1,200"), &json!(true)));
    let box_ = row(&page, "Kotak Rapat");
    assert_eq!((&box_["left"], &box_["each"], &box_["text"]), (&Value::Null, &Value::Null, &json!("not known yet")));
    assert_eq!(box_["mark"], "unknown");
    assert!(box_["notes"][0].as_str().unwrap().starts_with("What it costs you is not said yet"));
    // One unknown thing, and the month has no figure: what is known of it still stands in the parts.
    let total = &page["total"];
    assert_eq!((&total["left"], &total["mark"], &total["id"]), (&Value::Null, &json!("unknown"), &json!("all")));
    assert_eq!((&total["parts"][0]["part"], &total["parts"][0]["amount"]), (&json!("sales"), &json!(109_000)));
    let rows = page["things"].as_array().unwrap().iter().chain([total]);
    assert!(rows.clone().all(|r| r["before_ads"] == true));
    assert!(rows.clone().all(|r| r["notes"].to_string().contains("Before ads")));
    assert_eq!(page["payout"]["words"], "Matches the payouts: yes, to the rupiah.");

    // The owner says the rest, and it is sure.
    p.post(&format!("/things/{}", id("Kotak Rapat")), json!({"cost": 5_000, "from": "2026-12-01"}));
    p.post("/ads/shopee", json!({"from": "2026-12-03", "to": "2026-12-31", "amount": 10_900}));
    let page = p.get("/earned/2026-12");
    let total = &page["total"];
    assert_eq!((&total["left"], &total["mark"], &total["before_ads"]), (&json!(6_300), &json!("sure"), &json!(false)));
    assert_eq!(total["notes"], json!([]));
    for wrong in ["/earned/2025-01", "/earned/2026-12/thing-000000000000", "/earned/2026-12/rest"] {
        assert_eq!(p.call_get(wrong).0, 404, "{wrong}");
    }
}

/// From every figure on the page down to its rows: they add up to it, and each names a file and a cell
/// or a rule.
#[test]
fn every_figure_leads_to_its_rows() {
    let mut p = shop();
    let refund: Vec<_> = vec![("Nastar", Kind::Refund, 40_000, "2027-01-02")];
    p.read_in("shopee", &refund);
    p.post("/ads/shopee", json!({"from": "2026-12-03", "to": "2026-12-31", "amount": 10_000}));
    let mut seen = 0;
    for month in ["2026-12", "2027-01"] {
        let page = p.get(&format!("/earned/{month}"));
        for r in page["things"].as_array().unwrap().iter().chain([&page["total"]]) {
            let from = p.get(&format!("/earned/{month}/{}", r["id"].as_str().unwrap()));
            assert_eq!(&from["row"], r);
            let mut sums: BTreeMap<String, i64> = BTreeMap::new();
            for s in from["sources"].as_array().unwrap() {
                let part = s["part"].as_str().unwrap().to_string();
                *sums.entry(part).or_default() += s["amount"].as_i64().unwrap();
                let row = s["file"].is_string() && s["cell"].as_str().is_some_and(|c| c.starts_with("Income!H"));
                assert!(row || s["rule"] == "spread", "{s}");
                assert!(!s["words"].as_str().unwrap().is_empty());
                seen += 1;
            }
            let parts = r["parts"].as_array().unwrap().iter();
            let parts: BTreeMap<String, i64> = parts.map(|x| (x["part"].as_str().unwrap().to_string(), x["amount"].as_i64().unwrap())).collect();
            assert_eq!(sums, parts);
        }
    }
    assert!(seen > 20, "{seen}");
}

#[test]
fn a_rule_has_its_name_and_a_share_says_of_what() {
    let mut p = Program::new(false);
    p.set_up();
    let day = "2027-01-05";
    p.read_in("shopee", &[("Kue Lapis", Kind::Sale, 60_000, day), ("+Nastar", Kind::Sale, 30_000, day), ("+", Kind::PlatformFee, 10_000, day)]);
    p.post(&format!("/things/{}", id("Nastar")), json!({"cost": 9_000, "from": "2027-01-01"}));
    let from = p.get(&format!("/earned/2027-01/{}", id("Nastar")));
    let of = |part: &str| from["sources"].as_array().unwrap().iter().find(|s| s["part"] == part).unwrap().clone();
    let (sale, fee, cost) = (of("sales"), of("fees"), of("cost"));
    assert_eq!((&sale["rule"], &sale["cell"]), (&Value::Null, &json!("Income!H7")));
    assert_eq!((&fee["rule"], &fee["amount"], &fee["cell"]), (&json!("share"), &json!(-3_333), &json!("Income!H8")));
    assert_eq!(fee["words"], "5 January 2027, order shopee-2027-01-05-0, the share of Rp10,000 by sales");
    assert_eq!((&cost["rule"], &cost["cell"]), (&json!("cost"), &json!("Income!H7")));
    assert_eq!(cost["words"], "5 January 2027: 1 times Rp9,000, the cost you wrote since 1 January 2027");
}

#[test]
fn a_long_list_is_cut_and_still_adds_up() {
    let mut p = Program::new(false);
    p.set_up();
    let lines: Vec<_> = (0..450).map(|n| ("Kue Lapis", Kind::Sale, 1_000 + n, "2027-01-05")).collect();
    p.read_in("shopee", &lines);
    let from = p.get(&format!("/earned/2027-01/{}", id("Kue Lapis")));
    let listed = from["sources"].as_array().unwrap();
    let sum: i64 = listed.iter().map(|s| s["amount"].as_i64().unwrap()).sum();
    let more = &from["more"][0];
    assert_eq!((listed.len(), &more["count"]), (200, &json!(250)));
    assert_eq!(json!(sum + more["amount"].as_i64().unwrap()), from["row"]["parts"][0]["amount"]);
}

/// A file of TikTok Shop, read by its card, gives what is left in the month: with the pieces from the
/// file, the cost of one piece times them is taken, and nobody is asked how many were sold.
#[test]
fn an_order_file_of_a_card_gives_the_pieces_and_what_is_left() {
    use reeve_connectors::cards::Card;
    use reeve_control::book::line::{Head, Once, FORMAT};
    use reeve_control::book::shop_file::Reader;
    let path = format!("{}/../reeve-connectors/cards/tiktok-order-file.json", env!("CARGO_MANIFEST_DIR"));
    let card: Card = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    // The headings of the card, one order of two pieces.
    let folder = format!("{}/../reeve-connectors/cards/tiktok-order-file", env!("CARGO_MANIFEST_DIR"));
    let recorded = std::fs::read_to_string(format!("{folder}/good-1.csv")).unwrap();
    let heads: Vec<&str> = recorded.lines().next().unwrap().split(',').collect();
    let value = |h: &str| match h {
        "Order ID" => "580000001",
        "Order Status" => "Completed",
        "Product Name" => "Kaos hitam",
        "Quantity" => "2",
        "SKU Unit Original Price" => "150000",
        "SKU Subtotal Before Discount" => "300000",
        "SKU Seller Discount" => "10000",
        "Created Time" => "2026-12-03",
        _ => "",
    };
    let cells: Vec<&str> = heads.iter().map(|h| value(h)).collect();
    let file = format!("{}\n{}\n", heads.join(","), cells.join(","));
    let book = reeve_connectors::forms::sheet::open(file.as_bytes(), "orders.csv").unwrap();
    let got = Reader::from_card(&card, "orders").unwrap().read(&book, None).unwrap();
    let sale = got.lines.iter().find(|l| l.kind == Kind::Sale).unwrap();
    assert_eq!((sale.pieces, sale.thing.as_deref(), sale.amount), (Some(2), Some("Kaos hitam"), 300_000));
    let mut p = Program::new(false);
    p.set_up();
    let head = Head {
        format: FORMAT,
        file: "ab".repeat(32),
        source: "tiktok-order-file".into(),
        version: 2,
        once: Once::Orders,
        bank: false,
        as_of: got.lines[0].day,
        lines: got.lines.len() as u32,
    };
    p.add_import(head, got.lines);
    let id = id_of(Called { place: "tiktok-shop", name: "Kaos hitam" });
    p.post(&format!("/things/{id}"), json!({"cost": 50_000, "from": "2026-12-01"}));
    let page = p.get("/earned/2026-12");
    let row = row(&page, "Kaos hitam");
    // 300,000 - 10,000 - 2 x 50,000, before ads.
    assert_eq!((&row["left"], &row["before_ads"]), (&json!(190_000), &json!(true)));
}
