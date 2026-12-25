//! T-PL-965, the old Reeve: a Reeve that was put back from a copy writes a marker into the folder of
//! the copies, and the old one, which may still be running, is retired by it: it sends nothing and
//! writes no copy. Also the proof over a month, with the old Reeve running while copies of every
//! age are put back: nobody gets the same message twice. All names are invented.

mod common;

use common::{Program, CODE, MONDAY};
use hmac::{Hmac, Mac};
use reeve_app::backup_file::TEST_COST;
use reeve_app::backup_restore::restore;
use reeve_app::chat::Channel;
use reeve_app::core::Options;
use reeve_app::tell::Rules;
use serde_json::{json, Value};
use sha2::Sha256;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

const DAY: u64 = 86_400;
const HOUR: u64 = 3_600;
static SPOTS: AtomicUsize = AtomicUsize::new(0);

struct Spot(PathBuf);

impl Spot {
    fn new() -> Spot {
        let n = SPOTS.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("reeve-marker-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Spot(path)
    }

    /// The names of the copies, oldest first.
    fn names(&self) -> Vec<String> {
        let mut all: Vec<String> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".age"))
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

struct Old {
    p: Program,
    spot: Spot,
    code: String,
}

fn old() -> Old {
    let p = Program::new(true);
    p.approved(&[("Sari Contoh", 1, 1_500_000), ("Budi Contoh", 1, 1_250_000)]);
    let spot = Spot::new();
    p.post("/backup", json!({"folder": spot.0.to_string_lossy()}));
    let code = p.post("/backup", json!({"make_code": true}))["code"]
        .as_str()
        .unwrap()
        .to_string();
    p.post("/backup", json!({"typed_back": code}));
    Old { p, spot, code }
}

/// Puts the first copy back at `at`, and starts it.
fn back(o: &Old, at: u64) -> Program {
    let into = Program::new_folder();
    let clock = Arc::new(AtomicU64::new(at));
    let c = clock.clone();
    let options = Options {
        practice: false,
        clock: Box::new(move || Some(c.load(Ordering::SeqCst))),
        proposer: Box::new(Rules),
        rounds: 2,
        channel: Channel::practice(),
    };
    let first = o.spot.0.join(&o.spot.names()[0]);
    restore(&first, &o.code, TEST_COST, &into, options).unwrap();
    Program::existing(into, at)
}

fn sent(p: &Program, alias: &str) -> Vec<String> {
    p.thread(alias)
        .into_iter()
        .filter(|(from, _)| from == "business")
        .map(|(_, text)| text)
        .collect()
}

fn chat_key(p: &Program) -> String {
    let text = std::fs::read_to_string(p.folder.join("state.json")).unwrap();
    let state: Value = serde_json::from_str(text.lines().nth(1).unwrap()).unwrap();
    state["chat_key"].as_str().unwrap().to_string()
}

fn marker(key: &str, lineage: &str, epoch: u64, at: u64) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).unwrap();
    mac.update(format!("reeve-current\n{lineage}\n{epoch}\n{at}").as_bytes());
    let mac: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    json!({"lineage": lineage, "epoch": epoch, "at": at, "mac": mac}).to_string()
}

fn lineage_of(p: &Program) -> String {
    let text = std::fs::read_to_string(p.folder.join("state.json")).unwrap();
    let state: Value = serde_json::from_str(text.lines().nth(1).unwrap()).unwrap();
    state["backup"]["lineage"].as_str().unwrap().to_string()
}

#[test]
fn the_old_reeve_is_retired_by_the_marker_and_sends_and_writes_nothing_more() {
    let o = old();
    // Wednesday noon: the old one has been running, with a copy each day.
    let noon = MONDAY + 2 * DAY + 3 * HOUR;
    o.p.wait(noon - o.p.now());
    let copies = o.spot.names();
    assert!(copies.len() >= 3, "{copies:?}");
    // A Reeve that was not put back from a copy writes no marker.
    assert!(!o.spot.0.join("reeve-current").exists());
    let new = back(&o, noon);
    // The restored one writes the marker and a copy under names of its own, at its first look.
    new.wait(120);
    assert!(o.spot.0.join("reeve-current").exists());
    let names = o.spot.names();
    assert!(names.iter().any(|n| n.contains("-e1-")), "{names:?}");
    // The old one, still running, reads it within a minute.
    assert_eq!(o.p.get("/backup")["mode"], "working");
    o.p.wait(120);
    let view = o.p.get("/backup");
    assert_eq!(view["mode"], "retired", "{view}");
    assert!(
        view["message"]
            .as_str()
            .unwrap()
            .contains("took over on Wednesday 27 January"),
        "{view}"
    );
    // Then it sends nothing and writes nothing: Friday's run does not even ask.
    let before = o.spot.names();
    o.p.wait(2 * DAY + 3 * HOUR);
    assert!(
        o.p.open().iter().all(|c| c["kind"] != "send_messages"),
        "{:#?}",
        o.p.open()
    );
    assert_eq!(sent(&o.p, "K01").len() + sent(&o.p, "K02").len(), 0);
    assert!(
        o.spot
            .names()
            .iter()
            .filter(|n| !n.contains("-e1-"))
            .count()
            <= before.iter().filter(|n| !n.contains("-e1-")).count()
    );
    assert_eq!(o.p.call_post("/backup", json!({"now": true})).0, 422);
    // Also an old one that was off and starts later: it reads the marker at its first look.
    let mut o = o;
    o.p.off();
    o.p.restart();
    o.p.wait(120);
    assert_eq!(o.p.get("/backup")["mode"], "retired");
    assert_eq!(sent(&o.p, "K01").len() + sent(&o.p, "K02").len(), 0);
}

#[test]
fn a_marker_that_is_not_right_does_not_retire_anybody() {
    let o = old();
    o.p.wait(2 * HOUR);
    let key = chat_key(&o.p);
    let lineage = lineage_of(&o.p);
    let file = o.spot.0.join("reeve-current");
    let still_working = |why: &str| {
        o.p.wait(120);
        assert_eq!(o.p.get("/backup")["mode"], "working", "{why}");
    };
    let now = o.p.now();
    // Not made with the key, another lineage, the same epoch, an older one, words, and too much.
    let wrong = [
        marker("not-the-key", &lineage, 1, now),
        marker(&key, "ffffffffffffffffffffffffffffffff", 1, now),
        marker(&key, &lineage, 0, now),
        "not json at all".to_string(),
        "x".repeat(10_000),
        json!({"lineage": lineage, "epoch": 5, "at": now}).to_string(),
    ];
    for (n, text) in wrong.iter().enumerate() {
        std::fs::write(&file, text).unwrap();
        still_working(&format!("marker {n}"));
    }
    // One that is right retires it, and a change of the time of it changes the code.
    let tampered = marker(&key, &lineage, 1, now).replace(&now.to_string(), &(now + 1).to_string());
    std::fs::write(&file, tampered).unwrap();
    still_working("a marker with its time changed");
    std::fs::write(&file, marker(&key, &lineage, 1, now)).unwrap();
    o.p.wait(120);
    assert_eq!(o.p.get("/backup")["mode"], "retired");
    // And it stays so after a start, also when the folder has no marker any more.
    let mut o = o;
    std::fs::remove_file(&file).unwrap();
    o.p.restart();
    o.p.wait(120);
    assert_eq!(o.p.get("/backup")["mode"], "retired");
}

/// What the old one sent since `after`, and what the restored one sent after the restore, per
/// person: no message of one run is there twice.
fn no_message_twice(
    old: &Program,
    new: &Program,
    old_before: &BTreeMap<String, usize>,
    new_before: &BTreeMap<String, usize>,
) {
    for alias in ["K01", "K02"] {
        let mut all: Vec<String> = sent(old, alias)
            .into_iter()
            .skip(old_before[alias])
            .collect();
        all.extend(sent(new, alias).into_iter().skip(new_before[alias]));
        let mut seen = std::collections::BTreeSet::new();
        for text in &all {
            assert!(
                seen.insert(text.clone()),
                "{alias} got this twice: {text}\n{all:#?}"
            );
        }
    }
}

#[test]
fn over_a_month_with_the_old_reeve_running_nobody_gets_a_message_twice() {
    // From a minute to four weeks after the copy.
    for age in [60, HOUR, DAY, 4 * DAY + 4 * HOUR, 7 * DAY, 28 * DAY] {
        let o = old();
        // The old one runs the whole time and the owner says yes to every reminder.
        let mut at = 0;
        let mut copy_state: Option<BTreeMap<String, usize>> = None;
        let restored_at = MONDAY + age;
        let mut new: Option<Program> = None;
        let mut new_before: BTreeMap<String, usize> = BTreeMap::new();
        while at < 36 * DAY {
            let step = 3 * HOUR;
            o.p.wait(step);
            at += step;
            for card in
                o.p.open()
                    .into_iter()
                    .filter(|c| c["kind"] == "send_messages")
            {
                o.p.decide(&card, json!({"answer": "send"}));
            }
            if copy_state.is_none() && o.p.now() >= MONDAY + 60 {
                // What the old one sent until the copy (the copy is the Monday one).
                copy_state = Some(
                    ["K01", "K02"]
                        .iter()
                        .map(|a| (a.to_string(), sent(&o.p, a).len()))
                        .collect(),
                );
            }
            if new.is_none() && o.p.now() >= restored_at {
                let p = back(&o, o.p.now());
                // The owner answers the card honestly: what the old one sent, they say "it left".
                let lines = p.get("/restore")["lines"].clone();
                let answers: Vec<Value> = lines
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|l| {
                        let alias = l["alias"].as_str().unwrap();
                        let first = copy_state.as_ref().unwrap()[alias];
                        let left = sent(&o.p, alias).len() > first;
                        json!({"id": l["id"], "answer": if left { "left" } else { "did_not" }})
                    })
                    .collect();
                // Nothing leaves before the answer.
                p.wait(HOUR);
                new_before = ["K01", "K02"]
                    .iter()
                    .map(|a| (a.to_string(), sent(&p, a).len()))
                    .collect();
                p.wait(2 * HOUR);
                assert_eq!(
                    ["K01", "K02"]
                        .iter()
                        .map(|a| (a.to_string(), sent(&p, a).len()))
                        .collect::<BTreeMap<_, _>>(),
                    new_before,
                    "age {age}: nothing leaves before the answer"
                );
                p.post(
                    "/restore",
                    json!({"lines": answers, "nobody_stopped": true, "owner_code": CODE}),
                );
                new = Some(p);
            }
            if let Some(p) = &new {
                p.wait(step);
                for card in p
                    .open()
                    .into_iter()
                    .filter(|c| c["kind"] == "send_messages")
                {
                    p.decide(&card, json!({"answer": "send"}));
                }
            }
        }
        let new = new.expect("it was restored");
        let old_before: BTreeMap<String, usize> = copy_state.unwrap();
        no_message_twice(&o.p, &new, &old_before, &new_before);
        // The old one was told: from the first look after the restore it sent nothing more.
        assert_eq!(o.p.get("/backup")["mode"], "retired", "age {age}");
    }
}
