//! T-PL-969, the copies: somebody who was erased after a copy was made is in that copy. The file
//! `reeve-erased` next to the copies tells a restore, so that they are erased again before the card
//! is shown, and a STOP they had still holds. All names are invented.

mod common;

use common::{Program, CODE, MONDAY};
use hmac::{Hmac, Mac};
use reeve_app::backup_file::TEST_COST;
use reeve_app::backup_restore::restore;
use reeve_app::backup_write::{fail_at, steps_so_far, Fault};
use reeve_app::chat::Channel;
use reeve_app::core::Options;
use reeve_app::tell::Rules;
use serde_json::{json, Value};
use sha2::Sha256;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

const DAY: u64 = 86_400;
const HOUR: u64 = 3_600;
const NOON: u64 = MONDAY + 4 * DAY + 3 * HOUR;
const PHONE: &str = "+62 812-0000-0001";
const WORDS: &str = "Bisa tolong kirim ulang rincian tagihan kost kamar nomor tiga bulan Februari ke nomor saya yang baru ya terima kasih banyak";
static SPOTS: AtomicUsize = AtomicUsize::new(0);

struct Spot(PathBuf);

impl Spot {
    fn new() -> Spot {
        let n = SPOTS.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("reeve-erasedcopy-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Spot(path)
    }

    fn copies(&self) -> Vec<PathBuf> {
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

/// Two customers with a number each, and a copy that holds both of them.
struct Old {
    p: Program,
    spot: Spot,
    code: String,
}

fn old() -> Old {
    let p = Program::new(true);
    p.set_up();
    let agreed = json!({"how": "said_so", "words": null});
    for (name, phone, email) in [
        ("Sari Contoh", PHONE, "sari@example.test"),
        ("Budi Contoh", "+62 812-0000-0002", "budi@example.test"),
    ] {
        let new = json!({"name": name, "due_day": 1, "amount": 1_500_000, "phone": phone,
            "email": email, "agreed": agreed});
        p.post("/people", new);
    }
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

/// Puts the oldest copy back, later. The old one is left as it is.
fn back(o: &Old, at: u64) -> (Program, PathBuf) {
    let into = Program::new_folder();
    let clock = Arc::new(AtomicU64::new(at));
    restore(
        &o.spot.copies()[0],
        &o.code,
        TEST_COST,
        &into,
        options(&clock),
    )
    .unwrap();
    (Program::existing(into.clone(), at), into)
}

fn all_text(folder: &Path) -> String {
    let mut all = String::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            all.push_str(&String::from_utf8_lossy(&std::fs::read(path).unwrap()).to_lowercase());
        }
    }
    all
}

fn names(p: &Program) -> Vec<String> {
    let all = p.get("/people");
    let rows = all["people"].as_array().unwrap().iter();
    rows.map(|r| r["name"].as_str().unwrap().to_string()).collect()
}

fn erase(o: &Old, alias: &str) {
    o.p.post(&format!("/erase/{alias}"), json!({"owner_code": CODE}));
}

#[test]
fn somebody_erased_after_the_copy_is_erased_again_before_the_card() {
    let mut o = old();
    o.p.wait(HOUR);
    o.p.says("K01", WORDS);
    // The copy holds them.
    let (held, held_in) = back(&o, NOON);
    assert_eq!(names(&held), ["Sari Contoh", "Budi Contoh"]);
    drop(held);
    let _ = std::fs::remove_dir_all(held_in);
    erase(&o, "K01");
    o.p.restart();
    // The file next to the copies holds only the code, when, and a code made with the key.
    let note = std::fs::read_to_string(o.spot.0.join("reeve-erased")).unwrap();
    assert!(note.contains("K01"), "{note}");
    // The note holds codes of 64 random hex letters, so a short digit string would show up by chance:
    // look for the number in the forms it is written in, which are long.
    let long = ["6281200000001", "081200000001", "81200000001", "812-0000-0001", "812 0000 0001"];
    for word in ["sari", "contoh", "example.test", "bisa tolong"].into_iter().chain(long) {
        assert!(!note.to_lowercase().contains(word), "{word} in {note}");
    }
    // Put back: they are not.
    let (p, into) = back(&o, NOON);
    assert_eq!(names(&p), ["Budi Contoh"]);
    let view = p.get("/restore");
    assert_eq!(view["mode"], "card", "{view}");
    assert!(
        view["erased_again"].as_str().unwrap().contains("1 person you erased"),
        "{view}"
    );
    for needle in ["sari", "6281200000001", "081200000001", "bisa tolong kirim ulang"] {
        assert!(!all_text(&into).contains(needle), "{needle}");
    }
    // After a start again it is the same, and Budi is untouched.
    let mut p = p;
    p.restart();
    assert_eq!(names(&p), ["Budi Contoh"]);
    assert!(p.get("/restore")["erased_again"].as_str().unwrap().contains("1 person"));
    assert!(!all_text(&into).contains("sari"));
}

#[test]
fn a_stop_after_the_copy_still_holds_for_the_same_number_after_a_restore() {
    let mut o = old();
    o.p.says("K01", "STOP");
    erase(&o, "K01");
    // The note next to the copies holds the slow codes, not the number and not the fast code.
    let note = std::fs::read_to_string(o.spot.0.join("reeve-erased")).unwrap();
    assert_eq!(note.matches("\"s1:").count(), 2, "{note}");
    let (mut p, _) = back(&o, NOON);
    assert_eq!(names(&p), ["Budi Contoh"]);
    p.post(
        "/people",
        json!({"name": "Dewi Contoh", "due_day": 1, "amount": 900_000, "phone": PHONE,
            "email": null, "agreed": {"how": "said_so", "words": null}}),
    );
    let rows = p.get("/people");
    let dewi = rows["people"].as_array().unwrap().iter().find(|r| r["name"] == "Dewi Contoh");
    assert_eq!(dewi.unwrap()["stopped"], true, "{rows}");
    p.restart();
    let rows = p.get("/people");
    let dewi = rows["people"].as_array().unwrap().iter().find(|r| r["name"] == "Dewi Contoh");
    assert_eq!(dewi.unwrap()["stopped"], true);
}

/// A file as the real Reeve would write it, made with the key that the state holds.
fn note_for(folder: &Path, alias: &str, at: u64, key_of_state: &Value) -> String {
    let key = key_of_state["chat_key"].as_str().unwrap();
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).unwrap();
    mac.update(format!("reeve-erased\n{alias}\n{at}\n").as_bytes());
    let mac: String = mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect();
    let _ = folder;
    json!({"entries": [{"alias": alias, "at": at, "keys": [], "mac": mac}]}).to_string()
}

fn state_of(folder: &Path) -> Value {
    let text = std::fs::read_to_string(folder.join("state.json")).unwrap();
    serde_json::from_str(text.lines().nth(1).unwrap()).unwrap()
}

#[test]
fn a_file_that_is_not_theirs_or_is_older_than_the_copy_erases_nobody() {
    let o = old();
    let state = state_of(&o.p.folder);
    let taken = o.p.now();
    // Not made with this Reeve's key.
    let forged = json!({"entries": [{"alias": "K01", "at": taken + 10, "keys": [], "mac": "00"}]});
    std::fs::write(o.spot.0.join("reeve-erased"), forged.to_string()).unwrap();
    let (p, _) = back(&o, NOON);
    assert_eq!(names(&p), ["Sari Contoh", "Budi Contoh"]);
    assert_eq!(p.get("/restore")["erased_again"], "");
    // Right key, but written before the copy was made: it is about somebody of another time.
    let older = note_for(&o.spot.0, "K01", taken - 1, &state);
    std::fs::write(o.spot.0.join("reeve-erased"), older).unwrap();
    let (p, _) = back(&o, NOON);
    assert_eq!(names(&p), ["Sari Contoh", "Budi Contoh"]);
    // Right key and after the copy: erased.
    let right = note_for(&o.spot.0, "K01", taken + 10, &state);
    std::fs::write(o.spot.0.join("reeve-erased"), right).unwrap();
    let (p, _) = back(&o, NOON);
    assert_eq!(names(&p), ["Budi Contoh"]);
    // A file that is not a file of ours is nothing.
    std::fs::write(o.spot.0.join("reeve-erased"), "not json").unwrap();
    let (p, _) = back(&o, NOON);
    assert_eq!(names(&p), ["Sari Contoh", "Budi Contoh"]);
}

#[test]
fn a_program_that_ends_at_any_step_of_a_restore_that_erases_leaves_the_whole_folder_or_none() {
    let o = old();
    erase(&o, "K01");
    let file = o.spot.copies()[0].clone();
    let clock = Arc::new(AtomicU64::new(NOON));
    let counted = {
        let into = Program::new_folder();
        fail_at(None);
        restore(&file, &o.code, TEST_COST, &into, options(&clock)).unwrap();
        let n = steps_so_far();
        let _ = std::fs::remove_dir_all(&into);
        n
    };
    assert!(counted >= 5, "{counted}");
    for step in 1..=counted {
        let into = Program::new_folder();
        fail_at(Some((step, Fault::Crash)));
        let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            restore(&file, &o.code, TEST_COST, &into, options(&clock))
        }));
        fail_at(None);
        assert!(ended.is_err(), "step {step} is a step");
        // Whole, and without them, or not there.
        if into.exists() {
            let p = Program::existing(into.clone(), NOON);
            assert_eq!(names(&p), ["Budi Contoh"], "step {step}");
            assert!(!all_text(&into).contains("sari"), "step {step}");
        }
        let _ = std::fs::remove_dir_all(&into);
    }
}

#[test]
fn the_folder_that_cannot_be_written_is_said() {
    let o = old();
    // The folder of the copies is not there any more when the owner erases.
    std::fs::remove_dir_all(&o.spot.0).unwrap();
    erase(&o, "K01");
    let home = o.p.get("/home");
    let lines = ["attention", "activity"].iter().flat_map(|k| home[k].as_array().unwrap().clone());
    let day: String = lines.map(|l| l["text"].as_str().unwrap().to_string()).collect();
    assert!(day.contains("K01 is erased, but the folder of your copies could not be written"), "{day}");
    // Nothing is left of them in the files that are there.
    assert!(!all_text(&o.p.folder).contains("sari"));
    std::fs::create_dir_all(&o.spot.0).unwrap();
}

#[test]
fn a_folder_that_was_away_keeps_a_thing_on_the_desk_until_the_note_is_written() {
    let mut o = old();
    let away = o.spot.0.with_extension("away");
    let _ = std::fs::remove_dir_all(&away);
    std::fs::rename(&o.spot.0, &away).unwrap();
    erase(&o, "K01");
    let thing = |o: &Old| {
        let open = o.p.open();
        open.into_iter().any(|c| c["kind"] == "for_you" && c.to_string().contains("not in the folder of your copies"))
    };
    assert!(thing(&o));
    // Days pass; it is not given up, also after a start again.
    o.p.wait(5 * DAY);
    o.p.restart();
    assert!(thing(&o));
    assert!(!away.join("reeve-erased").exists());
    // The folder is there once: the note is written and the thing is gone.
    std::fs::rename(&away, &o.spot.0).unwrap();
    o.p.wait(HOUR);
    assert!(!thing(&o));
    let note = std::fs::read_to_string(o.spot.0.join("reeve-erased")).unwrap();
    assert!(note.contains("K01"), "{note}");
}
