//! T-DP-974: a mistake in a pay that was said yes to is fixed in the next month. A correction says
//! which month it is for, why, and adds or takes off. The first month does not change; the next
//! draft shows the correction as a suggestion; it goes into one pay only; the month page counts it
//! once, in the month in which it is paid.

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// Sunday 28 March 2027, 09:00 in Jakarta, and the same time on Wednesday 28 April.
const MARCH28: u64 = 1_806_199_200;
const APRIL28: u64 = MARCH28 + 31 * 86_400;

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

/// Sari (pay-1) earns Rp2,600,000 and Pak Joko (pay-2) Rp1,800,000. March is approved and paid.
fn march_paid() -> Program {
    let p = Program::new(false);
    p.set_up();
    p.clock.store(MARCH28, Ordering::SeqCst);
    p.post("/lists/pay", json!({"name": "Sari", "number": 2_600_000}));
    p.post(
        "/lists/pay",
        json!({"name": "Pak Joko", "number": 1_800_000}),
    );
    assert_eq!(yes(&p, "2027-03").0, 200);
    for who in ["pay-1", "pay-2"] {
        assert_eq!(
            p.call_post(&format!("/pay/2027-03/paid/{who}"), json!({"paid": true}))
                .0,
            200
        );
    }
    p
}

/// A page without its revision, which counts every change of the program and not what the page says.
fn page(p: &Program, path: &str) -> Value {
    let mut v = p.get(path);
    v.as_object_mut().unwrap().remove("revision");
    v
}

fn wrong(adds: bool, amount: u64, why: &str) -> Value {
    json!({"person": "pay-1", "for_month": "2027-03", "adds": adds, "amount": amount, "reason": why})
}

fn suggested(p: &Program, month: &str) -> Vec<Value> {
    p.get(&format!("/pay/{month}"))["suggested"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn put_in(p: &Program, month: &str, n: u32) -> (u16, Value) {
    p.call_post(
        &format!("/pay/{month}/person/pay-1"),
        json!({"use_correction": n}),
    )
}

#[test]
fn a_correction_leaves_the_first_month_as_it_was_and_is_suggested_in_the_next() {
    let p = march_paid();
    let before = page(&p, "/pay/2027-03");
    let (status, _) = p.call_post(
        "/pay/corrections",
        wrong(true, 100_000, "Sunday shift left out"),
    );
    assert_eq!(status, 200);
    assert_eq!(page(&p, "/pay/2027-03"), before, "March must not change");
    assert_eq!(before["state"], "approved");
    // March itself does not suggest it; April does, with the month it is for and the reason.
    assert!(suggested(&p, "2027-03").is_empty());
    let april = suggested(&p, "2027-04");
    assert_eq!(april.len(), 1);
    assert_eq!(april[0]["name"], "Sari");
    assert_eq!(april[0]["for_month"], "2027-03");
    assert_eq!(april[0]["for_month_text"], "March 2027");
    assert_eq!(april[0]["adds"], true);
    assert_eq!(april[0]["amount_text"], "Rp100,000");
    assert_eq!(april[0]["reason"], "Sunday shift left out");
    // Suggested only: April's pay does not move until it is put in.
    assert_eq!(
        p.get("/pay/2027-04")["people"][0]["pay_text"],
        "Rp2,600,000"
    );
}

#[test]
fn putting_it_in_adds_one_line_and_the_pay_changes_once() {
    let p = march_paid();
    p.post(
        "/pay/corrections",
        wrong(true, 100_000, "Sunday shift left out"),
    );
    assert_eq!(put_in(&p, "2027-04", 1).0, 200);
    let april = p.get("/pay/2027-04");
    assert_eq!(april["people"][0]["pay_text"], "Rp2,700,000");
    assert!(
        suggested(&p, "2027-04").is_empty(),
        "no longer a suggestion"
    );
    let text = april["people"][0]["lines"].to_string();
    assert!(
        text.contains("March 2027") && text.contains("Sunday shift left out"),
        "{text}"
    );
    // The same correction cannot go in twice, in the same month or in another.
    let (status, _) = put_in(&p, "2027-04", 1);
    assert_ne!(status, 200);
    let (status, _) = put_in(&p, "2027-05", 1);
    assert_ne!(status, 200);
    assert!(suggested(&p, "2027-05").is_empty());
    assert_eq!(
        p.get("/pay/2027-04")["people"][0]["pay_text"],
        "Rp2,700,000"
    );
    // Taking the line out gives the suggestion back.
    let (status, _) = p.call_post("/pay/2027-04/person/pay-1", json!({"remove_line": 0}));
    assert_eq!(status, 200);
    assert_eq!(suggested(&p, "2027-04").len(), 1);
    assert_eq!(
        p.get("/pay/2027-04")["people"][0]["pay_text"],
        "Rp2,600,000"
    );
}

#[test]
fn a_correction_for_a_month_that_never_existed_is_refused() {
    let p = march_paid();
    for month in ["2027-02", "2026-12", "2027-13", "soon", "2027-04"] {
        let (status, _) = p.call_post(
            "/pay/corrections",
            json!({"person": "pay-1", "for_month": month, "adds": true, "amount": 50_000, "reason": "Forgotten"}),
        );
        assert_ne!(status, 200, "{month}");
    }
    assert!(suggested(&p, "2027-05").is_empty());
    // A person who is not on the list, no amount, a reason that is too short.
    for body in [
        json!({"person": "pay-9", "for_month": "2027-03", "adds": true, "amount": 50_000, "reason": "Forgotten"}),
        wrong(true, 0, "Forgotten"),
        wrong(true, 50_000, "x"),
    ] {
        let (status, _) = p.call_post("/pay/corrections", body);
        assert_ne!(status, 200);
    }
}

#[test]
fn a_correction_that_takes_a_pay_below_nothing_is_refused_and_stays_suggested() {
    let p = march_paid();
    p.post(
        "/pay/corrections",
        wrong(false, 3_000_000, "Paid twice by mistake"),
    );
    let (status, _) = put_in(&p, "2027-04", 1);
    assert_ne!(status, 200);
    assert_eq!(
        p.get("/pay/2027-04")["people"][0]["pay_text"],
        "Rp2,600,000"
    );
    assert_eq!(suggested(&p, "2027-04").len(), 1);
    // The right size goes in.
    p.post(
        "/pay/corrections",
        wrong(false, 400_000, "Paid twice by mistake"),
    );
    assert_eq!(put_in(&p, "2027-04", 2).0, 200);
    assert_eq!(
        p.get("/pay/2027-04")["people"][0]["pay_text"],
        "Rp2,200,000"
    );
}

#[test]
fn the_same_correction_written_twice_is_kept_once() {
    let p = march_paid();
    let body = wrong(true, 100_000, "Sunday shift left out");
    assert_eq!(p.call_post("/pay/corrections", body.clone()).0, 200);
    assert_ne!(p.call_post("/pay/corrections", body).0, 200);
    assert_eq!(suggested(&p, "2027-04").len(), 1);
    // A different one for the same person and month is a different correction.
    assert_eq!(
        p.call_post("/pay/corrections", wrong(true, 50_000, "Meal money"))
            .0,
        200
    );
    assert_eq!(suggested(&p, "2027-04").len(), 2);
    // One that is not in any pay can be taken away; one that is in a pay cannot.
    assert_eq!(put_in(&p, "2027-04", 1).0, 200);
    assert_ne!(
        p.call_post("/pay/corrections/1", json!({"remove": true})).0,
        200
    );
    assert_eq!(
        p.call_post("/pay/corrections/2", json!({"remove": true})).0,
        200
    );
    assert!(suggested(&p, "2027-04").is_empty());
}

#[test]
fn a_restart_between_the_suggestion_and_the_yes_keeps_the_correction() {
    let mut p = march_paid();
    p.post(
        "/pay/corrections",
        wrong(true, 100_000, "Sunday shift left out"),
    );
    p.restart();
    assert_eq!(suggested(&p, "2027-04").len(), 1);
    assert_eq!(put_in(&p, "2027-04", 1).0, 200);
    p.restart();
    assert!(suggested(&p, "2027-04").is_empty());
    p.clock.store(APRIL28, Ordering::SeqCst);
    assert_eq!(yes(&p, "2027-04").0, 200);
    p.restart();
    let april = p.get("/pay/2027-04");
    assert_eq!(april["state"], "approved");
    assert_eq!(april["people"][0]["pay_text"], "Rp2,700,000");
    // A new correction after the restart gets a new number, not the old one.
    p.post("/pay/corrections", wrong(true, 20_000, "Phone credit"));
    assert_eq!(suggested(&p, "2027-05")[0]["id"], 2);
}

#[test]
fn the_month_page_counts_it_once_in_the_month_in_which_it_is_paid() {
    let p = march_paid();
    let march_before = page(&p, "/month/2027-03");
    assert_eq!(march_before["went_out_pay"]["total_text"], "Rp4,400,000");
    p.post(
        "/pay/corrections",
        wrong(true, 100_000, "Sunday shift left out"),
    );
    // Written down: no month page moves.
    assert_eq!(page(&p, "/month/2027-03"), march_before);
    assert_eq!(p.get("/month/2027-04")["went_out_pay"]["count"], 0);
    // In April: put in and said yes to, not yet paid. It is open, not gone out.
    p.clock.store(APRIL28, Ordering::SeqCst);
    assert_eq!(put_in(&p, "2027-04", 1).0, 200);
    assert_eq!(yes(&p, "2027-04").0, 200);
    let open = p.get("/month/2027-04");
    assert_eq!(open["went_out_pay"]["count"], 0);
    assert_eq!(open["open_pay"]["total_text"], "Rp4,500,000");
    // Marked paid in April: it counts there, once, as part of Sari's April pay.
    for who in ["pay-1", "pay-2"] {
        p.post(&format!("/pay/2027-04/paid/{who}"), json!({"paid": true}));
    }
    let april = p.get("/month/2027-04");
    assert_eq!(april["went_out_pay"]["count"], 2);
    assert_eq!(april["went_out_pay"]["total_text"], "Rp4,500,000");
    let rows = april["went_out_pay"]["rows"].as_array().unwrap();
    let sari = rows.iter().find(|r| r["what"] == "Sari").unwrap();
    assert_eq!(sari["amount_text"], "Rp2,700,000");
    assert_eq!(rows.iter().filter(|r| r["what"] == "Sari").count(), 1);
    assert_eq!(april["open_pay"]["count"], 0);
    // March stays as it was: the correction does not come back to it.
    assert_eq!(page(&p, "/month/2027-03"), march_before);
    // Nobody can count it a second time in May.
    assert!(suggested(&p, "2027-05").is_empty());
}

#[test]
fn receipts_hold_codes_and_no_names_sums_or_reasons() {
    let p = march_paid();
    p.post(
        "/pay/corrections",
        wrong(true, 123_457, "Sunday shift left out"),
    );
    put_in(&p, "2027-04", 1);
    p.call_post("/pay/corrections", wrong(false, 7_001, "Phone credit"));
    p.call_post("/pay/corrections/2", json!({"remove": true}));
    let words = p.words_in_receipts();
    for hidden in [
        "Sari",
        "Pak Joko",
        "123457",
        "123,457",
        "Sunday",
        "Phone credit",
    ] {
        assert!(
            !words.iter().any(|w| w.contains(hidden)),
            "{hidden} is in a receipt"
        );
    }
    for code in ["correction", "written", "removed"] {
        assert!(words.contains(code), "{code} missing in {words:?}");
    }
}
