//! T-DP-751 (INC-10): what came in within 14 days after a text. Compared with a second computation
//! in another language over 300 invented histories. Synthetic names and sums only.

use reeve_app::api::PromiseKind;
use reeve_app::came_after::{figures, middle, Sent, Week};
use reeve_app::promises::{Part, Promise, PromiseBook};
use reeve_control::schedule::{civil_from_days, days_from_civil, Date};
use serde_json::Value;

/// Monday 1 March 2027 is day 0 of the histories.
fn day(n: i64) -> Date {
    let first = days_from_civil(Date {
        year: 2027,
        month: 3,
        day: 1,
    });
    civil_from_days(first + n)
}

fn history(line: &Value) -> (PromiseBook, Vec<Sent>) {
    let mut book = PromiseBook::default();
    for (n, p) in line["promises"].as_array().unwrap().iter().enumerate() {
        let parts = p[2].as_array().unwrap().iter().zip(1..);
        book.promises.push(Promise {
            id: format!("promise-{n}"),
            person: format!("K{n:02}"),
            what: "sesuatu".into(),
            kind: PromiseKind::Other,
            amount: p[0].as_u64().unwrap(),
            due: day(p[1].as_i64().unwrap()),
            promised: None,
            parts: parts
                .map(|(x, id)| Part {
                    id,
                    amount: x[0].as_u64().unwrap(),
                    day: day(x[1].as_i64().unwrap()),
                    at: 0,
                    taken_back: x[2].as_bool().unwrap(),
                    by_mark: false,
                    named: None,
                })
                .collect(),
            mark: None,
            disputes: p[3]
                .as_array()
                .into_iter()
                .flatten()
                .map(|d| (day(d[0].as_i64().unwrap()), d[1].as_i64().map(day)))
                .collect(),
            month: false,
            added: 0,
        });
    }
    let texts = line["texts"].as_array().unwrap().iter();
    let sent = texts.map(|t| Sent {
        day: day(t[0].as_i64().unwrap()),
        about: t[1]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| format!("promise-{n}"))
            .collect(),
    });
    let sent = sent.collect();
    (book, sent)
}

#[test]
fn it_equals_a_second_computation_over_300_histories() {
    let lines = include_str!("data/came-after.jsonl");
    let mut seen = 0;
    for (n, line) in lines.lines().enumerate() {
        let line: Value = serde_json::from_str(line).unwrap();
        let (book, sent) = history(&line);
        let f = figures(&book, &sent, |_, _| true);
        assert_eq!(f.came, line["came"].as_u64().unwrap(), "came, line {n}");
        assert_eq!(f.after, line["after"].as_u64().unwrap(), "after, line {n}");
        let zero = days_from_civil(day(0));
        let weeks: Vec<(i64, Week)> = f.weeks.iter().map(|(d, w)| (d - zero, *w)).collect();
        let theirs: Vec<(i64, Week)> = line["weeks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| {
                let week = Week {
                    came: w[1].as_u64().unwrap(),
                    after: w[2].as_u64().unwrap(),
                    sent: w[3].as_u64().unwrap() as u32,
                };
                (w[0].as_i64().unwrap(), week)
            })
            .collect();
        assert_eq!(weeks, theirs, "weeks, line {n}");
        for (mine, name) in [(f.before, "before"), (f.since, "since")] {
            let mut mine = mine;
            mine.sort_unstable();
            let theirs: Vec<i64> = serde_json::from_value(line[name].clone()).unwrap();
            assert_eq!(mine, theirs, "{name}, line {n}");
        }
        seen += 1;
    }
    assert_eq!(seen, 300);
}

#[test]
fn day_14_counts_day_15_does_not_and_two_texts_count_a_part_once() {
    for (paid_on, texts, after) in [
        (14, vec![0], 100),
        (15, vec![0], 0),
        (0, vec![0], 100),
        (0, vec![1], 0),
        (15, vec![0, 10], 100),
        (12, vec![0, 5, 10], 100),
        (40, vec![0, 5, 41], 0),
    ] {
        let line = serde_json::json!({
            "promises": [[100, 0, [[100, paid_on, false]]]],
            "texts": texts.iter().map(|t| (t, [0])).collect::<Vec<_>>(),
        });
        let (book, sent) = history(&line);
        let f = figures(&book, &sent, |_, _| true);
        assert_eq!(f.after, after, "paid on {paid_on}, texts {texts:?}");
    }
}

#[test]
fn a_text_about_something_else_and_a_part_without_a_receipt_do_not_count() {
    let line = serde_json::json!({
        "promises": [[100, 0, [[100, 3, false]]], [50, 0, [[50, 3, false]]]],
        "texts": [[1, [1]]],
    });
    let (book, sent) = history(&line);
    assert_eq!(figures(&book, &sent, |_, _| true).after, 50);
    let f = figures(&book, &sent, |p, _| p.id == "promise-0");
    assert_eq!((f.came, f.after), (100, 0));
    assert_eq!(f.since, [3]);
}

#[test]
fn the_middle_is_a_day_that_happened() {
    assert_eq!(middle(&[]), None);
    assert_eq!(middle(&[9]), Some(9));
    assert_eq!(middle(&[9, 1, 4]), Some(4));
    assert_eq!(middle(&[9, 1, 4, 6]), Some(4));
}
