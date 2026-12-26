//! T-DP-971: BP-6.3.1.1, F-DP-08, BR-030. The pay of one month for each person, from what the owner
//! wrote: a fixed amount (the pay list of R2) or a rate and the days worked in halves, then a bonus,
//! a cut, an advance that is taken off, or a correction, each with a reason. Reeve pays nothing and
//! sends no slip: the owner pays in her own bank app.
//!
//! Whole rupiah. The base is rounded half up for each person, never on the total, and the total is
//! the sum of what each person gets. A pay is never below Rp0: an advance that is more than was
//! earned is taken only up to what was earned, and the rest stays open for the next month.
//! No wage rule, rate or tax is in here: that is [AWAITING HANS: legal check].
//! Plan: `docs/06-design/delivery/INC-5-plan.md`.

use crate::seen::seen;
use reeve_verify::Lang;

/// The largest amount, as for the lists.
pub const MAX_AMOUNT: i64 = 100_000_000_000;
pub const MAX_PEOPLE: usize = 60;
pub const MAX_LINES: usize = 20;
const MIN_REASON: usize = 3;
const MAX_REASON: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// One amount for the month, as on the pay list.
    Fixed { amount: i64 },
    /// A rate for one day and the days worked, counted in halves (18,5 days is 37).
    Daily { rate: i64, halves: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bonus,
    Cut,
    /// Takes off part or all of what is open of the advances given to this person.
    Advance,
    /// A correction of an earlier month: adds, or takes off.
    CorrectionAdds,
    CorrectionTakesOff,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    /// At least Rp1.
    pub amount: i64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonInput {
    pub alias: String,
    pub mode: Mode,
    pub lines: Vec<Line>,
    /// What is open of the advances given to this person before this month's lines.
    pub advance_open: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonPay {
    pub alias: String,
    pub base: i64,
    /// Bonuses and corrections that add.
    pub extra: i64,
    /// Cuts, corrections that take off, and the advances taken off.
    pub taken_off: i64,
    /// The part of `taken_off` that is advances.
    pub advance_taken: i64,
    pub pay: i64,
    pub advance_open_after: i64,
    /// The owner asked to take off more advance than was earned: the rest stays open.
    pub advance_clipped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Totals {
    pub base: i64,
    pub extra: i64,
    pub taken_off: i64,
    pub pay: i64,
    pub advance_open: i64,
}

/// Why a pay cannot be made. The owner reads the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayFault {
    TooManyPeople,
    TooManyLines,
    /// A rate, a fixed amount or a line of less than Rp1, or more than the most.
    Amount,
    /// More days than the month has.
    Days {
        most_halves: u32,
    },
    /// A reason of fewer than 3 or more than 120 characters.
    Reason,
    /// Cuts and corrections that take off are more than was earned.
    CutsTooBig {
        earned: i64,
    },
    /// An advance line above what is open.
    AdvanceTooBig {
        open: i64,
    },
}

/// `num / den` rounded half up, for a non-negative `num`.
pub fn half_up(num: i128, den: i128) -> i128 {
    (2 * num + den) / (2 * den)
}

fn fine(n: i64) -> bool {
    (1..=MAX_AMOUNT).contains(&n)
}

/// The words of a reason, or `None` when fewer than 3 characters of it can be seen, or when it has more
/// than 120.
pub fn reason_of(words: &str) -> Option<String> {
    let r = words.split_whitespace().collect::<Vec<_>>().join(" ");
    (seen(&r) >= MIN_REASON && r.chars().count() <= MAX_REASON).then_some(r)
}

pub fn base_of(mode: Mode, days_in_month: u32) -> Result<i64, PayFault> {
    match mode {
        Mode::Fixed { amount } => fine(amount).then_some(amount).ok_or(PayFault::Amount),
        Mode::Daily { rate, halves } => {
            if !fine(rate) {
                return Err(PayFault::Amount);
            }
            let most_halves = days_in_month * 2;
            if halves > most_halves {
                return Err(PayFault::Days { most_halves });
            }
            let base = half_up(i128::from(rate) * i128::from(halves), 2);
            i64::try_from(base)
                .ok()
                .filter(|b| *b <= MAX_AMOUNT)
                .ok_or(PayFault::Amount)
        }
    }
}

/// The pay of one person for a month of `days_in_month` days.
pub fn pay_of(p: &PersonInput, days_in_month: u32) -> Result<PersonPay, PayFault> {
    if p.lines.len() > MAX_LINES {
        return Err(PayFault::TooManyLines);
    }
    let base = base_of(p.mode, days_in_month)?;
    let (mut extra, mut off, mut advances) = (0_i64, 0_i64, 0_i64);
    for l in &p.lines {
        if !fine(l.amount) {
            return Err(PayFault::Amount);
        }
        if reason_of(&l.reason).is_none() {
            return Err(PayFault::Reason);
        }
        let slot = match l.kind {
            Kind::Bonus | Kind::CorrectionAdds => &mut extra,
            Kind::Cut | Kind::CorrectionTakesOff => &mut off,
            Kind::Advance => &mut advances,
        };
        *slot = slot.checked_add(l.amount).ok_or(PayFault::Amount)?;
    }
    let earned = base.checked_add(extra).ok_or(PayFault::Amount)?;
    if earned > MAX_AMOUNT {
        return Err(PayFault::Amount);
    }
    if off > earned {
        return Err(PayFault::CutsTooBig { earned });
    }
    if advances > p.advance_open.max(0) {
        return Err(PayFault::AdvanceTooBig {
            open: p.advance_open.max(0),
        });
    }
    let room = earned - off;
    let advance_taken = advances.min(room);
    Ok(PersonPay {
        alias: p.alias.clone(),
        base,
        extra,
        taken_off: off + advance_taken,
        advance_taken,
        pay: room - advance_taken,
        advance_open_after: p.advance_open.max(0) - advance_taken,
        advance_clipped: advances > advance_taken,
    })
}

/// Everyone's pay and the totals, which are sums of what each person gets. A fault says whose it is.
pub fn sheet(
    people: &[PersonInput],
    days_in_month: u32,
) -> Result<(Vec<PersonPay>, Totals), (usize, PayFault)> {
    if people.len() > MAX_PEOPLE {
        return Err((MAX_PEOPLE, PayFault::TooManyPeople));
    }
    let mut out = Vec::new();
    let mut t = Totals::default();
    for (i, p) in people.iter().enumerate() {
        let pay = pay_of(p, days_in_month).map_err(|f| (i, f))?;
        let sum = |a: i64, b: i64| a.checked_add(b).ok_or((i, PayFault::Amount));
        t = Totals {
            base: sum(t.base, pay.base)?,
            extra: sum(t.extra, pay.extra)?,
            taken_off: sum(t.taken_off, pay.taken_off)?,
            pay: sum(t.pay, pay.pay)?,
            advance_open: sum(t.advance_open, pay.advance_open_after)?,
        };
        out.push(pay);
    }
    Ok((out, t))
}

fn rupiah(n: i64, lang: Lang) -> String {
    crate::cost_card::rupiah(n.max(0) as u64, lang)
}

/// What the owner reads about a fault.
pub fn fault_words(f: PayFault, lang: Lang) -> String {
    let p = |en: String, id: String| match lang {
        Lang::English => en,
        Lang::Indonesian => id,
    };
    match f {
        PayFault::TooManyPeople => p(
            format!("A pay month holds at most {MAX_PEOPLE} people."),
            format!("Satu bulan gaji memuat paling banyak {MAX_PEOPLE} orang."),
        ),
        PayFault::TooManyLines => p(
            format!("A person has at most {MAX_LINES} lines in a month."),
            format!("Satu orang punya paling banyak {MAX_LINES} baris dalam sebulan."),
        ),
        PayFault::Amount => p(
            "An amount is at least Rp1 and at most Rp100,000,000,000, in whole rupiah.".into(),
            "Jumlah uang paling sedikit Rp1 dan paling banyak Rp100.000.000.000, dalam rupiah penuh.".into(),
        ),
        PayFault::Days { most_halves } => p(
            format!("This month has {} days at most. Days are counted in halves.", most_halves / 2),
            format!("Bulan ini paling banyak {} hari. Hari dihitung per setengah.", most_halves / 2),
        ),
        PayFault::Reason => p(
            "Every line needs a reason of 3 to 120 characters.".into(),
            "Setiap baris butuh alasan 3 sampai 120 huruf.".into(),
        ),
        PayFault::CutsTooBig { earned } => p(
            format!("The cuts are more than the {} earned. A pay is never below Rp0.", rupiah(earned, lang)),
            format!("Potongannya lebih dari {} yang didapat. Gaji tidak pernah di bawah Rp0.", rupiah(earned, lang)),
        ),
        PayFault::AdvanceTooBig { open } => p(
            format!("Only {} of advances is open for this person.", rupiah(open, lang)),
            format!("Hanya {} uang muka yang masih terbuka untuk orang ini.", rupiah(open, lang)),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(kind: Kind, amount: i64, reason: &str) -> Line {
        Line {
            kind,
            amount,
            reason: reason.into(),
        }
    }

    fn person(alias: &str, mode: Mode, lines: Vec<Line>, open: i64) -> PersonInput {
        PersonInput {
            alias: alias.into(),
            mode,
            lines,
            advance_open: open,
        }
    }

    /// The month of the plan: 31 days.
    fn story() -> Vec<PersonInput> {
        vec![
            person(
                "K01",
                Mode::Daily {
                    rate: 90_000,
                    halves: 52,
                },
                vec![
                    line(Kind::Bonus, 150_000, "Wedding weekend"),
                    line(Kind::Advance, 300_000, "Advance of the 8th"),
                ],
                300_000,
            ),
            person(
                "K02",
                Mode::Daily {
                    rate: 83_333,
                    halves: 37,
                },
                vec![line(Kind::Cut, 25_000, "Left early on the 12th, agreed")],
                0,
            ),
            person(
                "K03",
                Mode::Daily {
                    rate: 80_000,
                    halves: 10,
                },
                vec![line(Kind::Advance, 600_000, "Advance of the 14th")],
                600_000,
            ),
        ]
    }

    #[test]
    fn the_pay_of_the_story_adds_up_to_the_table_of_the_plan() {
        let (pays, t) = sheet(&story(), 31).unwrap();
        let rows: Vec<(i64, i64, i64, i64, i64)> = pays
            .iter()
            .map(|p| (p.base, p.extra, p.taken_off, p.pay, p.advance_open_after))
            .collect();
        assert_eq!(
            rows,
            [
                (2_340_000, 150_000, 300_000, 2_190_000, 0),
                (1_541_661, 0, 25_000, 1_516_661, 0),
                (400_000, 0, 400_000, 0, 200_000),
            ]
        );
        assert!(pays[2].advance_clipped && !pays[0].advance_clipped);
        assert_eq!(
            t,
            Totals {
                base: 4_281_661,
                extra: 150_000,
                taken_off: 725_000,
                pay: 3_706_661,
                advance_open: 200_000
            }
        );
    }

    #[test]
    fn the_base_rounds_half_up_for_each_person_and_never_on_the_total() {
        // 83.333 x 18,5 days is 1.541.660,5: Rp1.541.661. Two of them are not rounded together.
        assert_eq!(
            base_of(
                Mode::Daily {
                    rate: 83_333,
                    halves: 37
                },
                31
            ),
            Ok(1_541_661)
        );
        assert_eq!(
            base_of(
                Mode::Daily {
                    rate: 83_333,
                    halves: 36
                },
                31
            ),
            Ok(1_499_994)
        );
        assert_eq!(base_of(Mode::Daily { rate: 1, halves: 1 }, 31), Ok(1));
        assert_eq!(base_of(Mode::Daily { rate: 1, halves: 0 }, 31), Ok(0));
        let two = [83_333, 83_333].map(|r| {
            base_of(
                Mode::Daily {
                    rate: r,
                    halves: 37,
                },
                31,
            )
            .unwrap()
        });
        assert_eq!(
            two.iter().sum::<i64>(),
            3_083_322,
            "not 3.083.321: each person is rounded"
        );
        assert_eq!(half_up(5, 2), 3);
        assert_eq!(half_up(4, 2), 2);
    }

    #[test]
    fn a_pay_is_never_below_rupiah_zero() {
        // An advance of 600.000 against 400.000 earned: 400.000 is taken, 200.000 stays open.
        let p = &sheet(&story(), 31).unwrap().0[2];
        assert_eq!(
            (p.pay, p.advance_taken, p.advance_open_after),
            (0, 400_000, 200_000)
        );
        // The owner may take off less.
        let mut rina = story().remove(2);
        rina.lines = vec![line(Kind::Advance, 150_000, "Part of it")];
        let p = pay_of(&rina, 31).unwrap();
        assert_eq!(
            (p.pay, p.advance_open_after, p.advance_clipped),
            (250_000, 450_000, false)
        );
        // Cuts above the pay are refused, not clipped; an advance above what is open too.
        rina.lines = vec![line(Kind::Cut, 400_001, "Too much")];
        assert_eq!(
            pay_of(&rina, 31),
            Err(PayFault::CutsTooBig { earned: 400_000 })
        );
        rina.lines = vec![line(Kind::Advance, 600_001, "More than given")];
        assert_eq!(
            pay_of(&rina, 31),
            Err(PayFault::AdvanceTooBig { open: 600_000 })
        );
        // A correction takes off like a cut, or adds like a bonus.
        rina.lines = vec![
            line(Kind::CorrectionAdds, 50_000, "Short last month"),
            line(Kind::CorrectionTakesOff, 20_000, "Paid twice last month"),
        ];
        let p = pay_of(&rina, 31).unwrap();
        assert_eq!((p.extra, p.taken_off, p.pay), (50_000, 20_000, 430_000));
    }

    #[test]
    fn every_line_has_a_reason_and_amounts_and_days_are_limited() {
        let mut p = story().remove(1);
        for reason in ["", "ab", "  ", &"x".repeat(121)] {
            p.lines = vec![line(Kind::Cut, 1_000, reason)];
            assert_eq!(pay_of(&p, 31), Err(PayFault::Reason), "{reason:?}");
        }
        p.lines = vec![line(Kind::Cut, 1_000, "  Late   twice ")];
        assert!(pay_of(&p, 31).is_ok());
        assert_eq!(reason_of("  Late   twice "), Some("Late twice".to_string()));
        p.lines = vec![line(Kind::Bonus, 0, "Nothing")];
        assert_eq!(pay_of(&p, 31), Err(PayFault::Amount));
        p.lines = vec![line(Kind::Bonus, MAX_AMOUNT + 1, "Too much")];
        assert_eq!(pay_of(&p, 31), Err(PayFault::Amount));
        p.lines = vec![line(Kind::Bonus, 1, "x1"); MAX_LINES + 1];
        assert_eq!(pay_of(&p, 31), Err(PayFault::TooManyLines));
        // 62 halves are 31 days; 63 are not. February has 28 days.
        assert!(base_of(
            Mode::Daily {
                rate: 1,
                halves: 62
            },
            31
        )
        .is_ok());
        assert_eq!(
            base_of(
                Mode::Daily {
                    rate: 1,
                    halves: 63
                },
                31
            ),
            Err(PayFault::Days { most_halves: 62 })
        );
        assert_eq!(
            base_of(
                Mode::Daily {
                    rate: 1,
                    halves: 57
                },
                28
            ),
            Err(PayFault::Days { most_halves: 56 })
        );
        assert_eq!(
            base_of(Mode::Daily { rate: 0, halves: 2 }, 31),
            Err(PayFault::Amount)
        );
        assert_eq!(
            base_of(Mode::Fixed { amount: 0 }, 31),
            Err(PayFault::Amount)
        );
        assert_eq!(
            base_of(Mode::Fixed { amount: 1_500_000 }, 31),
            Ok(1_500_000)
        );
    }

    #[test]
    fn at_most_sixty_people_and_a_fault_says_whose_it_is() {
        let many: Vec<PersonInput> = (0..=MAX_PEOPLE)
            .map(|i| person(&format!("K{i:02}"), Mode::Fixed { amount: 1 }, vec![], 0))
            .collect();
        assert_eq!(sheet(&many, 31).unwrap_err().1, PayFault::TooManyPeople);
        assert!(sheet(&many[..MAX_PEOPLE], 31).is_ok());
        let mut s = story();
        s[1].lines = vec![line(Kind::Cut, 1, "")];
        assert_eq!(sheet(&s, 31).unwrap_err(), (1, PayFault::Reason));
    }

    #[test]
    fn the_words_say_what_is_wrong_in_both_languages() {
        for f in [
            PayFault::TooManyPeople,
            PayFault::TooManyLines,
            PayFault::Amount,
            PayFault::Days { most_halves: 62 },
            PayFault::Reason,
            PayFault::CutsTooBig { earned: 400_000 },
            PayFault::AdvanceTooBig { open: 600_000 },
        ] {
            let (en, id) = (
                fault_words(f, Lang::English),
                fault_words(f, Lang::Indonesian),
            );
            assert!(!en.is_empty() && !id.is_empty() && en != id, "{f:?}");
        }
        assert_eq!(
            fault_words(PayFault::AdvanceTooBig { open: 600_000 }, Lang::English),
            "Only Rp600,000 of advances is open for this person."
        );
    }

    #[test]
    fn a_person_can_have_twenty_lines_and_not_one_more() {
        let p = |n| {
            let lines = (0..n).map(|_| line(Kind::Bonus, 1, "abc")).collect();
            person("K01", Mode::Fixed { amount: 1 }, lines, 0)
        };
        assert_eq!(pay_of(&p(20), 31).unwrap().pay, 21);
        assert_eq!(pay_of(&p(21), 31), Err(PayFault::TooManyLines));
    }
}
