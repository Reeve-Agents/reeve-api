//! T-VF-973: the pay against a second computation in a second language. `pay_cases.txt` holds typed
//! months and the rupiah Python worked out for them from the pay rules of `INC-5-plan.md`
//! (`scripts/dev/pay-cases.py`). The program gets the same typed months and must say the same.

use reeve_control::pay_sheet::{pay_of, sheet, Kind, Line, Mode, PayFault, PersonInput};

const CASES: &str = include_str!("pay_cases.txt");

fn number<T: std::str::FromStr>(words: &str) -> T {
    words
        .parse()
        .unwrap_or_else(|_| panic!("not a number: {words}"))
}

/// The six typed columns of a case: days, F or D, amount or rate, half days, open advance, lines.
fn typed(columns: &[&str]) -> (u32, PersonInput) {
    let [days, mode, amount, halves, open, lines] = columns else {
        panic!("not six columns: {columns:?}");
    };
    let mode = match *mode {
        "F" => Mode::Fixed {
            amount: number(amount),
        },
        _ => Mode::Daily {
            rate: number(amount),
            halves: number(halves),
        },
    };
    let lines = lines
        .split(';')
        .filter(|l| *l != "-")
        .map(|l| {
            let mut part = l.splitn(3, ':');
            let kind = match part.next() {
                Some("bonus") => Kind::Bonus,
                Some("cut") => Kind::Cut,
                Some("advance") => Kind::Advance,
                Some("corr+") => Kind::CorrectionAdds,
                Some("corr-") => Kind::CorrectionTakesOff,
                other => panic!("no such line: {other:?}"),
            };
            Line {
                kind,
                amount: number(part.next().expect("an amount")),
                reason: part.next().expect("a reason").to_owned(),
            }
        })
        .collect();
    let person = PersonInput {
        alias: "K01".to_owned(),
        mode,
        lines,
        advance_open: number(open),
    };
    (number(days), person)
}

#[test]
fn the_program_and_python_agree_on_every_month() {
    let (mut people, mut wanted, mut days, mut months) = (Vec::new(), Vec::new(), 0, 0);
    for row in CASES.lines() {
        let columns: Vec<&str> = row.split('\t').collect();
        match columns[0] {
            "P" => {
                let (d, person) = typed(&columns[1..7]);
                days = d;
                people.push(person);
                wanted.push((row, columns[7]));
            }
            "T" => {
                let (pays, totals) = sheet(&people, days)
                    .unwrap_or_else(|f| panic!("{f:?} in the month before {row}"));
                assert_eq!(pays.len(), wanted.len());
                for (p, (case, want)) in pays.iter().zip(&wanted) {
                    let got = format!(
                        "{} {} {} {} {} {} {}",
                        p.base,
                        p.extra,
                        p.taken_off,
                        p.advance_taken,
                        p.pay,
                        p.advance_open_after,
                        u8::from(p.advance_clipped)
                    );
                    assert_eq!(&got, want, "{case}");
                }
                let got = format!(
                    "{} {} {} {} {}",
                    totals.base, totals.extra, totals.taken_off, totals.pay, totals.advance_open
                );
                assert_eq!(got, columns[1], "the totals of a month");
                people.clear();
                wanted.clear();
                months += 1;
            }
            _ => {}
        }
    }
    assert_eq!(months, 60);
    assert!(people.is_empty());
}

#[test]
fn what_python_refuses_the_program_refuses_for_the_same_reason() {
    let mut refused = 0;
    for row in CASES.lines().filter(|r| r.starts_with("F\t")) {
        let columns: Vec<&str> = row.split('\t').collect();
        let (days, person) = typed(&columns[1..7]);
        let got = match pay_of(&person, days) {
            Ok(_) => "no fault",
            Err(PayFault::Amount) => "amount",
            Err(PayFault::Days { .. }) => "days",
            Err(PayFault::Reason) => "reason",
            Err(PayFault::CutsTooBig { .. }) => "cuts",
            Err(PayFault::AdvanceTooBig { .. }) => "advance",
            Err(PayFault::TooManyPeople | PayFault::TooManyLines) => "too many",
        };
        assert_eq!(got, columns[7], "{row}");
        refused += 1;
    }
    assert_eq!(refused, 60);
}
