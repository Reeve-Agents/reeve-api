//! T-VF-975: one press counts once. The same press again (a lost answer, a program that ended) does
//! nothing a second time, on every route that changes something; another press with the same money is
//! asked about.

mod common;

use common::{Program, CODE};
use reeve_app::api::Tongue;
use reeve_app::backup_file::TEST_COST;
use reeve_app::backup_restore::restore;
use reeve_app::chat::Channel;
use reeve_app::core::Options;
use reeve_app::rooms::ROUTES;
use reeve_app::tell::Rules;
use reeve_app::web::Method;
use reeve_control::autonomy::MESSAGE_CLEAN_RUNS;
use reeve_control::book::costs::id_of;
use reeve_control::book::line::Kind;
use reeve_control::book::shares::Called;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::atomic::Ordering;

const FILES: [&str; 3] = ["state.json", "receipts.jsonl", "mock-chat.jsonl"];

fn kept(p: &Program) -> [Vec<u8>; 3] {
    FILES.map(|f| std::fs::read(p.folder.join(f)).unwrap_or_default())
}

/// Every change is sent twice with the id of one press.
struct Twice {
    seen: RefCell<BTreeSet<(String, bool)>>,
    n: RefCell<u32>,
}

impl Twice {
    fn say(&self, p: &Program, path: &str, body: Value) -> Value {
        *self.n.borrow_mut() += 1;
        let id = format!("twice-{:04}", self.n.borrow());
        let press = |body: &Value| p.press(&id, Method::Post, path, Tongue::En, body.clone());
        let before = kept(p);
        let (status, first) = press(&body);
        assert_eq!(status, 200, "{path}: {first}");
        let after = kept(p);
        let (again, second) = press(&body);
        assert_eq!(kept(p), after, "{path} was done twice");
        let mut parts = path.trim_matches('/').splitn(2, '/');
        let (room, more) = (parts.next().unwrap(), parts.next().is_some());
        if before == after {
            // It changed nothing, so there is nothing that could count twice.
            assert_eq!((again, &second), (200, &first), "{path}");
        } else if ["backup", "erase", "hand", "recover"].contains(&room) {
            // Its answer is kept nowhere (a code, a link, a name): it says that it was done.
            assert_eq!(again, 409, "{path}: {second}");
            assert!(second.to_string().contains("already done"), "{path}: {second}");
        } else {
            assert_eq!((again, &second), (200, &first), "{path}");
        }
        if before != after {
            // The same press with something else in it is refused, and does nothing either.
            let mut other = body.clone();
            other["something"] = json!("else");
            assert_eq!(press(&other).0, 409, "{path}");
            assert_eq!(kept(p), after, "{path}");
            self.seen.borrow_mut().insert((room.into(), more));
        }
        first
    }
}

/// A folder beside the workspace, taken away at the end.
struct Beside(std::path::PathBuf);

impl Drop for Beside {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_same_press_twice_changes_nothing_the_second_time_on_every_route() {
    let t = Twice {
        seen: RefCell::default(),
        n: RefCell::new(0),
    };
    a_business(&t);
    by_hand(&t);
    a_kind_that_answers_by_itself(&t);
    put_back(&t);
    what_things_cost(&t);
    same_money(&t);
    // Every route that changes something was here. One that is added has to come here too.
    let all = ROUTES.iter().filter(|(m, ..)| *m == Method::Post);
    let all: BTreeSet<_> = all.map(|(_, room, more)| (room.to_string(), *more)).collect();
    let missing: Vec<_> = all.difference(&t.seen.borrow()).cloned().collect();
    assert!(missing.is_empty(), "no press was sent twice to {missing:?}");
}

const AGREED: &str = "said_so";

fn a_business(t: &Twice) {
    let mut p = Program::new(true);
    let copies = Beside(p.folder.with_extension("presses"));
    std::fs::create_dir_all(&copies.0).unwrap();
    let first = json!({"business_name": "Kost Contoh", "language": "en", "owner_code": CODE});
    t.say(&p, "/setup", first);
    t.say(&p, "/language", json!({"language": "id"}));
    p.restart_locked();
    p.post("/lock", json!({"action": "open", "owner_code": CODE}));
    t.say(&p, "/lock", json!({"action": "minutes", "minutes": 60}));
    let agreed = json!({"how": AGREED, "words": null});
    for (name, phone) in [("Sari Contoh", "0812-0000-0001"), ("Budi Umpama", "0812-0000-0002")] {
        t.say(&p, "/people", json!({"name": name, "due_day": 1, "amount": 1_500_000, "phone": phone, "agreed": agreed}));
    }
    t.say(&p, "/people/K02", json!({"amount": 1_250_000}));
    let lines = json!({"text": "Rina Misal, 12, 1.500.000", "chosen": {}, "add": true, "agreed": null});
    t.say(&p, "/people-lines", lines);
    t.say(&p, "/people-agreed", json!({"aliases": ["K03"], "how": "contract", "words": null}));
    money(t, &p);
    // Telling Reeve what to do, the yes, the message, and taking it back.
    let words = "remind my tenants three days before the rent is due";
    let told = t.say(&p, "/tell", json!({"words": words, "pasted": null}));
    t.say(&p, &format!("/tell/{}", text(&told["id"])), json!({"this_is_it": true}));
    let decision = |card: &Value| format!("/decisions/{}", text(&card["id"]));
    let yes = json!({"answer": "approve", "owner_code": CODE});
    t.say(&p, &decision(&p.only("approve_automation")), yes);
    while p.open().is_empty() {
        t.say(&p, "/practice/skip", json!({"to": "next_event"}));
    }
    t.say(&p, &decision(&p.open()[0]), json!({"answer": "send"}));
    let leaving = p.get("/home")["leaving_soon"][0]["id"].clone();
    t.say(&p, &format!("/undo/{}", text(&leaving)), json!({}));
    t.say(&p, "/pause", json!({"on": true}));
    t.say(&p, "/pause", json!({"on": false, "owner_code": CODE}));
    let id = p.get("/home")["automations"][0]["id"].clone();
    t.say(&p, &format!("/automations/{}", text(&id)), json!({"action": "stop"}));
    // The copies, a new owner code, and an erase: their answers are kept nowhere.
    t.say(&p, "/backup", json!({"folder": copies.0.to_string_lossy()}));
    let code = t.say(&p, "/backup", json!({"make_code": true}))["code"].clone();
    t.say(&p, "/backup", json!({"typed_back": code}));
    t.say(&p, "/recover", json!({"recovery_code": code, "new_owner_code": "739104"}));
    t.say(&p, "/people", json!({"name": "Lulu Seumpama", "due_day": 1, "amount": 100_000}));
    let gone = p.get("/people")["people"].as_array().unwrap().last().unwrap()["alias"].clone();
    t.say(&p, &format!("/erase/{}", text(&gone)), json!({"owner_code": "739104"}));
    for file in ["state.json", "receipts.jsonl"] {
        let kept = common::without_hashes(&std::fs::read_to_string(p.folder.join(file)).unwrap());
        for never in ["Seumpama", text(&code), "739104"] {
            assert!(!kept.contains(never), "{file} holds {never}");
        }
    }
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_else(|| panic!("no text: {value}"))
}

fn money(t: &Twice, p: &Program) {
    let album = json!({"person": "K01", "what": "album", "kind": "service", "amount": 900_000, "due": "2027-01-10"});
    t.say(p, "/promises", album);
    t.say(p, "/promises/promise-1", json!({"came": 400_000}));
    let lines = json!({"add": true, "text": "Rina Misal, foto, 300rb, 5", "kind": "service"});
    t.say(p, "/promise-lines", lines);
    let bill = "Supplier: Toko Makmur\nNumber: M-0412\nDate: 2027-01-03\nDue: 2027-01-29\nFlour; 4 sack; 350.000; 1.400.000\nTotal: 1.400.000";
    t.say(p, "/bills", json!({"text": bill}));
    t.say(p, "/bills/B001", json!({"pay": 400_000}));
    t.say(p, "/lists/pay", json!({"name": "Dewi", "number": 2_340_000}));
    t.say(p, "/pay/advances", json!({"person": "pay-1", "amount": 300_000, "reason": "Advance"}));
    let sold = json!({"note": "Counter sales", "amount": 750_000});
    t.say(p, "/month/2027-01/typed", sold);
}

/// Messages that leave by the owner's own hand, and the question of the day before a text about money.
fn by_hand(t: &Twice) {
    let mut p = Program::new(false);
    p.set_up();
    p.restart_by(Channel::by_hand());
    let owes = json!({"text": "Rina Contoh, foto nikah, 1.500.000, 1", "kind": "service", "add": true});
    t.say(&p, "/promise-lines", owes);
    p.post("/people/K01", json!({"phone": "0812-0000-0001"}));
    p.post("/people-agreed", json!({"aliases": ["K01"], "how": "contract", "words": null}));
    let today = p.get("/promises")["ask"]["day"].clone();
    t.say(&p, "/came-in", json!({"day": today, "came": []}));
    let made = t.say(&p, "/promise-text", json!({"person": "K01"}));
    let open = format!("/hand/{}/open", text(&made["id"]));
    t.say(&p, &open, json!({"again": false}));
    let kept = std::fs::read_to_string(p.folder.join("state.json")).unwrap();
    assert!(!kept.contains("wa.me"), "the link is kept nowhere");
}

/// A question of a customer, the answer that is kept, the facts, and a kind that needs no owner.
fn a_kind_that_answers_by_itself(t: &Twice) {
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 20, 5), ("Budi Contoh", 20, 5), ("Rina Umpama", 20, 5)]);
    t.say(&p, "/facts", json!({"name": "Jam buka", "value": "08:00 sampai 17:00"}));
    let ask = |n: usize| {
        let who = ["K01", "K02", "K03"][n % 3];
        let words = json!({"text": "Buka jam berapa?", "message_id": format!("m-{n}")});
        t.say(&p, &format!("/chat/{who}"), words);
        p.open().into_iter().rfind(|c| c["kind"] == "customer_asks")
    };
    let after = |seconds: u64| {
        p.clock.fetch_add(seconds, Ordering::SeqCst);
        p.tick();
    };
    for n in 0..=MESSAGE_CLEAN_RUNS as usize {
        let own = json!({"answer": "own_words", "text": "Kami buka 08:00 sampai 17:00."});
        let answer = if n == 0 { own } else { json!({"answer": "first"}) };
        p.decide(&ask(n).unwrap(), answer);
        after(601);
        after(1);
    }
    let yes = json!({"answer": "approve", "owner_code": CODE});
    p.decide(&p.only("more_trust"), yes);
    t.say(&p, "/answer-classes/hours", json!({"action": "ask_again"}));
    t.say(&p, "/facts/fact-1", json!({"value": "09:00 sampai 17:00"}));
    t.say(&p, "/answers/answer-1", json!({"remove": true}));
}

/// What a thing costs: said, not known, two names for one thing, and all of it taken back.
fn what_things_cost(t: &Twice) {
    let mut p = Program::new(false);
    p.set_up();
    p.read_in("shopee", &[("Kue Lapis", Kind::Sale, 90_000, "2027-01-10"), ("Nastar", Kind::Sale, 60_000, "2027-01-11")]);
    let at = |name| format!("/things/{}", id_of(Called { place: "shopee", name }));
    t.say(&p, &at("Kue Lapis"), json!({"cost": 41_000, "from": "2027-01-10"}));
    t.say(&p, &at("Nastar"), json!({"unknown": true}));
    t.say(&p, &at("Nastar"), json!({"same_as": id_of(Called { place: "shopee", name: "Kue Lapis" })}));
    t.say(&p, &at("Kue Lapis"), json!({"apart": {"place": "shopee", "name": "Nastar"}}));
    t.say(&p, &at("Kue Lapis"), json!({"take_back": "2027-01-10"}));
    let days = |more: Value| {
        let mut said = json!({"from": "2027-01-10", "to": "2027-01-11"});
        said.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        said
    };
    t.say(&p, "/ads/shopee", days(json!({"amount": 25_000})));
    t.say(&p, "/ads/shopee", days(json!({"take_back": true})));
    t.say(&p, "/ads/shopee", days(json!({"no_ads": true})));
}

/// Money in two files: each kind of answer, "not now", and an answer that is taken back.
fn same_money(t: &Twice) {
    let mut p = Program::new(false);
    p.set_up();
    p.read_as("tiktok-shop", "tiktok-order-file", &[("Order a1", Kind::Sale, 500_000, "2027-01-02")]);
    p.read_as(
        "tiktok-shop",
        "tiktok-payout-file",
        &[("Sum ST1", Kind::Sale, 500_000, "2027-01-20"), ("Sum ST1", Kind::OtherOut, 40_000, "2027-01-20")],
    );
    let at = |p: &Program, kind: &str| {
        let all = p.get("/book-questions")["questions"].clone();
        let one = all.as_array().unwrap().iter().find(|q| q["kind"] == kind).unwrap().clone();
        format!("/book-questions/{}", one["id"].as_str().unwrap())
    };
    let refund = at(&p, "refund");
    t.say(&p, &refund, json!({"answer": "yes"}));
    t.say(&p, &refund, json!({"answer": "take_back"}));
    let days = at(&p, "orders");
    t.say(&p, &days, json!({"answer": "later"}));
    t.say(&p, &days, json!({"answer": "none"}));
}

/// The card of a Reeve that was put back from a copy.
fn put_back(t: &Twice) {
    let old = Program::new(true);
    old.approved(&[("Sari Contoh", 1, 1_500_000)]);
    let copies = Beside(old.folder.with_extension("copies"));
    std::fs::create_dir_all(&copies.0).unwrap();
    old.post("/backup", json!({"folder": copies.0.to_string_lossy()}));
    let code = old.post("/backup", json!({"make_code": true}))["code"].clone();
    old.post("/backup", json!({"typed_back": code}));
    old.wait(86_400);
    let copy = std::fs::read_dir(&copies.0).unwrap().map(|e| e.unwrap().path());
    let copy = copy.filter(|p| p.extension().is_some_and(|e| e == "age")).min().unwrap();
    let to = Program::new_folder();
    let now = old.now();
    let options = Options {
        practice: false,
        clock: Box::new(move || Some(now)),
        proposer: Box::new(Rules),
        rounds: 2,
        channel: Channel::practice(),
    };
    restore(&copy, text(&code), TEST_COST, &to, options).unwrap();
    let p = Program::existing(to, now);
    // The presses of the old one stayed there.
    assert_eq!(kept_state(&p)["presses"], Value::Null);
    assert_eq!(p.get("/restore")["mode"], "card");
    let lines = p.get("/restore")["lines"].clone();
    let lines = lines.as_array().unwrap().iter();
    let lines: Vec<Value> = lines.map(|l| json!({"id": l["id"], "answer": "did_not"})).collect();
    let said = json!({"lines": lines, "nobody_stopped": true, "owner_code": CODE});
    t.say(&p, "/restore", said);
}

/// One place where the owner writes money down: the call, and all the money that stands there now.
type Place = (&'static str, &'static str, Value, fn(&Program) -> Vec<u64>);

fn sums(rows: &Value, of: &str) -> Vec<u64> {
    let rows = rows.as_array().unwrap().iter();
    rows.map(|r| r[of].as_u64().unwrap()).collect()
}

fn kept_state(p: &Program) -> Value {
    let state = kept(p)[0].clone();
    // The first line is the check of the second.
    let line = state.split(|b| *b == b'\n').nth(1).unwrap();
    serde_json::from_slice(line).unwrap()
}

fn money_places() -> [Place; 4] {
    [
        ("a part on a promise", "/promises/promise-1", json!({"came": 400_000}), |p| {
            sums(&kept_state(p)["promises"]["promises"][0]["parts"], "amount")
        }),
        ("a part of a bill", "/bills/B001", json!({"pay": 400_000}), |p| {
            sums(&kept_state(p)["bills"]["bills"][0]["payments"], "amount")
        }),
        ("an advance", "/pay/advances", json!({"person": "pay-1", "amount": 400_000, "reason": "Advance"}), |p| {
            sums(&kept_state(p)["pay"]["advances"], "amount")
        }),
        ("a typed line", "/month/2027-01/typed", json!({"note": "Counter sales", "amount": 400_000}), |p| {
            sums(&kept_state(p)["month"]["typed"], "amount")
        }),
    ]
}

fn a_day_of_money() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.post("/promise-lines", json!({"text": "Rina Contoh, foto nikah, 1.500.000, 30", "kind": "service", "add": true}));
    let bill = "Supplier: Toko Makmur\nNumber: M-0412\nDate: 2027-01-03\nDue: 2027-01-29\nFlour; 10 sack; 350.000; 3.500.000\nTotal: 3.500.000";
    p.post("/bills", json!({"text": bill}));
    p.post("/lists/pay", json!({"name": "Dewi", "number": 2_340_000}));
    p
}

/// The program ended after the save and before the answer. The press is known when it starts again.
#[test]
fn a_press_whose_answer_was_lost_is_known_after_a_new_start() {
    let mut p = a_day_of_money();
    for (what, path, body, all) in money_places() {
        let id = format!("lost-{}", what.replace(' ', "-"));
        let press = |p: &Program| p.press(&id, Method::Post, path, Tongue::Id, body.clone());
        let first = press(&p);
        assert_eq!(first.0, 200, "{what}: {}", first.1);
        p.restart();
        assert_eq!(press(&p), first, "{what}");
        assert_eq!(all(&p), [400_000], "{what}");
    }
}

/// Another press with the same money: a second window, a slow answer, or really other money.
#[test]
fn the_same_money_a_moment_later_is_a_question_and_only_yes_adds_it() {
    for (what, path, body, all) in money_places() {
        let p = a_day_of_money();
        p.post(path, body.clone());
        p.clock.fetch_add(125, Ordering::SeqCst);
        let before = kept(&p);
        for (lang, asked) in [
            (Tongue::Id, "Rp400.000 untuk ini sudah dicatat 2 menit lalu. Ini uang yang lain?"),
            (Tongue::En, "Rp400,000 for this was written down 2 minutes ago. Is this other money?"),
        ] {
            let (status, no) = p.call(Method::Post, path, lang, body.clone());
            assert_eq!((status, text(&no["error"]["message"])), (422, asked), "{what}");
            assert_eq!(no["error"]["ask"], "again", "{what}");
        }
        // The question itself writes nothing down.
        assert_eq!(kept(&p), before, "{what}");
        let mut other = body.clone();
        let sum = if body["came"].is_u64() { "came" } else if body["pay"].is_u64() { "pay" } else { "amount" };
        other[sum] = json!(300_000);
        p.post(path, other);
        assert_eq!(all(&p), [400_000, 300_000], "{what}: another sum is not asked");
        let mut yes = body.clone();
        yes["again"] = json!(true);
        p.post(path, yes);
        assert_eq!(all(&p), [400_000, 300_000, 400_000], "{what}");
        // Ten minutes after the last one nobody is asked any more.
        p.clock.fetch_add(599, Ordering::SeqCst);
        assert_eq!(p.call_post(path, body.clone()).0, 422, "{what}");
        p.clock.fetch_add(1, Ordering::SeqCst);
        p.post(path, body);
        assert_eq!(all(&p).len(), 4, "{what}");
    }
}

/// What was taken back is not there any more, so the same money again is no question.
#[test]
fn money_that_was_taken_back_is_not_asked_about() {
    let p = a_day_of_money();
    for (path, body, back, undo) in [
        ("/promises/promise-1", json!({"came": 400_000}), "/promises/promise-1", json!({"take_back": 1})),
        ("/bills/B001", json!({"pay": 400_000}), "/bills/B001", json!({"take_back": 1})),
        ("/pay/advances", json!({"person": "pay-1", "amount": 400_000, "reason": "Advance"}), "/pay/advances/1", json!({"remove": true})),
        ("/month/2027-01/typed", json!({"note": "Counter sales", "amount": 400_000}), "/month/2027-01/typed/1", json!({"remove": true})),
    ] {
        p.post(path, body.clone());
        p.post(back, undo);
        p.post(path, body);
    }
}
