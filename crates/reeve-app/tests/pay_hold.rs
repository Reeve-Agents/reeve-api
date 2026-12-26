//! T-VF-973: the attack on the second computation of the pay. Two things have to stay true.
//!
//! 1. A draft whose two computations differ is held, and no road leads to a yes: not the same hash from
//!    another window or language, not a start again between the look and the yes, not a change of the
//!    pay list in between, not a yes taken back and said again, not a slip. The way to make the two
//!    differ without changing the program is a line of a kind that a program of another time left in
//!    the state: the first computation does not know it, the second says "no figure".
//! 2. A month that was said yes to opens with the same figures and the same hash after every road an
//!    old workspace can take: kept before, not kept before, a start again, and a restore from a copy.

mod common;

use common::{Program, CODE};
use reeve_app::api::Tongue;
use reeve_app::backup_file::TEST_COST;
use reeve_app::backup_restore::restore;
use reeve_app::chat::Channel;
use reeve_app::core::Options;
use reeve_app::tell::Rules;
use reeve_app::web::Method;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

/// Sunday 28 March 2027, 09:00 in Jakarta; and 15 April, the same hour.
const DAY28: u64 = 1_806_199_200;
const APRIL15: u64 = DAY28 + 18 * 86_400;

/// Dewi (pay-1), Budi (pay-2) and Rina (pay-3), the month of the plan, not said yes to.
fn draft() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(DAY28, Ordering::SeqCst);
    for (name, n) in [("Dewi", 2_340_000), ("Budi", 1_500_000), ("Rina", 400_000)] {
        p.post("/lists/pay", json!({"name": name, "number": n}));
    }
    for (id, n, day) in [("pay-1", 300_000, 8), ("pay-3", 600_000, 14)] {
        let body = json!({"person": id, "amount": n, "reason": "Advance in cash", "date": format!("2027-03-{day:02}")});
        p.post("/pay/advances", body);
    }
    let daily = |rate: u64, halves: u32| json!({"mode": {"kind": "daily", "rate": rate, "halves": halves}});
    let line = |kind: &str, n: u64, why: &str| json!({"add_line": {"kind": kind, "amount": n, "reason": why}});
    for (id, body) in [
        ("pay-1", daily(90_000, 52)),
        ("pay-1", line("bonus", 150_000, "Wedding weekend")),
        ("pay-1", line("advance", 300_000, "Advance of the 8th")),
        ("pay-2", daily(83_333, 37)),
        ("pay-2", line("cut", 25_000, "Left early on the 12th")),
        ("pay-3", daily(80_000, 10)),
        ("pay-3", line("advance", 600_000, "Advance of the 14th")),
    ] {
        p.post(&format!("/pay/2027-03/person/{id}"), body);
    }
    p
}

fn view(p: &Program, month: &str) -> Value {
    p.get(&format!("/pay/{month}"))
}

fn hash(p: &Program, month: &str) -> String {
    view(p, month)["hash"].as_str().unwrap().to_string()
}

fn yes_with(p: &Program, month: &str, hash: &str, lang: Tongue, code: Option<&str>) -> (u16, Value) {
    let body = json!({"hash": hash, "owner_code": code});
    p.call(Method::Post, &format!("/pay/{month}/approve"), lang, body)
}

fn yes(p: &Program, month: &str) -> (u16, Value) {
    yes_with(p, month, &hash(p, month), Tongue::En, Some(CODE))
}

/// Changes the state on the disk while the program is off, as a program of another time left it.
fn edit_state(p: &mut Program, change: impl Fn(&mut Value)) {
    p.off();
    let path = p.folder.join("state.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let mut lines = text.lines().filter(|l| !l.is_empty());
    let mut label: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    let mut state: Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    change(&mut state);
    let state = serde_json::to_string(&state).unwrap();
    label["sha256"] = json!(reeve_receipts::sha256_hex(state.as_bytes()));
    std::fs::write(&path, format!("{label}\n{state}\n")).unwrap();
    let _ = std::fs::remove_file(p.folder.join("state.previous.json"));
    p.restart();
}

/// A line of a kind that this program does not know, for Dewi: the first computation leaves it out
/// without a word, and the second says it has no figure.
fn leave_a_tip(p: &mut Program, month: &str) {
    edit_state(p, |state| {
        let months = state["pay"]["months"].as_array_mut().unwrap();
        let this = months.iter_mut().find(|m| m["month"] == month).unwrap();
        let dewi = this["people"].as_array_mut().unwrap().iter_mut().find(|c| c["id"] == "pay-1").unwrap();
        dewi["lines"].as_array_mut().unwrap().push(json!({"kind": "tip", "amount": 5_000, "reason": "A tip"}));
    });
}

fn receipts(p: &Program) -> String {
    std::fs::read_to_string(p.folder.join("receipts.jsonl")).unwrap_or_default()
}

fn approvals(p: &Program) -> usize {
    receipts(p).matches("pay_approved").count()
}

fn held(p: &Program, month: &str) {
    let v = view(p, month);
    assert_eq!(v["ready"], false, "{v}");
    assert_eq!(v["state"], "draft", "{v}");
    let said = v["people"][0]["fault"].as_str().unwrap_or_default();
    assert!(said.contains("cannot make these figures agree"), "{v}");
    assert!(said.contains("no figure"), "{said}");
}

#[test]
fn a_held_draft_has_no_road_to_a_yes() {
    let mut p = draft();
    let agreed = hash(&p, "2027-03");
    assert_eq!(view(&p, "2027-03")["ready"], true);
    leave_a_tip(&mut p, "2027-03");
    held(&p, "2027-03");
    let now = hash(&p, "2027-03");
    let before = approvals(&p);
    // The hash of the look before the fault, the hash of now, in the other language, without a code, with
    // a wrong one: never a yes.
    let roads = [
        yes_with(&p, "2027-03", &agreed, Tongue::En, Some(CODE)),
        yes_with(&p, "2027-03", &now, Tongue::En, Some(CODE)),
        yes_with(&p, "2027-03", &now, Tongue::Id, Some(CODE)),
        yes_with(&p, "2027-03", &now, Tongue::En, None),
        yes_with(&p, "2027-03", &now, Tongue::En, Some("000000")),
        yes_with(&p, "2027-03", "", Tongue::En, Some(CODE)),
    ];
    for (n, (status, said)) in roads.iter().enumerate() {
        assert!((400..500).contains(status), "road {n}: {status} {said}");
    }
    // A start again between the look and the yes.
    p.restart();
    let (status, said) = yes_with(&p, "2027-03", &now, Tongue::En, Some(CODE));
    assert_eq!(status, 422, "{said}");
    held(&p, "2027-03");
    // A change of the pay list between: a new look has a new hash, and it is held too.
    p.post("/lists/pay", json!({"name": "Sari", "number": 1_000_000}));
    held(&p, "2027-03");
    assert_ne!(hash(&p, "2027-03"), now);
    assert_eq!(yes_with(&p, "2027-03", &now, Tongue::En, Some(CODE)).0, 409);
    assert_eq!(yes(&p, "2027-03").0, 422);
    // The slip of the person with the problem is not given; the others say it is a draft.
    assert_eq!(p.call_get("/pay/2027-03/slip/pay-1").0, 422);
    let slip = p.get("/pay/2027-03/slip/pay-2");
    assert!(slip["text"].as_str().unwrap().contains("Draft: not said yet") || slip["text"].as_str().unwrap().contains("Draft"), "{slip}");
    // Nothing was written: no yes, no receipt of one, and the month is a draft with the same version.
    assert_eq!(approvals(&p), before);
    assert_eq!(view(&p, "2027-03")["state"], "draft");
    // Nobody can be marked as paid for a month without a yes.
    assert_eq!(p.call_post("/pay/2027-03/paid/pay-2", json!({"paid": true})).0, 422);
}

#[test]
fn a_held_draft_goes_on_when_the_line_is_taken_away_and_not_before() {
    let mut p = draft();
    leave_a_tip(&mut p, "2027-03");
    held(&p, "2027-03");
    let stale = hash(&p, "2027-03");
    // Dewi's lines: the bonus, the advance, and the tip at the end.
    assert_eq!(p.call_post("/pay/2027-03/person/pay-1", json!({"remove_line": 2})).0, 200);
    let v = view(&p, "2027-03");
    assert_eq!(v["ready"], true, "{v}");
    assert_eq!(v["check"]["agrees"], true);
    assert_eq!(v["totals"]["pay"], 3_706_661);
    // The hash of the held look no longer works; the new one does, once.
    assert_eq!(yes_with(&p, "2027-03", &stale, Tongue::En, Some(CODE)).0, 409);
    assert_eq!(yes(&p, "2027-03").0, 200);
    assert_eq!(approvals(&p), 1);
}

#[test]
fn a_yes_taken_back_and_a_fault_in_between_is_held_again() {
    let mut p = draft();
    assert_eq!(yes(&p, "2027-03").0, 200);
    let approved = hash(&p, "2027-03");
    assert_eq!(p.call_post("/pay/2027-03/reopen", json!({"owner_code": CODE})).0, 200);
    leave_a_tip(&mut p, "2027-03");
    held(&p, "2027-03");
    // The hash of the approved month, of the draft before the fault, and the hash of now.
    for h in [approved.clone(), hash(&p, "2027-03")] {
        let (status, said) = yes_with(&p, "2027-03", &h, Tongue::En, Some(CODE));
        assert!(status == 409 || status == 422, "{status} {said}");
    }
    assert_eq!(approvals(&p), 1);
    assert_eq!(p.call_post("/pay/2027-03/person/pay-1", json!({"remove_line": 2})).0, 200);
    assert_eq!(yes(&p, "2027-03").0, 200);
    assert_eq!(approvals(&p), 2);
    assert_ne!(hash(&p, "2027-03"), approved, "a month said yes to again is another version");
}

#[test]
fn a_fault_that_comes_after_the_yes_does_not_move_the_month() {
    let mut p = draft();
    assert_eq!(yes(&p, "2027-03").0, 200);
    let before = [view(&p, "2027-03").to_string(), p.get("/pay/2027-03/slip/pay-1").to_string()];
    leave_a_tip(&mut p, "2027-03");
    // What was said yes to is kept as it was; the state of today does not change it.
    let mut now = [view(&p, "2027-03"), p.get("/pay/2027-03/slip/pay-1")];
    for v in &mut now {
        v.as_object_mut().unwrap().remove("revision");
    }
    for (was, now) in before.iter().zip(now) {
        let mut was: Value = serde_json::from_str(was).unwrap();
        was.as_object_mut().unwrap().remove("revision");
        assert_eq!(was, now);
    }
}

// ---- the months that were said yes to open the same

/// March and April said yes to, with an advance that carries over, a clipped advance, a fixed amount and
/// half days: figures that a change in either computation would move.
fn two_months(clipped: bool) -> Program {
    let p = draft();
    if !clipped {
        // Rina's advance of March is taken whole: Rp400,000 of the Rp600,000, the pay is Rp0 all the same.
        let rina = "/pay/2027-03/person/pay-3";
        p.post(rina, json!({"remove_line": 0}));
        p.post(rina, json!({"add_line": {"kind": "advance", "amount": 400_000, "reason": "Advance of the 14th"}}));
    }
    p.post("/pay/advances", json!({"person": "pay-1", "amount": 100_000, "reason": "Advance in cash", "date": "2027-03-27"}));
    assert_eq!(yes(&p, "2027-03").0, 200);
    p.post("/pay/2027-03/paid/pay-1", json!({"paid": true}));
    p.clock.store(APRIL15, Ordering::SeqCst);
    p.post("/pay/advances", json!({"person": "pay-3", "amount": 250_000, "reason": "Advance in cash", "date": "2027-04-03"}));
    let line = |kind: &str, n: u64, why: &str| json!({"add_line": {"kind": kind, "amount": n, "reason": why}});
    for (id, body) in [
        ("pay-1", line("advance", 100_000, "Advance of the 27th")),
        ("pay-2", json!({"mode": {"kind": "fixed", "amount": 1_000_001}})),
        ("pay-3", json!({"mode": {"kind": "daily", "rate": 83_333, "halves": 37}})),
        ("pay-3", line("advance", 450_000, "Two advances in one line")),
    ] {
        p.post(&format!("/pay/2027-04/person/{id}"), body);
    }
    assert_eq!(yes(&p, "2027-04").0, 200);
    p
}

/// Every page of the two months, as bytes, without the counter that goes up with every change.
fn pages(p: &Program) -> String {
    let mut all = String::new();
    for path in [
        "/pay/2027-03",
        "/pay/2027-04",
        "/pay/2027-03/slip/pay-1",
        "/pay/2027-03/slip/pay-3",
        "/pay/2027-04/slip/pay-2",
        "/pay/2027-04/slip/pay-3",
        "/month/2027-03",
        "/month/2027-04",
    ] {
        let mut v = p.get(path);
        v.as_object_mut().unwrap().remove("revision");
        all.push_str(&v.to_string());
        all.push('\n');
    }
    all
}

fn same(p: &Program, before: &str, what: &str) {
    let now = pages(p);
    if now == before {
        return;
    }
    let at = now.bytes().zip(before.bytes()).position(|(a, b)| a != b).unwrap_or(0);
    let from = at.saturating_sub(80);
    panic!(
        "{what}: the months moved at byte {at}\n now:    {}\n before: {}",
        &now[from..(at + 80).min(now.len())],
        &before[from..(at + 80).min(before.len())]
    );
}

/// The hashes of the two months of `two_months`, from the program of the day this was written. They
/// are the yes of the owner: a program that works them out in another way would not open them.
/// Since the open advances are in it, the hash is another one than before; the older one still opens.
const MARCH: &str = "3006972cdee4344c";
const APRIL: &str = "c26ec4395e7bfe8d";

#[test]
fn two_months_said_yes_to_open_with_the_same_hash_after_a_start_again_and_a_pay_list_that_moved() {
    let mut p = two_months(true);
    let before = pages(&p);
    assert_eq!((hash(&p, "2027-03").as_str(), hash(&p, "2027-04").as_str()), (MARCH, APRIL));
    assert_eq!(view(&p, "2027-03")["totals"]["pay"], 3_706_661);
    p.restart();
    same(&p, &before, "a start again");
    p.post("/lists/pay/pay-2", json!({"number": 9_000_000}));
    p.post("/lists/pay", json!({"name": "Sari", "number": 1_000_000}));
    same(&p, &before, "a pay list that moved");
    assert!(p.get("/status")["notices"].as_array().unwrap().is_empty());
}

fn forget_kept(state: &mut Value) {
    for month in state["pay"]["months"].as_array_mut().unwrap() {
        month.as_object_mut().unwrap().remove("kept");
    }
}

/// The same two months from a program that kept no copy and whose hash did not hold the open advances.
/// The hashes are the ones that program gave: they prove who was paid what, and not what was open of
/// the advances. So every figure is as it was, and for the open advances it says that.
#[test]
fn an_older_month_opens_with_its_figures_and_says_that_the_open_advances_were_not_kept() {
    const OLD: [&str; 2] = ["8b64327f166c2c76", "88100cc66e1691a9"];
    const NOTE: &str = "What was open of the advances at that time was not kept.";
    let mut p = two_months(true);
    let was = ["2027-03", "2027-04"].map(|m| view(&p, m));
    edit_state(&mut p, |state| {
        forget_kept(state);
        for (n, old) in OLD.iter().enumerate() {
            state["pay"]["months"][n]["approved"]["hash"] = json!(old);
        }
    });
    for round in 0..2 {
        for (n, month) in ["2027-03", "2027-04"].iter().enumerate() {
            let mut now = view(&p, month);
            assert_eq!((&now["hash"], &now["advances_note"]), (&json!(OLD[n]), &json!(NOTE)));
            assert_eq!(now["totals"]["advance_open_text"], "not kept");
            // All the rest is what it was.
            let mut before = was[n].clone();
            for v in [&mut now, &mut before] {
                for key in ["hash", "advances_note", "revision"] {
                    v.as_object_mut().unwrap().remove(key);
                }
                v["totals"].as_object_mut().unwrap().remove("advance_open_text");
                for person in v["people"].as_array_mut().unwrap() {
                    let person = person.as_object_mut().unwrap();
                    person.remove("advance_open_text");
                    person.remove("advance_open_after_text");
                }
            }
            assert_eq!(now, before, "{month}, round {round}");
        }
        let slip = p.get("/pay/2027-03/slip/pay-3")["text"].as_str().unwrap().to_string();
        assert!(slip.contains(NOTE) && !slip.contains("still open"), "{slip}");
        assert!(p.get("/status")["notices"].as_array().unwrap().is_empty());
        // It is kept now: the pay list moves and the months do not.
        p.post("/lists/pay/pay-2", json!({"number": 9_000_000 + round}));
        p.restart();
    }
}

/// Was a finding, repaired: Dewi was given Rp300,000 on the 8th and Rp100,000 on the 27th of March.
/// March took the first off, April the second. A program that kept no copy of March is worked out again when this program
/// starts, with April's yes counted against it: March now says Rp300,000 of advances were open, and the
/// Rp0 left, where Dewi had Rp400,000 open and Rp100,000 left. The pay and the hash do not move, and
/// the wrong numbers are kept as the copy of the month from then on.
#[test]
fn two_months_of_an_older_program_without_a_kept_copy_open_the_same() {
    let mut p = two_months(false);
    let before = pages(&p);
    let hashes = (hash(&p, "2027-03"), hash(&p, "2027-04"));
    edit_state(&mut p, forget_kept);
    same(&p, &before, "months without a kept copy");
    assert_eq!((hash(&p, "2027-03"), hash(&p, "2027-04")), hashes);
    // Now they are kept: the list moves and the months do not.
    p.post("/lists/pay/pay-2", json!({"number": 9_000_000}));
    same(&p, &before, "a pay list that moved after it was kept");
    assert!(p.get("/status")["notices"].as_array().unwrap().is_empty());
}

/// Was a finding, repaired: Rina asked for Rp600,000 of advance in March and the pay could carry Rp400,000: the rest
/// stayed open, and April took Rp450,000 of what was open. A month said yes to by a program that kept no
/// copy is worked out again when this program starts, and with April's yes the advance of March is
/// "more than is open": Rina has no pay in March, no slip, and the owner reads that March no longer
/// matches what she said yes to. The hash is the same only because the pay is Rp0 either way.
#[test]
fn a_clipped_advance_of_an_older_program_does_not_turn_the_month_into_a_fault() {
    let mut p = two_months(true);
    let before = pages(&p);
    edit_state(&mut p, forget_kept);
    same(&p, &before, "months without a kept copy, with a clipped advance");
    assert!(p.get("/status")["notices"].as_array().unwrap().is_empty());
}

/// Was a finding, repaired: the hash of a draft holds who is paid how, the lines and the pay of each person, and not
/// what is still open of the advances. Dewi looks at March (Rina has Rp200,000 open after it). In
/// another window Rina is given another Rp100,000 on the 20th. The page now says Rp300,000, and the hash
/// is the same: the yes with the old hash goes through and keeps Rp300,000, which the owner never saw.
/// The pay does not move; the open advance on the slip and in the kept month does.
#[test]
fn an_advance_given_between_the_look_and_the_yes_changes_the_hash() {
    let p = draft();
    let seen = view(&p, "2027-03");
    assert_eq!(seen["people"][2]["advance_open_after_text"], "Rp200,000");
    let body = json!({"person": "pay-3", "amount": 100_000, "reason": "Advance in cash", "date": "2027-03-20"});
    p.post("/pay/advances", body);
    let now = view(&p, "2027-03");
    assert_eq!(now["people"][2]["advance_open_after_text"], "Rp300,000");
    assert_ne!(now["hash"], seen["hash"], "the owner looked at another page");
}

/// Was a finding, repaired: a reason is 3 to 120 characters after the spaces are made single, in both computations and
/// in the third. Three zero-width spaces are three characters: the line is accepted, and the owner cannot
/// read why on the slip.
#[test]
fn a_reason_that_cannot_be_seen_is_not_a_reason() {
    let p = draft();
    for reason in ["\u{200b}\u{200b}\u{200b}", "\u{1c}\u{1c}\u{1c}", "\u{200b}a\u{200b}"] {
        let line = json!({"add_line": {"kind": "bonus", "amount": 1_000, "reason": reason}});
        let (status, said) = p.call_post("/pay/2027-03/person/pay-2", line);
        assert_eq!(status, 422, "{reason:?}: {said}");
    }
}

static SPOTS: AtomicUsize = AtomicUsize::new(0);

#[test]
fn two_months_said_yes_to_open_the_same_after_a_restore() {
    let p = two_months(true);
    let before = pages(&p);
    let n = SPOTS.fetch_add(1, Ordering::SeqCst);
    let spot: PathBuf = std::env::temp_dir().join(format!("reeve-pay-hold-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&spot);
    std::fs::create_dir_all(&spot).unwrap();
    p.post("/backup", json!({"folder": spot.to_string_lossy()}));
    let code = p.post("/backup", json!({"make_code": true}))["code"].as_str().unwrap().to_string();
    p.post("/backup", json!({"typed_back": code}));
    let mut files: Vec<PathBuf> = std::fs::read_dir(&spot)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|f| f.extension().is_some_and(|e| e == "age"))
        .collect();
    files.sort();
    let into = Program::new_folder();
    let clock = Arc::new(AtomicU64::new(APRIL15 + 3_600));
    let options = {
        let clock = clock.clone();
        Options {
            practice: false,
            clock: Box::new(move || Some(clock.load(Ordering::SeqCst))),
            proposer: Box::new(Rules),
            rounds: 2,
            channel: Channel::practice(),
        }
    };
    restore(&files[0], &code, TEST_COST, &into, options).unwrap();
    let back = Program::existing(into, APRIL15 + 3_600);
    same(&back, &before, "a restore from a copy");
    assert_eq!((hash(&back, "2027-03").as_str(), hash(&back, "2027-04").as_str()), (MARCH, APRIL));
    let _ = std::fs::remove_dir_all(&spot);
}
