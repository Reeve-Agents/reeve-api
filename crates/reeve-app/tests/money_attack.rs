//! T-VF-975: money in the whole increment, attacked: supplier bills, pay, the month page and money
//! that came in for what people owe. The tests that run hold today. Each ignored one is a fault
//! found: it says what is wrong, fails now, and runs again once it is fixed. All names, numbers and
//! amounts are invented.

mod common;

use common::{Program, CODE};
use reeve_app::api::Tongue;
use reeve_app::web::Method;
use reeve_receipts::sha256_hex;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

/// Sunday 28 March 2027, 09:00 in Jakarta.
const DAY28: u64 = 1_806_199_200;
/// Friday 31 December 2027, 23:59:59 in Jakarta.
const LAST_SECOND_OF_2027: u64 = 1_830_272_399;
const MOST: u64 = 100_000_000_000;
const BILL: &str = "Supplier: Toko Makmur\nNumber: M-1\nDate: 2027-03-20\nDue: 2027-03-30\nFlour; 4 sack; 250.000";
const OWED: &str = "Sari Contoh, foto nikah, 1.500.000, 27";
const OTHER_CODE: &str = "739146";

/// A bill of Rp1,000,000, somebody on the pay list and somebody who owes Rp1,500,000.
fn shop() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(DAY28, Ordering::SeqCst);
    p.post("/lists/pay", json!({"name": "Dewi", "number": 2_000_000}));
    p.post("/bills", json!({ "text": BILL }));
    p.post(
        "/promise-lines",
        json!({"text": OWED, "kind": "service", "add": true}),
    );
    p
}

fn state(p: &Program) -> Value {
    let text = std::fs::read_to_string(p.folder.join("state.json")).unwrap();
    serde_json::from_str(text.lines().nth(1).unwrap()).unwrap()
}

fn receipts(p: &Program) -> Vec<Value> {
    let text = std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap();
    text.lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn field<'a>(entry: &'a Value, name: &str) -> Option<&'a str> {
    let direct = entry.get(name).and_then(Value::as_str);
    direct.or_else(|| {
        let inner = entry.as_object()?.values();
        inner
            .filter(|v| v.is_object())
            .find_map(|v| field(v, name))
    })
}

/// How many receipts name this action.
fn done(p: &Program, action: &str) -> usize {
    let all = receipts(p);
    all.iter()
        .filter(|e| field(e, "action") == Some(action))
        .count()
}

/// A receipt of this action whose hash is the hash of exactly these figures.
fn proven(all: &[Value], action: &str, figures: &str) -> bool {
    let hash = sha256_hex(figures.as_bytes());
    all.iter()
        .any(|e| field(e, "action") == Some(action) && field(e, "trace_hash") == Some(&hash))
}

fn bill_id(p: &Program) -> String {
    p.get("/bills")["bills"][0]["id"]
        .as_str()
        .unwrap()
        .to_string()
}

fn owed_id(p: &Program) -> String {
    p.get("/promises")["rows"][0]["id"]
        .as_str()
        .unwrap()
        .to_string()
}

fn pay_hash(p: &Program) -> Value {
    p.get("/pay/2027-03")["hash"].clone()
}

fn week_hash(p: &Program) -> Value {
    p.get("/bills/week")["list_hash"].clone()
}

fn figure(p: &Program, month: &str, part: &str) -> u64 {
    let page = p.get(&format!("/month/{month}"));
    let v = if page[part].is_object() {
        &page[part]["total"]
    } else {
        &page[part]
    };
    v.as_u64().unwrap_or_else(|| panic!("{part}: {page}"))
}

fn attention(p: &Program) -> String {
    p.get("/home")["attention"].to_string()
}

/// Many windows that press at the same time, each a press of its own.
fn at_once(p: &Program, path: &str, body: &Value, windows: usize) -> Vec<u16> {
    std::thread::scope(|s| {
        let all: Vec<_> = (0..windows)
            .map(|_| s.spawn(|| p.call_post(path, body.clone()).0))
            .collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    })
}

// ---- money never moves ----

/// The program writes down what the owner paid in their own bank app. It has no way to pay: the
/// only connection out of the app is the mail to a server on this computer (`one_gate.rs`).
#[test]
fn the_app_has_no_connection_of_its_own_to_anything() {
    let mut folders = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    let mut found = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let all = std::fs::read_to_string(&path).unwrap_or_default();
            let code = all.lines().filter(|l| !l.trim_start().starts_with("//"));
            let text: String = code.collect::<Vec<_>>().join("\n");
            for mark in [
                "TcpStream::connect",
                "UdpSocket",
                "UnixStream",
                "Command::new",
                "http_wire",
                "smtp_wire",
                "whatsapp_cloud",
                "owner_email",
                "erasure_holders",
                "reqwest",
            ] {
                if text.contains(mark) {
                    found.push(format!("{}: {mark}", path.display()));
                }
            }
        }
    }
    assert_eq!(found, Vec::<String>::new());
}

// ---- every yes needs the owner code ----

/// The presses that need the code, each with what is otherwise right.
fn yeses(p: &Program) -> Vec<(&'static str, Value)> {
    vec![
        ("/bills/week/approve", json!({"list_hash": week_hash(p)})),
        ("/pay/2027-03/approve", json!({"hash": pay_hash(p)})),
        ("/pay/2027-03/reopen", json!({})),
        ("/erase/K01", json!({})),
    ]
}

fn with(mut body: Value, code: Option<&str>) -> Value {
    if let Some(code) = code {
        body["owner_code"] = json!(code);
    }
    body
}

fn money_receipts(p: &Program) -> usize {
    ["week_approved", "pay_approved", "pay_reopened", "person_erased"]
        .iter()
        .map(|a| done(p, a))
        .sum()
}

#[test]
fn no_yes_without_the_right_code_also_after_five_wrong_ones_and_a_restart() {
    let mut p = shop();
    p.post(
        "/pay/2027-03/approve",
        json!({"hash": pay_hash(&p), "owner_code": CODE}),
    );
    let before = money_receipts(&p);
    for (path, body) in yeses(&p) {
        if path == "/erase/K01" {
            continue;
        }
        for code in [None, Some(""), Some("482916"), Some(" 482915"), Some("４８２９１５")] {
            let (status, said) = p.call_post(path, with(body.clone(), code));
            assert!(status == 403 || status == 429, "{path} {code:?}: {said}");
        }
        // Every wrong one counts: after five the right one waits too.
        for _ in 0..5 {
            p.call_post(path, with(body.clone(), Some("111222")));
        }
        let (status, said) = p.call_post(path, with(body.clone(), Some(CODE)));
        assert_eq!(status, 429, "{path}: {said}");
        p.restart();
        let (status, said) = p.call_post(path, with(body.clone(), Some(CODE)));
        assert_eq!(status, 429, "{path} after a restart: {said}");
        p.clock.fetch_add(301, Ordering::SeqCst);
    }
    assert_eq!(money_receipts(&p), before, "nothing was approved");
    assert_eq!(p.get("/bills/week")["approved"], false);
}

#[test]
fn a_code_that_was_replaced_says_yes_to_nothing() {
    let p = shop();
    let spot = std::env::temp_dir().join(format!("reeve-money-oldcode-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&spot);
    std::fs::create_dir_all(&spot).unwrap();
    p.post("/backup", json!({"folder": spot.to_string_lossy()}));
    let recovery = p.post("/backup", json!({"make_code": true}))["code"].clone();
    p.post("/backup", json!({"typed_back": recovery}));
    p.post(
        "/recover",
        json!({"recovery_code": recovery, "new_owner_code": OTHER_CODE}),
    );
    let _ = std::fs::remove_dir_all(&spot);
    let before = money_receipts(&p);
    for (path, body) in yeses(&p) {
        if path == "/erase/K01" || path == "/pay/2027-03/reopen" {
            continue;
        }
        let (status, said) = p.call_post(path, with(body, Some(CODE)));
        assert_eq!(status, 403, "{path}: {said}");
    }
    assert_eq!(money_receipts(&p), before);
    let week = json!({"list_hash": week_hash(&p), "owner_code": OTHER_CODE});
    p.post("/bills/week/approve", week);
    assert_eq!(done(&p, "week_approved"), 1);
}

#[test]
fn windows_that_guess_at_the_same_time_get_five_tries_between_them() {
    let p = shop();
    let wrong = json!({"hash": pay_hash(&p), "owner_code": "111222"});
    let answers = at_once(&p, "/pay/2027-03/approve", &wrong, 12);
    assert_eq!(answers.iter().filter(|s| **s == 403).count(), 4, "{answers:?}");
    assert_eq!(answers.iter().filter(|s| **s == 429).count(), 8, "{answers:?}");
}

// ---- once is once ----

#[test]
fn the_same_yes_or_mark_from_many_windows_is_one() {
    let p = shop();
    let week = json!({"list_hash": week_hash(&p), "owner_code": CODE});
    at_once(&p, "/bills/week/approve", &week, 8);
    assert_eq!(done(&p, "week_approved"), 1);
    let pay = json!({"hash": pay_hash(&p), "owner_code": CODE});
    at_once(&p, "/pay/2027-03/approve", &pay, 8);
    assert_eq!(done(&p, "pay_approved"), 1);
    let paid = at_once(&p, "/pay/2027-03/paid/pay-1", &json!({"paid": true}), 8);
    assert_eq!(paid.iter().filter(|s| **s == 200).count(), 1, "{paid:?}");
    assert_eq!(done(&p, "pay_paid"), 1);
    let whole = json!({"pay": 1_000_000});
    let bill = format!("/bills/{}", bill_id(&p));
    let full = at_once(&p, &bill, &whole, 8);
    assert_eq!(full.iter().filter(|s| **s == 200).count(), 1, "{full:?}");
    assert_eq!(done(&p, "bill_paid"), 1);
    let sugar = "Supplier: Toko Gula\nNumber: G-2\nDate: 2027-03-21\nDue: 2027-03-31\nSugar; 10 kg; 17.500";
    at_once(&p, "/bills", &json!({ "text": sugar }), 8);
    assert_eq!(p.get("/bills")["bills"].as_array().unwrap().len(), 2);
    assert_eq!(figure(&p, "2027-03", "went_out"), 3_000_000);
}

/// Four writes of money, each with where its figure shows: the part of the month page, and how
/// much one press adds there.
fn doubles(p: &Program) -> Vec<(String, Value, &'static str, u64)> {
    vec![
        (
            format!("/bills/{}", bill_id(p)),
            json!({"pay": 400_000}),
            "went_out_bills",
            400_000,
        ),
        (
            "/pay/advances".into(),
            json!({"person": "pay-1", "amount": 300_000, "reason": "Cash on the 28th"}),
            "went_out_advances",
            300_000,
        ),
        (
            "/month/2027-03/typed".into(),
            json!({"note": "Counter sales", "amount": 1_000_000, "day": "2027-03-27"}),
            "came_in",
            1_000_000,
        ),
        (
            format!("/promises/{}", owed_id(p)),
            json!({"came": 500_000}),
            "came_in",
            500_000,
        ),
    ]
}

/// A lost answer that is sent again is the same press: it says the same and writes nothing.
#[test]
fn the_same_press_sent_twice_counts_once() {
    let p = shop();
    for (path, body, part, one) in doubles(&p) {
        let before = figure(&p, "2027-03", part);
        let press = |body: Value| p.press(&path, Method::Post, &path, Tongue::En, body);
        let first = press(body.clone());
        let second = press(body.clone());
        assert_eq!(first.0, 200, "{path}: {}", first.1);
        assert_eq!(second.0, 200, "{path}: {}", second.1);
        assert_eq!(first.1["message"], second.1["message"], "{path}");
        assert_eq!(figure(&p, "2027-03", part), before + one, "{path}");
    }
}

/// A second window: the same money a moment later is asked about, and counts only when the owner
/// says it is other money.
#[test]
fn the_same_money_from_a_second_window_is_asked_about() {
    let p = shop();
    for (path, mut body, part, one) in doubles(&p) {
        let before = figure(&p, "2027-03", part);
        p.post(&path, body.clone());
        let (status, said) = p.call_post(&path, body.clone());
        assert_eq!((status, &said["error"]["ask"]), (422, &json!("again")), "{path}: {said}");
        assert_eq!(figure(&p, "2027-03", part), before + one, "{path}");
        body["again"] = json!(true);
        p.post(&path, body);
        assert_eq!(figure(&p, "2027-03", part), before + 2 * one, "{path}");
    }
}

// ---- a crash at every write ----

/// The program ends after the receipt and before the state: the state is put back as it was.
fn cut(p: &mut Program, path: &str, body: Value) {
    let before = std::fs::read(p.folder.join("state.json")).unwrap();
    p.post(path, body);
    p.off();
    std::fs::write(p.folder.join("state.json"), before).unwrap();
    let _ = std::fs::remove_file(p.folder.join("state.previous.json"));
    p.restart();
    p.tick();
}

/// Leads up to one write, and says which press it is.
type Ready = fn(&Program) -> (String, Value);

/// Every write of money, with the steps that lead up to it.
fn money_writes() -> Vec<(&'static str, &'static str, Ready)> {
    fn typed(p: &Program) {
        let line = json!({"note": "Counter sales", "amount": 70_000, "day": "2027-03-27"});
        p.post("/month/2027-03/typed", line);
    }
    fn yes(p: &Program) {
        let body = json!({"hash": pay_hash(p), "owner_code": CODE});
        p.post("/pay/2027-03/approve", body);
    }
    vec![
        ("a payment of a bill", "bills", |p| {
            (format!("/bills/{}", bill_id(p)), json!({"pay": 400_000}))
        }),
        ("a payment taken back", "bills", |p| {
            let bill = format!("/bills/{}", bill_id(p));
            p.post(&bill, json!({"pay": 400_000}));
            (bill, json!({"take_back": 1}))
        }),
        ("a bill taken off", "bills", |p| {
            (format!("/bills/{}", bill_id(p)), json!({"remove": true}))
        }),
        ("a yes to the week", "bills", |p| {
            let body = json!({"list_hash": week_hash(p), "owner_code": CODE});
            ("/bills/week/approve".into(), body)
        }),
        ("an advance", "the pay", |_| {
            let body = json!({"person": "pay-1", "amount": 300_000, "reason": "Cash on the 28th"});
            ("/pay/advances".into(), body)
        }),
        ("a yes to the pay", "the pay", |p| {
            let body = json!({"hash": pay_hash(p), "owner_code": CODE});
            ("/pay/2027-03/approve".into(), body)
        }),
        ("a yes taken back", "the pay", |p| {
            yes(p);
            ("/pay/2027-03/reopen".into(), json!({"owner_code": CODE}))
        }),
        ("a person paid", "the pay", |p| {
            yes(p);
            ("/pay/2027-03/paid/pay-1".into(), json!({"paid": true}))
        }),
        ("a typed line", "the month page", |_| {
            let line = json!({"note": "Counter sales", "amount": 70_000, "day": "2027-03-27"});
            ("/month/2027-03/typed".into(), line)
        }),
        ("a typed line changed", "the month page", |p| {
            typed(p);
            ("/month/2027-03/typed/1".into(), json!({"amount": 90_000}))
        }),
        ("a typed line removed", "the month page", |p| {
            typed(p);
            ("/month/2027-03/typed/1".into(), json!({"remove": true}))
        }),
    ]
}

/// The state never knows the step, the receipts do: the page is the page from before it, and the
/// owner is told which part to look at.
#[test]
fn a_crash_between_receipt_and_state_is_told_for_bills_pay_and_month() {
    for (name, part, ready) in money_writes() {
        let mut p = shop();
        let (path, body) = ready(&p);
        let was = p.get("/month/2027-03")["text"].clone();
        assert!(!attention(&p).contains("stopped in the middle"), "{name}");
        cut(&mut p, &path, body);
        assert_eq!(p.get("/status")["mode"], "running", "{name}");
        assert_eq!(p.get("/month/2027-03")["text"], was, "{name}");
        let told = attention(&p);
        let line = format!("last step(s) with {part}");
        assert!(told.contains(&line), "{name}: {told}");
    }
}

#[test]
#[ignore = "fault: money that came in is lost without a word when the program ends before the save"]
fn a_crash_between_receipt_and_state_is_told_for_money_that_came_in() {
    let mut p = shop();
    let owed = format!("/promises/{}", owed_id(&p));
    cut(&mut p, &owed, json!({"came": 500_000}));
    let row = p.get("/promises")["rows"][0].clone();
    assert!(
        row["open"] == 1_000_000 || attention(&p).contains("stopped in the middle"),
        "{row}"
    );
}

// ---- figures at the edges ----

#[test]
fn the_last_second_of_a_year_counts_in_that_year() {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(LAST_SECOND_OF_2027, Ordering::SeqCst);
    let bill = BILL.replace("2027-03-20", "2027-12-20").replace("2027-03-30", "2028-01-05");
    p.post("/bills", json!({ "text": bill }));
    let id = bill_id(&p);
    p.post(&format!("/bills/{id}"), json!({"pay": 1}));
    p.clock.fetch_add(1, Ordering::SeqCst);
    p.post(&format!("/bills/{id}"), json!({"pay": 2}));
    assert_eq!(figure(&p, "2027-12", "went_out"), 1);
    assert_eq!(figure(&p, "2028-01", "went_out"), 2);
    assert_eq!(figure(&p, "2027-12", "open_bills"), 999_999);
    assert_eq!(figure(&p, "2028-01", "open_bills"), 999_997);
}

#[test]
fn one_rupiah_the_largest_amount_and_three_hundred_of_it_add_up() {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(DAY28, Ordering::SeqCst);
    // `again`: the owner says each of these equal lines is other money.
    let line = |n: u64| json!({"note": "Edge", "amount": n, "day": "2027-03-27", "again": true});
    for n in [0, MOST + 1, u64::MAX] {
        let (status, said) = p.call_post("/month/2027-03/typed", line(n));
        assert_ne!(status, 200, "{n}: {said}");
    }
    p.post("/month/2027-03/typed", line(1));
    for _ in 0..299 {
        p.post("/month/2027-03/typed", line(MOST));
    }
    let (status, said) = p.call_post("/month/2027-03/typed", line(1));
    assert_ne!(status, 200, "the 301st: {said}");
    assert_eq!(figure(&p, "2027-03", "came_in"), 299 * MOST + 1);
    assert_eq!(figure(&p, "2027-03", "left"), 299 * MOST + 1);
    let page = p.get("/month/2027-03");
    assert_eq!(page["left_text"], "Rp29,900,000,000,001");
}

#[test]
fn a_clock_that_goes_back_pays_nothing_twice_and_stays_running() {
    let p = shop();
    let bill = format!("/bills/{}", bill_id(&p));
    p.post(&bill, json!({"pay": 400_000}));
    p.clock.fetch_sub(40 * 86_400, Ordering::SeqCst);
    p.tick();
    let (status, said) = p.call_post(&bill, json!({"pay": 700_000}));
    assert_ne!(status, 200, "more than is open: {said}");
    p.post(&bill, json!({"pay": 600_000}));
    assert_eq!(p.get("/status")["mode"], "running");
    let both = figure(&p, "2027-03", "went_out_bills") + figure(&p, "2027-02", "went_out_bills");
    assert_eq!(both, 1_000_000);
}

#[test]
#[ignore = "fault: the pay takes and approves a 61st person, the plan says at most 60"]
fn a_pay_month_has_at_most_sixty_people() {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(DAY28, Ordering::SeqCst);
    for n in 0..61 {
        p.call_post("/lists/pay", json!({"name": format!("Orang {n}"), "number": 1}));
    }
    let body = json!({"hash": pay_hash(&p), "owner_code": CODE});
    let (status, said) = p.call_post("/pay/2027-03/approve", body);
    let people = p.get("/pay/2027-03")["people"].as_array().unwrap().len();
    assert!(people <= 60 || status != 200, "{people}: {said}");
}

#[test]
fn a_later_change_of_an_amount_leaves_a_past_month_as_it_was() {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(DAY28, Ordering::SeqCst);
    p.add("Sari Contoh", 1, 1_500_000);
    p.post("/people/K01", json!({"paid": true}));
    assert_eq!(figure(&p, "2027-03", "came_in"), 1_500_000);
    p.post("/people/K01", json!({"amount": 1_800_000, "seen": true}));
    assert_eq!(figure(&p, "2027-03", "came_in"), 1_500_000);
}

// ---- the month, a second time ----

/// Each money item in the state has its receipt with the hash of exactly its figures.
fn receipts_prove_the_state(p: &Program, story: u64) {
    let (state, all) = (state(p), receipts(p));
    let day = |v: &Value| {
        format!(
            "{:04}-{:02}-{:02}",
            v["year"].as_u64().unwrap(),
            v["month"].as_u64().unwrap(),
            v["day"].as_u64().unwrap()
        )
    };
    let mut payments = 0;
    for bill in state["bills"]["bills"].as_array().unwrap() {
        let (id, code) = (
            bill["id"].as_str().unwrap(),
            bill["supplier_code"].as_str().unwrap(),
        );
        let total: i64 = p.get("/bills")["bills"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["id"] == id)
            .unwrap()["total"]
            .as_i64()
            .unwrap();
        let mut open = total;
        for pay in bill["payments"].as_array().unwrap() {
            let amount = pay["amount"].as_i64().unwrap();
            let n = pay["id"].as_u64().unwrap();
            let figures = format!("{id}|{code}|{n}|{amount}|{}", open - amount);
            assert!(proven(&all, "bill_paid", &figures), "{story}: {figures}");
            if pay["taken_back"] != true {
                open -= amount;
            }
            payments += 1;
        }
    }
    assert_eq!(done(p, "bill_paid"), payments, "{story}");
    for a in state["pay"]["advances"].as_array().unwrap() {
        let figures = format!(
            "advance|{}|{}|{}|{}",
            a["id"],
            a["person"].as_str().unwrap(),
            a["amount"],
            day(&a["day"])
        );
        assert!(proven(&all, "advance_given", &figures), "{story}: {figures}");
    }
    let advances = state["pay"]["advances"].as_array().unwrap().len();
    assert_eq!(done(p, "advance_given"), advances, "{story}");
    for month in state["pay"]["months"].as_array().unwrap() {
        for mark in month["paid"].as_array().unwrap() {
            let figures = format!(
                "{}|{}|{}",
                month["month"].as_str().unwrap(),
                mark[0].as_str().unwrap(),
                month["version"]
            );
            assert!(proven(&all, "pay_paid", &figures), "{story}: {figures}");
        }
    }
}

/// `scripts/checks/month-page.py` invents 200 months and works each page out from the rules of the
/// plan. The same presses go to the program, and every figure must be the same.
#[test]
fn two_hundred_months_add_up_a_second_time() {
    let stories = include_str!("data/month-pages.jsonl");
    let mut count = 0;
    for line in stories.lines() {
        let story: Value = serde_json::from_str(line).unwrap();
        let n = story["story"].as_u64().unwrap();
        let p = Program::new(false);
        p.clock
            .store(story["start"].as_u64().unwrap(), Ordering::SeqCst);
        p.set_up();
        let mut ids: BTreeMap<String, String> = BTreeMap::new();
        for op in story["ops"].as_array().unwrap() {
            p.clock.store(op[0].as_u64().unwrap(), Ordering::SeqCst);
            let mut path = op[1].as_str().unwrap().to_string();
            let mut body = op[2].clone();
            if path == "approve" {
                let month = body["month"].as_str().unwrap().to_string();
                let hash = p.get(&format!("/pay/{month}"))["hash"].clone();
                path = format!("/pay/{month}/approve");
                body = json!({"hash": hash, "owner_code": CODE});
            }
            for (name, id) in &ids {
                path = path.replace(&format!("{{{name}}}"), id);
            }
            let (mut status, mut said) = p.call_post(&path, body.clone());
            if said["error"]["ask"] == "again" {
                // The generator means two presses: it is other money.
                body["again"] = json!(true);
                (status, said) = p.call_post(&path, body);
            }
            assert_eq!(status, 200, "story {n}: {path} {said}");
            if let Some(name) = op[3].as_str() {
                let id = said["id"].as_str().unwrap_or_else(|| panic!("{n}: {said}"));
                ids.insert(name.into(), id.into());
            }
        }
        for (month, expect) in story["expect"].as_object().unwrap() {
            let page = p.get(&format!("/month/{month}"));
            for (part, want) in expect.as_object().unwrap() {
                let got = if page[part].is_object() {
                    &page[part]["total"]
                } else {
                    &page[part]
                };
                assert_eq!(got, want, "story {n}, {month}, {part}: {page}");
            }
        }
        receipts_prove_the_state(&p, n);
        count += 1;
    }
    assert_eq!(count, 200);
}
