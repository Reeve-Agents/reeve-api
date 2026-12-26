//! T-VF-975: a receipt is written before the list. A program that ends between the two finishes the
//! press when it starts again. When it cannot, no text about money goes to that person until the
//! owner has looked.

mod common;

use common::Program;
use reeve_app::api::Tongue;
use reeve_app::chat::Channel;
use reeve_app::presses::full_at_the_last_save;
use reeve_app::web::Method;
use reeve_control::book::costs::id_of;
use reeve_control::book::line::Kind;
use reeve_control::book::shares::Called;
use serde_json::{json, Value};

const STATE: &str = "state.json";
const BEFORE: &str = "state.previous.json";
const RECEIPTS: &str = "receipts.jsonl";

fn read(p: &Program, file: &str) -> Vec<u8> {
    std::fs::read(p.folder.join(file)).unwrap()
}

/// Where the ends of the lines are, after the first `from` bytes.
fn ends(bytes: &[u8], from: usize) -> Vec<usize> {
    let all = bytes.iter().enumerate().skip(from);
    all.filter(|(_, b)| **b == b'\n').map(|(n, _)| n + 1).collect()
}

/// The program is off, and starts again with these files.
fn start_with(p: &mut Program, state: &[u8], receipts: &[u8]) {
    p.off();
    let _ = std::fs::remove_file(p.folder.join(BEFORE));
    std::fs::write(p.folder.join(STATE), state).unwrap();
    std::fs::write(p.folder.join(RECEIPTS), receipts).unwrap();
    p.restart();
}

fn memory(bytes: &[u8]) -> Value {
    let line = bytes.split(|b| *b == b'\n').nth(1).unwrap();
    serde_json::from_slice(line).unwrap()
}

/// All that the state knows about money.
fn money(p: &Program) -> Value {
    let all = memory(&read(p, STATE));
    let of = |k: &str| all[k].clone();
    json!([of("promises"), of("bills"), of("pay"), of("month"), of("people"), of("things"), of("ads"), of("same_money")])
}

/// An order file and a statement of the same place, with one amount to ask about.
fn two_files(p: &mut Program) {
    p.read_as("tiktok-shop", "tiktok-order-file", &[("Order a1", Kind::Sale, 500_000, "2027-01-19")]);
    let sum = [("Sum ST1", Kind::Sale, 500_000, "2027-01-20"), ("Sum ST1", Kind::OtherOut, 40_000, "2027-01-20")];
    p.read_as("tiktok-shop", "tiktok-payout-file", &sum);
}

/// The address of the question about that amount.
fn refund() -> String {
    let mut p = Program::new(false);
    p.set_up();
    two_files(&mut p);
    let all = p.get("/book-questions")["questions"].clone();
    let one = all.as_array().unwrap().iter().find(|q| q["kind"] == "refund").unwrap().clone();
    format!("/book-questions/{}", one["id"].as_str().unwrap())
}

fn business() -> Program {
    let mut p = Program::new(false);
    p.set_up();
    p.restart_by(Channel::by_hand());
    // Monday 25 January: both are over their day, and Sari's rent is due tomorrow.
    let lines = "Rina Contoh, foto nikah, 1.500.000, 20 jan\nBudi Contoh, album, 350.000, 21 jan";
    let read = p.post("/promise-lines", json!({"text": lines, "kind": "service", "add": true}));
    assert_eq!(read["added"], 2, "{read}");
    assert_eq!(p.add("Sari Umpama", 26, 900_000), "K03");
    for (n, k) in ["K01", "K02", "K03"].iter().enumerate() {
        p.post(&format!("/people/{k}"), json!({"phone": format!("0812-0000-000{n}")}));
    }
    p.post("/people-agreed", json!({"aliases": ["K01", "K02", "K03"], "how": "contract", "words": null}));
    let bill = "Supplier: Toko Makmur\nNumber: M-0412\nDate: 2027-01-03\nDue: 2027-01-29\nFlour; 4 sack; 350.000; 1.400.000\nTotal: 1.400.000";
    p.post("/bills", json!({"text": bill}));
    p.post("/lists/pay", json!({"name": "Dewi", "number": 2_340_000}));
    p.read_in("shopee", &[("Kue Lapis", Kind::Sale, 90_000, "2027-01-10")]);
    two_files(&mut p);
    p.tick();
    p
}

const RENT: &str = "month-K03-2027-01-26";

/// Every way in which the owner writes money down, and how many receipts it has at least.
fn presses() -> Vec<(String, Value, usize)> {
    let at = |path: &str| path.to_string();
    vec![
        (at("/promises/promise-1"), json!({"came": 400_000}), 1),
        (at("/came-in"), json!({"day": "2027-01-25", "came": ["K01", "K02"]}), 3),
        (format!("/promises/{RENT}"), json!({"came": 900_000}), 1),
        (at("/people/K03"), json!({"paid": true}), 0),
        (at("/bills/B001"), json!({"pay": 400_000}), 1),
        (at("/pay/advances"), json!({"person": "pay-1", "amount": 400_000, "reason": "Advance"}), 1),
        (at("/month/2027-01/typed"), json!({"note": "Counter sales", "amount": 400_000}), 1),
        (format!("/things/{}", id_of(Called { place: "shopee", name: "Kue Lapis" })), json!({"cost": 41_000, "from": "2027-01-10"}), 1),
        (at("/ads/shopee"), json!({"from": "2027-01-10", "to": "2027-01-10", "amount": 25_000}), 1),
        (refund(), json!({"answer": "yes"}), 1),
        (at("/promise-lines"), json!({"text": "Andi Contoh, kue, 170rb, 30 jan\nDina Contoh, kue, 90rb, 30 jan", "kind": "preorder", "add": true}), 2),
    ]
}

/// The program ends after every single receipt of every press about money. The next start has the
/// same lists and the very same receipts as when nothing had happened, and the same press sent again
/// gets its answer.
#[test]
fn a_press_that_was_cut_off_after_any_receipt_is_finished_at_the_next_start() {
    for (path, body, least) in presses() {
        let mut p = business();
        let press = |p: &Program| p.press("cut-off-1", Method::Post, &path, Tongue::Id, body.clone());
        let first = read(&p, RECEIPTS).len();
        let answer = press(&p);
        assert_eq!(answer.0, 200, "{path}: {}", answer.1);
        let (whole, right) = (read(&p, RECEIPTS), money(&p));
        // The state that stood on the disk while the receipts were written.
        let during = read(&p, BEFORE);
        assert_eq!(memory(&during)["doing"]["id"], "cut-off-1", "{path}");
        assert_eq!(memory(&read(&p, STATE))["doing"], Value::Null, "{path}");
        let cuts = ends(&whole, first);
        assert!(cuts.len() >= least, "{path}: {} receipts", cuts.len());
        for cut in cuts {
            start_with(&mut p, &during, &whole[..cut]);
            assert_eq!(read(&p, RECEIPTS), whole, "{path}");
            assert_eq!(money(&p), right, "{path}");
            let told = p.get("/home").to_string();
            assert!(told.contains("while it wrote down your last press"), "{path}: {told}");
            let again = press(&p);
            assert_eq!((again.0, &again.1["message"]), (200, &answer.1["message"]), "{path}");
            assert_eq!(money(&p), right, "{path}");
            p.tick();
            assert_eq!(p.get("/promises")["rows"].to_string().matches("\"look\"").count(), 0);
        }
        // Not one receipt yet: nothing was done, and nothing is.
        start_with(&mut p, &during, &whole[..first]);
        assert_eq!(read(&p, RECEIPTS).len(), first, "{path}");
        assert_eq!(memory(&read(&p, STATE))["doing"], Value::Null, "{path}");
        assert_eq!(press(&p).0, 200, "{path}");
        assert_eq!(money(&p), right, "{path}");
    }
}

/// The disk was full right after the receipts. The owner hears that it was not written; as soon as it
/// can be, it is, once, also when the press comes again.
#[test]
fn a_press_that_the_disk_cut_off_is_finished_when_it_can_be_written() {
    for again in [true, false] {
        for (path, body, _) in presses().into_iter().filter(|p| p.2 > 0) {
            let p = business();
            let press = |id: &str| p.press(id, Method::Post, &path, Tongue::En, body.clone());
            full_at_the_last_save(true);
            assert_eq!(press("full-disk").0, 503, "{path}");
            full_at_the_last_save(false);
            assert_eq!(p.get("/status")["mode"], "stopped", "{path}");
            let there = read(&p, RECEIPTS);
            if again {
                assert_eq!(press("full-disk").0, 200, "{path}");
            } else {
                p.tick();
            }
            assert_eq!(p.get("/status")["mode"], "running", "{path}");
            assert_eq!(read(&p, RECEIPTS), there, "{path}");
            let done = money(&p);
            assert_eq!(press("full-disk").0, 200, "{path}");
            p.tick();
            assert_eq!(money(&p), done, "{path}");
            assert!(p.get("/home").to_string().contains("It is written down now"), "{path}");
        }
    }
}

/// The receipts are not those of the press: nothing is written twice, and Reeve asks to look.
#[test]
fn another_step_than_the_press_is_not_taken_for_it() {
    let mut p = business();
    p.post("/promises/promise-1", json!({"came": 400_000}));
    let whole = read(&p, RECEIPTS);
    // The state says that the press was about another sum than the receipt.
    let during = String::from_utf8(read(&p, BEFORE)).unwrap();
    let (label, line) = during.split_once('\n').unwrap();
    let other = line.replace("{\\\"came\\\":400000}", "{\\\"came\\\":500000}");
    assert_ne!(other, line);
    let other = other.trim_end();
    let mut label: Value = serde_json::from_str(label).unwrap();
    label["sha256"] = json!(reeve_receipts::sha256_hex(other.as_bytes()));
    start_with(&mut p, format!("{label}\n{other}\n").as_bytes(), &whole);
    p.tick();
    assert_eq!(read(&p, RECEIPTS), whole);
    assert_eq!(p.get("/status")["mode"], "running");
    assert_eq!(row(&p, "promise-1")["look"], true);
    assert_eq!(row(&p, "promise-1")["open"], 1_500_000);
}

fn row(p: &Program, id: &str) -> Value {
    let rows = p.get("/promises")["rows"].clone();
    rows.as_array().unwrap().iter().find(|r| r["id"] == id).unwrap().clone()
}

const LOOK: &str = "Money may have come in from them that is not written down. Look at this first.";

/// The state is older than the receipts and does not have the press. Nothing about money goes to
/// this person, the others are not held, and one press of the owner ends it.
#[test]
fn no_text_about_money_goes_to_somebody_whose_money_may_be_lost() {
    let mut p = business();
    p.post("/came-in", json!({"day": "2027-01-25", "came": []}));
    let made = |p: &Program, k: &str| p.call_post("/promise-text", json!({"person": k}));
    let (status, ready) = made(&p, "K01");
    assert_eq!(status, 200, "{ready}");
    let old = read(&p, STATE);
    p.post("/promises/promise-1", json!({"came": 400_000}));
    let receipts = read(&p, RECEIPTS);
    start_with(&mut p, &old, &receipts);
    p.tick();
    let words = |answer: &(u16, Value)| answer.1["error"]["message"].as_str().unwrap_or("").to_string();
    for _ in 0..2 {
        assert_eq!(row(&p, "promise-1")["look"], true);
        assert_eq!(row(&p, "promise-1")["waits"], LOOK);
        assert_eq!(row(&p, "promise-2")["look"], Value::Null);
        let view = p.get("/promises");
        let texts = view["texts"]["people"].as_array().unwrap();
        assert!(!texts.contains(&json!("K01")) && texts.contains(&json!("K02")), "{view}");
        // No new text, and the one that was ready is not opened.
        assert_eq!(words(&made(&p, "K01")), LOOK);
        let open = format!("/hand/{}/open", ready["id"].as_str().unwrap());
        assert_eq!(words(&p.call_post(&open, json!({"again": false}))), LOOK);
        assert!(p.get("/home").to_string().contains("Rina Contoh"));
        // Also after another start.
        p.restart();
        p.tick();
    }
    assert_eq!(made(&p, "K02").0, 200);
    // The owner writes it down and says that the list is right.
    p.post("/promises/promise-1", json!({"came": 400_000}));
    assert_eq!(words(&made(&p, "K01")), LOOK, "the owner has not said it yet");
    p.post("/promises/promise-1", json!({"looked": true}));
    assert_eq!(p.call_post("/promises/promise-1", json!({"looked": true})).0, 409);
    assert_eq!(row(&p, "promise-1")["look"], Value::Null);
    let text = made(&p, "K01");
    assert_eq!(text.0, 200, "{}", text.1);
    assert!(text.1["text"].as_str().unwrap().contains("Rp1.100.000") || text.1["text"].as_str().unwrap().contains("Rp1,100,000"));
}

/// An approved reminder of a rent asks the people list, and is held there too.
#[test]
fn an_approved_reminder_waits_as_well() {
    let mut p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000), ("Budi Contoh", 1, 1_250_000)]);
    // From the first day of the month the rent of February stands on the list.
    while p.get("/promises")["rows"].as_array().unwrap().is_empty() {
        p.post("/practice/skip", json!({"to": "day"}));
        for card in p.open() {
            p.decide(&card, json!({"answer": "dont_send"}));
        }
    }
    let rent = p.get("/promises")["rows"][0].clone();
    let old = read(&p, STATE);
    p.post(&format!("/promises/{}", rent["id"].as_str().unwrap()), json!({"came": 100_000}));
    let receipts = read(&p, RECEIPTS);
    start_with(&mut p, &old, &receipts);
    p.tick();
    let state = memory(&read(&p, STATE));
    let person = state["people"].as_array().unwrap().iter();
    let mut person = person.filter(|w| w["alias"] == rent["person"]);
    let held = &person.next().unwrap()["held"];
    assert!(held.as_array().unwrap().contains(&rent["due"]), "{held}");
}
