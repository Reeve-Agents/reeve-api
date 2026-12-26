//! The second computation of a month's pay (T-DP-972). It is written from the pay rules in
//! `INC-5-plan.md` and shares no code of a figure with the first one (only how many characters of a
//! reason can be seen, `seen.rs`): a draft whose two computations differ is held and cannot be approved. It takes what the owner typed and gives every figure again.
//!
//! Where the plan can be read in two ways, it is said here:
//! - Cuts that come to more than was earned: the plan says pay is never below Rp0 and what is taken
//!   off is at most what was earned. Here such a draft is refused, never silently made smaller.
//! - An advance line that is more than the pay can carry takes what the pay can carry, and the rest
//!   stays open (the plan's example with Rina). One that is more than is open is refused.
//! - A pay above the largest amount Reeve keeps is refused.

/// The largest amount Reeve keeps (the plan, "Money").
const LARGEST: i64 = 100_000_000_000;
const MOST_PEOPLE: usize = 60;
const REASON: std::ops::RangeInclusive<usize> = 3..=120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wage {
    /// One amount for the month.
    Fixed(i64),
    /// A rate for a day, and the days in halves.
    Daily { rate: i64, halves: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bonus,
    Cut,
    /// Takes off part or all of what is still open of the advances.
    Advance,
    CorrectionAdds,
    CorrectionTakes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typed {
    pub kind: Kind,
    pub amount: i64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub code: String,
    pub wage: Wage,
    pub lines: Vec<Typed>,
    /// The advances given that no earlier pay has taken off.
    pub advance_open: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Figures {
    pub code: String,
    pub base: i64,
    pub extra: i64,
    pub taken_off: i64,
    pub advance_taken: i64,
    pub advance_left: i64,
    pub pay: i64,
    /// What each typed line adds or takes off, in the order they were typed: the pay is the base
    /// with these.
    pub lines: Vec<i64>,
    /// What was typed on each line. Only an advance line can take less than that.
    pub typed: Vec<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Totals {
    pub base: i64,
    pub extra: i64,
    pub taken_off: i64,
    pub pay: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Month {
    pub people: Vec<Figures>,
    pub totals: Totals,
}

/// Why no figure can be given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Month,
    TooManyPeople,
    SamePersonTwice,
    Amount,
    Days,
    Reason,
    MoreThanOpen,
    MoreThanEarned,
    TooLarge,
}

fn days_in(year: i32, month: u32) -> Option<u32> {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    Some(match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    })
}

fn typed_amount(n: i64) -> Result<i64, Fault> {
    if (1..=LARGEST).contains(&n) {
        Ok(n)
    } else {
        Err(Fault::Amount)
    }
}

fn keep(n: i128) -> Result<i64, Fault> {
    i64::try_from(n)
        .ok()
        .filter(|n| (0..=LARGEST).contains(n))
        .ok_or(Fault::TooLarge)
}

fn base_of(wage: Wage, days: u32) -> Result<i64, Fault> {
    match wage {
        Wage::Fixed(amount) => typed_amount(amount),
        Wage::Daily { rate, halves } => {
            if halves > days * 2 {
                return Err(Fault::Days);
            }
            // Half a rupiah goes up, for this person and nowhere else.
            let twice = i128::from(typed_amount(rate)?) * i128::from(halves);
            keep((twice + 1) / 2)
        }
    }
}

fn one(person: &Person, days: u32) -> Result<Figures, Fault> {
    let base = base_of(person.wage, days)?;
    if person.advance_open < 0 {
        return Err(Fault::Amount);
    }
    let (mut extra, mut cut, mut advance) = (0i128, 0i128, 0i128);
    for line in &person.lines {
        let words: Vec<&str> = line.reason.split_whitespace().collect();
        let words = words.join(" ");
        if crate::seen::seen(&words) < *REASON.start() || words.chars().count() > *REASON.end() {
            return Err(Fault::Reason);
        }
        let amount = i128::from(typed_amount(line.amount)?);
        match line.kind {
            Kind::Bonus | Kind::CorrectionAdds => extra += amount,
            Kind::Cut | Kind::CorrectionTakes => cut += amount,
            Kind::Advance => advance += amount,
        }
    }
    if advance > i128::from(person.advance_open) {
        return Err(Fault::MoreThanOpen);
    }
    let earned = i128::from(base) + extra;
    if cut > earned {
        return Err(Fault::MoreThanEarned);
    }
    let taken = advance.min(earned - cut);
    let pay = keep(earned - cut - taken)?;
    // Of the advances the first line is taken off first: a line has what all lines up to it take,
    // without what the lines before it take.
    let mut asked = 0i128;
    let mut lines = Vec::new();
    for line in &person.lines {
        let amount = i128::from(line.amount);
        if line.kind == Kind::Advance {
            let before = taken.min(asked);
            asked += amount;
            lines.push(keep(taken.min(asked) - before)?);
        } else {
            lines.push(keep(amount)?);
        }
    }
    Ok(Figures {
        code: person.code.clone(),
        base,
        extra: keep(extra)?,
        taken_off: keep(cut + taken)?,
        advance_taken: keep(taken)?,
        advance_left: keep(i128::from(person.advance_open) - taken)?,
        pay,
        lines,
        typed: person.lines.iter().map(|l| l.amount).collect(),
    })
}

/// Every figure of the month again. The totals are the sums of the people, never rounded again.
pub fn compute(year: i32, month: u32, people: &[Person]) -> Result<Month, Fault> {
    let days = days_in(year, month).ok_or(Fault::Month)?;
    if people.len() > MOST_PEOPLE {
        return Err(Fault::TooManyPeople);
    }
    let mut out = Vec::new();
    let mut totals = Totals::default();
    for (n, person) in people.iter().enumerate() {
        if people[..n].iter().any(|p| p.code == person.code) {
            return Err(Fault::SamePersonTwice);
        }
        let f = one(person, days)?;
        // Sixty people, each at most the largest amount: far inside an i64.
        totals.base += f.base;
        totals.extra += f.extra;
        totals.taken_off += f.taken_off;
        totals.pay += f.pay;
        out.push(f);
    }
    Ok(Month {
        people: out,
        totals,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(kind: Kind, amount: i64) -> Typed {
        Typed {
            kind,
            amount,
            reason: "agreed with Sari".into(),
        }
    }

    fn daily(code: &str, rate: i64, halves: u32) -> Person {
        Person {
            code: code.into(),
            wage: Wage::Daily { rate, halves },
            lines: Vec::new(),
            advance_open: 0,
        }
    }

    /// The pay draft of day 28 in the plan.
    #[test]
    fn the_month_of_the_story() {
        let mut dewi = daily("K01", 90_000, 52);
        dewi.lines = vec![line(Kind::Bonus, 150_000), line(Kind::Advance, 300_000)];
        dewi.advance_open = 300_000;
        let mut budi = daily("K02", 83_333, 37);
        budi.lines = vec![line(Kind::Cut, 25_000)];
        let mut rina = daily("K03", 80_000, 10);
        rina.lines = vec![line(Kind::Advance, 600_000)];
        rina.advance_open = 600_000;
        let month = compute(2027, 3, &[dewi, budi, rina]).unwrap();
        let row = |n: usize| {
            let p = &month.people[n];
            (p.base, p.extra, p.taken_off, p.pay, p.advance_left)
        };
        assert_eq!(row(0), (2_340_000, 150_000, 300_000, 2_190_000, 0));
        assert_eq!(row(1), (1_541_661, 0, 25_000, 1_516_661, 0));
        assert_eq!(row(2), (400_000, 0, 400_000, 0, 200_000));
        assert_eq!(
            month.totals,
            Totals {
                base: 4_281_661,
                extra: 150_000,
                taken_off: 725_000,
                pay: 3_706_661
            }
        );
    }

    #[test]
    fn half_a_rupiah_goes_up_for_each_person_and_the_total_is_the_sum() {
        let two = [daily("K01", 3, 1), daily("K02", 3, 1)];
        let month = compute(2027, 3, &two).unwrap();
        assert_eq!((month.people[0].base, month.totals.pay), (2, 4));
    }

    #[test]
    fn days_are_halves_and_not_more_than_the_month_has() {
        for (year, month, days) in [(2027, 1, 31), (2027, 2, 28), (2028, 2, 29), (2027, 4, 30)] {
            assert!(compute(year, month, &[daily("K01", 1_000, days * 2)]).is_ok());
            let over = compute(year, month, &[daily("K01", 1_000, days * 2 + 1)]);
            assert_eq!(over, Err(Fault::Days));
        }
        assert_eq!(compute(2027, 13, &[]), Err(Fault::Month));
    }

    #[test]
    fn corrections_go_both_ways_and_each_line_needs_an_amount_and_a_reason() {
        let mut p = daily("K01", 100_000, 2);
        p.lines = vec![
            line(Kind::CorrectionAdds, 5_000),
            line(Kind::CorrectionTakes, 2_000),
        ];
        let f = &compute(2027, 3, &[p.clone()]).unwrap().people[0];
        assert_eq!((f.extra, f.taken_off, f.pay), (5_000, 2_000, 103_000));
        for (amount, fault) in [(0, true), (1, false), (LARGEST + 1, true), (-5, true)] {
            p.lines = vec![line(Kind::Bonus, amount)];
            let got = compute(2027, 3, &[p.clone()]);
            assert_eq!(got == Err(Fault::Amount), fault, "{amount}");
        }
        for (reason, fine) in [
            ("", false),
            ("ab", false),
            ("  a   ", false),
            ("abc", true),
            (&"x".repeat(120), true),
            (&"x".repeat(121), false),
        ] {
            p.lines = vec![Typed {
                kind: Kind::Cut,
                amount: 1,
                reason: reason.into(),
            }];
            assert_eq!(compute(2027, 3, &[p.clone()]).is_ok(), fine, "{reason}");
        }
    }

    #[test]
    fn nothing_is_taken_off_twice_and_pay_is_never_below_nothing() {
        let mut p = daily("K01", 100_000, 2);
        p.advance_open = 250_000;
        p.lines = vec![line(Kind::Cut, 30_000), line(Kind::Advance, 250_000)];
        let f = &compute(2027, 3, &[p.clone()]).unwrap().people[0];
        assert_eq!(
            (f.advance_taken, f.advance_left, f.pay),
            (70_000, 180_000, 0)
        );
        assert_eq!(f.taken_off, 100_000);
        assert_eq!(f.lines, [30_000, 70_000]);
        // The first advance first, then a part of the next, then nothing.
        let three = [50_000, 40_000, 10_000].map(|n| line(Kind::Advance, n));
        p.lines = [vec![line(Kind::Cut, 30_000)], three.to_vec()].concat();
        let f = &compute(2027, 3, &[p.clone()]).unwrap().people[0];
        assert_eq!(f.lines, [30_000, 50_000, 20_000, 0]);
        // Two lines for one advance may not come to more than is open.
        p.lines = vec![line(Kind::Advance, 200_000), line(Kind::Advance, 50_001)];
        assert_eq!(compute(2027, 3, &[p.clone()]), Err(Fault::MoreThanOpen));
        p.lines = vec![line(Kind::Cut, 100_001)];
        assert_eq!(compute(2027, 3, &[p.clone()]), Err(Fault::MoreThanEarned));
    }

    #[test]
    fn the_limits() {
        let fixed = |amount| Person {
            code: "K01".into(),
            wage: Wage::Fixed(amount),
            lines: Vec::new(),
            advance_open: 0,
        };
        assert!(compute(2027, 3, &[fixed(LARGEST)]).is_ok());
        assert_eq!(compute(2027, 3, &[fixed(0)]), Err(Fault::Amount));
        let big = daily("K01", LARGEST, 4);
        assert_eq!(compute(2027, 3, &[big]), Err(Fault::TooLarge));
        let many: Vec<Person> = (0..61).map(|n| daily(&format!("K{n}"), 1, 1)).collect();
        assert!(compute(2027, 3, &many[..60]).is_ok());
        assert_eq!(compute(2027, 3, &many), Err(Fault::TooManyPeople));
        let twice = [fixed(1), fixed(1)];
        assert_eq!(compute(2027, 3, &twice), Err(Fault::SamePersonTwice));
    }
}
