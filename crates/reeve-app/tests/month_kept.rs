//! A month that is over does not move. The mark "paid" under People keeps the amount, the name and
//! the day of the moment of the press; the month page counts what is kept and never the amount or
//! the name of today. Names and amounts are invented.

mod common;

use common::{Program, CODE};
use reeve_control::schedule::{days_from_civil, Date};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// 09:00 in Jakarta on this day.
fn at(year: i64, month: u32, day: u32) -> u64 {
    (days_from_civil(Date { year, month, day }) as u64) * 86_400 + 2 * 3_600
}

fn go(p: &Program, year: i64, month: u32, day: u32) {
    p.clock.store(at(year, month, day), Ordering::SeqCst);
}

/// The page without the number of the revision, which moves with every change.
fn page(p: &Program, month: &str, lang: &str) -> Value {
    let (status, mut v) = p.call(
        reeve_app::web::Method::Get,
        &format!("/month/{month}"),
        if lang == "id" {
            reeve_app::api::Tongue::Id
        } else {
            reeve_app::api::Tongue::En
        },
        Value::Null,
    );
    assert_eq!(status, 200, "{month}: {v}");
    v.as_object_mut().unwrap().remove("revision");
    v
}

fn came_rows(v: &Value) -> Vec<(String, i64)> {
    let rows = v["came_in"]["rows"].as_array().unwrap();
    let one = |r: &Value| {
        (
            r["what"].as_str().unwrap().to_string(),
            r["amount"].as_i64().unwrap(),
        )
    };
    rows.iter().map(one).collect()
}

fn rent(p: &Program) -> String {
    let who = p.add("Dewi Contoh", 4, 1_500_000);
    assert_eq!(who, "K01");
    who
}

#[test]
fn paid_in_march_then_a_new_amount_leaves_march_as_it_was() {
    let p = Program::new(false);
    p.set_up();
    go(&p, 2027, 3, 1);
    let who = rent(&p);
    go(&p, 2027, 3, 9);
    p.post(&format!("/people/{who}"), json!({"paid": true}));
    // Pressed on the 9th of March: it counts in March, whichever due date it is for.
    let before = page(&p, "2027-03", "en");
    assert_eq!(
        came_rows(&before),
        vec![("Dewi Contoh".to_string(), 1_500_000)]
    );

    go(&p, 2027, 3, 20);
    p.post(
        &format!("/people/{who}"),
        json!({"amount": 1_800_000, "seen": true}),
    );
    p.post(&format!("/people/{who}"), json!({"name": "Dewi Baru"}));
    p.post(&format!("/people/{who}"), json!({"due_day": 10}));
    assert_eq!(page(&p, "2027-03", "en"), before);
    assert_eq!(page(&p, "2027-03", "id")["came_in"]["total"], 1_500_000);

    // The next month is paid at the new amount, by the new name.
    go(&p, 2027, 4, 12);
    p.post(&format!("/people/{who}"), json!({"paid": true}));
    let april = page(&p, "2027-04", "en");
    assert_eq!(
        came_rows(&april),
        vec![("Dewi Baru".to_string(), 1_800_000)]
    );
    assert_eq!(page(&p, "2027-03", "en"), before);

    let mut p = p;
    p.restart();
    assert_eq!(page(&p, "2027-03", "en"), before);
    assert_eq!(page(&p, "2027-04", "en"), april);
}

#[test]
fn rent_paid_in_parts_then_paid_is_the_amount_that_was_due_then() {
    let p = Program::new(false);
    p.set_up();
    go(&p, 2027, 3, 1);
    let who = rent(&p);
    go(&p, 2027, 3, 6);
    p.post(
        "/promises/month-K01-2027-03-04",
        json!({"came": 500_000, "came_on": "2027-03-05"}),
    );
    p.post(&format!("/people/{who}"), json!({"last_paid": true}));
    let before = page(&p, "2027-03", "en");
    let rows = came_rows(&before);
    assert_eq!(rows.iter().map(|r| r.1).sum::<i64>(), 1_500_000, "{rows:?}");
    assert_eq!(rows.len(), 2, "{rows:?}");

    go(&p, 2027, 3, 25);
    p.post(
        &format!("/people/{who}"),
        json!({"amount": 2_000_000, "seen": true}),
    );
    p.post(&format!("/people/{who}"), json!({"name": "Dewi Baru"}));
    assert_eq!(page(&p, "2027-03", "en"), before);
}

#[test]
fn a_person_taken_off_the_list_leaves_the_month_as_it_was() {
    let p = Program::new(false);
    p.set_up();
    go(&p, 2027, 3, 1);
    let who = rent(&p);
    go(&p, 2027, 3, 9);
    p.post(&format!("/people/{who}"), json!({"paid": true}));
    let before = page(&p, "2027-03", "en");
    go(&p, 2027, 4, 2);
    p.post(&format!("/people/{who}"), json!({"remove": true}));
    assert_eq!(page(&p, "2027-03", "en"), before);
    let mut p = p;
    p.restart();
    assert_eq!(page(&p, "2027-03", "en"), before);
}

#[test]
fn an_erased_person_keeps_the_line_without_the_name() {
    let p = Program::new(false);
    p.set_up();
    go(&p, 2027, 3, 1);
    let who = rent(&p);
    go(&p, 2027, 3, 9);
    p.post(&format!("/people/{who}"), json!({"paid": true}));
    let before = page(&p, "2027-03", "en");
    go(&p, 2027, 4, 2);
    p.post(&format!("/erase/{who}"), json!({"owner_code": CODE}));
    let after = page(&p, "2027-03", "en");
    assert_eq!(came_rows(&after), vec![("Erased person".to_string(), 1_500_000)]);
    // The same page but for the name.
    let text = |v: &Value| v.to_string().replace("Dewi Contoh", "Erased person");
    assert_eq!(text(&before), after.to_string());
    assert!(!after.to_string().contains("Dewi"));
    let mut p = p;
    p.restart();
    assert_eq!(page(&p, "2027-03", "en"), after);
}

/// A small generator, so that the test is the same on every machine.
struct Dice(u64);

impl Dice {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
}

/// 200 months in a row. In each one the owner changes amounts, days and names, marks some due dates
/// as paid, writes down parts of rent, and sometimes the program starts again. Every page of a
/// month that is over is, byte for byte, what it was on the day the month ended.
#[test]
fn two_hundred_random_months_never_move_after_they_are_over() {
    let mut p = Program::new(false);
    p.set_up();
    go(&p, 2027, 1, 1);
    let people = ["K01", "K02", "K03"];
    for (n, name) in ["Dewi Contoh", "Budi Contoh", "Rina Contoh"]
        .iter()
        .enumerate()
    {
        p.add(name, 3 + 7 * n as u8, 900_000 + 300_000 * n as u64);
    }
    let mut dice = Dice(20_270_101);
    let mut due_days = [3u8, 10, 17];
    let mut names = ["Dewi Contoh", "Budi Contoh", "Rina Contoh"].map(String::from);
    let mut kept: Vec<(String, Value)> = Vec::new();
    let (mut year, mut month) = (2027i64, 1u32);
    let mut full = 0;
    for step in 0..200 {
        let key = |y: i64, m: u32| format!("{y}-{m:02}");
        if step > 0 {
            // The month before is over now: this is how it stays.
            let (py, pm) = if month == 1 {
                (year - 1, 12)
            } else {
                (year, month - 1)
            };
            let v = page(&p, &key(py, pm), "en");
            if !v["came_in"]["rows"].as_array().unwrap().is_empty() {
                full += 1;
            }
            kept.push((key(py, pm), v));
        }
        for _ in 0..1 + dice.next(4) {
            let day = 1 + dice.next(28) as u32;
            go(&p, year, month, day);
            let i = dice.next(3) as usize;
            let who = people[i];
            let op = dice.next(7);
            match op {
                0 => {
                    let amount = 1_000 * (300 + dice.next(3_000));
                    let _ = p.call_post(
                        &format!("/people/{who}"),
                        json!({"amount": amount, "seen": true}),
                    );
                }
                1 => {
                    let d = 1 + dice.next(28) as u8;
                    let (status, _) = p.call_post(&format!("/people/{who}"), json!({"due_day": d}));
                    if status == 200 {
                        due_days[i] = d;
                    }
                }
                2 => {
                    let new = format!("Nama {step} {i}");
                    let (status, _) = p.call_post(&format!("/people/{who}"), json!({"name": new}));
                    if status == 200 {
                        names[i] = new;
                    }
                }
                3 | 4 => {
                    let _ = p.call_post(&format!("/people/{who}"), json!({"paid": true}));
                }
                5 => {
                    let _ = p.call_post(&format!("/people/{who}"), json!({"last_paid": true}));
                }
                _ => {
                    let id = format!("month-{who}-{year}-{month:02}-{:02}", due_days[i]);
                    let part = 1_000 * (50 + dice.next(300));
                    let _ = p.call_post(&format!("/promises/{id}"), json!({"came": part}));
                }
            }
            if dice.next(25) == 0 {
                p.restart();
            }
            // Nothing that is over has moved: ten months picked by chance and the newest two after
            // each change, and all of them every 20 steps and at the end.
            let every = step % 20 == 19;
            let n = kept.len();
            let picked: Vec<usize> = (0..10.min(n))
                .map(|_| dice.next(n as u64) as usize)
                .chain(n.saturating_sub(2)..n)
                .collect();
            for (at, (k, v)) in kept.iter().enumerate() {
                if every || picked.contains(&at) {
                    assert_eq!(&page(&p, k, "en"), v, "step {step}: {k} moved");
                }
            }
        }
        if month == 12 {
            (year, month) = (year + 1, 1);
        } else {
            month += 1;
        }
    }
    for (k, v) in &kept {
        assert_eq!(&page(&p, k, "en"), v, "at the end: {k} moved");
    }
    p.restart();
    for (k, v) in &kept {
        assert_eq!(&page(&p, k, "en"), v, "after the last start: {k} moved");
    }
    assert!(full >= 60, "only {full} months had money in them");
    assert_eq!(kept.len(), 199);
    assert!(names.iter().all(|n| !n.is_empty()));
}
