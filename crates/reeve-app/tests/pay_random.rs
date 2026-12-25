//! T-VF-973: the pay of 3,000 random months against a third computation. `scripts/checks/pay-second.py`
//! is written from the rules of the plan and shares nothing with the program. It plays histories of an
//! owner (advances, how people are paid, lines, the yes of a month in order and not, the yes taken back,
//! paid marks, a changed pay list, a restart) and says what the program must answer after each step and
//! every figure of a month at a check. This test plays the same steps on the real program through its
//! API and wants the same answers: 0 differences. Both computations of the program agree at every
//! check too, and a month that is said yes to is the same when it is opened again.
//! Set `REEVE_PAY_HISTORIES=5` to play only the first histories while looking for a difference.

mod common;

use common::{Program, CODE};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// Saturday 15 January 2028, 09:00 in Jakarta: every day of 2027 is behind, and within 400 days.
const JAN2028: u64 = 1_831_514_400;

fn third_computation() -> String {
    let script = format!("{}/../../scripts/checks/pay-second.py", env!("CARGO_MANIFEST_DIR"));
    let mut cmd = std::process::Command::new("python3");
    cmd.arg(script);
    if let Ok(n) = std::env::var("REEVE_PAY_HISTORIES") {
        cmd.args(["--histories", &n]);
    }
    let out = cmd.output().expect("python3 is needed to run the third computation");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// The rupiah in a shown amount: "Rp2,340,000" is 2340000.
fn rupiah(text: &Value) -> i64 {
    let digits: String = text.as_str().unwrap().chars().filter(char::is_ascii_digit).collect();
    digits.parse().unwrap()
}

fn status_is(got: u16, want: &str, what: &str) {
    match want {
        "ok" => assert_eq!(got, 200, "{what}"),
        _ => assert!((400..500).contains(&got), "{what}: {got}"),
    }
}

struct Run {
    p: Program,
    history: usize,
    checked: usize,
}

impl Run {
    fn new(history: usize, amounts: &str) -> Run {
        let p = Program::new(false);
        p.set_up();
        p.clock.store(JAN2028, Ordering::SeqCst);
        for (n, amount) in amounts.split(',').enumerate() {
            let number: u64 = amount.parse().unwrap();
            p.post("/lists/pay", json!({"name": format!("Pekerja Contoh {}", n + 1), "number": number}));
        }
        Run { p, history, checked: 0 }
    }

    fn view(&self, month: &str) -> Value {
        self.p.get(&format!("/pay/{month}"))
    }

    fn yes(&self, month: &str) -> u16 {
        let hash = self.view(month)["hash"].clone();
        let body = json!({"hash": hash, "owner_code": CODE});
        self.p.call_post(&format!("/pay/{month}/approve"), body).0
    }

    fn check(&mut self, f: &[&str], line: &str) {
        let (month, state, ready) = (f[1], f[2], f[3] == "1");
        let v = self.view(month);
        let what = format!("history {} line `{line}`: {v}", self.history);
        assert_eq!(v["state"], state, "{what}");
        assert_eq!(v["ready"], ready, "{what}");
        let people = v["people"].as_array().unwrap();
        let last = f.len() - 1;
        assert_eq!(people.len(), last - 4, "{what}");
        for (row, want) in people.iter().zip(&f[4..last]) {
            let (id, rest) = want.split_once(':').unwrap();
            assert_eq!(row["id"], id, "{what}");
            if rest.parse::<i64>().is_err() && !rest.contains(',') {
                assert!(!row["fault"].is_null(), "{id} must have no pay: {rest}: {what}");
                continue;
            }
            assert!(row["fault"].is_null(), "{id} must have a pay: {what}");
            let n: Vec<i64> = rest.split(',').map(|n| n.parse().unwrap()).collect();
            let got = [
                rupiah(&row["base_text"]),
                rupiah(&row["extra_text"]),
                rupiah(&row["taken_off_text"]),
                row["pay"].as_i64().unwrap(),
                rupiah(&row["advance_open_after_text"]),
            ];
            assert_eq!(got.to_vec(), n, "{id}: base, extra, taken off, pay, open after: {what}");
        }
        let n: Vec<i64> = f[last].split(',').map(|n| n.parse().unwrap()).collect();
        let t = &v["totals"];
        let got = [
            rupiah(&t["base_text"]),
            rupiah(&t["extra_text"]),
            rupiah(&t["taken_off_text"]),
            t["pay"].as_i64().unwrap(),
            rupiah(&t["advance_open_text"]),
        ];
        assert_eq!(got.to_vec(), n, "totals: {what}");
        if ready {
            // Both computations of the program agree on this month, and the total is their sum.
            assert_eq!(v["check"]["agrees"], true, "{what}");
            assert_eq!(v["check"]["second_total"], t["pay"], "{what}");
        }
        self.checked += 1;
    }

    fn step(&mut self, line: &str) {
        let f: Vec<&str> = line.split('\t').collect();
        let what = format!("history {} line `{line}`", self.history);
        let last = *f.last().unwrap();
        match f[0] {
            "A" => {
                let body = json!({"person": f[1], "amount": f[3].parse::<u64>().unwrap(),
                    "reason": "Advance in cash", "date": f[2], "again": true});
                status_is(self.p.call_post("/pay/advances", body).0, last, &what);
            }
            "L" => {
                let body = json!({"number": f[2].parse::<u64>().unwrap()});
                assert_eq!(self.p.call_post(&format!("/lists/pay/{}", f[1]), body).0, 200, "{what}");
            }
            "M" => {
                let mode = match f[3] {
                    "F" => json!({"kind": "fixed", "amount": f[4].parse::<u64>().unwrap()}),
                    _ => json!({"kind": "daily", "rate": f[4].parse::<u64>().unwrap(),
                        "halves": f[5].parse::<u32>().unwrap()}),
                };
                let path = format!("/pay/{}/person/{}", f[1], f[2]);
                status_is(self.p.call_post(&path, json!({"mode": mode})).0, last, &what);
            }
            "W" => {
                let reason = if f[5] == "-" { "" } else { f[5] };
                let line = json!({"kind": f[3], "amount": f[4].parse::<u64>().unwrap(), "reason": reason});
                let path = format!("/pay/{}/person/{}", f[1], f[2]);
                status_is(self.p.call_post(&path, json!({"add_line": line})).0, last, &what);
            }
            "R" => {
                let path = format!("/pay/{}/person/{}", f[1], f[2]);
                let body = json!({"remove_line": f[3].parse::<usize>().unwrap()});
                status_is(self.p.call_post(&path, body).0, last, &what);
            }
            "Y" => status_is(self.yes(f[1]), last, &what),
            "O" => {
                let path = format!("/pay/{}/reopen", f[1]);
                status_is(self.p.call_post(&path, json!({"owner_code": CODE})).0, last, &what);
            }
            "P" => {
                let path = format!("/pay/{}/paid/{}", f[1], f[2]);
                status_is(self.p.call_post(&path, json!({"paid": true})).0, last, &what);
            }
            "X" => self.p.restart(),
            "C" => self.check(&f, line),
            other => panic!("a line nobody knows: {other}"),
        }
    }
}

#[test]
fn three_thousand_months_give_the_same_rupiah_as_a_third_computation() {
    let cases = third_computation();
    let mut run: Option<Run> = None;
    let (mut histories, mut months) = (0, 0);
    for line in cases.lines() {
        if let Some(rest) = line.strip_prefix("H\t") {
            if let Some(done) = run.take() {
                months += done.checked;
            }
            let amounts = rest.split('\t').nth(1).unwrap();
            run = Some(Run::new(histories, amounts));
            histories += 1;
            continue;
        }
        run.as_mut().unwrap().step(line);
    }
    months += run.map_or(0, |r| r.checked);
    let wanted = if std::env::var("REEVE_PAY_HISTORIES").is_ok() { 1 } else { 3_000 };
    assert!(months >= wanted, "{months} checks of a month in {histories} histories");
}
