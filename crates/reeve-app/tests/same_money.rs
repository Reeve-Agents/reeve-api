//! BR-034: the questions about money in more than one file, and what is kept of the answers. All
//! numbers are invented.

mod common;

use common::Program;
use reeve_app::api::Tongue;
use reeve_app::web::Method;
use reeve_control::book::line::Kind;
use serde_json::{json, Value};

const SHOP: &str = "tiktok-shop";
const ORDERS: &str = "tiktok-order-file";
const PAYOUT: &str = "tiktok-payout-file";

fn program() -> Program {
    let p = Program::new(false);
    p.set_up();
    p
}

/// One order on 19 January, and a statement of the 20th that took Rp40.000 away.
fn shop() -> Program {
    let mut p = program();
    p.read_as(SHOP, ORDERS, &[("Order a1", Kind::Sale, 500_000, "2027-01-19")]);
    let sum = [
        ("Sum ST1", Kind::Sale, 500_000, "2027-01-20"),
        ("Sum ST1", Kind::PlatformFee, 25_000, "2027-01-20"),
        ("Sum ST1", Kind::OtherOut, 40_000, "2027-01-20"),
    ];
    p.read_as(SHOP, PAYOUT, &sum);
    p
}

fn questions(p: &Program) -> Vec<Value> {
    p.get("/book-questions")["questions"].as_array().unwrap().clone()
}

fn one(p: &Program, kind: &str) -> Value {
    let all = questions(p);
    all.iter().find(|q| q["kind"] == kind).unwrap_or_else(|| panic!("no {kind} in {all:?}")).clone()
}

fn say(p: &Program, q: &Value, answer: &str) -> Value {
    p.post(&format!("/book-questions/{}", q["id"].as_str().unwrap()), json!({"answer": answer}))
}

/// What was sold in January, as the page of the things says it.
fn sold(p: &Program) -> i64 {
    let page = p.get("/things");
    page["things"].as_array().unwrap().iter().map(|t| t["sold"].as_i64().unwrap()).sum()
}

#[test]
fn a_refund_is_asked_once_and_the_answer_stays_after_a_restart() {
    let mut p = shop();
    let q = one(&p, "refund");
    assert_eq!(q["words"], "The payout ST1 of TikTok Shop on 20 January 2027 took away Rp40,000, called \"Adjustment\". Is that a refund that your order file has already?");
    assert_eq!((&q["place"], &q["place_text"]), (&json!(SHOP), &json!("TikTok Shop")));
    let answers: Vec<&Value> = q["choices"].as_array().unwrap().iter().map(|c| &c["answer"]).collect();
    assert_eq!(answers, ["yes", "no"]);
    say(&p, &q, "yes");
    p.restart();
    let page = p.get("/book-questions");
    assert!(questions(&p).iter().all(|x| x["kind"] != "refund"));
    assert_eq!(page["answered"][0]["id"], q["id"]);
    assert_eq!(page["answered"][0]["text"], "TikTok Shop, ST1, Rp40,000: a refund that the order file has");
    // Taken back: the same question is there again, with the same address.
    say(&p, &q, "take_back");
    assert_eq!(one(&p, "refund")["id"], q["id"]);
    say(&p, &q, "no");
    assert_eq!(p.get("/book-questions")["answered"][0]["text"], "TikTok Shop, ST1, Rp40,000: something else, it counts");
}

#[test]
fn missing_days_that_are_put_aside_come_back_only_when_a_new_file_changes_them() {
    let mut p = shop();
    let q = one(&p, "orders");
    assert_eq!(q["put_aside"], false);
    let days = q["days"].as_array().unwrap();
    assert_eq!(days.last().unwrap()["to"], "2027-01-18");
    say(&p, &q, "later");
    p.restart();
    assert_eq!(one(&p, "orders")["put_aside"], true);
    // A file of another place changes nothing here.
    p.read_as("shopee", "shopee-order-file", &[("Order b1", Kind::Sale, 90_000, "2027-01-05")]);
    let again = one(&p, "orders");
    assert_eq!((&again["id"], &again["put_aside"]), (&q["id"], &json!(true)));
    // Orders of some of those days: other days are missing now, and that is a new question.
    p.read_as(SHOP, ORDERS, &[("Order a0", Kind::Sale, 10_000, "2027-01-05")]);
    let next = one(&p, "orders");
    assert_ne!(next["id"], q["id"]);
    assert_eq!(next["put_aside"], false);
    say(&p, &next, "none");
    assert!(questions(&p).iter().all(|x| x["kind"] != "orders"));
    let answered = p.get("/book-questions")["answered"].clone();
    assert_eq!(answered.as_array().unwrap().len(), next["days"].as_array().unwrap().len());
    // Each stretch of days can be taken back by itself.
    say(&p, &answered[0], "take_back");
    assert_eq!(one(&p, "orders")["days"].as_array().unwrap().len(), 1);
}

#[test]
fn the_file_read_later_counts_only_after_the_owner_said_that_it_is_other_money() {
    let mut p = program();
    p.read_as(SHOP, ORDERS, &[("Order a1", Kind::Sale, 500_000, "2027-01-19")]);
    p.clock.fetch_add(86_400, std::sync::atomic::Ordering::SeqCst);
    p.read_as(SHOP, "plain-sheet", &[("", Kind::Sale, 300_000, "2027-01-19")]);
    let q = one(&p, "same_money");
    let words = q["words"].as_str().unwrap();
    assert!(words.starts_with("Two files of TikTok Shop may tell about the same money: the one you read on "), "{words}");
    assert_eq!(sold(&p), 500_000);
    say(&p, &q, "no");
    assert_eq!((questions(&p).len(), sold(&p)), (0, 800_000));
    let text = p.get("/book-questions")["answered"][0]["text"].clone();
    assert!(text.as_str().unwrap().ends_with("other money, both count"), "{text}");
    say(&p, &q, "take_back");
    say(&p, &q, "yes");
    assert_eq!((questions(&p).len(), sold(&p)), (0, 500_000));
}

#[test]
fn an_answer_that_does_not_fit_is_refused_and_writes_nothing() {
    let p = shop();
    let files = || ["state.json", "receipts.jsonl"].map(|f| std::fs::read(p.folder.join(f)).unwrap());
    let before = files();
    let (refund, days) = (one(&p, "refund"), one(&p, "orders"));
    let at = |q: &Value| format!("/book-questions/{}", q["id"].as_str().unwrap());
    for (n, (path, answer, status)) in [
        (at(&refund), "later", 422),
        (at(&refund), "none", 422),
        (at(&refund), "", 422),
        (at(&days), "yes", 422),
        (at(&refund), "take_back", 404),
        ("/book-questions/ask-000000000000".to_string(), "yes", 404),
    ]
    .into_iter()
    .enumerate()
    {
        let got = p.press(&format!("no-{n}"), Method::Post, &path, Tongue::En, json!({"answer": answer}));
        assert_eq!(got.0, status, "{path} {answer}: {}", got.1);
    }
    assert!(before == files());
}

#[test]
fn a_book_without_two_files_asks_nothing_and_a_question_is_in_both_languages() {
    let p = program();
    let page = p.get("/book-questions");
    assert_eq!((&page["questions"], &page["answered"]), (&json!([]), &json!([])));
    let p = shop();
    let id = p.press("id-1", Method::Get, "/book-questions", Tongue::Id, Value::Null).1;
    let words: Vec<&str> = id["questions"].as_array().unwrap().iter().map(|q| q["words"].as_str().unwrap()).collect();
    assert!(words.iter().any(|w| w.starts_with("Tambahkan file pesanan TikTok Shop untuk ")), "{words:?}");
    assert!(words.iter().any(|w| w.starts_with("Pencairan ST1 dari TikTok Shop pada 20 Januari 2027 dipotong Rp40.000")), "{words:?}");
}

/// What the month says of the money a payout took away, and what it does not know.
fn month(p: &Program) -> (i64, String) {
    let page = p.get("/earned/2027-01");
    let all = page["things"].as_array().unwrap();
    let parts = all.iter().flat_map(|t| t["parts"].as_array().unwrap()).filter(|x| x["part"] != "sales" && x["part"] != "fees");
    (parts.map(|x| x["amount"].as_i64().unwrap()).sum(), json!([all, page["total"]]).to_string())
}

#[test]
fn an_answer_changes_the_month_and_nothing_else_needs_a_press() {
    let p = shop();
    let (refund, days) = (one(&p, "refund"), one(&p, "orders"));
    let (taken, before) = month(&p);
    assert_eq!(taken, -40_000);
    assert!(before.contains("\"unknown\""), "{before}");
    say(&p, &days, "none");
    let (_, known) = month(&p);
    assert_ne!(known, before);
    say(&p, &refund, "yes");
    assert_eq!(month(&p).0, 0);
    say(&p, &refund, "take_back");
    assert_eq!(month(&p), (-40_000, known));
    // Two receipts for the refund and one for the days; each only a code, no name and no amount.
    let receipts = std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap();
    let mine: Vec<&str> = receipts.lines().filter(|l| l.contains("same_money_")).collect();
    assert_eq!(mine.len(), 3, "{mine:?}");
    assert!(mine.iter().all(|l| !l.contains("ST1") && !l.contains("Adjustment")), "{mine:?}");
}
