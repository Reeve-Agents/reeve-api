//! T-PL-967: the program locks. Every route is tried from the program's own list, so one that is
//! added later is in this test by itself.

mod common;

use common::{Program, CODE};
use reeve_app::api::Tongue;
use reeve_app::rooms::ROUTES;
use reeve_app::web::Method;
use reeve_receipts::sha256_hex;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

const MINUTE: u64 = 60;

/// Two customers, an approved reminder, a question that waits, and then a start with a lock.
fn business() -> Program {
    let mut p = Program::new(true);
    p.approved(&[
        ("Sari Contoh", 28, 1_234_567),
        ("Budi Contoh", 1, 7_654_321),
    ]);
    p.says("K01", "Boleh bawa kucing pelangi?");
    p.restart_locked();
    p
}

fn lock(p: &Program, body: Value) -> (u16, Value) {
    p.call_post("/lock", body)
}

fn open(p: &Program) {
    let (status, said) = lock(p, json!({"action": "open", "owner_code": CODE}));
    assert_eq!(status, 200, "{said}");
}

fn locked(p: &Program) -> bool {
    let view = p.get("/lock");
    let (status, _) = p.call(Method::Get, "/home", Tongue::En, Value::Null);
    assert_eq!(status, if view["locked"] == true { 423 } else { 200 });
    view["locked"] == true
}

fn after(p: &Program, seconds: u64) {
    p.clock.fetch_add(seconds, Ordering::SeqCst);
}

fn kept(p: &Program) -> [Vec<u8>; 3] {
    ["state.json", "receipts.jsonl", "mock-chat.jsonl"]
        .map(|f| std::fs::read(p.folder.join(f)).unwrap_or_default())
}

#[test]
fn every_route_answers_only_that_it_is_locked() {
    let p = business();
    let before = kept(&p);
    let refusal = |en: bool| {
        if en {
            json!({"error": {"code": "locked", "message": "Reeve is locked.", "next_step": "Open it with your owner code."}})
        } else {
            json!({"error": {"code": "locked", "message": "Reeve terkunci.", "next_step": "Buka dengan kode pemilik Anda."}})
        }
    };
    // What a call may carry: nothing, something that fits, the right code, and nonsense.
    let bodies = [
        Value::Null,
        json!({}),
        json!({"answer": "send", "owner_code": CODE}),
        json!({"action": "stop"}),
        json!({"action": "still_here"}),
        json!({"action": "lock"}),
        json!({"action": "minutes", "minutes": 60}),
        json!({"on": false, "owner_code": CODE}),
        json!({"to": "day"}),
        json!({"text": "Halo", "message_id": "x-1"}),
        json!({"language": "en"}),
        json!({"name": "Rina Umpama", "due_day": 1, "amount": 5}),
        json!({"words": "stop everything", "pasted": null}),
    ];
    let ids = [
        "",
        "K01",
        "tell-1",
        "stock",
        "stock/stock-1",
        "rent-reminders",
        "skip",
        "hours",
    ];
    let mut tried = 0;
    for (method, room, more) in ROUTES {
        for id in ids.iter().filter(|id| id.is_empty() != *more) {
            for body in &bodies {
                for lang in [Tongue::En, Tongue::Id] {
                    let path = if *more {
                        format!("/{room}/{id}")
                    } else {
                        format!("/{room}")
                    };
                    let (status, said) = p.call(*method, &path, lang, body.clone());
                    if (*method, *room) == (Method::Get, "lock") {
                        assert_eq!(status, 200);
                        continue;
                    }
                    assert_eq!(status, 423, "{path} {body}: {said}");
                    assert_eq!(said, refusal(lang == Tongue::En), "{path} {body}");
                    tried += 1;
                }
            }
        }
    }
    assert!(tried > 1_000, "{tried}");
    // Also what does not exist, and other spellings of a route.
    for path in [
        "/nothing",
        "/",
        "//home",
        "/home/",
        "/lock/open",
        "/pause/on",
    ] {
        for method in [Method::Get, Method::Post] {
            assert_eq!(
                p.call(method, path, Tongue::En, Value::Null).0,
                423,
                "{path}"
            );
        }
    }
    assert_eq!(kept(&p), before, "something was changed");
    // What it does say.
    for lang in [Tongue::En, Tongue::Id] {
        let (_, view) = p.call(Method::Get, "/lock", lang, Value::Null);
        assert_eq!(view["business_name"], "Kost Contoh");
        assert_eq!(view["locks_in"], Value::Null);
        let all = view.to_string().to_lowercase();
        for secret in [
            "sari",
            "budi",
            "k01",
            "k02",
            "1234567",
            "1.234.567",
            "kucing",
            "rent",
        ] {
            assert!(!all.contains(secret), "{secret}: {all}");
        }
    }
    assert_eq!(p.get("/lock")["waiting"], "1 thing waits for you.");
}

#[test]
fn it_locks_after_the_minutes_without_a_press_and_reading_is_not_a_press() {
    let p = business();
    assert!(locked(&p));
    open(&p);
    assert_eq!(p.get("/lock")["locks_in"], 15 * MINUTE);
    // The screens read all the time.
    for _ in 0..14 {
        after(&p, MINUTE);
        p.tick();
        assert!(!locked(&p));
        p.get("/status");
    }
    after(&p, MINUTE - 1);
    assert_eq!(p.get("/lock")["locks_in"], 1);
    assert!(!locked(&p));
    after(&p, 1);
    assert!(locked(&p));
    // A key pressed too late does not open it.
    assert_eq!(lock(&p, json!({"action": "still_here"})).0, 423);
    open(&p);
    // A key, and every press.
    for body in [
        ("/lock", json!({"action": "still_here"})),
        ("/language", json!({"language": "en"})),
        (
            "/people",
            json!({"name": "Rina Umpama", "due_day": 1, "amount": 5}),
        ),
    ] {
        after(&p, 14 * MINUTE);
        p.post(body.0, body.1);
        after(&p, 14 * MINUTE);
        assert!(!locked(&p), "{}", body.0);
        p.post("/lock", json!({"action": "still_here"}));
    }
    // The owner locks it when they leave.
    p.post("/lock", json!({"action": "lock"}));
    assert!(locked(&p));
}

#[test]
fn the_owner_chooses_the_minutes_and_never_is_not_one_of_them() {
    let mut p = business();
    open(&p);
    for no in [json!(0), json!(1), json!(61), json!(65_535), Value::Null] {
        let (status, _) = lock(&p, json!({"action": "minutes", "minutes": no}));
        assert_eq!(status, 422, "{no}");
    }
    for minutes in [5, 60, 15] {
        p.post("/lock", json!({"action": "minutes", "minutes": minutes}));
        assert_eq!(p.get("/lock")["minutes"], minutes);
        p.restart();
        assert!(locked(&p));
        open(&p);
        after(&p, minutes * MINUTE - 1);
        assert!(!locked(&p), "{minutes}");
        after(&p, 1);
        assert!(locked(&p), "{minutes}");
        open(&p);
    }
    // Another number in the file is not a way around it, even with a label that fits.
    p.off();
    let path = p.folder.join("state.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let (label, state) = text.trim_end().split_once('\n').unwrap();
    let new = state.replace("\"lock_minutes\":15", "\"lock_minutes\":60000");
    assert_ne!(new, state);
    let label = label.replace(&sha256_hex(state.as_bytes()), &sha256_hex(new.as_bytes()));
    std::fs::write(&path, format!("{label}\n{new}\n")).unwrap();
    p.restart();
    assert_eq!(p.get("/lock")["minutes"], 15);
    open(&p);
    after(&p, 15 * MINUTE);
    assert!(locked(&p));
}

/// A new start, a second window, a computer that slept, a clock that was set, and the practice clock.
#[test]
fn nothing_but_the_code_opens_it() {
    let mut p = business();
    open(&p);
    // The practice clock is another one: skipping a day is one press.
    p.post("/practice/skip", json!({"to": "day"}));
    assert!(!locked(&p));
    p.restart();
    assert!(locked(&p));
    open(&p);
    // Slept for a night.
    after(&p, 9 * 3_600);
    assert!(locked(&p));
    // Set back to the moment it was open: seen while it was locked, also when nobody asked.
    open(&p);
    let then = p.now();
    after(&p, 3_600);
    p.tick();
    p.clock.store(then, Ordering::SeqCst);
    assert!(locked(&p));
    // Set back while it is open: a moment is a correction, more is not, and neither gives more time.
    open(&p);
    p.clock.store(then - 60, Ordering::SeqCst);
    assert!(!locked(&p));
    assert_eq!(p.get("/lock")["locks_in"], 15 * MINUTE);
    p.clock.store(then - 121, Ordering::SeqCst);
    assert!(locked(&p));
    // The key of the page alone, without a code or with an empty one.
    for body in [
        json!({"action": "open"}),
        json!({"action": "open", "owner_code": ""}),
        json!({"action": "open", "owner_code": null, "minutes": 60}),
    ] {
        assert_eq!(lock(&p, body).0, 403);
    }
    assert!(locked(&p));
}

/// Set back by less than the time that has passed since the last press: that time is not given back.
#[test]
fn a_clock_set_back_after_a_wait_locks_too() {
    let p = business();
    open(&p);
    after(&p, 14 * MINUTE);
    assert!(!locked(&p));
    p.clock.fetch_sub(10 * MINUTE, Ordering::SeqCst);
    assert!(locked(&p));
}

/// The same five tries as at every other place, also over a new start and with the practice clock.
#[test]
fn five_wrong_codes_close_it_for_five_minutes() {
    let mut p = business();
    let wrong = || json!({"action": "open", "owner_code": "135790"});
    for left in (1..5).rev() {
        let (status, said) = lock(&p, wrong());
        assert_eq!(status, 403);
        let next = said["error"]["next_step"].as_str().unwrap();
        assert!(next.contains(&left.to_string()), "{next}");
        p.restart();
    }
    assert_eq!(p.get("/lock")["wait"], Value::Null);
    assert_eq!(lock(&p, wrong()).0, 429);
    p.restart();
    let right = || json!({"action": "open", "owner_code": CODE});
    assert_eq!(lock(&p, right()).0, 429);
    let wait = p.get("/lock")["wait"].as_str().unwrap().to_string();
    assert!(wait.contains("5 minutes"), "{wait}");
    after(&p, 250);
    assert_eq!(
        p.get("/lock")["wait"],
        "Too many wrong codes. Try again after 1 minute."
    );
    let said = lock(&p, right()).1;
    assert_eq!(said["error"]["next_step"], "Try again after 1 minute.");
    after(&p, 49);
    assert_eq!(lock(&p, right()).0, 429);
    after(&p, 1);
    assert_eq!(p.get("/lock")["wait"], Value::Null);
    open(&p);
    // Tries at an approval and at the lock are counted together.
    p.post("/pause", json!({"on": true}));
    for _ in 0..4 {
        p.refused("/pause", json!({"on": false, "owner_code": "135790"}));
    }
    p.post("/lock", json!({"action": "lock"}));
    assert_eq!(lock(&p, wrong()).0, 429);
}

/// What was approved goes on while it is locked, and anybody can stop everything. Nobody can go on.
#[test]
fn automations_go_on_and_everybody_can_pause() {
    let p = business();
    open(&p);
    // A run asks, the owner says yes and leaves.
    let card = loop {
        if let Some(card) = p.open().into_iter().find(|c| c["kind"] == "send_messages") {
            break card;
        }
        p.post("/practice/skip", json!({"to": "next_event"}));
    };
    p.decide(&card, json!({"answer": "send"}));
    let sent = |p: &Program| kept(p)[2].len();
    let before = sent(&p);
    p.post("/lock", json!({"action": "lock"}));
    after(&p, 601);
    p.tick();
    assert!(sent(&p) > before);
    assert!(locked(&p));
    let done = p.post("/pause", json!({"on": true}));
    assert_eq!(
        done["message"],
        "Everything is paused. Nothing new starts or leaves."
    );
    assert_eq!(p.get("/lock")["mode"], "paused");
    assert!(locked(&p), "a pause is no way in");
    let go_on = json!({"on": false, "owner_code": CODE});
    assert_eq!(p.call_post("/pause", go_on.clone()).0, 423);
    open(&p);
    p.post("/pause", go_on);
    assert_eq!(p.get("/lock")["mode"], "running");
}

#[test]
fn before_there_is_a_code_there_is_nothing_to_lock() {
    let mut p = Program::new(false);
    p.restart_locked();
    let view = p.get("/lock");
    assert_eq!(
        (&view["locked"], &view["business_name"]),
        (&json!(false), &Value::Null)
    );
    assert!(view["forgotten"]
        .as_str()
        .unwrap()
        .contains("Write the code down"));
    assert_eq!(lock(&p, json!({"action": "lock"})).0, 409);
    p.set_up();
    // Whoever made the code is there.
    assert!(!locked(&p));
    after(&p, 15 * MINUTE);
    assert!(locked(&p));
    assert_eq!(
        p.call_post(
            "/setup",
            json!({"business_name": "Lain", "language": "en", "owner_code": "739154"})
        )
        .0,
        423
    );
}

/// Receipts that were changed stop Reeve for good. The owner can still open it and read, and nobody
/// else can.
#[test]
fn a_stopped_program_is_locked_and_opens_too() {
    let mut p = business();
    p.off();
    let path = p.folder.join("receipts.jsonl");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replacen("\"at\":\"2027", "\"at\":\"2026", 1)).unwrap();
    let state = kept(&p)[0].clone();
    p.restart();
    assert_eq!(p.get("/lock")["mode"], "stopped");
    assert!(locked(&p));
    assert_eq!(
        lock(&p, json!({"action": "open", "owner_code": "135790"})).0,
        403
    );
    open(&p);
    assert!(p.get("/people").to_string().contains("Sari Contoh"));
    assert_eq!(kept(&p)[0], state, "a stopped Reeve writes nothing");
}
