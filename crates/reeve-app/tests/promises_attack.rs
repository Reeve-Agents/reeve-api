//! T-VF-751: the first step of INC-10, "money that is not in yet", attacked by somebody who did not
//! build it. Each test fails when a rule is broken on purpose
//! (`docs/06-design/delivery/INC-10-planted-defects.jsonl`). The last one presses 10,000 random
//! orders and never may get a link for somebody who has paid. All names are invented.
//!
//! The second half attacks the same text by email (T-CN-751): one text for a person, a mail server
//! that is late or cuts the line, addresses that try to add a header or a receiver.

mod common;

use common::{Program, CODE};
use reeve_app::api::Tongue;
use reeve_app::chat::Channel;
use reeve_app::core::{Core, Options};
use reeve_app::tell::Rules;
use reeve_connectors::fake_smtp::{FakeSmtpServer, SmtpBehavior};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

const HOUR: u64 = 3_600;
const DAY: u64 = 24 * HOUR;
/// Monday 1 March 2027, 09:00 in Jakarta.
const FIRST: u64 = 1_803_866_400;

/// 1 March is day 1.
fn on_day(p: &Program, day: u64) {
    p.clock.store(FIRST + (day - 1) * DAY, Ordering::SeqCst);
    p.tick();
}

fn owes(p: &Program, lines: &str) {
    let n = lines.lines().count();
    let body = json!({"text": lines, "kind": "service", "add": true});
    let done = p.post("/promise-lines", body);
    assert_eq!(done["added"], n, "{done}");
}

fn may_write(p: &Program, people: &[&str]) {
    for (n, k) in people.iter().enumerate() {
        p.post(
            &format!("/people/{k}"),
            json!({"phone": format!("0812-0000-01{n:02}"), "seen": true}),
        );
        p.post(
            "/people-agreed",
            json!({"aliases": [k], "how": "contract", "words": null}),
        );
    }
}

/// K01 owes two things and K02 one, all due on 1 March. It is 4 March and nothing came.
fn program() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(FIRST, Ordering::SeqCst);
    owes(&p, "Rina Contoh, foto nikah, 1.500.000, 1\nBudi Contoh, sisa kursi trip, 350rb, 1\nRina Contoh, album, 400.000, 1");
    may_write(&p, &["K01", "K02"]);
    on_day(&p, 4);
    p
}

fn came_in(p: &Program, day: u64, came: &[&str]) {
    let body = json!({"day": format!("2027-03-{day:02}"), "came": came});
    p.post("/came-in", body);
}

fn text(p: &Program, person: &str) -> String {
    let made = p.post("/promise-text", json!({ "person": person }));
    made["id"].as_str().unwrap().into()
}

fn open(p: &Program, id: &str) -> (u16, Value) {
    p.call_post(&format!("/hand/{id}/open"), json!({"again": true}))
}

fn say(p: &Program, id: &str, answer: &str) {
    p.post(&format!("/hand/{id}/answer"), json!({ "answer": answer }));
}

fn send(p: &Program, person: &str) -> String {
    let id = text(p, person);
    assert_eq!(open(p, &id).0, 200);
    say(p, &id, "sent");
    id
}

fn came(p: &Program, promise: &str, amount: u64) {
    p.post(&format!("/promises/{promise}"), json!({ "came": amount }));
}

fn row(p: &Program, id: &str) -> Value {
    let view = p.get("/promises");
    let rows = view["rows"].as_array().unwrap().iter();
    rows.chain(view["closed"].as_array().unwrap())
        .find(|r| r["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no row {id}"))
}

fn ready_for(p: &Program) -> Value {
    p.get("/promises")["texts"]["people"].clone()
}

fn after(p: &Program) -> Value {
    p.get("/came-after")
}

#[test]
fn money_counts_on_day_14_after_a_text_and_not_on_day_15() {
    let p = program();
    came_in(&p, 4, &[]);
    send(&p, "K01");
    send(&p, "K02");
    on_day(&p, 18);
    came(&p, "promise-1", 1_500_000);
    on_day(&p, 19);
    came(&p, "promise-2", 350_000);
    let a = after(&p);
    assert_eq!(
        (&a["came"], &a["after"]),
        (&json!(1_850_000), &json!(1_500_000)),
        "{a}"
    );
}

#[test]
fn a_part_counts_once_with_two_texts_and_not_at_all_when_taken_back() {
    let p = program();
    came_in(&p, 4, &[]);
    send(&p, "K01");
    on_day(&p, 8);
    came_in(&p, 8, &[]);
    send(&p, "K01");
    came(&p, "promise-1", 200_000);
    came(&p, "promise-3", 100_000);
    p.post("/promises/promise-3", json!({"take_back": 1}));
    let a = after(&p);
    assert_eq!(
        (&a["came"], &a["after"]),
        (&json!(200_000), &json!(200_000)),
        "{a}"
    );
    assert_eq!(a["texts"]["sent"], 2);
}

#[test]
fn opened_is_not_sent() {
    let p = program();
    came_in(&p, 4, &[]);
    let id = text(&p, "K01");
    assert_eq!(open(&p, &id).0, 200);
    came(&p, "promise-1", 1_500_000);
    let a = after(&p);
    assert_eq!(
        (&a["texts"]["sent"], &a["texts"]["not_known"]),
        (&json!(0), &json!(1)),
        "{a}"
    );
    assert_eq!(a["after"], 0, "{a}");
}

#[test]
fn nothing_is_asked_on_the_due_day_itself() {
    let p = program();
    owes(&p, "Kopi Tiga, video, 500rb, 4");
    let view = p.get("/promises");
    let asked = view["ask"]["people"].as_array().unwrap().iter();
    assert!(asked.clone().all(|x| x["name"] != "Kopi Tiga"), "{view}");
    on_day(&p, 5);
    let view = p.get("/promises");
    let asked = view["ask"]["people"].as_array().unwrap();
    assert!(asked.iter().any(|x| x["name"] == "Kopi Tiga"), "{view}");
}

#[test]
fn a_promised_day_holds_until_it_is_over() {
    let p = program();
    p.post("/promises/promise-2", json!({"promised": "2027-03-06"}));
    for day in [4, 5, 6] {
        on_day(&p, day);
        came_in(&p, day, &[]);
        assert_eq!(ready_for(&p), json!(["K01"]), "day {day}");
        p.refused("/promise-text", json!({"person": "K02"}));
    }
    on_day(&p, 7);
    came_in(&p, 7, &[]);
    assert_eq!(ready_for(&p), json!(["K01", "K02"]));
}

#[test]
fn who_paid_is_asked_about_no_more_and_gets_no_text() {
    let p = program();
    came_in(&p, 4, &["K01"]);
    assert_eq!(ready_for(&p), json!(["K02"]));
    p.refused("/promise-text", json!({"person": "K01"}));
    on_day(&p, 5);
    let view = p.get("/promises");
    assert_eq!(view["ask"]["people"].as_array().unwrap().len(), 1, "{view}");
    assert!(view["rows"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["person"] != "K01"));
}

#[test]
fn no_text_before_todays_answer_and_an_old_question_is_not_answered() {
    let p = program();
    p.refused("/promise-text", json!({"person": "K02"}));
    p.refused("/came-in", json!({"day": "2027-03-03", "came": []}));
    came_in(&p, 4, &[]);
    p.refused("/came-in", json!({"day": "2027-03-04", "came": ["K02"]}));
    on_day(&p, 5);
    p.refused("/promise-text", json!({"person": "K02"}));
}

#[test]
fn a_text_made_before_money_came_opens_no_link() {
    let p = program();
    came_in(&p, 4, &[]);
    let (all, part) = (text(&p, "K02"), text(&p, "K01"));
    came(&p, "promise-2", 350_000);
    came(&p, "promise-1", 100_000);
    for id in [all, part] {
        let (status, body) = open(&p, &id);
        assert_eq!(status, 422, "{body}");
        assert!(body["link"].is_null(), "{body}");
    }
}

#[test]
fn three_days_of_rest_hold_after_a_restart_and_after_a_new_number() {
    let mut p = program();
    came_in(&p, 4, &[]);
    let id = text(&p, "K01");
    assert_eq!(open(&p, &id).0, 200);
    p.restart();
    p.post(
        "/people/K01",
        json!({"phone": "0812-0000-0999", "seen": true}),
    );
    for day in [4, 5, 6] {
        on_day(&p, day);
        if day > 4 {
            came_in(&p, day, &[]);
        }
        let (status, why) = p.refused("/promise-text", json!({"person": "K01"}));
        assert!(
            why.contains("less than three days ago"),
            "day {day}: {status} {why}"
        );
        assert_eq!(ready_for(&p), json!(["K02"]), "day {day}");
    }
    on_day(&p, 7);
    came_in(&p, 7, &[]);
    text(&p, "K01");
}

#[test]
fn while_paused_nothing_is_asked_nothing_is_prepared_and_nothing_leaves() {
    let p = program();
    p.post("/pause", json!({"on": true}));
    let view = p.get("/promises");
    assert!(view["ask"].is_null(), "asked while paused: {view}");
    p.post("/pause", json!({"on": false, "owner_code": CODE}));
    came_in(&p, 4, &[]);
    let id = text(&p, "K01");
    p.post("/pause", json!({"on": true}));
    let (status, body) = open(&p, &id);
    assert_eq!(status, 422, "{body}");
    let (_, why) = p.refused("/promise-text", json!({"person": "K02"}));
    assert!(why.contains("prepares no message"), "{why}");
    assert_eq!(ready_for(&p), json!([]));
}

#[test]
fn what_is_disputed_or_let_go_is_in_no_text() {
    let p = program();
    came_in(&p, 4, &[]);
    p.post("/promises/promise-3", json!({"disputed": true}));
    p.post("/promises/promise-2", json!({"given_up": true}));
    p.refused("/promise-text", json!({"person": "K02"}));
    let made = p.post("/promise-text", json!({"person": "K01"}));
    let words = made["text"].as_str().unwrap();
    assert!(
        !words.contains("album") && !words.contains("400"),
        "{words}"
    );
    assert!(words.contains("1,500,000"), "{words}");
}

#[test]
fn own_words_with_another_amount_in_rupiah_are_held() {
    let p = program();
    came_in(&p, 4, &[]);
    for words in ["Please pay Rp9,999,999.", "Mohon transfer 2 juta."] {
        p.refused("/promise-text", json!({"person": "K02", "text": words}));
    }
    p.post(
        "/promise-text",
        json!({"person": "K02", "text": "Please pay Rp350,000."}),
    );
}

#[test]
fn no_receipt_has_a_name_or_what_it_is_for() {
    let p = program();
    came_in(&p, 4, &[]);
    send(&p, "K01");
    came(&p, "promise-1", 100_000);
    p.post("/promises/promise-3", json!({"disputed": true}));
    p.post("/promises/promise-2", json!({"promised": "2027-03-09"}));
    let receipts = std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap();
    let receipts = common::without_hashes(&receipts);
    for word in ["Rina", "Budi", "foto", "album", "kursi", "1500000", "0812"] {
        assert!(!receipts.contains(word), "{word}");
    }
}

#[test]
fn money_is_never_more_than_what_is_open_and_is_taken_back_only_in_ten_minutes() {
    let p = program();
    p.refused("/promises/promise-2", json!({"came": 350_001}));
    p.refused(
        "/promises/promise-2",
        json!({"came": 1, "came_on": "2027-03-05"}),
    );
    came(&p, "promise-2", 350_000);
    p.refused("/promises/promise-2", json!({"came": 1}));
    p.wait(601);
    p.refused("/promises/promise-2", json!({"take_back": 1}));
    assert_eq!(row(&p, "promise-2")["state"], "paid");
}

/// Sari pays a rent on the fifth. An approved reminder goes two days after it was due.
fn rent() -> Program {
    let p = Program::new(false);
    p.clock.store(FIRST, Ordering::SeqCst);
    p.set_up();
    p.add("Sari Contoh", 5, 1_000_000);
    p.post(
        "/people/K01",
        json!({"phone": "0812-0000-0201", "seen": true}),
    );
    let words = "remind my tenants two days after the rent was due";
    let told = p.post("/tell", json!({"words": words, "pasted": null}));
    let path = format!("/tell/{}", told["id"].as_str().unwrap());
    p.post(&path, json!({"this_is_it": true}));
    let card = p.only("approve_automation");
    p.decide(&card, json!({"answer": "approve", "owner_code": CODE}));
    p
}

fn run_day_of_the_reminder(p: &Program) {
    for half_hours in 0..30 {
        p.clock
            .store(FIRST + 6 * DAY + half_hours * HOUR / 2, Ordering::SeqCst);
        p.tick();
    }
}

#[test]
fn a_text_by_hand_and_the_approved_reminder_never_go_about_one_rent() {
    // Opened by hand the day before: the reminder leaves her out.
    let p = rent();
    on_day(&p, 6);
    came_in(&p, 6, &[]);
    let id = text(&p, "K01");
    assert_eq!(open(&p, &id).0, 200);
    run_day_of_the_reminder(&p);
    assert!(
        p.open().iter().all(|c| c["kind"] != "send_messages"),
        "{:?}",
        p.open()
    );
    // Only ready by hand, never opened: the reminder asks, and the text opens no link then.
    let p = rent();
    on_day(&p, 6);
    came_in(&p, 6, &[]);
    let id = text(&p, "K01");
    run_day_of_the_reminder(&p);
    p.only("send_messages");
    let (status, body) = open(&p, &id);
    assert_eq!(status, 422, "{body}");
    // With today's answer given or not needed, there is still no new text about it.
    p.call_post("/came-in", json!({"day": "2027-03-07", "came": []}));
    let (_, why) = p.refused("/promise-text", json!({"person": "K01"}));
    assert!(why.contains("approved reminder"), "{why}");
}

#[test]
fn many_texts_are_one_thing_on_the_desk_and_the_money_stays() {
    let p = program();
    owes(&p, "Kopi Tiga, video, 200rb, 1");
    p.post(
        "/people/K03",
        json!({"phone": "0812-0000-0199", "seen": true}),
    );
    p.post(
        "/people-agreed",
        json!({"aliases": ["K03"], "how": "said_so", "words": null}),
    );
    came_in(&p, 4, &[]);
    for k in ["K01", "K02", "K03"] {
        let id = text(&p, k);
        assert_eq!(open(&p, &id).0, 200);
    }
    // Two days later the three texts are one question, and they do not push the money away.
    let kinds = |desk: &Value| -> Vec<String> {
        let things = desk["things"].as_array().unwrap().iter();
        things.map(|t| t["kind"].as_str().unwrap().into()).collect()
    };
    on_day(&p, 6);
    let desk = p.get("/desk");
    assert_eq!(kinds(&desk), ["promises", "hand"], "{desk}");
    let title = desk["things"][1]["title"].as_str().unwrap();
    assert!(title.starts_with("3 messages"), "{desk}");
    let line = desk["things"][1]["line"].as_str().unwrap();
    for name in ["Rina", "Kopi Tiga"] {
        assert!(line.contains(name), "{desk}");
    }
    assert_eq!(desk["more"], 0, "{desk}");
    // After three days without an answer the desk asks no more, and the money is still there.
    on_day(&p, 8);
    let desk = p.get("/desk");
    assert_eq!(kinds(&desk), ["promises"], "{desk}");
}

// ---- 10,000 random orders of presses ----

struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn body<T: serde::de::DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

/// The core alone, in a folder of its own: no door and no second program.
struct Shop {
    core: Core,
    clock: Arc<AtomicU64>,
    folder: std::path::PathBuf,
}

impl Shop {
    fn new() -> Shop {
        let folder = Program::new_folder();
        let clock = Arc::new(AtomicU64::new(FIRST));
        let read = clock.clone();
        let mut core = Core::open(
            &folder,
            Options {
                practice: false,
                clock: Box::new(move || Some(read.load(Ordering::SeqCst))),
                proposer: Box::new(Rules),
                rounds: 2,
                channel: Channel::practice(),
            },
        )
        .unwrap();
        core.set_up(&body(
            json!({"business_name": "Kost Contoh", "language": "en", "owner_code": CODE}),
        ))
        .unwrap();
        Shop {
            core,
            clock,
            folder,
        }
    }

    fn now(&self) -> u64 {
        self.clock.load(Ordering::SeqCst)
    }

    fn today(&self) -> String {
        let day = reeve_control::schedule::wib_day(self.now()).0;
        day.to_string()
    }

    /// Somebody new who agreed, with one or two things that were due yesterday.
    fn person(&mut self, n: u64, r: &mut Random) -> String {
        let now = self.now();
        let due = reeve_control::schedule::wib_day(now - DAY).0.to_string();
        let new = json!({"name": format!("Orang {n} Contoh"), "what": "foto", "kind": "service", "amount": 100_000 + r.below(9) * 50_000, "due": due});
        let done = self.core.promise_add(&body(new), Tongue::En, now).unwrap();
        let who = done.person;
        let phone = format!("0812-{:04}-{:04}", n / 10_000, n % 10_000);
        let change =
            json!({"phone": phone, "seen": true, "agreed": {"how": "said_so", "words": null}});
        self.core.change_person(&who, &body(change), now).unwrap();
        if r.below(2) == 0 {
            let new = json!({"person": who, "what": "album", "kind": "service", "amount": 75_000, "due": due});
            self.core.promise_add(&body(new), Tongue::En, now).unwrap();
        }
        who
    }

    /// The ids of the things of one person, what is open of each, the parts that can still be
    /// taken back, and whether a text may name it: open, not disputed, and no named day ahead.
    fn things(&self, who: &str) -> Vec<(String, u64, Vec<u32>, bool)> {
        let today = self.today();
        let view = self.core.promises_view(Tongue::En);
        view.rows
            .iter()
            .chain(&view.closed)
            .filter(|row| row.person == who)
            .map(|row| {
                let parts = row.parts.iter().filter(|x| x.can_take_back).map(|x| x.id);
                let waits = row.promised.as_ref().is_some_and(|day| *day >= today);
                let may = row.state == reeve_app::api::PromiseState::Open && !waits;
                (row.id.clone(), row.open, parts.collect(), may)
            })
            .collect()
    }

    fn texts(&self, who: &str) -> Vec<(String, String)> {
        let all = self.core.hand_view(Tongue::En).messages;
        all.into_iter()
            .filter(|m| m.person == who)
            .map(|m| (m.id, m.text))
            .collect()
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// What the order did that must hold at every press that gives a link.
#[derive(Default)]
struct Seen {
    links: u32,
    paid_in_full: u32,
}

fn one_order(shop: &mut Shop, n: u64, r: &mut Random, seen: &mut Seen) {
    let who = shop.person(n, r);
    let mut trace = Vec::new();
    for _ in 0..8 + r.below(8) {
        let now = shop.now();
        let things = shop.things(&who);
        let pick = &things[r.below(things.len() as u64) as usize];
        let texts = shop.texts(&who);
        let text = texts.last().map(|t| t.0.clone());
        let step = r.below(14);
        trace.push(step);
        match step {
            0 => {
                let came: &[&str] = if r.below(4) == 0 { &[&who] } else { &[] };
                let said = json!({"day": shop.today(), "came": came});
                let _ = shop.core.came_in(&body(said), Tongue::En, now);
            }
            1..=3 => {
                let _ = shop
                    .core
                    .promise_text(&body(json!({ "person": who })), Tongue::En, now);
            }
            4..=6 => {
                let Some(id) = text else { continue };
                let said = body(json!({"again": true}));
                let Ok(opened) = shop.core.hand_open(&id, &said, Tongue::En, now) else {
                    continue;
                };
                seen.links += 1;
                let words = shop.texts(&who).into_iter().find(|t| t.0 == id).unwrap().1;
                assert!(opened.link.is_some(), "order {n}");
                let owed: Vec<u64> = shop
                    .things(&who)
                    .iter()
                    .filter(|t| t.3 && t.1 > 0)
                    .map(|t| t.1)
                    .collect();
                let sum: u64 = owed.iter().sum();
                assert!(
                    sum > 0,
                    "order {n} {trace:?}: a link for somebody who owes nothing: {words}"
                );
                let money = reeve_control::cost_card::rupiah(sum, reeve_verify::Lang::English);
                assert!(
                    words.contains(&money),
                    "order {n} {trace:?}: {money} is owed, the text says {words}"
                );
            }
            7 => {
                let Some(id) = text else { continue };
                let answer = ["sent", "not_sent", "later"][r.below(3) as usize];
                let _ = shop
                    .core
                    .hand_answer(&id, &body(json!({ "answer": answer })), now);
            }
            8 => {
                let amount = if r.below(2) == 0 { pick.1 } else { pick.1 / 2 };
                let change = json!({ "came": amount });
                let _ = shop
                    .core
                    .promise_change(&pick.0, &body(change), Tongue::En, now);
            }
            9 => {
                let Some(part) = pick.2.last() else { continue };
                let change = json!({ "take_back": part });
                let _ = shop
                    .core
                    .promise_change(&pick.0, &body(change), Tongue::En, now);
            }
            10 => {
                let day = reeve_control::schedule::wib_day(now + r.below(3) * DAY).0;
                let change = json!({"promised": day.to_string()});
                let _ = shop
                    .core
                    .promise_change(&pick.0, &body(change), Tongue::En, now);
            }
            11 => {
                let change = json!({"disputed": r.below(2) == 0});
                let _ = shop
                    .core
                    .promise_change(&pick.0, &body(change), Tongue::En, now);
            }
            12 => {
                shop.clock
                    .fetch_add(DAY * (1 + r.below(4)), Ordering::SeqCst);
            }
            _ => {
                shop.clock
                    .fetch_add(60 * (1 + r.below(30)), Ordering::SeqCst);
            }
        }
    }
    if shop.things(&who).iter().all(|t| t.1 == 0) {
        seen.paid_in_full += 1;
    }
}

/// Orders in one thread. A new shop every 4: every press reads all the receipts there are, so a
/// long-lived shop makes the time grow with the square of the orders.
fn orders(seed: u64, many: u64) -> Seen {
    let mut r = Random(seed);
    let mut seen = Seen::default();
    let mut shop = Shop::new();
    for n in 0..many {
        if n % 4 == 3 {
            shop = Shop::new();
        }
        // Each order starts in the morning, when messages may be opened.
        let days = (shop.now() - FIRST) / DAY + 1;
        shop.clock.store(FIRST + days * DAY, Ordering::SeqCst);
        one_order(&mut shop, n, &mut r, &mut seen);
    }
    seen
}

#[test]
fn ten_thousand_random_orders_never_write_to_somebody_who_paid() {
    let many: u64 = 10_000;
    let seen: Vec<Seen> = std::thread::scope(|scope| {
        let each: Vec<_> = (0..4)
            .map(|k| scope.spawn(move || orders(0x2027_0301 + k, many / 4)))
            .collect();
        each.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let links: u64 = seen.iter().map(|s| u64::from(s.links)).sum();
    let paid: u64 = seen.iter().map(|s| u64::from(s.paid_in_full)).sum();
    // The orders did reach what they are about.
    assert!(links > many / 10, "{links} links");
    assert!(paid > many / 20, "{paid} paid");
}

/// The same orders in words, through the door of the program: 200 of them.
#[test]
fn two_hundred_random_orders_through_the_routes_give_no_link_to_who_paid() {
    let mut r = Random(0x2027_0401);
    let mut links = 0;
    for _ in 0..10 {
        let p = Program::new(false);
        p.set_up();
        p.clock.store(FIRST, Ordering::SeqCst);
        for n in 0..20u64 {
            let day = 2 + n;
            on_day(&p, day);
            let new = json!({"name": format!("Orang {n} Contoh"), "what": "foto", "kind": "service", "amount": 250_000, "due": format!("2027-03-{:02}", day - 1)});
            let done = p.post("/promises", new);
            let (who, thing) = (
                done["person"].as_str().unwrap(),
                done["id"].as_str().unwrap(),
            );
            p.post(
                &format!("/people/{who}"),
                json!({"phone": format!("0812-0000-{n:04}"), "seen": true}),
            );
            p.post(
                "/people-agreed",
                json!({"aliases": [who], "how": "said_so", "words": null}),
            );
            let mut id = String::new();
            let mut open_now = 250_000u64;
            for _ in 0..8 {
                match r.below(5) {
                    0 => {
                        let said = json!({"day": format!("2027-03-{day:02}"), "came": []});
                        p.call_post("/came-in", said);
                    }
                    1 => {
                        let (status, made) = p.call_post("/promise-text", json!({ "person": who }));
                        if status == 200 {
                            id = made["id"].as_str().unwrap().into();
                        }
                    }
                    2 if !id.is_empty() => {
                        let (status, body) = open(&p, &id);
                        if status == 200 {
                            links += 1;
                            assert!(open_now > 0, "a link after all was paid: {body}");
                        }
                    }
                    3 if open_now > 0 => {
                        let amount = if r.below(2) == 0 { open_now } else { 50_000 };
                        let (status, _) =
                            p.call_post(&format!("/promises/{thing}"), json!({ "came": amount }));
                        if status == 200 {
                            open_now -= amount;
                        }
                    }
                    4 if !id.is_empty() => {
                        p.call_post(&format!("/hand/{id}/answer"), json!({"answer": "sent"}));
                    }
                    _ => {}
                }
            }
        }
    }
    assert!(links > 20, "{links} links");
}

// ---- the same text by email (T-CN-751), practice only ----

const EMAIL: &str = "rina.contoh@example.org";
/// The ten minutes in which a mail can be taken back.
const TAKE_BACK: u64 = 600;

/// Rina and Budi owe since 1 March, both agreed and have a number and an email. It is 2 March and
/// the owner said that nothing came in.
fn mailing(server: Option<String>, budi_email: &str) -> Program {
    let mut p = Program::new(true);
    p.mail = server;
    p.restart();
    p.set_up();
    p.clock.store(FIRST, Ordering::SeqCst);
    owes(
        &p,
        "Rina Contoh, foto nikah, 1.500.000, 1\nBudi Contoh, sisa kursi trip, 350rb, 1",
    );
    for (k, number, email) in [
        ("K01", "0812-0000-0101", EMAIL),
        ("K02", "0812-0000-0102", budi_email),
    ] {
        p.post(
            &format!("/people/{k}"),
            json!({"phone": number, "email": email, "seen": true}),
        );
    }
    p.post(
        "/people-agreed",
        json!({"aliases": ["K01", "K02"], "how": "contract", "words": null}),
    );
    p.clock.store(FIRST + DAY, Ordering::SeqCst);
    came_in(&p, 2, &[]);
    p
}

fn way(p: &Program, person: &str, way: &str) {
    p.post(&format!("/people/{person}"), json!({ "way": way }));
}

fn press_email(p: &Program, id: &str) -> (u16, Value) {
    p.call_post(&format!("/hand/{id}/email"), json!({}))
}

fn later(p: &Program, seconds: u64) {
    p.clock.fetch_add(seconds, Ordering::SeqCst);
    p.tick();
}

/// The text of this person that waits for its mail, is out, or is unknown.
fn mail_state(p: &Program, id: &str) -> Value {
    let all = p.get("/hand")["messages"].as_array().unwrap().clone();
    all.into_iter().find(|m| m["id"] == id).unwrap()["mail"].clone()
}

fn practice_mail(p: &Program) -> String {
    let file = p.folder.join("practice-mail.jsonl");
    std::fs::read_to_string(file).unwrap_or_default()
}

/// Whatever the order of presses, ways, restarts and waits, inside three days a person is reached
/// by one text: by the chat or by one mail, never by both and never by two.
#[test]
fn whatever_is_pressed_a_person_gets_one_text_by_one_way() {
    let mut r = Random(0x2027_0751);
    let (mut mails, mut links) = (0, 0);
    for order in 0..150 {
        let mut p = mailing(None, "budi.contoh@example.org");
        way(&p, "K01", if r.below(2) == 0 { "email" } else { "chat" });
        let mut id = text(&p, "K01");
        let mut chats = std::collections::BTreeSet::new();
        let mut trace = Vec::new();
        for _ in 0..12 {
            let step = r.below(8);
            trace.push(step);
            match step {
                0 => way(&p, "K01", "email"),
                1 => way(&p, "K01", "chat"),
                2 => {
                    press_email(&p, &id);
                }
                3 => {
                    if open(&p, &id).0 == 200 {
                        chats.insert(id.clone());
                    }
                }
                4 => {
                    p.call_post(&format!("/hand/{id}/email-undo"), json!({}));
                }
                5 => p.restart(),
                6 => later(&p, [1, 599, 600, 3_600][r.below(4) as usize]),
                _ => {
                    let (status, made) = p.call_post("/promise-text", json!({"person": "K01"}));
                    if status == 200 {
                        id = made["id"].as_str().unwrap().into();
                    }
                }
            }
        }
        later(&p, TAKE_BACK);
        let sent = practice_mail(&p).lines().count();
        assert!(
            sent + chats.len() <= 1,
            "order {order} {trace:?}: {sent} mail and {} by chat",
            chats.len()
        );
        mails += sent;
        links += chats.len();
    }
    // The orders did reach both ways.
    assert!(mails > 10 && links > 10, "{mails} mails, {links} by chat");
}

#[test]
fn it_is_taken_back_in_the_last_second_and_not_after_it_went() {
    for before_the_look in [TAKE_BACK - 1, TAKE_BACK] {
        let p = mailing(None, "budi.contoh@example.org");
        way(&p, "K01", "email");
        let id = text(&p, "K01");
        assert_eq!(press_email(&p, &id).0, 200);
        // The clock is at the end of the ten minutes, and the program has not looked yet.
        p.clock.fetch_add(before_the_look, Ordering::SeqCst);
        p.post(&format!("/hand/{id}/email-undo"), json!({}));
        later(&p, 3_600);
        assert_eq!(practice_mail(&p), "", "after {before_the_look}");
    }
    let p = mailing(None, "budi.contoh@example.org");
    way(&p, "K01", "email");
    let id = text(&p, "K01");
    assert_eq!(press_email(&p, &id).0, 200);
    later(&p, TAKE_BACK);
    let (status, body) = p.call_post(&format!("/hand/{id}/email-undo"), json!({}));
    assert_ne!(status, 200, "{body}");
    assert_eq!(practice_mail(&p).lines().count(), 1);
}

/// Two entries with one email, written in another way: one text, whoever is pressed first and by
/// whichever way the second is tried. Both messages were ready before anything was pressed.
#[test]
fn two_entries_with_one_email_get_one_text() {
    for second_by_chat in [false, true] {
        let p = mailing(None, "Rina.Contoh@Example.ORG");
        way(&p, "K01", "email");
        if !second_by_chat {
            way(&p, "K02", "email");
        }
        let (first, second) = (text(&p, "K01"), text(&p, "K02"));
        assert_eq!(press_email(&p, &first).0, 200);
        let (status, body) = if second_by_chat {
            open(&p, &second)
        } else {
            press_email(&p, &second)
        };
        assert_eq!(status, 422, "by chat: {second_by_chat}: {body}");
        later(&p, TAKE_BACK);
        assert_eq!(practice_mail(&p).lines().count(), 1);
    }
}

#[test]
fn an_address_cannot_add_a_header_or_a_receiver() {
    let server = FakeSmtpServer::start(vec![SmtpBehavior::Accept]).unwrap();
    let p = mailing(Some(server.url()), "budi.contoh@example.org");
    for bad in [
        "rina.contoh@example.org\r\nBcc: other@example.org",
        "rina.contoh@example.org\nRCPT TO:<other@example.org>",
        "rina.contoh@example.org, other@example.org",
        "rina.contoh@example.org;other@example.org",
        "rina.contoh@example.org other@example.org",
        "<rina.contoh@example.org> <other@example.org>",
        "rina.contoh@example.org\u{0}@other.example",
    ] {
        let (status, body) = p.call_post("/people/K01", json!({"email": bad, "seen": true}));
        assert_ne!(status, 200, "{bad:?} {body}");
    }
    // A name with a line break never reaches a header either: the subject is Reeve's own.
    p.call_post("/people/K01", json!({"name": "Rina\r\nBcc: somebody"}));
    way(&p, "K01", "email");
    let id = text(&p, "K01");
    assert_eq!(press_email(&p, &id).0, 200);
    later(&p, TAKE_BACK);
    let sessions = server.sessions();
    assert_eq!(sessions.len(), 1, "{sessions:?}");
    assert_eq!(sessions[0].rcpt_to, vec![EMAIL.to_string()]);
    let data = sessions[0].data.clone().unwrap();
    let headers = data.split("\r\n\r\n").next().unwrap();
    let names: Vec<&str> = headers
        .lines()
        .map(|l| l.split(':').next().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "From",
            "To",
            "Subject",
            "Message-ID",
            "MIME-Version",
            "Content-Type",
            "Content-Transfer-Encoding"
        ],
        "{headers}"
    );
    // The subject is the business and what the mail is: nothing of the person is in it.
    let subject = "Subject: Kost Contoh: payment reminder\r\n";
    assert!(headers.contains(subject), "{headers}");
    // The business name is in the subject, so it is kept as one line.
    let other = Program::new(true);
    let setup = json!({"business_name": "Kost\r\nBcc: other@example.org", "language": "en",
        "owner_code": CODE});
    other.post("/setup", setup);
    let name = other.get("/status")["business_name"].clone();
    assert!(!name.as_str().unwrap().contains(['\r', '\n']), "{name}");
}

/// What a mail server of our own does with one call.
#[derive(Clone, Copy)]
enum Rude {
    /// Takes the whole mail and answers after the client has stopped waiting.
    LateAnswer,
    /// Cuts the line while the mail text is on its way.
    CutInTheMiddle,
    /// Cuts the line before the mail text is asked for.
    CutBeforeTheText,
}

/// A server on this computer that behaves so once for each entry, and takes all that comes after.
/// Gives its address and a count of the calls that reached the mail text.
fn rude_server(how: Vec<Rude>) -> (String, Arc<AtomicU64>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("smtp://{}", listener.local_addr().unwrap());
    let texts = Arc::new(AtomicU64::new(0));
    let count = texts.clone();
    std::thread::spawn(move || {
        let mut how = how.into_iter();
        for stream in listener.incoming() {
            let Ok(stream) = stream else { break };
            let rude = how.next();
            let count = count.clone();
            std::thread::spawn(move || {
                let mut out = stream.try_clone().unwrap();
                let mut lines = BufReader::new(stream).lines();
                let mut say =
                    |words: &str| out.write_all(format!("{words}\r\n").as_bytes()).is_ok();
                say("220 rude.invalid");
                while let Some(Ok(line)) = lines.next() {
                    if line.starts_with("DATA") {
                        if matches!(rude, Some(Rude::CutBeforeTheText)) {
                            return;
                        }
                        say("354 go on");
                        count.fetch_add(1, Ordering::SeqCst);
                        while let Some(Ok(line)) = lines.next() {
                            if matches!(rude, Some(Rude::CutInTheMiddle)) {
                                return;
                            }
                            if line == "." {
                                break;
                            }
                        }
                        if matches!(rude, Some(Rude::LateAnswer)) {
                            std::thread::sleep(std::time::Duration::from_secs(7));
                        }
                        say("250 taken");
                    } else if line.starts_with("QUIT") {
                        say("221 bye");
                        return;
                    } else {
                        say("250 fine");
                    }
                }
            });
        }
    });
    (url, texts)
}

/// The server may have the mail: it is "not known", and never handed over a second time.
#[test]
fn a_server_that_is_late_or_cuts_the_text_is_not_tried_again() {
    for how in [Rude::LateAnswer, Rude::CutInTheMiddle] {
        let (url, texts) = rude_server(vec![how]);
        let mut p = mailing(Some(url), "budi.contoh@example.org");
        way(&p, "K01", "email");
        let id = text(&p, "K01");
        assert_eq!(press_email(&p, &id).0, 200);
        later(&p, TAKE_BACK);
        assert_eq!(mail_state(&p, &id), "unknown");
        p.restart();
        later(&p, 3_600);
        later(&p, 3_600);
        assert_eq!(texts.load(Ordering::SeqCst), 1);
        assert_ne!(press_email(&p, &id).0, 200);
    }
}

/// Nothing reached the server: it is tried again, once, and then it is out.
#[test]
fn a_server_that_cuts_before_the_text_gets_it_once_later() {
    let (url, texts) = rude_server(vec![Rude::CutBeforeTheText]);
    let p = mailing(Some(url), "budi.contoh@example.org");
    way(&p, "K01", "email");
    let id = text(&p, "K01");
    assert_eq!(press_email(&p, &id).0, 200);
    later(&p, TAKE_BACK);
    assert_eq!(
        (mail_state(&p, &id), texts.load(Ordering::SeqCst)),
        (json!("waiting"), 0)
    );
    later(&p, 300);
    later(&p, 3_600);
    assert_eq!(
        (mail_state(&p, &id), texts.load(Ordering::SeqCst)),
        (json!("sent"), 1)
    );
}
