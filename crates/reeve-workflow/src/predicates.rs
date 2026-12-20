//! Closed set of conditions, evaluated without model calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Predicate {
    ThreeDaysBefore,
    DueTomorrow,
    DueToday,
    OneDayLate,
    ThreeDaysLate,
    TenDaysLate,
    Unpaid,
    Paid,
    PositiveBalance,
    ZeroBalance,
}

#[derive(Debug)]
pub struct Facts {
    pub days_from_due: i32,
    pub paid: bool,
    pub balance_minor: u64,
}

pub fn compile(phrase: &str) -> Result<Predicate, &'static str> {
    match phrase.trim().to_ascii_lowercase().as_str() {
        "3 days before due date" => Ok(Predicate::ThreeDaysBefore),
        "1 day before due date" => Ok(Predicate::DueTomorrow),
        "due today" => Ok(Predicate::DueToday),
        "1 day late" => Ok(Predicate::OneDayLate),
        "3 days late" => Ok(Predicate::ThreeDaysLate),
        "10 days late" => Ok(Predicate::TenDaysLate),
        "still unpaid" => Ok(Predicate::Unpaid),
        "already paid" => Ok(Predicate::Paid),
        "balance is positive" => Ok(Predicate::PositiveBalance),
        "balance is zero" => Ok(Predicate::ZeroBalance),
        _ => Err("What condition should Reeve check? Please choose a supported condition."),
    }
}

pub fn evaluate(predicate: Predicate, facts: &Facts) -> bool {
    match predicate {
        Predicate::ThreeDaysBefore => facts.days_from_due == -3,
        Predicate::DueTomorrow => facts.days_from_due == -1,
        Predicate::DueToday => facts.days_from_due == 0,
        Predicate::OneDayLate => facts.days_from_due == 1,
        Predicate::ThreeDaysLate => facts.days_from_due == 3,
        Predicate::TenDaysLate => facts.days_from_due == 10,
        Predicate::Unpaid => !facts.paid,
        Predicate::Paid => facts.paid,
        Predicate::PositiveBalance => facts.balance_minor > 0,
        Predicate::ZeroBalance => facts.balance_minor == 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ten_phrases_and_unknown() {
        let cases = [
            ("3 days before due date", -3),
            ("1 day before due date", -1),
            ("due today", 0),
            ("1 day late", 1),
            ("3 days late", 3),
            ("10 days late", 10),
        ];
        for (phrase, day) in cases {
            let p = compile(phrase).unwrap();
            assert!(evaluate(
                p,
                &Facts {
                    days_from_due: day,
                    paid: false,
                    balance_minor: 1
                }
            ));
            assert!(!evaluate(
                p,
                &Facts {
                    days_from_due: day + 1,
                    paid: false,
                    balance_minor: 1
                }
            ));
        }
        for (phrase, paid, balance) in [
            ("still unpaid", false, 1),
            ("already paid", true, 0),
            ("balance is positive", false, 1),
            ("balance is zero", true, 0),
        ] {
            assert!(evaluate(
                compile(phrase).unwrap(),
                &Facts {
                    days_from_due: 0,
                    paid,
                    balance_minor: balance
                }
            ));
        }
        assert!(compile("anything else").is_err());
    }
}
