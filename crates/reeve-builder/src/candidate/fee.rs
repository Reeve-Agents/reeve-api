//! Late fee rule inside the candidate (T-AG-850, BP-11.3.1, BR-001, BR-012).
//!
//! A fee rule only drafts one fee line for the owner to approve. It has no way to charge: the
//! result type [`FeeLine`] carries [`DraftState::AwaitingOwner`] and nothing else. All money is
//! whole minor units (`u64`), the percent is whole basis points (1% is 100), and the rounding is
//! stated in the rule. There are no floats. The late-fee example is one case; any bill, invoice or
//! subscription that can run late uses the same rule.
//!
//! When it fires: on the first day after the grace days, once, for a bill that is still unpaid with
//! an open balance. The rule keeps no history, so a day that was missed is not caught up later.

use super::{Bill, DraftState, Reason};
use crate::codegen::{days_until_due, Date};

/// A grace longer than this is almost surely a typo, so the compile asks again.
pub const MAX_GRACE_DAYS: u32 = 90;
/// Largest amount a frozen bundle holds exactly: 2^53 - 1 minor units (the canonical JSON limit).
pub const MAX_AMOUNT_MINOR: u64 = 9_007_199_254_740_991;
/// 100% in basis points. A late fee above the bill itself is refused.
pub const MAX_BASIS_POINTS: u32 = 10_000;

/// How a percent fee that is not a whole unit is rounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rounding {
    /// Drop the rest (always in favour of the payer).
    Down,
    /// 0.5 or more rounds up.
    HalfUp,
    /// Any rest rounds up.
    Up,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeeAmount {
    /// The same fee for every late bill.
    Fixed { minor: u64 },
    /// A share of the open balance.
    Percent {
        basis_points: u32,
        rounding: Rounding,
    },
}

/// What the owner confirmed for one late fee.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeeSpec {
    pub name: String,
    pub amount: FeeAmount,
    /// Days after the due date before any fee applies.
    pub grace_days: u32,
    /// The most one bill can be charged, in minor units.
    pub cap_minor: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeeError {
    EmptyName,
    ZeroAmount,
    ZeroCap,
    FixedAboveCap {
        amount: u64,
        cap: u64,
    },
    PercentTooHigh {
        basis_points: u32,
    },
    GraceTooLong {
        days: u32,
    },
    /// The top limit is beyond what a bundle can hold exactly (`MAX_AMOUNT_MINOR`).
    CapTooLarge {
        cap: u64,
    },
}

impl FeeError {
    /// Plain words for the owner, in English and Indonesian.
    pub fn reason(&self) -> Reason {
        let (en, id) = match self {
            FeeError::EmptyName => (
                "The late fee has no name yet.".to_string(),
                "Denda keterlambatan belum punya nama.".to_string(),
            ),
            FeeError::ZeroAmount => (
                "The late fee is zero. Give an amount above zero.".to_string(),
                "Dendanya nol. Isi jumlah di atas nol.".to_string(),
            ),
            FeeError::ZeroCap => (
                "The late fee has no top limit. Give the most one bill can be charged.".to_string(),
                "Denda belum punya batas atas. Isi denda paling besar per tagihan.".to_string(),
            ),
            FeeError::FixedAboveCap { amount, cap } => (
                format!("The fee ({amount}) is above its own top limit ({cap}). Change one of them."),
                format!("Dendanya ({amount}) lebih besar dari batas atasnya ({cap}). Ubah salah satunya."),
            ),
            FeeError::PercentTooHigh { basis_points } => (
                format!("A fee of {}% is more than the bill. Use 100% or less.", pct(*basis_points)),
                format!("Denda {}% lebih besar dari tagihannya. Pakai 100% atau kurang.", pct(*basis_points)),
            ),
            FeeError::CapTooLarge { cap } => (
                format!("The top limit ({cap}) is too large. The most is {MAX_AMOUNT_MINOR}."),
                format!("Batas atas ({cap}) terlalu besar. Paling besar {MAX_AMOUNT_MINOR}."),
            ),
            FeeError::GraceTooLong { days } => (
                format!("{days} grace days is too long. The most is {MAX_GRACE_DAYS}."),
                format!("{days} hari tenggang terlalu lama. Paling lama {MAX_GRACE_DAYS}."),
            ),
        };
        Reason { en, id }
    }
}

/// Basis points as a plain percent text with integers only (250 becomes "2.50").
fn pct(basis_points: u32) -> String {
    format!("{}.{:02}", basis_points / 100, basis_points % 100)
}

/// A checked fee rule. Build it with [`FeeRule::new`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeeRule {
    pub card_id: String,
    pub amount: FeeAmount,
    pub grace_days: u32,
    pub cap_minor: u64,
}

/// One drafted fee line. Nothing here charges anyone: the owner approves it first (BR-001).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeeLine {
    /// Index of the fee rule in the candidate.
    pub rule: usize,
    pub card_id: String,
    pub amount_minor: u64,
    /// The open balance the amount was worked out from.
    pub balance_minor: u64,
    pub state: DraftState,
}

impl FeeRule {
    pub fn new(card_id: String, spec: &FeeSpec) -> Result<FeeRule, FeeError> {
        if spec.cap_minor == 0 {
            return Err(FeeError::ZeroCap);
        }
        if spec.cap_minor > MAX_AMOUNT_MINOR {
            return Err(FeeError::CapTooLarge {
                cap: spec.cap_minor,
            });
        }
        if spec.grace_days > MAX_GRACE_DAYS {
            return Err(FeeError::GraceTooLong {
                days: spec.grace_days,
            });
        }
        match spec.amount {
            FeeAmount::Fixed { minor: 0 }
            | FeeAmount::Percent {
                basis_points: 0, ..
            } => return Err(FeeError::ZeroAmount),
            FeeAmount::Fixed { minor } if minor > spec.cap_minor => {
                return Err(FeeError::FixedAboveCap {
                    amount: minor,
                    cap: spec.cap_minor,
                })
            }
            FeeAmount::Percent { basis_points, .. } if basis_points > MAX_BASIS_POINTS => {
                return Err(FeeError::PercentTooHigh { basis_points })
            }
            _ => {}
        }
        Ok(FeeRule {
            card_id,
            amount: spec.amount,
            grace_days: spec.grace_days,
            cap_minor: spec.cap_minor,
        })
    }

    /// The fee for an open balance: the rule's amount, rounded as stated, never above the cap.
    pub fn fee_for(&self, balance_minor: u64) -> u64 {
        let raw = match self.amount {
            FeeAmount::Fixed { minor } => minor,
            FeeAmount::Percent {
                basis_points,
                rounding,
            } => {
                // u64 times u32 always fits in u128, and the result is at most the balance.
                let top = u128::from(balance_minor) * u128::from(basis_points);
                let (whole, rest) = (top / 10_000, top % 10_000);
                let up = match rounding {
                    Rounding::Down => false,
                    Rounding::HalfUp => rest >= 5_000,
                    Rounding::Up => rest > 0,
                };
                u64::try_from(whole + u128::from(up)).unwrap_or(u64::MAX)
            }
        };
        raw.min(self.cap_minor)
    }

    /// Drafts a fee line on the first day after the grace days. `None` on every other day, for a
    /// paid bill, for an empty balance, or when the rounded fee is zero.
    pub fn draft(&self, rule: usize, bill: &Bill, today: Date) -> Option<FeeLine> {
        let days_late = -days_until_due(today, bill.due);
        if bill.paid || bill.balance_minor == 0 || days_late != i64::from(self.grace_days) + 1 {
            return None;
        }
        let amount_minor = self.fee_for(bill.balance_minor);
        (amount_minor > 0).then(|| FeeLine {
            rule,
            card_id: self.card_id.clone(),
            amount_minor,
            balance_minor: bill.balance_minor,
            state: DraftState::AwaitingOwner,
        })
    }

    /// One stable line for the version record. Integers only, so it hashes.
    pub fn outline(&self) -> String {
        let how = match self.amount {
            FeeAmount::Fixed { minor } => format!("fixed:{minor}"),
            FeeAmount::Percent {
                basis_points,
                rounding,
            } => format!(
                "percent_bp:{basis_points} round:{}",
                rounding_name(rounding)
            ),
        };
        format!(
            "fee {}: {how} grace_days:{} cap:{}",
            self.card_id, self.grace_days, self.cap_minor
        )
    }
}

pub fn rounding_name(r: Rounding) -> &'static str {
    match r {
        Rounding::Down => "down",
        Rounding::HalfUp => "half_up",
        Rounding::Up => "up",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(amount: FeeAmount) -> FeeSpec {
        FeeSpec {
            name: "Late fee".into(),
            amount,
            grace_days: 3,
            cap_minor: 100_000,
        }
    }

    fn rule(amount: FeeAmount) -> FeeRule {
        FeeRule::new("FEE-late-fee".into(), &spec(amount)).unwrap()
    }

    fn pc(basis_points: u32, rounding: Rounding) -> FeeAmount {
        FeeAmount::Percent {
            basis_points,
            rounding,
        }
    }

    fn bill(balance: u64) -> Bill {
        Bill {
            due: Date::parse("2027-01-01").unwrap(),
            paid: false,
            balance_minor: balance,
        }
    }

    #[test]
    fn the_stated_rounding_decides_the_last_unit() {
        // 2.50% of 1,010 is 25.25, of 1,020 is 25.5, of 1,030 is 25.75.
        for (balance, down, half_up, up) in [
            (1_010, 25, 25, 26),
            (1_020, 25, 26, 26),
            (1_030, 25, 26, 26),
            (1_000, 25, 25, 25),
        ] {
            let by = |r| rule(pc(250, r)).fee_for(balance);
            assert_eq!(by(Rounding::Down), down, "down {balance}");
            assert_eq!(by(Rounding::HalfUp), half_up, "half up {balance}");
            assert_eq!(by(Rounding::Up), up, "up {balance}");
        }
    }

    #[test]
    fn the_cap_is_the_most_one_bill_pays_and_huge_numbers_do_not_wrap() {
        assert_eq!(rule(pc(1_000, Rounding::Down)).fee_for(5_000_000), 100_000);
        assert_eq!(rule(pc(1_000, Rounding::Down)).fee_for(500_000), 50_000);
        assert_eq!(rule(pc(10_000, Rounding::Up)).fee_for(u64::MAX), 100_000);
        assert_eq!(rule(FeeAmount::Fixed { minor: 40_000 }).fee_for(1), 40_000);
    }

    #[test]
    fn one_fee_line_on_the_first_day_after_grace_and_never_before_or_again() {
        let r = rule(FeeAmount::Fixed { minor: 25_000 });
        let b = bill(1_500_000);
        let on = |day: &str| r.draft(0, &b, Date::parse(day).unwrap());
        assert_eq!(on("2027-01-04"), None, "last grace day");
        let line = on("2027-01-05").expect("first day after grace");
        assert_eq!(line.amount_minor, 25_000);
        assert_eq!(line.state, DraftState::AwaitingOwner);
        assert_eq!(on("2027-01-06"), None, "not again");
        assert_eq!(on("2026-12-20"), None, "before due");
    }

    #[test]
    fn no_fee_for_a_paid_or_empty_bill_or_a_fee_that_rounds_to_zero() {
        let r = rule(pc(100, Rounding::Down));
        let day = Date::parse("2027-01-05").unwrap();
        let mut b = bill(1_500_000);
        assert!(r.draft(0, &b, day).is_some());
        b.paid = true;
        assert_eq!(r.draft(0, &b, day), None);
        assert_eq!(r.draft(0, &bill(0), day), None);
        assert_eq!(
            r.draft(0, &bill(99), day),
            None,
            "1% of 99 rounds down to 0"
        );
    }

    #[test]
    fn unclear_fees_are_refused_in_plain_words_in_both_languages() {
        let try_new = |s: FeeSpec| FeeRule::new("FEE-x".into(), &s).unwrap_err();
        let mut s = spec(FeeAmount::Fixed { minor: 1 });
        s.cap_minor = 0;
        assert_eq!(try_new(s), FeeError::ZeroCap);
        assert_eq!(
            try_new(spec(FeeAmount::Fixed { minor: 0 })),
            FeeError::ZeroAmount
        );
        assert_eq!(
            try_new(spec(FeeAmount::Fixed { minor: 100_001 })),
            FeeError::FixedAboveCap {
                amount: 100_001,
                cap: 100_000
            }
        );
        let high = try_new(spec(pc(10_001, Rounding::Down)));
        assert_eq!(
            high,
            FeeError::PercentTooHigh {
                basis_points: 10_001
            }
        );
        assert!(high.reason().en.contains("100.01%"));
        assert!(high.reason().id.contains("100.01%"));
        let mut s = spec(FeeAmount::Fixed { minor: 1 });
        s.grace_days = 91;
        assert_eq!(try_new(s), FeeError::GraceTooLong { days: 91 });
    }

    #[test]
    fn the_outline_is_integers_only_and_stable() {
        assert_eq!(
            rule(pc(250, Rounding::HalfUp)).outline(),
            "fee FEE-late-fee: percent_bp:250 round:half_up grace_days:3 cap:100000"
        );
        assert_eq!(
            rule(FeeAmount::Fixed { minor: 25_000 }).outline(),
            "fee FEE-late-fee: fixed:25000 grace_days:3 cap:100000"
        );
    }
}
