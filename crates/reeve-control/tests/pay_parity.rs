//! T-DP-972: the two computations of a month's pay, over thousands of made-up months. Where both
//! give figures they must be the same ones, and where one gives none the other must give none.

use reeve_control::pay_check as second;
use reeve_control::pay_sheet as first;

const LARGEST: i64 = 100_000_000_000;

/// The same months on every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }

    fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.roll(all.len() as u64) as usize]
    }

    /// Mostly a usual amount, sometimes one at an edge.
    fn amount(&mut self) -> i64 {
        match self.roll(120) {
            0 => 0,
            1 => 1,
            2 => LARGEST,
            3 => LARGEST + 1,
            4 => -1,
            5 => 3,
            _ => 1 + self.roll(2_000_000) as i64,
        }
    }
}

fn reason(dice: &mut Dice) -> String {
    match dice.roll(150) {
        0 => "ab".into(),
        1 => "  a    b ".into(),
        2 => "x".repeat(120),
        3 => "x".repeat(121),
        _ => "agreed with Sari".into(),
    }
}

fn person(dice: &mut Dice, n: usize, days: u32) -> (first::PersonInput, second::Person) {
    let (mode, wage) = if dice.roll(3) == 0 {
        let amount = dice.amount();
        (first::Mode::Fixed { amount }, second::Wage::Fixed(amount))
    } else {
        let rate = dice.amount();
        let halves = match dice.roll(60) {
            0 => days * 2,
            1 => days * 2 + 1,
            2 => 0,
            _ => dice.roll(u64::from(days) * 2) as u32 + 1,
        };
        (
            first::Mode::Daily { rate, halves },
            second::Wage::Daily { rate, halves },
        )
    };
    let open = dice.of(&[0, 0, 100_000, 400_000, 600_000, 5_000_000]);
    let kinds = [
        (first::Kind::Bonus, second::Kind::Bonus),
        (first::Kind::Cut, second::Kind::Cut),
        (first::Kind::Advance, second::Kind::Advance),
        (first::Kind::CorrectionAdds, second::Kind::CorrectionAdds),
        (
            first::Kind::CorrectionTakesOff,
            second::Kind::CorrectionTakes,
        ),
    ];
    let count = dice.of(&[0, 0, 0, 1, 1, 2, 2, 3, 5]);
    let (mut theirs, mut mine) = (Vec::new(), Vec::new());
    for _ in 0..count {
        let (mut a, mut b) = dice.of(&kinds);
        // An advance where none is open is a fault; a few are enough.
        if a == first::Kind::Advance && open == 0 && dice.roll(20) != 0 {
            (a, b) = kinds[0];
        }
        let mut amount = dice.amount();
        if a == first::Kind::Advance && open > 0 && dice.roll(4) != 0 {
            amount = dice.of(&[open, open, open / 2, open + 1, 1]);
        }
        let reason = reason(dice);
        theirs.push(first::Line {
            kind: a,
            amount,
            reason: reason.clone(),
        });
        mine.push(second::Typed {
            kind: b,
            amount,
            reason,
        });
    }
    let code = format!("K{n:02}");
    (
        first::PersonInput {
            alias: code.clone(),
            mode,
            lines: theirs,
            advance_open: open,
        },
        second::Person {
            code,
            wage,
            lines: mine,
            advance_open: open,
        },
    )
}

#[test]
fn over_thousands_of_months_both_give_the_same_figures_or_none() {
    let mut dice = Dice(0x5EED_2027_0325_0001);
    let months = [(2027, 1, 31), (2027, 2, 28), (2028, 2, 29), (2027, 4, 30)];
    let (mut same, mut none, mut above) = (0, 0, 0);
    for round in 0..20_000 {
        let (year, month, days) = dice.of(&months);
        let count = dice.of(&[1, 1, 1, 2, 2, 3, 4, 8]);
        let (theirs, mine): (Vec<_>, Vec<_>) =
            (0..count).map(|n| person(&mut dice, n, days)).unzip();
        let a = first::sheet(&theirs, days);
        let b = second::compute(year, month, &mine);
        match (a, b) {
            (Ok((pays, totals)), Ok(again)) => {
                let one: Vec<_> = pays
                    .iter()
                    .map(|p| {
                        let left = p.advance_open_after;
                        (p.base, p.extra, p.taken_off, p.advance_taken, left, p.pay)
                    })
                    .collect();
                let two: Vec<_> = again
                    .people
                    .iter()
                    .map(|p| {
                        let left = p.advance_left;
                        (p.base, p.extra, p.taken_off, p.advance_taken, left, p.pay)
                    })
                    .collect();
                assert_eq!(one, two, "round {round}: {theirs:?}");
                let t = &again.totals;
                assert_eq!(
                    (totals.base, totals.extra, totals.taken_off, totals.pay),
                    (t.base, t.extra, t.taken_off, t.pay),
                    "round {round}"
                );
                same += 1;
            }
            (Err(_), Err(_)) => none += 1,
            // The one known difference, two readings of the plan: base and bonus together above
            // the largest amount, with cuts that bring the pay under it. The first refuses.
            (Err((n, first::PayFault::Amount)), Ok(again))
                if i128::from(again.people[n].base) + i128::from(again.people[n].extra)
                    > i128::from(LARGEST) =>
            {
                above += 1;
            }
            (a, b) => panic!("round {round}: {a:?} against {b:?} for {theirs:?}"),
        }
    }
    // Not a run that only ever saw faults, or none.
    println!("same {same}, no figures {none}, above the largest before cuts {above}");
    assert!(same > 10_000 && none > 2_000, "{same} {none}");
}
