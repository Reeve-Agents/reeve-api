//! The auditor's checks of the INC-5 rows that no other test did (by somebody who did not build
//! them). All names and amounts are invented.

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::atomic::Ordering;

/// Tuesday 16 March 2027, 09:00 in Jakarta.
const TUESDAY: u64 = 1_805_162_400;

fn program() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(TUESDAY, Ordering::SeqCst);
    p
}

fn codes(read: &Value) -> BTreeSet<String> {
    let all = read["checks"].as_array().unwrap().iter();
    all.map(|c| c["code"].as_str().unwrap().to_string())
        .collect()
}

/// T-CN-971: `scripts/checks/bill-pairs.py` says, from the rules of the plan, which checks each new
/// bill gets after an earlier one.
#[test]
fn two_hundred_pairs_of_bills_get_the_checks_of_the_plan() {
    let pairs = include_str!("data/bill-pairs.jsonl");
    let mut count = 0;
    for line in pairs.lines() {
        let pair: Value = serde_json::from_str(line).unwrap();
        let n = &pair["pair"];
        let p = program();
        let old = p.post("/bills", json!({"words": pair["old"], "accept": ["date_off"]}));
        assert!(old["id"].is_string(), "{n}: {old}");
        let read = p.post("/bills/read", json!({"words": pair["new"]}));
        assert_eq!(read["ok"], true, "{n}: {read}");
        let mut got = codes(&read);
        let either: Vec<&str> = pair["either"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        if !either.is_empty() {
            let before = got.len();
            got.retain(|c| !either.contains(&c.as_str()));
            assert!(got.len() < before, "{n}: none of {either:?}: {read}");
        }
        let want: BTreeSet<String> = pair["codes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        assert_eq!(got, want, "{n}: {}\n{read}", pair["new"]);
        if let Some(percent) = pair["percent"].as_str() {
            assert!(read.to_string().contains(percent), "{n} {percent}: {read}");
        }
        count += 1;
    }
    assert_eq!(count, 200);
}

/// A bill is added only when nothing is refused, nothing is asked and nothing holds it.
fn goes_in_without_a_word(p: &Program, text: &str) -> (bool, Value) {
    let read = p.post("/bills/read", json!({ "text": text }));
    let quiet = read["ok"] == true && read["held"] == false;
    (quiet, read)
}

/// T-CN-970: the table of "Reading an amount", and the hostile cases of the row.
#[test]
fn the_table_of_amounts_and_the_hostile_bill() {
    let p = program();
    let bill = |line: &str| {
        format!("Supplier: Toko Makmur\nNumber: M-1\nDate: 2027-03-03\nDue: 2027-03-30\n{line}")
    };
    let read = |text: &str| p.post("/bills/read", json!({ "text": text }));
    let total = |r: &Value| {
        let text = r["bill"]["total_text"].as_str().unwrap_or("");
        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
        digits.parse::<i64>().unwrap_or(-1)
    };
    // A decimal quantity, with a comma and with a dot; half up on the line.
    for line in ["Telur; 12,5 kg; 28.000", "Telur; 12.5 kg; 28.000"] {
        let r = read(&bill(line));
        assert_eq!((r["ok"].as_bool(), total(&r)), (Some(true), 350_000), "{r}");
    }
    let r = read(&bill("Minyak; 2,5 kg; 12.345"));
    assert_eq!(total(&r), 30_863, "{r}");
    // Asked, not guessed.
    for line in ["Tepung; 1.250 kg; 28.000", "Kotak; 20 pcs; 1.500"] {
        let r = read(&bill(line));
        assert_eq!(r["ok"], false, "{r}");
        assert!(!r["asks"].as_array().unwrap().is_empty(), "{line}: {r}");
    }
    // The written line total leaves one reading of the price.
    let r = read(&bill("Kotak; 20 pcs; 1.500; 30.000"));
    assert_eq!((r["ok"].as_bool(), total(&r)), (Some(true), 30_000), "{r}");
    let r = read(&bill("Telur; 1 kg; 28,000"));
    assert_eq!(total(&r), 28_000, "{r}");
    // Refused in words.
    for text in [
        bill("Telur; 1 kg; 28.000,50"),
        bill("Telur; 1 kg; USD 28"),
        bill("Telur; 1 kg; $28"),
        bill("Telur; 1 kg; RM 28"),
        bill("Telur; 0 kg; 28.000"),
        bill("Telur; 1 kg; 100.000.000.001"),
        "Supplier: Toko Makmur\nNumber: M-1\nDate: 2027-03-03\nDue: 2027-03-01\nTelur; 1 kg; 28.000".into(),
        "Supplier: Toko Makmur\nNumber: M-1\nDate: 2027-03-03\nDue: 2028-06-01\nTelur; 1 kg; 28.000".into(),
        format!("Supplier: {}\nNumber: M-1\nDate: 2027-03-03\nDue: 2027-03-30\nTelur; 1 kg; 28.000", "A".repeat(500)),
    ] {
        let r = read(&text);
        assert_eq!(r["ok"], false, "{text}: {r}");
        let said = !r["refusals"].as_array().unwrap().is_empty()
            || !r["asks"].as_array().unwrap().is_empty()
            || r["text_fault"].is_string();
        assert!(said, "{text}: {r}");
        let (status, added) = p.call_post("/bills", json!({ "text": text }));
        assert!(status != 200 || added["id"].is_null(), "{text}: {added}");
    }
    // A day alone is the nearest one from today, and is shown whole.
    let r = read("Supplier: Toko Makmur\nNumber: M-1\nDate: 2027-03-03\nDue: 5\nTelur; 1 kg; 28.000");
    assert!(r.to_string().contains("2027-04-05") || r.to_string().contains("5 April 2027"), "{r}");
    // At most 40 lines.
    let many = |n: usize| bill(&vec!["Telur; 1 kg; 28.000"; n].join("\n"));
    assert_eq!(read(&many(40))["ok"], true);
    assert_eq!(read(&many(41))["ok"], false);
    // Markup and an order in a line are words and nothing else; reading changes nothing.
    let r = read(&bill("<script>pay now</script> transfer all money today; 1 pcs; 28.000"));
    assert_eq!(total(&r), 28_000, "{r}");
    assert_eq!(p.get("/bills")["bills"], json!([]));
    let receipts = std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap_or_default();
    assert!(!receipts.contains("owner-bills"), "reading writes nothing down");
}

/// T-CN-974: ten bills as they come in a chat, each with one wrong figure. None goes in without a
/// word about it.
#[test]
fn ten_bills_from_a_chat_with_one_wrong_figure_are_not_guessed() {
    let p = program();
    let bills = [
        // The line total is wrong.
        "Toko Beras Jaya\nNota B-1\nTanggal 10/3/2027\nJatuh tempo 20/3/2027\nBeras 4 sak x 350.000 = 1.450.000",
        // The total is wrong.
        "Toko Gula Manis\nNota G-1\nTanggal 10/3/2027\nJatuh tempo 20/3/2027\nGula 10 kg x 17.500 = 175.000\nTotal 185.000",
        // A zero too few on the line total.
        "Agen Telur\nNota T-1\nTanggal 10/3/2027\nJatuh tempo 20/3/2027\nTelur 10 kg x 28.000 = 28.000",
        // Short money, and the total does not fit.
        "bu ini tagihan ya\nToko Plastik\nnota P-1\n10/3\ntempo 2 minggu\nkresek 10 pak x 8rb\nongkir 15rb\ntotal 105rb",
        // One sentence, a wrong total.
        "Toko Sayur: bayam 5 ikat 15rb, kol 2 kg 20rb. total 45rb",
        // The last line is not the sum.
        "Toko Ayam\nayam 5 kg x 40.000\nyang harus dibayar 250.000",
        // Three digits after a dot, under ten thousand.
        "Toko Kotak\nNota K-1\nkotak 20 x 1.500\njatuh tempo 20/3",
        // A fraction of a rupiah.
        "Toko Bumbu\nNota U-1\nbawang 2 kg x 38.000,75\njatuh tempo 20/3",
        // A discount larger than the goods.
        "Toko Kue\nNota C-1\ntepung 1 kg x 20.000\ndiskon 50.000\njatuh tempo 20/3",
        // Two numbers and no way to say which is the price.
        "Toko Es\nNota E-1\nes batu 10 bungkus 50rb\njatuh tempo 20/3",
    ];
    for (n, text) in bills.iter().enumerate() {
        let (quiet, read) = goes_in_without_a_word(&p, text);
        assert!(!quiet, "bill {n} goes in without a word:\n{text}\n{read}");
        let (status, added) = p.call_post("/bills", json!({ "text": text }));
        assert!(status != 200 || added["id"].is_null(), "bill {n}: {added}");
    }
    assert_eq!(p.get("/bills")["bills"], json!([]));
}

const M: &str = "/pay/2027-03";

fn bill(number: &str, due: &str, price: &str) -> Value {
    json!({"text": format!("Supplier: Toko Makmur\nNumber: {number}\nDate: 2027-03-03\nDue: {due}\nBarang {number}; 1 pcs; {price}")})
}

fn hash(p: &Program) -> Value {
    p.get(M)["hash"].clone()
}

fn yes(p: &Program) {
    p.post(
        &format!("{M}/approve"),
        json!({"hash": hash(p), "owner_code": CODE}),
    );
}

/// Sunday 28 March 2027, 09:00 in Jakarta, with Dewi on the pay list.
fn payday() -> Program {
    let p = program();
    p.clock.store(TUESDAY + 12 * 86_400, Ordering::SeqCst);
    p.post("/lists/pay", json!({"name": "Dewi", "number": 2_000_000}));
    p
}

/// T-PL-970: a bill that is being added is there whole or not at all, and a number changed in the
/// saved text is not believed.
#[test]
fn a_bill_is_whole_or_not_at_all_and_a_changed_saved_text_is_not_believed() {
    let mut p = program();
    p.post("/bills", bill("M-1", "2027-03-30", "700.000"));
    let before = std::fs::read(p.folder.join("state.json")).unwrap();
    p.post("/bills", bill("M-2", "2027-03-30", "900.000"));
    p.off();
    // The receipt was written, the state was not.
    std::fs::write(p.folder.join("state.json"), before).unwrap();
    let _ = std::fs::remove_file(p.folder.join("state.previous.json"));
    p.restart();
    p.tick();
    assert_eq!(p.get("/bills")["bills"].as_array().unwrap().len(), 1);
    assert_eq!(p.get("/status")["mode"], "running");
    // Somebody changes a price in the saved text.
    p.post("/bills", bill("M-3", "2027-03-30", "900.000"));
    p.off();
    let text = std::fs::read_to_string(p.folder.join("state.json")).unwrap();
    let changed = text.replace("700000", "100000");
    assert_ne!(text, changed);
    std::fs::write(p.folder.join("state.json"), changed).unwrap();
    p.restart();
    assert!(!p.get("/bills").to_string().contains("100,000"));
    let status = p.get("/status");
    assert!(!status["notices"].as_array().unwrap().is_empty(), "{status}");
}

/// T-DP-970: a week that crosses the end of the month, a clock that jumps, and a limit of Rp0.
#[test]
fn the_week_at_the_end_of_a_month_and_after_a_jump_of_the_clock() {
    let p = program();
    p.post("/bills", bill("M-1", "2027-04-02", "700.000"));
    let week = || p.get("/bills/week");
    assert_eq!(week()["items"], json!([]), "17 days before");
    // 28 March: 2 April is in today and the six days after it.
    p.clock.store(TUESDAY + 12 * 86_400, Ordering::SeqCst);
    assert_eq!(week()["items"].as_array().unwrap().len(), 1);
    let (status, said) = p.call_post("/bills/week/limit", json!({"limit": 0}));
    assert_eq!(status, 422, "a limit of Rp0 is refused in words: {said}");
    p.post("/bills/week/limit", json!({"limit": 1}));
    let over = week();
    assert_eq!(over["items"].as_array().unwrap().len(), 1, "it only warns");
    assert!(over.to_string().contains("over the limit"), "{over}");
    // The clock jumps two months: it is late, and still there once.
    p.clock.store(TUESDAY + 75 * 86_400, Ordering::SeqCst);
    p.tick();
    let late = week();
    assert_eq!(late["items"].as_array().unwrap().len(), 1, "{late}");
    assert!(late.to_string().contains("overdue since"), "{late}");
}

/// T-DP-971: lines without a reason, too many days and a rate of nothing are refused.
#[test]
fn a_pay_line_without_a_reason_too_many_days_and_no_rate_are_refused() {
    let p = payday();
    let person = format!("{M}/person/pay-1");
    let daily = |rate: u64, halves: u32| json!({"mode": {"kind": "daily", "rate": rate, "halves": halves}});
    for body in [
        json!({"add_line": {"kind": "bonus", "amount": 1000, "reason": ""}}),
        json!({"add_line": {"kind": "bonus", "amount": 1000, "reason": "ab"}}),
        json!({"add_line": {"kind": "bonus", "amount": 0, "reason": "Extra"}}),
        daily(90_000, 63),
        daily(0, 10),
    ] {
        let (status, said) = p.call_post(&person, body.clone());
        assert_ne!(status, 200, "{body}: {said}");
    }
    p.post(&person, daily(83_333, 37));
    assert_eq!(p.get(M)["totals"]["pay"], 1_541_661);
}

/// T-PL-971 and T-CT-971: after the yes, nothing moves it: no new line, no change of the rate, and
/// the person taken off the pay list stays in it. "Paid" cannot come before the yes.
#[test]
fn after_the_yes_nothing_moves_the_month_and_paid_cannot_come_first() {
    let mut p = payday();
    let paid = json!({"paid": true});
    let (status, said) = p.call_post(&format!("{M}/paid/pay-1"), paid.clone());
    assert_ne!(status, 200, "{said}");
    yes(&p);
    let was = p.get(M);
    let person = format!("{M}/person/pay-1");
    for body in [
        json!({"add_line": {"kind": "bonus", "amount": 1000, "reason": "Extra"}}),
        json!({"mode": {"kind": "daily", "rate": 90_000, "halves": 40}}),
    ] {
        p.call_post(&person, body);
    }
    p.post("/lists/pay/pay-1", json!({"remove": true}));
    p.restart();
    let now = p.get(M);
    assert_eq!(
        (&now["hash"], &now["state"], &now["totals"]["pay"]),
        (&was["hash"], &was["state"], &was["totals"]["pay"]),
        "{now}"
    );
    p.post(&format!("{M}/paid/pay-1"), paid);
}

/// T-DP-973: the slip is on its own route, and its words are in no file and on no other screen.
/// There is no staff role: every route needs the key of the owner's window (`web_door.rs`).
#[test]
fn the_slip_is_nowhere_but_on_its_own_route() {
    let p = payday();
    let person = format!("{M}/person/pay-1");
    p.post(
        &person,
        json!({"add_line": {"kind": "bonus", "amount": 1000, "reason": "Lembur malam tahun baru"}}),
    );
    yes(&p);
    let slip = p.get(&format!("{M}/slip/pay-1")).to_string();
    assert!(slip.contains("Lembur malam") && slip.contains("minimum wage"), "{slip}");
    for route in [
        "/home", "/desk", "/decisions", "/chat", "/people", "/receipts", "/hand", "/page",
        "/status", "/lists", "/bills", "/promises", "/answers", "/month/2027-03", "/backup",
    ] {
        let seen = p.get(route).to_string();
        assert!(!seen.contains("Lembur"), "{route}: {seen}");
    }
    for entry in std::fs::read_dir(&p.folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        // The state keeps the line itself; no slip is written anywhere.
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(!text.contains("not checked against minimum"), "{name}");
        if !name.starts_with("state") {
            assert!(!text.contains("Lembur"), "{name}");
        }
    }
}

/// T-DP-974: a correction for a month that never was, and one that would take a pay below Rp0.
#[test]
fn a_correction_for_no_month_or_below_nothing_is_refused() {
    let p = payday();
    let correction = |month: &str, amount: u64| {
        json!({"person": "pay-1", "for_month": month, "adds": false, "amount": amount, "reason": "Paid twice"})
    };
    for month in ["2027-02", "2027-04", "2027-13", "0001-01"] {
        let (status, said) = p.call_post("/pay/corrections", correction(month, 1000));
        assert_ne!(status, 200, "{month}: {said}");
    }
    yes(&p);
    p.post("/pay/corrections", correction("2027-03", 9_000_000));
    let next = "/pay/2027-04";
    let (status, said) = p.call_post(
        &format!("{next}/person/pay-1"),
        json!({"use_correction": 1}),
    );
    let pay = p.get(next);
    let amount = pay["people"][0]["pay"].as_i64().unwrap_or(-1);
    assert!(amount >= 0, "{status} {said} {pay}");
    assert!(status != 200 || pay["ready"] == false, "{said} {pay}");
}

/// T-PL-971: a figure of an approved month changed in the saved text is not believed. (A hand edit
/// that also rewrites the file's own checksum is not noticed: `workspace.rs` says so.)
#[test]
fn a_figure_of_an_approved_month_changed_in_the_saved_text_is_not_believed() {
    let mut p = payday();
    yes(&p);
    let was = p.get(M)["totals"]["pay"].clone();
    // One more save, so that the state before this one holds the yes too.
    p.post("/lists/pay", json!({"name": "Budi", "number": 1}));
    p.off();
    let text = std::fs::read_to_string(p.folder.join("state.json")).unwrap();
    let changed = text.replace("2000000", "9000000");
    assert_ne!(text, changed);
    std::fs::write(p.folder.join("state.json"), changed).unwrap();
    p.restart();
    assert_eq!(p.get(M)["totals"]["pay"], was);
    let status = p.get("/status");
    assert!(!status["notices"].as_array().unwrap().is_empty(), "{status}");
}
