//! T-PL-964: the recovery code. It opens the newest copy to see that it was written down right, a
//! new one can be made, and it makes a new owner code when that is forgotten, while Reeve stays
//! locked. All names are invented.

mod common;

use common::{Program, CODE};
use reeve_app::api::Tongue;
use reeve_app::backup_file::{self, TEST_COST};
use reeve_app::web::Method;
use reeve_control::autonomy::MESSAGE_CLEAN_RUNS as NEEDED;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const DAY: u64 = 86_400;
const WRONG: &str = "AAAA-AAAA-AAAA-AAAA-AAAA-AAAA";
static FOLDERS: AtomicUsize = AtomicUsize::new(0);

struct Spot(PathBuf);

impl Spot {
    fn new() -> Spot {
        let n = FOLDERS.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("reeve-recover-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Spot(path)
    }

    fn files(&self) -> Vec<PathBuf> {
        let mut all: Vec<PathBuf> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "age"))
            .collect();
        all.sort();
        all
    }
}

impl Drop for Spot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn start(p: &Program, spot: &Spot) -> String {
    p.post("/backup", json!({"folder": spot.0.to_string_lossy()}));
    let code = p.post("/backup", json!({"make_code": true}))["code"]
        .as_str()
        .unwrap()
        .to_string();
    p.post("/backup", json!({"typed_back": code}));
    code
}

fn opens(file: &PathBuf, code: &str) -> bool {
    backup_file::open(&std::fs::read(file).unwrap(), code, TEST_COST).is_ok()
}

fn receipts(p: &Program) -> String {
    std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap()
}

#[test]
fn the_code_is_checked_against_the_newest_copy_and_a_month_later_it_asks_again() {
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    let spot = Spot::new();
    let code = start(&p, &spot);
    assert_eq!(p.get("/backup")["check_due"], false);
    // Wrong: nothing changes, and it counts as a try.
    let (status, said) = p.call_post("/backup", json!({"check_code": WRONG}));
    assert_eq!(
        (status, said["error"]["code"].as_str()),
        (403, Some("code_wrong"))
    );
    let first = p.get("/backup")["checked"].clone();
    assert!(first.is_object(), "typing it back was the first look");
    p.clock.fetch_add(60, Ordering::SeqCst);
    let said = p.post("/backup", json!({"check_code": code.to_lowercase()}));
    assert!(
        said["message"].as_str().unwrap().contains("It opens"),
        "{said}"
    );
    assert_ne!(p.get("/backup")["checked"], first);
    assert_eq!(p.get("/backup")["check_due"], false);
    // A month later the day asks.
    p.clock.fetch_add(31 * DAY, Ordering::SeqCst);
    assert_eq!(p.get("/backup")["check_due"], true);
    // A copy with a changed byte does not open, and the code is not blamed.
    let file = spot.files().pop().unwrap();
    let mut bytes = std::fs::read(&file).unwrap();
    let at = bytes.len() / 2;
    bytes[at] ^= 1;
    std::fs::write(&file, bytes).unwrap();
    let (status, said) = p.call_post("/backup", json!({"check_code": code}));
    assert_eq!(status, 422, "{said}");
    assert!(
        said["error"]["message"]
            .as_str()
            .unwrap()
            .contains("damaged"),
        "{said}"
    );
    assert_eq!(p.get("/backup")["check_due"], true);
}

#[test]
fn a_new_code_needs_the_owner_code_and_old_copies_keep_the_old_one() {
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    let spot = Spot::new();
    let old = start(&p, &spot);
    let before = spot.files();
    let (status, _) = p.call_post("/backup", json!({"new_code": true, "owner_code": "000000"}));
    assert_eq!(status, 403);
    assert!(p.refused("/backup", json!({"new_code": true})).0 >= 400);
    assert!(p.get("/backup")["mode"] == "working");
    let made = p.post("/backup", json!({"new_code": true, "owner_code": CODE}));
    let new = made["code"].as_str().unwrap().to_string();
    assert_ne!(new, old);
    // Until it is typed back, copies go on with the old one.
    assert_eq!(p.get("/backup")["mode"], "needs_typed_back");
    assert_eq!(p.get("/backup")["codes"].as_array().unwrap().len(), 1);
    let (status, _) = p.call_post("/backup", json!({"typed_back": old}));
    assert_eq!(status, 403, "the old code is not the new one");
    p.post("/backup", json!({"typed_back": new}));
    let view = p.get("/backup");
    assert_eq!(view["mode"], "working");
    let codes = view["codes"].as_array().unwrap();
    assert_eq!(codes.len(), 2);
    assert_eq!(
        (codes[0]["current"].as_bool(), codes[1]["current"].as_bool()),
        (Some(true), Some(false))
    );
    assert!(codes[1]["words"].as_str().unwrap().contains("Copies from"));
    let after = spot.files();
    assert_eq!(after.len(), before.len() + 1);
    for file in &before {
        assert!(opens(file, &old) && !opens(file, &new));
    }
    let newest = after.last().unwrap();
    assert!(opens(newest, &new) && !opens(newest, &old));
    assert!(receipts(&p).contains("backup_code_changed"));
    // The check is against the newest copy, so the new code.
    assert!(p.post("/backup", json!({"check_code": new}))["message"]
        .as_str()
        .is_some());
    assert_eq!(p.call_post("/backup", json!({"check_code": old})).0, 403);
}

fn card(p: &Program, kind: &str) -> Option<Value> {
    p.open().into_iter().find(|c| c["kind"] == kind)
}

/// The reminders earn "by itself": clean runs, and the owner's yes.
fn earned(p: &Program) {
    for _ in 0..NEEDED {
        let mut found = None;
        for _ in 0..40 {
            if let Some(c) = card(p, "send_messages") {
                found = Some(c);
                break;
            }
            p.post("/practice/skip", json!({"to": "next_event"}));
        }
        let c = found.expect("a run asks");
        p.decide(&c, json!({"answer": "send"}));
        p.clock.fetch_add(601, Ordering::SeqCst);
        p.tick();
        p.clock.fetch_add(1, Ordering::SeqCst);
        p.tick();
    }
    while let Some(c) = card(p, "more_trust") {
        p.decide(&c, json!({"answer": "approve", "owner_code": CODE}));
    }
}

fn level(p: &Program) -> String {
    p.get("/home")["automations"][0]["trust"]["level"]
        .as_str()
        .unwrap_or("off")
        .to_string()
}

#[test]
fn a_forgotten_owner_code_is_made_new_with_the_recovery_code_and_reeve_stays_locked() {
    let mut p = Program::new(true);
    p.approved(&[
        ("Sari Contoh", 1, 5),
        ("Budi Contoh", 1, 5),
        ("Rina Umpama", 1, 5),
    ]);
    earned(&p);
    assert_eq!(level(&p), "by_itself");
    let spot = Spot::new();
    let code = start(&p, &spot);
    p.restart_locked();
    assert_eq!(p.get("/lock")["locked"], true);
    assert!(p.get("/lock")["forgotten"]
        .as_str()
        .unwrap()
        .contains("recovery code"));
    let ours = |p: &Program| {
        ["receipts.jsonl", "mock-chat.jsonl"]
            .map(|f| std::fs::read(p.folder.join(f)).unwrap_or_default())
    };
    let before = ours(&p);
    let (home, _) = (p.call(Method::Get, "/home", Tongue::En, Value::Null).0, ());
    assert_eq!(home, 423);
    // A call that does not fit is "locked", like everything else.
    assert_eq!(
        p.call_post("/recover", json!({"recovery_code": code})).0,
        423
    );
    // A wrong code, and one that is too easy, change nothing that matters.
    let right_but_easy = json!({"recovery_code": code, "new_owner_code": "111111"});
    let (status, said) = p.call_post("/recover", right_but_easy);
    assert_eq!(status, 422, "{said}");
    let wrong = json!({"recovery_code": WRONG, "new_owner_code": "739104"});
    let (status, said) = p.call_post("/recover", wrong.clone());
    assert_eq!(
        (status, said["error"]["code"].as_str()),
        (403, Some("code_wrong"))
    );
    assert_eq!(ours(&p), before);
    assert_eq!(p.get("/lock")["locked"], true);
    let open = |p: &Program, owner: &str| {
        p.call_post("/lock", json!({"action": "open", "owner_code": owner}))
            .0
    };
    assert_eq!(open(&p, "739104"), 403, "the new code is not the code yet");
    // Five wrong ones close it, also for the right one, for five minutes of the real clock.
    for _ in 0..4 {
        p.call_post("/recover", wrong.clone());
    }
    let right = json!({"recovery_code": code, "new_owner_code": "739104"});
    assert_eq!(p.call_post("/recover", right.clone()).0, 429);
    p.clock.fetch_add(301, Ordering::SeqCst);
    let (status, said) = p.call_post("/recover", right);
    assert_eq!(status, 200, "{said}");
    assert!(said["message"].as_str().unwrap().contains("new owner code"));
    // Still locked. Only the new code opens it.
    assert_eq!(p.get("/lock")["locked"], true);
    assert_eq!(open(&p, CODE), 403);
    assert_eq!(open(&p, "739104"), 200);
    assert!(receipts(&p).contains("owner_code_recovered"));
    // What ran by itself asks again.
    assert_ne!(level(&p), "by_itself");
    // And a start again changes nothing of it.
    p.restart();
    assert_eq!(
        p.call_post("/lock", json!({"action": "open", "owner_code": "739104"}))
            .0,
        200
    );
}

#[test]
fn without_a_recovery_code_there_is_no_way_back_and_an_old_code_is_a_code_too() {
    let mut p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 5)]);
    let (status, said) = p.call_post(
        "/recover",
        json!({"recovery_code": WRONG, "new_owner_code": "739104"}),
    );
    assert_eq!(status, 422);
    assert!(said["error"]["message"]
        .as_str()
        .unwrap()
        .contains("No recovery code"));
    let spot = Spot::new();
    let old = start(&p, &spot);
    let made = p.post("/backup", json!({"new_code": true, "owner_code": CODE}));
    let new = made["code"].as_str().unwrap().to_string();
    p.post("/backup", json!({"typed_back": new}));
    // Either of the two is the owner's. Not the one that was not typed back.
    p.restart_locked();
    let (status, _) = p.call_post(
        "/recover",
        json!({"recovery_code": old, "new_owner_code": "739104"}),
    );
    assert_eq!(status, 200);
}
