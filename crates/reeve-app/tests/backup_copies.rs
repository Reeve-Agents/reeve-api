//! T-PL-964: copies of the workspace are made into a folder the owner chose, kept by age, and a
//! failure tells why and never stops Reeve. All names and numbers are invented.

mod common;

use common::{Program, CODE, MONDAY};
use reeve_app::api::CopyKind;
use reeve_app::backup::Copy;
use reeve_app::backup_file::{self, TEST_COST};
use reeve_app::backup_run::retention;
use reeve_app::backup_write::{fail_at, steps_so_far, Fault};
use serde_json::{json, Value};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const DAY: u64 = 86_400;
const HOUR: u64 = 3_600;
static FOLDERS: AtomicUsize = AtomicUsize::new(0);

/// A folder of its own, outside the workspace, taken away at the end.
struct Spot(PathBuf);

impl Spot {
    fn new() -> Spot {
        let n = FOLDERS.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("reeve-copies-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Spot(path)
    }

    fn text(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }

    /// The copies in it, oldest name first.
    fn copies(&self) -> Vec<PathBuf> {
        let mut all: Vec<PathBuf> = std::fs::read_dir(&self.0)
            .map(|d| d.map(|e| e.unwrap().path()).collect())
            .unwrap_or_default();
        all.retain(|p| p.extension().is_some_and(|e| e == "age"));
        all.sort();
        all
    }

    fn partials(&self) -> usize {
        std::fs::read_dir(&self.0)
            .map(|d| {
                d.filter(|e| {
                    e.as_ref()
                        .unwrap()
                        .file_name()
                        .to_string_lossy()
                        .ends_with(".partial")
                })
                .count()
            })
            .unwrap_or(0)
    }
}

impl Drop for Spot {
    fn drop(&mut self) {
        fail_at(None);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Starts the copies: the folder, the code, the code typed back. Returns the code.
fn start(p: &Program, spot: &Spot) -> String {
    p.post("/backup", json!({"folder": spot.text()}));
    let made = p.post("/backup", json!({"make_code": true}));
    let code = made["code"].as_str().unwrap().to_string();
    p.post("/backup", json!({"typed_back": code}));
    code
}

fn open(file: &Path, code: &str) -> backup_file::Plain {
    backup_file::open(&std::fs::read(file).unwrap(), code, TEST_COST).unwrap()
}

/// Something that matters was written: a pause and going on again are receipts.
fn something_matters(p: &Program) {
    p.post("/pause", json!({"on": true}));
    p.post("/pause", json!({"on": false, "owner_code": CODE}));
}

#[test]
fn the_first_copy_is_made_when_the_code_is_typed_back_and_not_before() {
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    let spot = Spot::new();
    p.post("/backup", json!({"folder": spot.text()}));
    assert_eq!(p.get("/backup")["mode"], "needs_code");
    let made = p.post("/backup", json!({"make_code": true}));
    let code = made["code"].as_str().unwrap().to_string();
    assert_eq!(code.len(), 29, "six groups of four, with dashes");
    // The code is shown once. It is not in the view, and not in what is kept.
    let view = p.get("/backup");
    assert_eq!(view["mode"], "needs_typed_back");
    assert!(!view.to_string().contains(&code));
    assert!(spot.copies().is_empty());
    // Wrong ones change nothing, and five of them close it.
    for left in [4, 3, 2, 1] {
        let (status, said) = p.call_post(
            "/backup",
            json!({"typed_back": "AAAA-AAAA-AAAA-AAAA-AAAA-AAAA"}),
        );
        assert_eq!(status, 403);
        assert_eq!(said["error"]["code"], "code_wrong");
        assert!(said["error"]["next_step"]
            .as_str()
            .unwrap()
            .contains(&format!("left: {left}")));
    }
    let (status, said) = p.call_post(
        "/backup",
        json!({"typed_back": "AAAA-AAAA-AAAA-AAAA-AAAA-AAAA"}),
    );
    assert_eq!(
        (status, said["error"]["code"].as_str()),
        (429, Some("code_locked"))
    );
    // Closed also for the right one, until the time is over (the real clock, not the practice one).
    let (status, _) = p.call_post("/backup", json!({"typed_back": code}));
    assert_eq!(status, 429);
    assert!(spot.copies().is_empty());
    assert_eq!(p.get("/backup")["mode"], "needs_typed_back");
}

#[test]
fn a_copy_opens_with_the_code_and_holds_what_is_needed_and_nothing_in_the_clear() {
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    let spot = Spot::new();
    p.post("/backup", json!({"folder": spot.text()}));
    let code = p.post("/backup", json!({"make_code": true}))["code"]
        .as_str()
        .unwrap()
        .to_string();
    // As a person types it: small letters, no dashes.
    let typed = code.replace('-', "").to_lowercase();
    let said = p.post("/backup", json!({"typed_back": typed}));
    assert!(
        said["message"]
            .as_str()
            .unwrap()
            .contains("first copy is made"),
        "{said}"
    );
    let view = p.get("/backup");
    assert_eq!(view["mode"], "working");
    assert_eq!(view["copies"].as_array().unwrap().len(), 1);
    assert_eq!(view["codes"].as_array().unwrap().len(), 1);
    assert_eq!(view["codes"][0]["current"], true);
    let files = spot.copies();
    assert_eq!(files.len(), 1);
    let plain = open(&files[0], &code);
    let names: Vec<&str> = plain.files.iter().map(|(n, _)| n.as_str()).collect();
    assert!(
        names.contains(&"state.json") && names.contains(&"receipts.jsonl"),
        "{names:?}"
    );
    assert_eq!(plain.manifest.generation, 1);
    assert!(plain.manifest.receipts > 0);
    // What is inside is what is on the disk of the workspace.
    let state = &plain
        .files
        .iter()
        .find(|(n, _)| n == "state.json")
        .unwrap()
        .1;
    assert!(String::from_utf8_lossy(state).contains("Sari Contoh"));
    // Nowhere in the copy file, in the folder, or in the workspace is a name, a number, the owner
    // code, or the recovery code in the clear, besides in the state that stays on the computer.
    let bytes = std::fs::read(&files[0]).unwrap();
    for needle in [
        "Sari Contoh",
        "Kost Contoh",
        "1500000",
        "state.json",
        "receipts",
    ] {
        assert!(
            !bytes.windows(needle.len()).any(|w| w == needle.as_bytes()),
            "{needle} is in the copy"
        );
    }
    let plain_code = code.replace('-', "");
    let mut looked = 0;
    for dir in [&spot.0, &p.folder] {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
                assert!(
                    !text.contains(&code) && !text.contains(&plain_code),
                    "{path:?}"
                );
                looked += 1;
            }
        }
    }
    assert!(looked >= 4);
    // A wrong code opens nothing, and says so.
    let wrong = backup_file::open(&bytes, "AAAA-AAAA-AAAA-AAAA-AAAA-AAAA", TEST_COST);
    assert_eq!(wrong.unwrap_err(), backup_file::OpenError::WrongCode);
}

#[test]
fn a_copy_is_made_each_day_after_two_and_after_an_hour_when_something_mattered() {
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    let spot = Spot::new();
    start(&p, &spot);
    assert_eq!(spot.copies().len(), 1);
    // Nothing happens, and there is no copy within the day.
    p.wait(8 * HOUR);
    assert_eq!(spot.copies().len(), 1);
    // The new day, but not before two in the night.
    let two = MONDAY - 9 * HOUR + DAY + 2 * HOUR;
    p.wait(two - 1_800 - p.now());
    assert_eq!(spot.copies().len(), 1);
    p.wait(3_600);
    assert_eq!(spot.copies().len(), 2, "{}", p.get("/backup"));
    // Something that matters: a copy after the hour, and not again for what did not matter.
    something_matters(&p);
    p.wait(HOUR / 4);
    assert_eq!(spot.copies().len(), 2);
    p.wait(HOUR);
    assert_eq!(spot.copies().len(), 3);
    p.wait(3 * HOUR);
    assert_eq!(spot.copies().len(), 3);
    let view = p.get("/backup");
    assert!(
        view["next_copy"]["text"]
            .as_str()
            .unwrap()
            .contains("02:00"),
        "{view}"
    );
    // The generation counts, and the newest copy holds the newest receipts.
    let code_files = spot.copies();
    let names: Vec<String> = code_files
        .iter()
        .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert!(
        names[0].contains("-g1-") && names[1].contains("-g2-") && names[2].contains("-g3-"),
        "{names:?}"
    );
}

#[test]
fn a_program_that_starts_again_goes_on_with_the_same_copies() {
    let mut p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    let spot = Spot::new();
    start(&p, &spot);
    let before = p.get("/backup");
    p.restart();
    assert_eq!(p.get("/backup")["copies"], before["copies"]);
    p.wait(2 * HOUR);
    assert_eq!(spot.copies().len(), 1);
    p.wait(DAY);
    assert_eq!(spot.copies().len(), 2);
}

#[test]
fn a_folder_that_does_not_work_is_refused_in_words() {
    let p = Program::new(true);
    p.set_up();
    let spot = Spot::new();
    let file = spot.0.join("not-a-folder");
    std::fs::write(&file, b"x").unwrap();
    let inside = p.folder.join("copies");
    std::fs::create_dir_all(&inside).unwrap();
    for (folder, words) in [
        ("copies", "whole path"),
        (spot.0.join("nowhere").to_str().unwrap(), "not there"),
        (file.to_str().unwrap(), "not there"),
        (inside.to_str().unwrap(), "inside Reeve's own folder"),
        (p.folder.to_str().unwrap(), "inside Reeve's own folder"),
    ] {
        let (status, said) = p.refused("/backup", json!({"folder": folder}));
        assert_eq!(status, 422, "{folder}");
        assert!(said.contains(words), "{folder}: {said}");
    }
    assert!(p.get("/backup")["folder"].is_null());
    // Only one thing at a time, a code only with a folder, and nothing to type back before a code.
    assert_eq!(
        p.refused("/backup", json!({"make_code": true, "now": true}))
            .0,
        422
    );
    let (_, said) = p.refused("/backup", json!({"make_code": true}));
    assert!(said.contains("Choose the folder"), "{said}");
    p.post("/backup", json!({"folder": spot.text()}));
    let (_, said) = p.refused(
        "/backup",
        json!({"typed_back": "AAAA-AAAA-AAAA-AAAA-AAAA-AAAA"}),
    );
    assert!(said.contains("no new code"), "{said}");
    // The test file is gone again.
    assert!(std::fs::read_dir(&spot.0)
        .unwrap()
        .all(|e| e.unwrap().file_name() == "not-a-folder"));
    // The folder is on the same disk as Reeve here, and the screen says what that means.
    let warning = p.get("/backup")["warning"].as_str().map(String::from);
    assert!(warning.is_some_and(|w| w.contains("same disk")));
}

#[test]
fn a_failure_says_why_keeps_the_old_copies_and_never_stops_reeve() {
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    let spot = Spot::new();
    start(&p, &spot);
    let first = std::fs::read(&spot.copies()[0]).unwrap();
    for (fault, reason) in [
        (ErrorKind::StorageFull, "disk_full"),
        (ErrorKind::PermissionDenied, "no_right"),
        (ErrorKind::NotFound, "folder_gone"),
        (ErrorKind::TimedOut, "other"),
    ] {
        // At each of the steps of writing.
        for step in 1..=6 {
            fail_at(Some((step, Fault::Error(fault))));
            let (status, said) = p.call_post("/backup", json!({"now": true}));
            assert_eq!(status, 422, "{reason} at {step}");
            assert!(said["error"]["message"].as_str().is_some());
            fail_at(None);
            let view = p.get("/backup");
            assert_eq!(view["reason"], reason);
            assert_eq!(spot.copies().len(), 1, "{reason} at {step}");
            assert_eq!(
                spot.partials(),
                0,
                "{reason} at {step}: nothing half written is left"
            );
            assert_eq!(std::fs::read(&spot.copies()[0]).unwrap(), first);
            assert_eq!(p.get("/status")["mode"], "running");
        }
    }
    // It tries again after an hour, and a try that works takes the reason away.
    p.wait(2 * HOUR);
    let view = p.get("/backup");
    assert!(
        view["reason"].is_null() && view["last_try"].is_object(),
        "{view}"
    );
    assert_eq!(spot.copies().len(), 2);
}

#[test]
fn a_disk_that_keeps_something_else_than_was_written_does_not_make_a_copy() {
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    let spot = Spot::new();
    start(&p, &spot);
    // The write is the second step of a copy.
    fail_at(Some((2, Fault::Lie)));
    let (status, _) = p.call_post("/backup", json!({"now": true}));
    fail_at(None);
    assert_eq!(status, 422);
    assert_eq!(
        spot.copies().len(),
        1,
        "what was read back was not what was written"
    );
    assert_eq!(spot.partials(), 0);
    assert_eq!(p.get("/backup")["reason"], "other");
}

#[test]
fn a_folder_that_is_gone_is_told_after_three_days_and_comes_back_by_itself() {
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    let spot = Spot::new();
    start(&p, &spot);
    let away = spot.0.with_extension("away");
    std::fs::rename(&spot.0, &away).unwrap();
    p.wait(2 * DAY);
    let view = p.get("/backup");
    assert_eq!(view["mode"], "working", "two days is not three: {view}");
    assert_eq!(view["reason"], "folder_gone");
    p.wait(DAY + 3 * HOUR);
    let view = p.get("/backup");
    assert_eq!(view["mode"], "late");
    assert!(
        view["message"]
            .as_str()
            .unwrap()
            .contains("3 days: the folder is not there"),
        "{view}"
    );
    assert_eq!(p.get("/status")["mode"], "running");
    // The disk is plugged in again.
    std::fs::rename(&away, &spot.0).unwrap();
    p.wait(2 * HOUR);
    let view = p.get("/backup");
    assert_eq!(view["mode"], "working", "{view}");
    assert!(view["reason"].is_null());
    assert_eq!(spot.copies().len(), 2);
}

#[test]
fn a_program_that_ends_at_any_step_leaves_only_whole_copies_and_goes_on() {
    // How many steps a copy has.
    let counted = {
        let p = Program::new(true);
        p.approved(&[("Sari Contoh", 1, 1_500_000)]);
        let spot = Spot::new();
        start(&p, &spot);
        fail_at(None);
        p.post("/backup", json!({"now": true}));
        steps_so_far()
    };
    assert!((6..=12).contains(&counted), "{counted}");
    for step in 1..=counted {
        let mut p = Program::new(true);
        p.approved(&[("Sari Contoh", 1, 1_500_000)]);
        let spot = Spot::new();
        let code = start(&p, &spot);
        fail_at(Some((step, Fault::Crash)));
        let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            p.call_post("/backup", json!({"now": true}))
        }));
        fail_at(None);
        assert!(ended.is_err(), "step {step} is a step");
        p.restart();
        // Every file that has the name of a copy is a whole one.
        for file in spot.copies() {
            open(&file, &code);
        }
        assert!(spot.copies().len() <= 2, "step {step}");
        // The program goes on, and the next copy works and cleans up what was left.
        p.post("/backup", json!({"now": true}));
        assert_eq!(spot.partials(), 0, "step {step}");
        let files = spot.copies();
        assert!(files.len() >= 2, "step {step}");
        let view = p.get("/backup");
        assert_eq!(
            view["copies"].as_array().unwrap().len(),
            files.len(),
            "step {step}"
        );
        for file in &files {
            open(file, &code);
        }
        assert_eq!(p.get("/status")["mode"], "running");
    }
}

#[test]
fn a_copy_that_cannot_be_taken_away_stays_in_the_list() {
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    let spot = Spot::new();
    start(&p, &spot);
    // One copy a day for a while: the hours of each day go by the day.
    for _ in 0..20 {
        p.wait(DAY);
    }
    let view = p.get("/backup");
    let kinds: Vec<&str> = view["copies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["kind"].as_str().unwrap())
        .collect();
    assert!(
        kinds.iter().filter(|k| **k == "day").count() <= 14,
        "{kinds:?}"
    );
    assert_eq!(
        view["copies"].as_array().unwrap().len(),
        spot.copies().len()
    );
    let before = spot.copies().len();
    // A copy that cannot be removed does not make the new one fail.
    // On a day when a copy goes, taking it away is refused.
    let mut refused = false;
    for _ in 0..8 {
        fail_at(Some((7, Fault::Error(ErrorKind::PermissionDenied))));
        p.wait(DAY);
        if steps_so_far() >= 7 {
            refused = true;
            break;
        }
    }
    assert!(refused, "a copy was taken away on one of those days");
    fail_at(None);
    let view = p.get("/backup");
    assert_eq!(view["mode"], "working");
    assert!(view["reason"].is_null(), "the copy worked: {view}");
    // The one that stayed is still listed, and goes at the next pass.
    assert_eq!(
        view["copies"].as_array().unwrap().len(),
        spot.copies().len()
    );
    assert!(spot.copies().len() >= before);
    p.wait(DAY);
    assert_eq!(
        p.get("/backup")["copies"].as_array().unwrap().len(),
        spot.copies().len()
    );
}

#[test]
fn what_is_kept_goes_by_age_over_a_busy_month_and_never_loses_the_newest() {
    let copy = |at: u64| Copy {
        at,
        kind: CopyKind::Hour,
        kb: 3,
        name: format!("c-{at}"),
    };
    let mut kept: Vec<Copy> = Vec::new();
    let mut most = 0;
    // A copy every hour for ninety days, with the retention after each.
    for hour in 0..(90 * 24) {
        let now = MONDAY + hour * HOUR;
        kept.push(copy(now));
        let (next, dropped) = retention(&kept, now);
        assert!(next.iter().any(|c| c.at == now), "the newest stays");
        assert!(next.len() >= 3.min(kept.len()));
        assert_eq!(next.len() + dropped.len(), kept.len());
        most = most.max(next.len());
        kept = next;
        let count = |k: CopyKind| kept.iter().filter(|c| c.kind == k).count();
        assert!(count(CopyKind::Hour) <= 24, "{hour}");
        assert!(count(CopyKind::Day) <= 14, "{hour}");
        assert!(count(CopyKind::Week) <= 9, "{hour}");
        for c in &kept {
            let age = now - c.at;
            let right = match c.kind {
                CopyKind::Hour => age < DAY,
                CopyKind::Day => (DAY..14 * DAY).contains(&age),
                CopyKind::Week => age >= 14 * DAY,
            };
            assert!(right, "{hour}: {age}");
        }
    }
    assert!(most <= 24 + 14 + 9, "{most}");
    // Not a copy of a month ago is lost on a day when the computer was off for ten weeks, and the
    // newest of them stays, as do three.
    let old = vec![
        copy(MONDAY),
        copy(MONDAY + HOUR),
        copy(MONDAY + 2 * HOUR),
        copy(MONDAY + 3 * HOUR),
    ];
    let (next, dropped) = retention(&old, MONDAY + 100 * DAY);
    assert_eq!(next.len(), 3, "never fewer than three");
    assert_eq!(dropped.len(), 1);
    assert!(next.iter().any(|c| c.at == MONDAY + 3 * HOUR));
}

#[test]
fn nothing_leaves_while_the_folder_is_gone_for_a_day_and_the_owner_has_not_answered() {
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    let spot = Spot::new();
    start(&p, &spot);
    assert!(p.get("/backup")["question"].is_null());
    std::fs::rename(&spot.0, spot.0.with_extension("away")).unwrap();
    // Friday: the run asks, and the owner says send.
    p.wait(MONDAY + 4 * DAY - HOUR - p.now());
    let view: Value = p.get("/backup");
    let question = &view["question"];
    assert!(
        question["question"]
            .as_str()
            .unwrap()
            .contains("only Reeve"),
        "{view}"
    );
    assert_eq!(question["options"].as_array().unwrap().len(), 2);
    let card = p.only("send_messages");
    p.decide(&card, json!({"answer": "send", "leave_out": []}));
    p.wait(2 * HOUR);
    let sent = |p: &Program| {
        p.thread("K01")
            .iter()
            .filter(|(from, _)| from == "business")
            .count()
    };
    assert_eq!(sent(&p), 0, "nothing leaves: {:?}", p.thread("K01"));
    // "No" holds it too, and "yes" lets it go.
    let said = p.post("/backup", json!({"only_reeve": false}));
    assert!(said["message"].as_str().unwrap().contains("nothing leaves"));
    p.wait(HOUR);
    assert_eq!(sent(&p), 0);
    p.post("/backup", json!({"only_reeve": true}));
    p.wait(HOUR);
    assert_eq!(sent(&p), 1, "{:?}", p.thread("K01"));
    // Seven days later it asks again.
    p.wait(8 * DAY);
    assert!(p.get("/backup")["question"].is_object());
    // And an answer without a question is not taken.
    std::fs::rename(spot.0.with_extension("away"), &spot.0).unwrap();
    p.wait(2 * HOUR);
    assert!(p.get("/backup")["question"].is_null());
    assert_eq!(p.refused("/backup", json!({"only_reeve": true})).0, 422);
}

#[test]
fn later_is_asked_again_in_a_week() {
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000)]);
    assert_eq!(p.get("/backup")["asks"], true);
    p.post("/backup", json!({"later": true}));
    assert_eq!(p.get("/backup")["asks"], false);
    p.wait(6 * DAY);
    assert_eq!(p.get("/backup")["asks"], false);
    p.wait(2 * DAY);
    assert_eq!(p.get("/backup")["asks"], true);
}
