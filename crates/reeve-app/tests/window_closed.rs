//! T-PL-968: Reeve goes on without its window. What the icon in the menu bar says, what stops when
//! Reeve ends, and what the day says about a run that did not happen because it was off.

mod common;

use common::{Program, CODE, MONDAY};
use reeve_app::api::{Mode, Tongue};
use reeve_app::web::Method;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

const HOUR: u64 = 3_600;
const DAY: u64 = 24 * HOUR;
/// Friday 29 January, 08:00 in Jakarta: the reminders for the first of February.
const FRIDAY: u64 = MONDAY + 4 * DAY - HOUR;
const TWO: [(&str, u8, u64); 2] = [("Sari Contoh", 1, 1_234_567), ("Budi Contoh", 1, 7_654_321)];

fn go_to(p: &Program, at: u64) {
    p.clock.store(at, Ordering::SeqCst);
    p.tick();
}

/// Off from now on, and started again at this moment.
fn off_until(p: &mut Program, at: u64) {
    p.off();
    p.clock.store(at, Ordering::SeqCst);
    p.restart();
    p.tick();
}

fn attention(p: &Program, t: Tongue) -> Vec<String> {
    let (_, home) = p.call(Method::Get, "/home", t, Value::Null);
    let all = home["attention"].as_array().unwrap().iter();
    all.map(|l| l["text"].as_str().unwrap().into()).collect()
}

fn sent(p: &Program, alias: &str) -> usize {
    let all = p.thread(alias).into_iter();
    all.filter(|(from, _)| from == "business").count()
}

fn late(card: &Value) -> Option<&str> {
    let about = card["about"].as_array().unwrap().iter();
    about
        .filter(|f| f["label"] == "Late")
        .find_map(|f| f["text"].as_str())
}

#[test]
fn the_icon_says_a_number_and_never_a_name_or_an_amount() {
    let mut p = Program::new(false);
    let before = p.house().outside();
    assert_eq!((before.mode, before.count), (Mode::Setup, 0));
    assert_eq!((before.words.en.as_str(), before.language), ("Reeve", None));
    p.approved(&TWO);
    assert_eq!(p.house().outside().words.en, "Nothing waits for you.");
    assert_eq!(p.house().outside().language, Some(Tongue::En));
    go_to(&p, FRIDAY);
    p.says("K01", "Boleh bawa kucing pelangi?");
    p.restart_locked();
    let now = p.house().outside();
    assert_eq!(now.count, 2);
    assert_eq!(now.words.en, "2 things wait for you.");
    assert_eq!(now.words.id, "2 hal menunggu Anda.");
    let stops = p.house().stands_still().unwrap();
    for text in [&now.words.en, &now.words.id, &stops.en, &stops.id] {
        for secret in [
            "Sari", "Budi", "Contoh", "K01", "567", "321", "kucing", "Kost",
        ] {
            assert!(!text.contains(secret), "{secret} in {text}");
        }
    }
    // The language pressed on a screen wins over the one of the business.
    p.post("/lock", json!({"action": "open", "owner_code": CODE}));
    p.post("/language", json!({"language": "id"}));
    assert_eq!(p.house().outside().language, Some(Tongue::Id));
}

#[test]
fn before_it_ends_it_says_what_stands_still() {
    let mut p = Program::new(false);
    assert_eq!(p.house().stands_still(), None);
    p.set_up();
    p.add("Sari Contoh", 1, 1_234_567);
    assert_eq!(p.house().stands_still(), None, "nothing is approved");
    p.off();
    let mut p = Program::new(false);
    p.approved(&TWO);
    let says = |p: &Program| p.house().stands_still().unwrap();
    assert_eq!(
        says(&p).en,
        "1 automation stands still until you open Reeve again. The next one is on Friday 29 January, 08:00."
    );
    assert_eq!(
        says(&p).id,
        "1 otomatisasi berhenti sampai Anda membuka Reeve lagi. Jadwal berikutnya Jumat 29 Januari, 08:00."
    );
    go_to(&p, FRIDAY);
    p.decide(&p.only("send_messages"), json!({"answer": "send"}));
    assert!(says(&p)
        .en
        .ends_with("Friday 26 February, 08:00. 2 messages that are on their way wait until then."));
    // They wait there, and go when Reeve is back that day.
    off_until(&mut p, FRIDAY + 3 * HOUR);
    p.wait(HOUR);
    assert_eq!((sent(&p, "K01"), sent(&p, "K02")), (1, 1));
    // Stopped: nothing is left that could stand still.
    let id = p.get("/home")["automations"][0]["id"].clone();
    let path = format!("/automations/{}", id.as_str().unwrap());
    p.post(&path, json!({"action": "stop"}));
    assert_eq!(p.house().stands_still(), None);
}

#[test]
fn the_icon_can_pause_while_it_is_locked_and_cannot_go_on() {
    let mut p = Program::new(false);
    p.approved(&TWO);
    p.restart_locked();
    p.house().pause_all().unwrap();
    let now = p.house().outside();
    assert_eq!(
        (now.mode, now.words.en.as_str()),
        (Mode::Paused, "Everything is paused.")
    );
    assert_eq!(p.house().stands_still(), None, "a pause has stopped it");
    assert_eq!(
        p.house().pause_all().unwrap_err().en,
        "Reeve is already paused."
    );
    go_to(&p, FRIDAY + HOUR);
    assert_eq!(p.house().outside().count, 0);
    p.restart();
    assert_eq!(p.house().outside().mode, Mode::Paused);
}

#[test]
fn a_closed_window_is_locked_and_the_automations_go_on() {
    let mut p = Program::new(false);
    p.approved(&TWO);
    p.restart_locked();
    let open = json!({"action": "open", "owner_code": CODE});
    p.post("/lock", open.clone());
    p.get("/people");
    p.house().lock_now();
    let (status, _) = p.call(Method::Get, "/people", Tongue::En, Value::Null);
    assert_eq!(status, 423);
    go_to(&p, FRIDAY);
    assert_eq!(p.house().outside().words.en, "1 thing waits for you.");
    p.post("/lock", open);
    p.only("send_messages");
}

#[test]
fn a_missed_run_is_told_with_its_reason_and_asked_about() {
    let mut p = Program::new(false);
    p.approved(&TWO);
    off_until(&mut p, FRIDAY + DAY + 2 * HOUR);
    let off = "the run of Friday 29 January, 08:00 did not happen, because Reeve was not running then: the computer was off or asleep, or Reeve was closed.";
    let told = attention(&p, Tongue::En);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains(off), "{told:?}");
    assert!(told[0].ends_with("The question is in your decisions."));
    let told = attention(&p, Tongue::Id);
    assert!(
        told[0]
            .contains("jadwal Jumat 29 Januari, 08:00 tidak berjalan, karena Reeve tidak menyala"),
        "{told:?}"
    );
    let card = p.only("send_messages");
    assert_eq!(late(&card).unwrap()[1..], off[1..]);
    // Another start asks nothing twice, and nothing leaves without the yes.
    p.restart();
    p.wait(2 * HOUR);
    assert_eq!((p.open().len(), sent(&p, "K01")), (1, 0));
    p.decide(&card, json!({"answer": "send"}));
    p.wait(HOUR);
    assert_eq!((sent(&p, "K01"), sent(&p, "K02")), (1, 1));
    p.restart();
    p.wait(DAY);
    assert_eq!((p.open().len(), sent(&p, "K01")), (0, 1));
    assert_eq!(attention(&p, Tongue::En).len(), 1);
}

#[test]
fn a_missed_run_leaves_out_who_paid_and_a_date_that_has_passed() {
    // One paid while Reeve was off, and the owner says so before the clock is looked at.
    let mut p = Program::new(false);
    p.approved(&TWO);
    p.post("/people/K01", json!({"paid": true}));
    off_until(&mut p, FRIDAY + DAY);
    let card = p.only("send_messages");
    let to: Vec<&Value> = card["messages"].as_array().unwrap().iter().collect();
    assert_eq!(to.len(), 1);
    assert_eq!(to[0]["to"]["alias"], "K02");
    // On the second of February "due on 1 February" is over: told, and not asked.
    let mut p = Program::new(false);
    p.approved(&TWO);
    off_until(&mut p, FRIDAY + 4 * DAY);
    assert_eq!(p.open().len(), 0);
    let told = attention(&p, Tongue::En);
    assert!(told[0].ends_with("It is not sent late."), "{told:?}");
}

#[test]
fn a_run_that_a_pause_held_back_says_so() {
    let mut p = Program::new(false);
    p.approved(&TWO);
    let pause = |p: &Program, on: bool| p.post("/pause", json!({"on": on, "owner_code": CODE}));
    // One pause that was over before the run is not the reason.
    pause(&p, true);
    go_to(&p, MONDAY + HOUR);
    pause(&p, false);
    let reason = |p: &Program| late(&p.only("send_messages")).unwrap().to_string();
    off_until(&mut p, FRIDAY + DAY);
    assert!(reason(&p).contains("Reeve was not running then"));

    let p = Program::new(false);
    p.approved(&TWO);
    pause(&p, true);
    go_to(&p, FRIDAY + DAY);
    assert_eq!((p.open().len(), attention(&p, Tongue::En).len()), (0, 0));
    pause(&p, false);
    p.tick();
    assert_eq!(
        reason(&p),
        "The run of Friday 29 January, 08:00 did not happen, because you had paused Reeve then."
    );
}

#[test]
fn every_missed_day_of_two_groups_is_a_card_of_its_own() {
    let mut p = Program::new(false);
    p.approved(&[
        ("Sari Contoh", 1, 5),
        ("Budi Contoh", 2, 6),
        ("Tono Contoh", 9, 7),
    ]);
    // Sunday: the runs of Friday and Saturday were missed. The one of 6 February is still ahead.
    off_until(&mut p, FRIDAY + 2 * DAY + HOUR);
    let open = p.open();
    let to = |c: &Value| c["messages"][0]["to"]["alias"].clone();
    let mut who: Vec<Value> = open.iter().map(to).collect();
    who.sort_by_key(|v| v.to_string());
    assert_eq!(who, ["K01", "K02"]);
    let said: Vec<&str> = open.iter().filter_map(late).collect();
    assert!(
        said.iter().any(|t| t.contains("Friday 29 January")),
        "{said:?}"
    );
    assert!(
        said.iter().any(|t| t.contains("Saturday 30 January")),
        "{said:?}"
    );
    assert_eq!(attention(&p, Tongue::En).len(), 2);
}

#[test]
fn a_run_of_today_that_comes_later_is_not_a_missed_one() {
    let mut p = Program::new(false);
    p.approved(&TWO);
    off_until(&mut p, FRIDAY + 6 * HOUR);
    assert_eq!(late(&p.only("send_messages")), None);
    assert!(attention(&p, Tongue::En).is_empty());
}
