//! T-PL-965: a copy is put back into an empty folder. Nothing leaves until the owner has seen what
//! the old Reeve may have sent since the copy; everything asks again; every person may have written
//! STOP; the file is looked at before anything is written, and a program that ends at any step
//! leaves the whole folder or none. All names are invented.

mod common;

use common::{Program, CODE, MONDAY};
use reeve_app::backup_file::TEST_COST;
use reeve_app::backup_restore::{restore, RestoreError};
use reeve_app::backup_write::{fail_at, steps_so_far, Fault};
use reeve_app::chat::Channel;
use reeve_app::core::Options;
use reeve_app::tell::Rules;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

const DAY: u64 = 86_400;
const HOUR: u64 = 3_600;
static SPOTS: AtomicUsize = AtomicUsize::new(0);

struct Spot(PathBuf);

impl Spot {
    fn new() -> Spot {
        let n = SPOTS.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("reeve-restore-{}-{n}", std::process::id()));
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
        fail_at(None);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An old Reeve with people, an approved reminder, a bill, an advance, and copies in a folder.
struct Old {
    p: Program,
    spot: Spot,
    code: String,
}

fn old() -> Old {
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000), ("Budi Contoh", 1, 1_250_000)]);
    p.post("/bills", json!({"text": "Supplier: Toko Makmur\nNumber: M-0391\nDate: 2027-01-05\nDue: 2027-01-19\nFlour; 4 sack; 310.000"}));
    p.post(
        "/lists/pay",
        json!({"name": "Dewi Contoh", "number": 2_340_000}),
    );
    p.post("/pay/advances", json!({"person": "pay-1", "amount": 300_000, "reason": "Advance of the 8th", "date": "2027-01-08"}));
    p.post(
        "/pay/2027-01/person/pay-1",
        json!({"mode": {"kind": "daily", "rate": 90_000, "halves": 52}}),
    );
    let spot = Spot::new();
    p.post("/backup", json!({"folder": spot.0.to_string_lossy()}));
    let code = p.post("/backup", json!({"make_code": true}))["code"]
        .as_str()
        .unwrap()
        .to_string();
    p.post("/backup", json!({"typed_back": code}));
    Old { p, spot, code }
}

fn options(clock: &Arc<AtomicU64>) -> Options {
    let clock = clock.clone();
    Options {
        practice: false,
        clock: Box::new(move || Some(clock.load(Ordering::SeqCst))),
        proposer: Box::new(Rules),
        rounds: 2,
        channel: Channel::practice(),
    }
}

/// Puts the oldest copy back, a few days later. The old one is left as it is.
fn back(o: &Old, at: u64) -> (Program, PathBuf) {
    let into = Program::new_folder();
    let clock = Arc::new(AtomicU64::new(at));
    restore(
        &o.spot.files()[0],
        &o.code,
        TEST_COST,
        &into,
        options(&clock),
    )
    .unwrap();
    (Program::existing(into.clone(), at), into)
}

fn sent(p: &Program, alias: &str) -> usize {
    p.thread(alias)
        .iter()
        .filter(|(from, _)| from == "business")
        .count()
}

fn state_of(folder: &Path) -> Value {
    let text = std::fs::read_to_string(folder.join("state.json")).unwrap();
    serde_json::from_str(text.lines().nth(1).unwrap()).unwrap()
}

/// The same day as the first reminder was due (Friday 29 January, 08:00), at noon.
const NOON: u64 = MONDAY + 4 * DAY + 3 * HOUR;

#[test]
fn a_restored_reeve_holds_everything_until_the_owner_has_seen_what_may_have_been_sent() {
    let o = old();
    // The old one goes on: the Friday run asks, and the owner says send, to Sari only.
    o.p.wait(4 * DAY - HOUR);
    let card = o.p.only("send_messages");
    o.p.decide(&card, json!({"answer": "send", "leave_out": ["K02"]}));
    o.p.wait(2 * HOUR);
    assert_eq!(sent(&o.p, "K01"), 1);
    let (p, _) = back(&o, NOON);
    let view = p.get("/restore");
    assert_eq!(view["mode"], "card", "{view}");
    assert!(view["message"]
        .as_str()
        .unwrap()
        .contains("Monday 25 January, 09:00"));
    let lines = view["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 2, "{view}");
    assert!(lines.iter().all(|l| l["answer"] == "open"));
    assert_eq!(view["people"].as_array().unwrap().len(), 2);
    assert!(view["removed_again"].as_str().unwrap().contains("removed"));
    assert_eq!(view["cannot_know"].as_array().unwrap().len(), 3);
    // Nothing leaves, and no run starts, for a day.
    p.wait(2 * HOUR);
    assert_eq!(sent(&p, "K01") + sent(&p, "K02"), 0);
    assert!(
        p.open().iter().all(|c| c["kind"] != "send_messages"),
        "{:#?}",
        p.open()
    );
    // A wrong owner code changes nothing.
    let before = std::fs::read(p.folder.join("receipts.jsonl")).unwrap();
    let said = json!({"lines": [], "people": [], "nobody_stopped": true, "owner_code": "000000"});
    assert_eq!(p.call_post("/restore", said).0, 403);
    assert_eq!(
        std::fs::read(p.folder.join("receipts.jsonl")).unwrap(),
        before
    );
    assert_eq!(p.get("/restore")["mode"], "card");
    // An answer for a message that is not on the card is refused before the code is tried.
    let (status, _) = p.call_post(
        "/restore",
        json!({"lines": [{"id": "due-99", "answer": "left"}], "owner_code": CODE}),
    );
    assert_eq!(status, 422);
    // Sari's reminder left, Budi's did not; nobody stopped.
    let said = json!({
        "lines": [{"id": "due-1", "answer": "left"}, {"id": "due-2", "answer": "did_not"}],
        "people": [], "nobody_stopped": true, "owner_code": CODE
    });
    p.post("/restore", said);
    let view = p.get("/restore");
    assert_eq!(view["mode"], "done", "{view}");
    // What did not leave asks as usual: one card, for Budi only. Sari's never comes again.
    p.wait(2 * HOUR);
    let card = p.only("send_messages");
    let who: Vec<&str> = card["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["to"]["alias"].as_str().unwrap())
        .collect();
    assert_eq!(who, ["K02"], "{card}");
    // Answered once, and a start again changes nothing of it.
    assert_eq!(
        p.call_post(
            "/restore",
            json!({"nobody_stopped": true, "owner_code": CODE})
        )
        .0,
        409
    );
    let mut p = p;
    p.restart();
    assert_eq!(p.get("/restore")["mode"], "done");
}

#[test]
fn a_person_who_may_have_stopped_gets_nothing_until_the_owner_has_said() {
    let o = old();
    let (mut p, _) = back(&o, NOON);
    let said = json!({
        "lines": [{"id": "due-1", "answer": "did_not"}, {"id": "due-2", "answer": "did_not"}],
        "people": [{"alias": "K01", "stopped": true}], "nobody_stopped": false, "owner_code": CODE
    });
    p.post("/restore", said);
    let view = p.get("/restore");
    assert_eq!(view["mode"], "people");
    assert_eq!(view["people"][0]["answer"], "stopped");
    assert_eq!(view["people"][1]["answer"], "open");
    assert!(std::fs::read_to_string(p.folder.join("receipts.jsonl"))
        .unwrap()
        .contains("contact_stopped"));
    // Sari stopped: she is not on the run that asks. Budi may have: he is, and it is held.
    p.wait(2 * HOUR);
    let run = p
        .open()
        .into_iter()
        .find(|c| c["kind"] == "send_messages")
        .unwrap();
    let who: Vec<&str> = run["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["to"]["alias"].as_str().unwrap())
        .collect();
    assert_eq!(who, ["K02"], "{run}");
    p.decide(&run, json!({"answer": "send"}));
    p.wait(HOUR);
    assert_eq!(sent(&p, "K02"), 0, "{:?}", p.thread("K02"));
    // Budi writes: his words wait behind the question that holds everything to him.
    p.says("K02", "Boleh bayar tanggal 5?");
    let kinds: Vec<String> = p
        .open()
        .iter()
        .map(|c| c["customer"]["wrote"].to_string())
        .collect();
    assert_eq!(kinds, ["\"\""], "only the stop question is open: {kinds:?}");
    assert_eq!(sent(&p, "K02"), 0, "{:?}", p.thread("K02"));
    // Budi did not write STOP, says the owner on the card of the restore: the question is gone,
    // his words ask as usual, and what waited for him goes. Sari's STOP holds.
    p.post(
        "/restore",
        json!({"people": [{"alias": "K02", "stopped": false}], "owner_code": CODE}),
    );
    assert_eq!(p.get("/restore")["mode"], "done");
    let ask = p
        .open()
        .into_iter()
        .find(|c| c["customer"]["wrote"] == "Boleh bayar tanggal 5?")
        .unwrap_or_else(|| panic!("{:#?}", p.open()));
    p.decide(
        &ask,
        json!({"answer": "own_words", "text": "Boleh, tidak apa-apa."}),
    );
    p.wait(2 * HOUR);
    assert_eq!(sent(&p, "K02"), 2, "{:?}", p.thread("K02"));
    assert_eq!(sent(&p, "K01"), 0);
}

#[test]
fn what_the_state_holds_comes_back_unchanged_the_bills_and_the_pay_included() {
    let o = old();
    let (p, into) = back(&o, NOON);
    let was = state_of(&o.p.folder);
    let now = state_of(&into);
    for part in [
        "bills", "pay", "people", "lists", "facts", "answers", "chat_key", "setup",
    ] {
        assert_eq!(was.get(part), now.get(part), "{part}");
    }
    // They are not empty: there was something to bring back.
    assert!(now["bills"].to_string().contains("Toko Makmur"));
    assert!(now["pay"].to_string().contains("Advance of the 8th"));
    assert!(now["restore"].is_object());
    // And they read the same.
    assert_eq!(p.get("/bills")["bills"], o.p.get("/bills")["bills"]);
    assert_eq!(
        p.get("/pay/2027-01")["people"],
        o.p.get("/pay/2027-01")["people"]
    );
}

/// A business that sends by hand, with a message that waits for the owner's hands, and a copy.
fn old_by_hand() -> Old {
    let mut p = Program::new(true);
    p.restart_by(Channel::by_hand());
    p.approved(&[("Sari Contoh", 5, 1_500_000), ("Budi Contoh", 5, 1_100_000)]);
    p.post("/people/K01", json!({"phone": "+62 812-0000-0001"}));
    let mut card = None;
    for _ in 0..40 {
        card = p.open().into_iter().find(|c| c["kind"] == "send_messages");
        if card.is_some() {
            break;
        }
        p.post("/practice/skip", json!({"to": "next_event"}));
    }
    p.decide(&card.expect("a run"), json!({"answer": "send"}));
    p.clock.fetch_add(11 * 60, Ordering::SeqCst);
    p.tick();
    let spot = Spot::new();
    p.post("/backup", json!({"folder": spot.0.to_string_lossy()}));
    let code = p.post("/backup", json!({"make_code": true}))["code"]
        .as_str()
        .unwrap()
        .to_string();
    p.post("/backup", json!({"typed_back": code}));
    Old { p, spot, code }
}

#[test]
fn the_messages_by_hand_come_back_unchanged_and_none_is_opened_by_itself() {
    let o = old_by_hand();
    let at = o.p.now() + 2 * HOUR;
    let before = o.p.get("/hand");
    assert_eq!(before["messages"].as_array().unwrap().len(), 2, "{before}");
    let (mut p, into) = back(&o, at);
    let was = state_of(&o.p.folder);
    let now = state_of(&into);
    assert_eq!(was.get("hand"), now.get("hand"));
    assert!(now["hand"].to_string().contains("Sari Contoh"));
    // They read the same: the same messages, none of them opened, the same words.
    let after = p.get("/hand");
    let rows = |v: &Value| -> Vec<(String, String)> {
        let all = v["messages"].as_array().unwrap().iter();
        all.map(|m| (m["id"].to_string(), m["text"].to_string())).collect()
    };
    assert_eq!(rows(&before), rows(&after));
    let opened = |v: &Value| v["messages"].as_array().unwrap().iter().any(|m| m["opened_on"] != Value::Null);
    assert!(!opened(&after));
    // Time passes and the program starts again: nothing was opened, nothing was said sent.
    p.wait(2 * DAY);
    p.restart();
    let later = p.get("/hand");
    assert!(!opened(&later));
    assert!(later["messages"]
        .as_array()
        .unwrap()
        .iter()
        .all(|m| m["answered_on"] == Value::Null));
}

#[test]
fn a_file_that_is_wrong_is_refused_in_words_and_nothing_is_written() {
    let o = old();
    let file = o.spot.files()[0].clone();
    let good = std::fs::read(&file).unwrap();
    let clock = Arc::new(AtomicU64::new(NOON));
    let target = Program::new_folder();
    let nothing_left = |why: &str| {
        assert!(!target.exists(), "{why}: the folder was made");
        let hidden = target.parent().unwrap().join(format!(
            ".{}.restoring",
            target.file_name().unwrap().to_string_lossy()
        ));
        assert!(!hidden.exists(), "{why}: something is left");
    };
    let bad = Spot::new();
    let try_it = |bytes: &[u8], code: &str| {
        let f = bad.0.join("copy.age");
        std::fs::write(&f, bytes).unwrap();
        restore(&f, code, TEST_COST, &target, options(&clock))
    };
    // A wrong code, and a code with one character changed.
    assert_eq!(
        try_it(&good, "AAAA-AAAA-AAAA-AAAA-AAAA-AAAA").unwrap_err(),
        RestoreError::WrongCode
    );
    let mut one = o.code.clone().into_bytes();
    let at = one.iter().position(|b| *b != b'-').unwrap();
    one[at] = if one[at] == b'0' { b'1' } else { b'0' };
    assert_eq!(
        try_it(&good, &String::from_utf8(one).unwrap()).unwrap_err(),
        RestoreError::WrongCode
    );
    nothing_left("wrong code");
    // Cut at many places, one byte changed at many places: damaged, never "wrong code" by luck.
    let step = (good.len() / 40).max(1);
    for cut in (0..good.len()).step_by(step) {
        let why = try_it(&good[..cut], &o.code).unwrap_err();
        assert!(
            matches!(why, RestoreError::Damaged | RestoreError::WrongCode),
            "cut {cut}: {why:?}"
        );
        nothing_left("cut");
    }
    for at in (0..good.len()).step_by(step) {
        let mut bytes = good.clone();
        bytes[at] ^= 1;
        let why = try_it(&bytes, &o.code).unwrap_err();
        assert!(
            matches!(why, RestoreError::Damaged | RestoreError::WrongCode),
            "byte {at}: {why:?}"
        );
        nothing_left("changed");
    }
    // No file, and a folder that is not empty.
    let none = bad.0.join("none.age");
    assert_eq!(
        restore(&none, &o.code, TEST_COST, &target, options(&clock)).unwrap_err(),
        RestoreError::Missing
    );
    let full = Spot::new();
    std::fs::write(full.0.join("something"), b"x").unwrap();
    assert_eq!(
        restore(&file, &o.code, TEST_COST, &full.0, options(&clock)).unwrap_err(),
        RestoreError::NotEmpty
    );
    assert!(full.0.join("something").exists());
    for why in [
        RestoreError::WrongCode,
        RestoreError::Damaged,
        RestoreError::NotEmpty,
        RestoreError::Missing,
        RestoreError::TooNew,
    ] {
        assert_ne!(why.words()[0], why.words()[1]);
    }
    // The right one works, into an empty folder that was asked for.
    let empty = Spot::new();
    assert!(restore(&file, &o.code, TEST_COST, &empty.0, options(&clock)).is_ok());
    assert!(empty.0.join("state.json").exists() && empty.0.join("receipts.jsonl").exists());
}

#[test]
fn a_program_that_ends_at_any_step_of_a_restore_leaves_the_whole_folder_or_none() {
    let o = old();
    let file = o.spot.files()[0].clone();
    let clock = Arc::new(AtomicU64::new(NOON));
    let counted = {
        let into = Program::new_folder();
        fail_at(None);
        restore(&file, &o.code, TEST_COST, &into, options(&clock)).unwrap();
        let n = steps_so_far();
        let _ = std::fs::remove_dir_all(&into);
        n
    };
    assert!((5..=12).contains(&counted), "{counted}");
    for step in 1..=counted {
        let into = Program::new_folder();
        fail_at(Some((step, Fault::Crash)));
        let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            restore(&file, &o.code, TEST_COST, &into, options(&clock))
        }));
        fail_at(None);
        assert!(ended.is_err(), "step {step} is a step");
        // Either the whole folder is there, and starts, or the name is free.
        if into.exists() {
            let p = Program::existing(into.clone(), NOON);
            assert_eq!(p.get("/restore")["mode"], "card", "step {step}");
        }
        // The next try works and cleans up.
        let _ = std::fs::remove_dir_all(&into);
        restore(&file, &o.code, TEST_COST, &into, options(&clock)).unwrap();
        let hidden = into.parent().unwrap().join(format!(
            ".{}.restoring",
            into.file_name().unwrap().to_string_lossy()
        ));
        assert!(!hidden.exists(), "step {step}");
        let _ = std::fs::remove_dir_all(&into);
    }
}

#[test]
fn everything_asks_again_after_a_restore() {
    let o = old();
    // The reminders earn "by itself": clean runs, and the owner's yes.
    for _ in 0..reeve_control::autonomy::MESSAGE_CLEAN_RUNS {
        let mut card = None;
        for _ in 0..40 {
            card =
                o.p.open()
                    .into_iter()
                    .find(|c| c["kind"] == "send_messages");
            if card.is_some() {
                break;
            }
            o.p.post("/practice/skip", json!({"to": "next_event"}));
        }
        o.p.decide(&card.expect("a run asks"), json!({"answer": "send"}));
        o.p.clock.fetch_add(601, Ordering::SeqCst);
        o.p.tick();
        o.p.clock.fetch_add(1, Ordering::SeqCst);
        o.p.tick();
    }
    while let Some(c) = o.p.open().into_iter().find(|c| c["kind"] == "more_trust") {
        o.p.decide(&c, json!({"answer": "approve", "owner_code": CODE}));
    }
    let level = |p: &Program| {
        p.get("/home")["automations"][0]["trust"]["level"]
            .as_str()
            .unwrap_or("off")
            .to_string()
    };
    assert_eq!(level(&o.p), "by_itself");
    // A copy now, put back.
    o.p.post("/backup", json!({"now": true}));
    let newest = o.spot.files().pop().unwrap();
    let into = Program::new_folder();
    let at = o.p.now() + HOUR;
    let clock = Arc::new(AtomicU64::new(at));
    restore(&newest, &o.code, TEST_COST, &into, options(&clock)).unwrap();
    let p = Program::existing(into, at);
    assert_ne!(level(&p), "by_itself");
    assert!(std::fs::read_to_string(p.folder.join("receipts.jsonl"))
        .unwrap()
        .contains("restored_from_copy"));
}

#[test]
fn a_message_that_waited_in_the_copy_asks_again_and_does_not_leave_by_itself() {
    let o = old();
    // Friday 08:00: the owner says send. The ten minutes are running when the copy is made.
    o.p.wait(4 * DAY - HOUR);
    let card = o.p.only("send_messages");
    o.p.decide(&card, json!({"answer": "send"}));
    o.p.post("/backup", json!({"now": true}));
    // The old one goes on, and sends it.
    o.p.wait(HOUR);
    assert_eq!(sent(&o.p, "K01"), 1);
    // The copy of the moment of the yes (08:00), not the one that was made after it left.
    let waiting = o
        .spot
        .files()
        .into_iter()
        .find(|f| f.to_string_lossy().contains("-0800-g"))
        .unwrap();
    let into = Program::new_folder();
    let clock = Arc::new(AtomicU64::new(NOON));
    restore(&waiting, &o.code, TEST_COST, &into, options(&clock)).unwrap();
    let p = Program::existing(into, NOON);
    // What the copy holds of the chat is history: nothing is added to it.
    let before = sent(&p, "K01") + sent(&p, "K02");
    p.post(
        "/restore",
        json!({"nobody_stopped": true, "owner_code": CODE}),
    );
    p.wait(2 * HOUR);
    // It does not leave by itself: it is a question again, and only the owner's yes sends it.
    assert_eq!(sent(&p, "K01") + sent(&p, "K02"), before);
    let again = p.only("send_messages");
    assert_eq!(again["messages"].as_array().unwrap().len(), 2, "{again}");
}

#[test]
fn a_message_that_is_not_answered_does_not_go_and_a_copy_that_does_not_match_itself_is_refused() {
    let o = old();
    let (p, _) = back(&o, NOON);
    // Only Sari's is answered ("it left"). Budi's is not: it does not go either.
    let said = json!({"lines": [{"id": "due-1", "answer": "left"}], "nobody_stopped": true, "owner_code": CODE});
    p.post("/restore", said);
    assert_eq!(p.get("/restore")["lines"][1]["answer"], "open");
    p.wait(2 * HOUR);
    assert!(
        p.open().iter().all(|c| c["kind"] != "send_messages"),
        "{:#?}",
        p.open()
    );
    assert_eq!(sent(&p, "K01") + sent(&p, "K02"), 0);
    // A copy whose manifest says more receipts than the file holds is damaged, also when it opens.
    let plain = reeve_app::backup_file::open(
        &std::fs::read(&o.spot.files()[0]).unwrap(),
        &o.code,
        TEST_COST,
    )
    .unwrap();
    let mut manifest = plain.manifest.clone();
    manifest.receipts += 1;
    let public = reeve_app::backup_file::public_of(&o.code, TEST_COST).unwrap();
    let forged = reeve_app::backup_file::seal(manifest, plain.files.clone(), &public).unwrap();
    let bad = Spot::new();
    let file = bad.0.join("forged.age");
    std::fs::write(&file, forged).unwrap();
    let into = Program::new_folder();
    let clock = Arc::new(AtomicU64::new(NOON));
    let why = restore(&file, &o.code, TEST_COST, &into, options(&clock)).unwrap_err();
    assert_eq!(why, RestoreError::Damaged);
    assert!(!into.exists());
}

#[test]
fn an_answer_of_the_owner_that_waited_in_the_copy_does_not_leave_by_itself_either() {
    let mut o = old();
    o.p.says("K01", "Boleh bayar tanggal 5?");
    let ask =
        o.p.open()
            .into_iter()
            .find(|c| c["customer"]["wrote"] == "Boleh bayar tanggal 5?")
            .unwrap();
    o.p.decide(
        &ask,
        json!({"answer": "own_words", "text": "Boleh, tidak apa-apa."}),
    );
    // The ten minutes are running when the copy is made; the old one never gets to send it here.
    o.p.post("/backup", json!({"now": true}));
    let newest = o.spot.files().pop().unwrap();
    let into = Program::new_folder();
    let clock = Arc::new(AtomicU64::new(NOON));
    restore(&newest, &o.code, TEST_COST, &into, options(&clock)).unwrap();
    let p = Program::existing(into, NOON);
    let before = sent(&p, "K01");
    p.post(
        "/restore",
        json!({"nobody_stopped": true, "owner_code": CODE}),
    );
    p.wait(2 * HOUR);
    assert_eq!(sent(&p, "K01"), before, "{:?}", p.thread("K01"));
    let again = p.only("send_messages");
    let text = again["messages"][0]["text"].as_str().unwrap();
    assert!(text.starts_with("Boleh, tidak apa-apa."), "{again}");
}

#[test]
fn the_locked_window_does_not_say_it_goes_on_while_a_copy_waits_for_its_answer() {
    let o = old();
    let (p, _) = back(&o, NOON);
    let held = "This Reeve was put back from a copy: nothing goes out until you have answered the card.";
    assert_eq!(p.get("/lock")["holds"], held);
    p.post(
        "/restore",
        json!({"nobody_stopped": true, "owner_code": CODE}),
    );
    assert_eq!(p.get("/lock")["holds"], Value::Null);
}

/// A copy put back at once: no message was due since, and the card does not speak of messages below.
#[test]
fn a_card_with_no_due_message_asks_only_who_wrote_stop() {
    let o = old();
    let (p, _) = back(&o, o.p.now());
    let view = p.get("/restore");
    assert_eq!(view["lines"].as_array().unwrap().len(), 0, "{view}");
    let said = view["message"].as_str().unwrap();
    assert!(!said.contains("below"), "{said}");
    assert!(
        said.ends_with("No message was due since then. Nothing leaves until you have said who wrote STOP."),
        "{said}"
    );
    let done = p.post(
        "/restore",
        json!({"people": [{"alias": "K01", "stopped": false}], "owner_code": CODE}),
    );
    assert_eq!(
        done["message"],
        "Reeve goes on. 1 person gets nothing until you have said if they wrote STOP."
    );
    let after = p.get("/restore");
    assert!(after["message"].as_str().unwrap().contains("Somebody may have written STOP"), "{after}");
}
