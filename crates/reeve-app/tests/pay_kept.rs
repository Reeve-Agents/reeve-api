//! What was said yes to is kept as it was (T-VF-973). The pay list only feeds months without a yes:
//! a change, a new name or a removal on the list does not move an approved month, its slips, the
//! month page or the advances taken off. An approved month nobody was paid for can be opened again
//! on purpose, with the code. A month is said yes to from its first day on.

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// Sunday 28 March 2027, 09:00 in Jakarta; and 1 April 00:00 in Jakarta, one second after 31 March.
const DAY28: u64 = 1_806_199_200;
const APRIL1: u64 = 1_806_512_400;

fn hash(p: &Program, month: &str) -> String {
    p.get(&format!("/pay/{month}"))["hash"]
        .as_str()
        .unwrap()
        .to_string()
}

fn yes(p: &Program, month: &str) -> (u16, Value) {
    p.call_post(
        &format!("/pay/{month}/approve"),
        json!({"hash": hash(p, month), "owner_code": CODE}),
    )
}

/// Dewi (pay-1), Budi (pay-2) and Rina (pay-3), with an advance for Dewi taken off in March.
/// March is approved and Dewi is marked as paid.
fn march() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(DAY28, Ordering::SeqCst);
    for (name, n) in [("Dewi", 2_340_000), ("Budi", 1_500_000), ("Rina", 400_000)] {
        p.post("/lists/pay", json!({"name": name, "number": n}));
    }
    p.post("/pay/advances", json!({"person": "pay-1", "amount": 300_000, "reason": "Advance of the 8th", "date": "2027-03-08"}));
    p.post(
        "/pay/2027-03/person/pay-1",
        json!({"add_line": {"kind": "advance", "amount": 300_000, "reason": "Advance of the 8th"}}),
    );
    assert_eq!(yes(&p, "2027-03").0, 200);
    p.post("/pay/2027-03/paid/pay-1", json!({"paid": true}));
    p
}

/// A page as the owner reads it, without the counter that goes up with every change.
fn page(p: &Program, path: &str) -> Value {
    let mut v = p.get(path);
    v.as_object_mut().unwrap().remove("revision");
    v
}

/// Everything about March that a screen or a slip can show, as bytes.
fn march_as_bytes(p: &Program) -> String {
    let mut all = String::new();
    for path in [
        "/pay/2027-03",
        "/pay/2027-03/slip/pay-1",
        "/pay/2027-03/slip/pay-2",
        "/pay/2027-03/slip/pay-3",
        "/month/2027-03",
    ] {
        all.push_str(&page(p, path).to_string());
        all.push('\n');
    }
    all
}

/// March is the same as before, byte for byte; if not, the first place where it differs is said.
fn same(p: &Program, before: &str, what: &str) {
    let now = march_as_bytes(p);
    if now == before {
        return;
    }
    let at = now.bytes().zip(before.bytes()).position(|(a, b)| a != b).unwrap_or(0);
    let from = at.saturating_sub(80);
    panic!(
        "{what}: March moved at byte {at}\n now:    {}\n before: {}",
        &now[from..(at + 80).min(now.len())],
        &before[from..(at + 80).min(before.len())]
    );
}

#[test]
fn a_change_a_new_name_and_a_removal_on_the_pay_list_do_not_move_an_approved_month() {
    let mut p = march();
    let before = march_as_bytes(&p);
    assert!(before.contains("Rp2,040,000") && before.contains("Marked as paid"));
    // The amount of somebody who is not paid, then of the one who is, her name, and then she is removed.
    let said = p.post("/lists/pay/pay-2", json!({"number": 9_000_000}));
    assert!(
        said["message"].as_str().unwrap().contains("March 2027 stays as it is")
            && said["message"].as_str().unwrap().contains("counts from April 2027"),
        "{said}"
    );
    same(&p, &before, "a change of somebody else");
    p.post("/lists/pay/pay-1", json!({"number": 5_000}));
    same(&p, &before, "a change of the paid person");
    p.post("/lists/pay/pay-1", json!({"name": "Dewi Lama"}));
    same(&p, &before, "a new name");
    p.post("/lists/pay/pay-1", json!({"remove": true}));
    same(&p, &before, "a removal");
    assert_eq!(page(&p, "/pay/2027-03")["state"], "approved");
    p.restart();
    same(&p, &before, "a restart");
    // The month still has her, with the name she had, and the yes still answers the same.
    let view = p.get("/pay/2027-03");
    assert_eq!(view["people"].as_array().unwrap().len(), 3);
    assert_eq!(view["people"][0]["name"], "Dewi");
    assert_eq!(view["people"][0]["paid_on"], "2027-03-28");
    let (status, said) = yes(&p, "2027-03");
    assert_eq!(status, 200);
    assert!(said["message"].as_str().unwrap().contains("already"), "{said}");
    // The new list is for the months without a yes: April has Budi's new amount and no Dewi.
    let april = p.get("/pay/2027-04");
    assert_eq!(april["people"].as_array().unwrap().len(), 2);
    assert_eq!(april["people"][0]["pay_text"], "Rp9,000,000");
    assert_eq!(april["state"], "draft");
}

#[test]
fn a_person_added_after_the_yes_is_not_in_that_month() {
    let p = march();
    let before = march_as_bytes(&p);
    p.post("/lists/pay", json!({"name": "Sari Baru", "number": 1_000_000}));
    assert_eq!(march_as_bytes(&p), before);
    assert_eq!(p.get("/pay/2027-03")["people"].as_array().unwrap().len(), 3);
    // She cannot be marked as paid in a month that was said yes to without her.
    let (status, _) = p.call_post("/pay/2027-03/paid/pay-4", json!({"paid": true}));
    assert_eq!(status, 404);
    assert_eq!(p.get("/pay/2027-04")["people"].as_array().unwrap().len(), 4);
}

#[test]
fn a_person_removed_from_the_list_can_still_be_marked_as_paid_in_the_month_she_was_in() {
    let p = march();
    p.post("/lists/pay/pay-2", json!({"remove": true}));
    let (status, _) = p.call_post("/pay/2027-03/paid/pay-2", json!({"paid": true}));
    assert_eq!(status, 200);
    assert_eq!(p.get("/pay/2027-03")["people"][1]["paid_on"], "2027-03-28");
    assert_eq!(p.get("/pay/2027-03")["people"][1]["name"], "Budi");
}

#[test]
fn an_approved_month_is_not_changed_and_is_opened_again_only_on_purpose_with_the_code() {
    let p = march();
    // Somebody is marked as paid: no change and no opening.
    let line = json!({"add_line": {"kind": "bonus", "amount": 1_000, "reason": "Extra shift"}});
    assert_eq!(p.call_post("/pay/2027-03/person/pay-2", line.clone()).0, 422);
    assert_eq!(p.call_post("/pay/2027-03/reopen", json!({"owner_code": CODE})).0, 422);
    assert_eq!(p.get("/pay/2027-03")["state"], "approved");
    // A month nobody was paid in: the code first, then a draft with the next version.
    let p = Program::new(false);
    p.set_up();
    p.clock.store(DAY28, Ordering::SeqCst);
    p.post("/lists/pay", json!({"name": "Dewi", "number": 2_340_000}));
    assert_eq!(yes(&p, "2027-03").0, 200);
    assert_eq!(p.call_post("/pay/2027-03/person/pay-1", line.clone()).0, 422);
    assert_eq!(p.call_post("/pay/2027-03/reopen", json!({"owner_code": null})).0, 403);
    assert_eq!(p.call_post("/pay/2027-03/reopen", json!({"owner_code": "000000"})).0, 403);
    assert_eq!(p.get("/pay/2027-03")["state"], "approved");
    assert_eq!(p.call_post("/pay/2027-03/reopen", json!({"owner_code": CODE})).0, 200);
    let draft = p.get("/pay/2027-03");
    assert_eq!((draft["state"].as_str(), draft["version"].as_u64()), (Some("draft"), Some(2)));
    // It follows the pay list again, and needs a new yes (nobody can be marked as paid before it).
    p.post("/lists/pay/pay-1", json!({"number": 2_500_000}));
    assert_eq!(p.get("/pay/2027-03")["people"][0]["pay_text"], "Rp2,500,000");
    assert_ne!(p.call_post("/pay/2027-03/paid/pay-1", json!({"paid": true})).0, 200);
    assert_eq!(yes(&p, "2027-03").0, 200);
    assert_eq!(p.get("/pay/2027-03")["version"], 2);
    // Nothing to take back where there was no yes.
    assert_ne!(p.call_post("/pay/2027-04/reopen", json!({"owner_code": CODE})).0, 200);
}

#[test]
fn a_month_is_said_yes_to_from_its_first_day_on() {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(APRIL1 - 1, Ordering::SeqCst);
    p.post("/lists/pay", json!({"name": "Dewi", "number": 2_340_000}));
    assert_eq!(yes(&p, "2027-04").0, 422);
    assert_eq!(yes(&p, "2027-09").0, 422);
    assert_eq!(p.get("/pay/2027-04")["state"], "draft");
    p.clock.store(APRIL1, Ordering::SeqCst);
    assert_eq!(yes(&p, "2027-04").0, 200);
    // Marking as paid needs the yes, as before.
    assert_eq!(p.call_post("/pay/2027-09/paid/pay-1", json!({"paid": true})).0, 422);
}

#[test]
fn the_reason_of_a_correction_fits_the_line_it_becomes() {
    let p = Program::new(false);
    p.set_up();
    // Late September 2027.
    p.clock.store(DAY28 + 184 * 86_400, Ordering::SeqCst);
    p.post("/lists/pay", json!({"name": "Dewi", "number": 2_340_000}));
    assert_eq!(yes(&p, "2027-09").0, 200);
    let correction = |reason: &str, amount: u64| {
        json!({"person": "pay-1", "for_month": "2027-09", "adds": true, "amount": amount, "reason": reason})
    };
    // "Fix for September 2027: " is 24 characters: 96 fit in a line of 120, 97 do not.
    assert_eq!(p.call_post("/pay/corrections", correction(&"a".repeat(97), 1_000)).0, 422);
    assert_eq!(p.call_post("/pay/corrections", correction(&"b".repeat(96), 2_000)).0, 200);
    assert_eq!(p.call_post("/pay/corrections", correction(&"c".repeat(96), 3_000)).0, 200);
    // Both put in, in English and in Indonesian: the line is never refused for its reason.
    assert_eq!(
        p.call_post("/pay/2027-10/person/pay-1", json!({"use_correction": 1})).0,
        200
    );
    let (status, _) = p.call(
        reeve_app::web::Method::Post,
        "/pay/2027-11/person/pay-1",
        reeve_app::api::Tongue::Id,
        json!({"use_correction": 2}),
    );
    assert_eq!(status, 200);
}

/// Changes the state on the disk while the program is off, as an older Reeve would have left it.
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

fn forget_kept(state: &mut Value) {
    for month in state["pay"]["months"].as_array_mut().unwrap() {
        month.as_object_mut().unwrap().remove("kept");
    }
}

#[test]
fn a_month_approved_before_this_is_kept_once_if_it_still_matches_what_was_approved() {
    let mut p = march();
    let before = march_as_bytes(&p);
    edit_state(&mut p, forget_kept);
    same(&p, &before, "a month without a kept copy");
    // Now it is kept: the list moves and the month does not.
    p.post("/lists/pay/pay-2", json!({"number": 9_000_000}));
    same(&p, &before, "a change after it was kept");
    assert!(p.get("/status")["notices"].as_array().unwrap().is_empty());
}

#[test]
fn a_month_approved_before_this_that_no_longer_matches_is_told_and_not_repaired() {
    let mut p = march();
    edit_state(&mut p, |state| {
        forget_kept(state);
        // The pay list was changed behind the yes, as the old program allowed.
        state["lists"]["pay"][0]["number"] = json!(200_000);
    });
    let notices = p.get("/status")["notices"].to_string();
    assert!(
        notices.contains("no longer matches what you said yes to") && notices.contains("March 2027"),
        "{notices}"
    );
    // It is still said yes to, and nothing was put right silently.
    assert_eq!(p.get("/pay/2027-03")["state"], "approved");
    // A yes for April must not make March wrong: this one would change March for Dewi.
    p.clock.store(APRIL1, Ordering::SeqCst);
    let (status, said) = yes(&p, "2027-04");
    assert_eq!(status, 422, "{said}");
    assert!(
        said["error"]["message"].as_str().unwrap().contains("would change March 2027 for Dewi"),
        "{said}"
    );
    // Said once, in the other language too.
    p.restart();
    assert!(p.get("/status")["notices"].to_string().contains("March 2027"));
}

#[test]
fn the_first_step_of_money_in_a_new_workspace_is_noticed_when_the_program_stops_after_its_receipt() {
    let mut p = Program::new(false);
    p.set_up();
    p.clock.store(DAY28, Ordering::SeqCst);
    p.post("/lists/pay", json!({"name": "Dewi", "number": 2_340_000}));
    // Nothing of money has had a receipt yet. The program stops after the receipt of the first advance
    // and before the state: the state is the old one.
    let before = std::fs::read(p.folder.join("state.json")).unwrap();
    p.post("/pay/advances", json!({"person": "pay-1", "amount": 300_000, "reason": "Advance of the 8th", "date": "2027-03-08"}));
    let receipts = std::fs::read(p.folder.join("receipts.jsonl")).unwrap();
    p.off();
    std::fs::write(p.folder.join("state.json"), before).unwrap();
    std::fs::write(p.folder.join("receipts.jsonl"), receipts).unwrap();
    let _ = std::fs::remove_file(p.folder.join("state.previous.json"));
    p.restart();
    p.tick();
    let said = p.get("/home")["attention"].to_string();
    assert!(said.contains("stopped in the middle"), "{said}");
}

/// The month of the plan, said yes to by the Reeve that still showed the typed Rp600,000 on Rina's
/// line. It opens, its hash and its figures are the same, and only the line reads differently.
#[test]
fn a_month_approved_before_the_lines_said_what_was_taken_off_keeps_its_hash_and_figures() {
    /// From `api/pay.json` as it was before that change.
    const WAS: &str = "4e7ea204fb26d7d9";
    let mut p = Program::new(false);
    p.set_up();
    p.clock.store(DAY28, Ordering::SeqCst);
    for (name, n) in [("Dewi", 2_340_000), ("Budi", 1_500_000), ("Rina", 400_000)] {
        p.post("/lists/pay", json!({"name": name, "number": n}));
    }
    for (id, n, day) in [("pay-1", 300_000, 8), ("pay-3", 600_000, 14)] {
        p.post("/pay/advances", json!({"person": id, "amount": n, "reason": format!("Advance of the {day}th"), "date": format!("2027-03-{day:02}")}));
    }
    let daily = |rate: u64, halves: u32| json!({"mode": {"kind": "daily", "rate": rate, "halves": halves}});
    let line = |kind: &str, n: u64, why: &str| json!({"add_line": {"kind": kind, "amount": n, "reason": why}});
    for (id, body) in [
        ("pay-1", daily(90_000, 52)),
        ("pay-1", line("bonus", 150_000, "Wedding weekend")),
        ("pay-1", line("advance", 300_000, "Advance of the 8th")),
        ("pay-2", daily(83_333, 37)),
        ("pay-2", line("cut", 25_000, "Left early on the 12th, agreed")),
        ("pay-3", daily(80_000, 10)),
        ("pay-3", line("advance", 600_000, "Advance of the 14th")),
    ] {
        p.post(&format!("/pay/2027-03/person/{id}"), body);
    }
    assert_eq!(yes(&p, "2027-03").0, 200);
    // Also when that Reeve was so old that it kept no copy of the month.
    // Then the sum that was open is not known: that hash never held it.
    for (forgets, open) in [(false, "Rp200,000"), (true, "not kept")] {
        edit_state(&mut p, |state| {
            // What that Reeve kept: today the advances that are open are in the hash too (T-VF-973).
            state["pay"]["months"][0]["approved"]["hash"] = json!(WAS);
            if forgets {
                forget_kept(state);
            }
        });
        let view = p.get("/pay/2027-03");
        assert_eq!((&view["hash"], &view["state"]), (&json!(WAS), &json!("approved")));
        assert_eq!(view["totals"]["pay"], 3_706_661);
        let rina = &view["people"][2];
        assert_eq!(rina["pay_text"], "Rp0");
        assert_eq!(rina["advance_open_after_text"], open);
        assert_eq!(rina["lines"][0]["amount_text"], "Rp400,000");
        assert_eq!(rina["lines"][0]["typed_text"], "of Rp600,000");
        assert!(p.get("/status")["notices"].as_array().unwrap().is_empty());
    }
}
