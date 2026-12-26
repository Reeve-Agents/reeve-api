//! T-CT-971: the owner's yes to the pay of a month needs the owner code and names exactly the pay she
//! looked at. A change after it is a new version. Marking a person as paid comes after the yes.
//! Reeve pays nothing.

mod common;

use common::{Program, CODE};
use reeve_app::api::Tongue;
use reeve_app::web::Method;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// Sunday 28 March 2027, 09:00 in Jakarta.
const DAY28: u64 = 1_806_199_200;
const M: &str = "/pay/2027-03/person/";

fn program() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(DAY28, Ordering::SeqCst);
    for (name, n) in [("Dewi", 2_340_000), ("Budi", 1_500_000), ("Rina", 400_000)] {
        p.post("/lists/pay", json!({"name": name, "number": n}));
    }
    p.post("/pay/advances", json!({"person": "pay-3", "amount": 600_000, "reason": "Advance of the 14th", "date": "2027-03-14"}));
    p.post(&format!("{M}pay-3"), json!({"add_line": {"kind": "advance", "amount": 600_000, "reason": "Advance of the 14th"}}));
    p
}

fn hash(p: &Program) -> String {
    p.get("/pay/2027-03")["hash"].as_str().unwrap().to_string()
}

fn yes(p: &Program) -> Value {
    p.post(
        "/pay/2027-03/approve",
        json!({"hash": hash(p), "owner_code": CODE}),
    )
}

fn said_yes(p: &Program) -> usize {
    p.get("/receipts")
        .to_string()
        .matches("You said yes to the pay of a month")
        .count()
}

#[test]
fn the_pay_of_one_is_said_as_one_person() {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(DAY28, Ordering::SeqCst);
    p.post("/lists/pay", json!({"name": "Dewi", "number": 2_340_000}));
    assert_eq!(
        yes(&p)["message"],
        "Yes, written down: Rp2,340,000 for 1 person. Reeve pays nothing. You pay, and tell Reeve."
    );
}

#[test]
fn the_yes_needs_the_owner_code_and_the_pay_she_looked_at() {
    let mut p = program();
    let h = hash(&p);
    let (status, why) = p.refused("/pay/2027-03/approve", json!({"hash": h}));
    assert_eq!((status, why.contains("owner code")), (403, true), "{why}");
    let (_, why) = p.refused(
        "/pay/2027-03/approve",
        json!({"hash": h, "owner_code": "111111"}),
    );
    assert!(why.contains("not your owner code"), "{why}");
    let (status, why) = p.refused(
        "/pay/2027-03/approve",
        json!({"hash": "0000", "owner_code": CODE}),
    );
    assert_eq!(status, 409, "{why}");
    assert_eq!(said_yes(&p), 0);
    let done = yes(&p);
    assert_eq!(
        done["message"],
        "Yes, written down: Rp3,840,000 for 3 people. Reeve pays nothing. You pay, and tell Reeve."
    );
    let v = p.get("/pay/2027-03");
    assert_eq!(
        (v["state"].as_str(), v["version"].as_u64()),
        (Some("approved"), Some(1))
    );
    assert_eq!(said_yes(&p), 1);
    // The same pay again is not a second yes. The code is asked first, as for the first one.
    let (status, _) = p.refused("/pay/2027-03/approve", json!({"hash": hash(&p)}));
    assert_eq!(status, 403);
    let again = p.post(
        "/pay/2027-03/approve",
        json!({"hash": hash(&p), "owner_code": CODE}),
    );
    assert_eq!(again["message"], "You already said yes to this pay.");
    assert_eq!(said_yes(&p), 1);
    p.restart();
    assert_eq!(p.get("/pay/2027-03")["state"], "approved");
    let receipts = p.get("/receipts").to_string();
    for word in ["Dewi", "Budi", "Rina", "3,840,000", "3840000"] {
        assert!(!receipts.contains(word), "{word} is in the receipts");
    }
}

#[test]
fn a_pay_with_a_fault_cannot_be_approved() {
    let p = program();
    // The advance is taken off the list after a line asked to take it off.
    p.post("/pay/advances/1", json!({"remove": true}));
    let v = p.get("/pay/2027-03");
    assert_eq!(v["ready"], false);
    assert!(v["people"][2]["fault"]
        .as_str()
        .unwrap()
        .contains("of advances is open"));
    let (status, why) = p.refused(
        "/pay/2027-03/approve",
        json!({"hash": hash(&p), "owner_code": CODE}),
    );
    assert_eq!(status, 422);
    assert!(why.contains("cannot make these figures agree"), "{why}");
    assert_eq!(said_yes(&p), 0);
}

#[test]
fn a_change_after_the_yes_is_the_next_version_and_needs_a_new_yes() {
    let p = program();
    yes(&p);
    // A change needs the yes taken back first, on purpose and with the code.
    let (status, _) = p.call_post(
        &format!("{M}pay-1"),
        json!({"add_line": {"kind": "bonus", "amount": 100_000, "reason": "Extra shift"}}),
    );
    assert_ne!(status, 200);
    assert_eq!(
        p.call_post("/pay/2027-03/reopen", json!({"owner_code": null})).0,
        403
    );
    assert_eq!(p.get("/pay/2027-03")["state"], "approved");
    p.post("/pay/2027-03/reopen", json!({"owner_code": CODE}));
    p.post(
        &format!("{M}pay-1"),
        json!({"add_line": {"kind": "bonus", "amount": 100_000, "reason": "Extra shift"}}),
    );
    let v = p.get("/pay/2027-03");
    assert_eq!(
        (v["state"].as_str(), v["version"].as_u64()),
        (Some("draft"), Some(2))
    );
    // What the old version had taken of the advances stays reserved until the new yes replaces it:
    // no other month can use it in between (600,000 given, 400,000 taken in March).
    assert_eq!(
        p.get("/pay/2027-04")["people"][2]["advance_open_text"],
        "Rp200,000"
    );
    yes(&p);
    assert_eq!(said_yes(&p), 2);
    assert_eq!(p.get("/pay/2027-03")["version"], 2);
}

#[test]
fn what_an_approved_month_took_of_the_advances_is_not_open_in_the_next() {
    let p = program();
    assert_eq!(
        p.get("/pay/2027-04")["people"][2]["advance_open_text"],
        "Rp600,000"
    );
    yes(&p);
    // Rina earned Rp400.000, so Rp400.000 was taken and Rp200.000 is open in April.
    assert_eq!(
        p.get("/pay/2027-04")["people"][2]["advance_open_text"],
        "Rp200,000"
    );
    assert_eq!(p.get("/pay/2027-03")["advances"][0]["can_remove"], false);
    assert_eq!(
        p.call_post("/pay/advances/1", json!({"remove": true})).0,
        422
    );
}

#[test]
fn paid_is_written_down_after_the_yes_taken_back_for_ten_minutes_and_a_paid_person_stays() {
    let p = program();
    let (status, why) = p.refused("/pay/2027-03/paid/pay-1", json!({"paid": true}));
    assert_eq!(status, 422);
    assert!(why.contains("Say yes to the pay first"), "{why}");
    yes(&p);
    p.post("/pay/2027-03/paid/pay-1", json!({"paid": true}));
    let v = p.get("/pay/2027-03");
    assert_eq!(v["people"][0]["paid_on"], "2027-03-28");
    assert_eq!(
        p.call_post("/pay/2027-03/paid/pay-1", json!({"paid": true}))
            .0,
        422,
        "twice"
    );
    assert_eq!(
        p.call_post("/pay/2027-03/paid/pay-9", json!({"paid": true}))
            .0,
        404
    );
    // A paid person's pay is not changed: it is fixed in the next month.
    let (status, why) = p.refused(
        &format!("{M}pay-1"),
        json!({"add_line": {"kind": "bonus", "amount": 1, "reason": "Too late"}}),
    );
    assert_eq!(status, 422);
    assert!(why.contains("next month"), "{why}");
    // Taken back in ten minutes, not after.
    p.clock.fetch_add(599, Ordering::SeqCst);
    p.post("/pay/2027-03/paid/pay-1", json!({"paid": false}));
    assert_eq!(p.get("/pay/2027-03")["people"][0]["paid_on"], Value::Null);
    p.post("/pay/2027-03/paid/pay-2", json!({"paid": true}));
    p.clock.fetch_add(600, Ordering::SeqCst);
    let (_, why) = p.refused("/pay/2027-03/paid/pay-2", json!({"paid": false}));
    assert!(why.contains("ten minutes"), "{why}");
    let receipts = p.get("/receipts").to_string();
    assert!(receipts.contains("wrote down that you paid a person"));
    assert!(!receipts.contains("Budi"));
}

/// Somebody who was forgotten is seen by neither computation (T-VF-973), so the draft says who was in
/// the last month with a yes and is not in this one, and who is new. It holds nothing back.
#[test]
fn a_draft_says_who_is_missing_and_who_is_new_since_the_last_yes() {
    let p = program();
    let said = |p: &Program, month: &str, t: Tongue| {
        let (status, v) = p.call(Method::Get, &format!("/pay/{month}"), t, Value::Null);
        assert_eq!(status, 200);
        v["who_changed"].as_str().map(String::from)
    };
    // No month with a yes yet, and the same people afterwards: nothing to say.
    assert_eq!(said(&p, "2027-03", Tongue::En), None);
    yes(&p);
    assert_eq!(said(&p, "2027-03", Tongue::En), None);
    assert_eq!(said(&p, "2027-04", Tongue::En), None);
    p.post("/lists/pay/pay-2", json!({"remove": true}));
    p.post("/lists/pay", json!({"name": "Tia", "number": 1_000_000}));
    let id = "Bulan lalu juga ada Budi. Ia tidak ada di draf ini. Baru di bulan ini: Tia.";
    let en = "Last month Budi was there too. They are not in this draft. New this month: Tia.";
    assert_eq!(said(&p, "2027-04", Tongue::Id).as_deref(), Some(id));
    assert_eq!(said(&p, "2027-04", Tongue::En).as_deref(), Some(en));
    // Not the month before: its name is said. The month with the yes itself, and one before it, say nothing.
    let may = said(&p, "2027-05", Tongue::Id).unwrap();
    assert!(may.starts_with("Di Maret 2027 juga ada Budi. "), "{may}");
    assert_eq!(said(&p, "2027-03", Tongue::Id), None);
    assert_eq!(said(&p, "2027-02", Tongue::Id), None);
    // Written down again under the same name, somebody is not missing and not new.
    p.post("/lists/pay", json!({"name": "budi", "number": 1_500_000}));
    assert_eq!(said(&p, "2027-04", Tongue::Id).as_deref(), Some("Baru di bulan ini: Tia."));
    for name in ["Ayu", "Citra", "Edi", "Fitri", "Gita"] {
        p.post("/lists/pay", json!({"name": name, "number": 1_000_000}));
    }
    assert_eq!(said(&p, "2027-04", Tongue::Id).as_deref(), Some("Baru di bulan ini: Tia, Ayu, Citra, Edi dan 2 orang lain."));
    // It is a word, not a hold.
    assert_eq!(p.get("/pay/2027-04")["ready"], true);
    p.clock.fetch_add(10 * 86_400, Ordering::SeqCst);
    let body = json!({"hash": p.get("/pay/2027-04")["hash"], "owner_code": CODE});
    p.post("/pay/2027-04/approve", body);
    assert_eq!(said(&p, "2027-05", Tongue::Id), None);
}
