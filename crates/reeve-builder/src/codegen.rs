//! Business math in pure Rust (T-AG-806, BP-11.2.3.2, F-AG-07, SEQ-AG-07, BR-004, BR-005).
//!
//! Dates, the unpaid filter and rupiah totals are plain functions. None of them takes a
//! wording helper, so none of them can call a model: the AI spend for this part is Rp0 by
//! construction. Only the optional message text goes through [`Wording`], and the two
//! helpers here are a pseudonymised template and a stub with a Rp0 cap.

pub mod cards;

use std::fmt;

/// A calendar date (proleptic Gregorian). Ordered by year, month, day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        _ => 28,
    }
}

impl Date {
    /// `None` when the day does not exist (for example 2027-02-29).
    pub fn new(year: i32, month: u32, day: u32) -> Option<Date> {
        let ok = (1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month);
        ok.then_some(Date { year, month, day })
    }

    /// Reads `YYYY-MM-DD`.
    pub fn parse(text: &str) -> Option<Date> {
        let mut parts = text.split('-');
        let year = parts.next()?.parse().ok()?;
        let month = parts.next()?.parse().ok()?;
        let day = parts.next()?.parse().ok()?;
        if parts.next().is_some() || text.len() != 10 {
            return None;
        }
        Date::new(year, month, day)
    }

    /// Days since 1970-01-01 (Hinnant's days-from-civil).
    pub fn to_days(self) -> i64 {
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let m = i64::from(self.month);
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(self.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// Inverse of [`Date::to_days`].
    pub fn from_days(days: i64) -> Date {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
        Date { year, month, day }
    }

    pub fn minus_days(self, days: i64) -> Date {
        Date::from_days(self.to_days() - days)
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// Days from `today` until `due`. Negative when the due date has passed.
pub fn days_until_due(today: Date, due: Date) -> i64 {
    due.to_days() - today.to_days()
}

/// The day a reminder goes out when it is set "N days before due".
pub fn reminder_day(due: Date, days_before: u32) -> Date {
    due.minus_days(i64::from(days_before))
}

/// BR-005: a reminder never goes out before 08:00 WIB. `minute_of_day_wib` is 0 to 1439.
pub fn may_send_at(minute_of_day_wib: u32) -> bool {
    (8 * 60..24 * 60).contains(&minute_of_day_wib)
}

/// Whole rupiah. No decimals, so totals are exact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Rupiah(pub u64);

impl fmt::Display for Rupiah {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = self.0.to_string();
        let mut out = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(c);
        }
        write!(f, "Rp{out}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathError {
    /// The sum does not fit in a whole number; refuse instead of wrapping.
    Overflow,
}

/// One amount owed. `pseudonym` (like `K03`) stands in for the real person everywhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bill {
    pub id: String,
    pub pseudonym: String,
    pub due: Date,
    pub amount: Rupiah,
    pub paid: bool,
}

/// Bills still unpaid, in the order given.
pub fn unpaid(bills: &[Bill]) -> Vec<&Bill> {
    bills.iter().filter(|b| !b.paid).collect()
}

/// Exact total of unpaid bills.
pub fn unpaid_total(bills: &[Bill]) -> Result<Rupiah, MathError> {
    unpaid(bills)
        .iter()
        .try_fold(0u64, |sum, b| sum.checked_add(b.amount.0))
        .map(Rupiah)
        .ok_or(MathError::Overflow)
}

/// A reminder the code decided to send: who, how much and when. Nothing here is wording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reminder {
    pub bill_id: String,
    pub pseudonym: String,
    pub amount: Rupiah,
    pub due: Date,
    pub days_left: i64,
}

/// Unpaid bills whose reminder day is `today`. Code decides who gets one (BR-004).
pub fn reminders_due_today(bills: &[Bill], today: Date, days_before: u32) -> Vec<Reminder> {
    unpaid(bills)
        .into_iter()
        .filter(|b| reminder_day(b.due, days_before) == today)
        .map(|b| Reminder {
            bill_id: b.id.clone(),
            pseudonym: b.pseudonym.clone(),
            amount: b.amount,
            due: b.due,
            days_left: days_until_due(today, b.due),
        })
        .collect()
}

/// Optional wording. It receives only a pseudonym and facts already decided by code.
pub trait Wording {
    fn phrase(&mut self, reminder: &Reminder) -> String;
}

/// Fixed template: the same input always gives the same text, Rp0.
pub struct TemplateWording;

impl Wording for TemplateWording {
    fn phrase(&mut self, r: &Reminder) -> String {
        format!(
            "Hello {}, a friendly reminder: {} is due on {} ({} days left).",
            r.pseudonym, r.amount, r.due, r.days_left
        )
    }
}

/// Stands in for a real model during tests. It counts calls and keeps spend at Rp0.
#[derive(Default)]
pub struct CappedStub {
    pub calls: u32,
    pub spend: Rupiah,
}

impl Wording for CappedStub {
    fn phrase(&mut self, r: &Reminder) -> String {
        self.calls += 1; // each call would cost money with a real model; the cap is Rp0
        TemplateWording.phrase(r)
    }
}

/// One drafted message per reminder. Drafts only; sending is a separate, approved step.
pub fn draft_messages(reminders: &[Reminder], wording: &mut dyn Wording) -> Vec<String> {
    reminders.iter().map(|r| wording.phrase(r)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    fn bill(id: &str, who: &str, due: &str, amount: u64, paid: bool) -> Bill {
        Bill {
            id: id.into(),
            pseudonym: who.into(),
            due: d(due),
            amount: Rupiah(amount),
            paid,
        }
    }

    fn sample() -> Vec<Bill> {
        vec![
            bill("B1", "K01", "2027-01-01", 1_500_000, false),
            bill("B2", "K02", "2027-01-01", 1_500_000, true),
            bill("B3", "K03", "2027-01-01", 1_500_000, false),
            bill("B4", "K04", "2027-01-15", 250_000, false),
        ]
    }

    #[test]
    fn date_math_matches_known_days() {
        assert_eq!(d("1970-01-01").to_days(), 0);
        assert_eq!(days_until_due(d("2026-12-29"), d("2027-01-01")), 3);
        assert_eq!(days_until_due(d("2027-01-03"), d("2027-01-01")), -2);
        assert_eq!(reminder_day(d("2027-01-01"), 3), d("2026-12-29"));
        assert_eq!(days_until_due(d("2028-02-28"), d("2028-03-01")), 2); // leap year
        assert_eq!(days_until_due(d("2027-02-28"), d("2027-03-01")), 1);
        for days in [-800_000, -1, 0, 20_000, 2_000_000] {
            assert_eq!(Date::from_days(days).to_days(), days);
        }
    }

    #[test]
    fn bad_dates_are_refused() {
        for bad in [
            "2027-02-29",
            "2027-13-01",
            "2027-1-01",
            "2027-01-01-01",
            "x",
        ] {
            assert!(Date::parse(bad).is_none(), "{bad}");
        }
        assert_eq!(d("2028-02-29").to_string(), "2028-02-29");
    }

    #[test]
    fn unpaid_filter_and_rupiah_total_are_exact() {
        let bills = sample();
        let ids: Vec<&str> = unpaid(&bills).iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids, ["B1", "B3", "B4"]);
        assert_eq!(unpaid_total(&bills), Ok(Rupiah(3_250_000)));
        assert_eq!(Rupiah(3_250_000).to_string(), "Rp3,250,000");
        assert_eq!(Rupiah(999).to_string(), "Rp999");
        assert_eq!(Rupiah(0).to_string(), "Rp0");
        let huge = [
            bill("X", "K01", "2027-01-01", u64::MAX, false),
            bill("Y", "K02", "2027-01-01", 1, false),
        ];
        assert_eq!(unpaid_total(&huge), Err(MathError::Overflow));
    }

    #[test]
    fn code_picks_who_gets_a_reminder() {
        let r = reminders_due_today(&sample(), d("2026-12-29"), 3);
        let who: Vec<&str> = r.iter().map(|x| x.pseudonym.as_str()).collect();
        assert_eq!(who, ["K01", "K03"]); // K02 already paid, K04 due later
        assert!(r.iter().all(|x| x.days_left == 3));
    }

    #[test]
    fn reminders_wait_for_eight_in_the_morning_wib() {
        assert!(!may_send_at(7 * 60 + 59));
        assert!(may_send_at(8 * 60));
        assert!(!may_send_at(24 * 60));
    }

    #[test]
    fn math_and_filtering_make_zero_model_calls_and_wording_costs_rp0() {
        let bills = sample();
        let mut stub = CappedStub::default();
        // Math and filtering take no wording helper, so the stub is untouched.
        let today = d("2026-12-29");
        let reminders = reminders_due_today(&bills, today, 3);
        let _ = (unpaid_total(&bills), days_until_due(today, d("2027-01-01")));
        assert_eq!(stub.calls, 0);
        // Only the optional text uses the helper: one call per draft.
        let drafts = draft_messages(&reminders, &mut stub);
        assert_eq!(stub.calls, 2);
        assert_eq!(stub.spend, Rupiah(0));
        assert_eq!(drafts, draft_messages(&reminders, &mut TemplateWording));
    }

    #[test]
    fn drafts_carry_only_pseudonyms_and_code_decided_facts() {
        let r = reminders_due_today(&sample(), d("2026-12-29"), 3);
        let text = draft_messages(&r, &mut TemplateWording).join("\n");
        assert!(
            text.contains("K01") && text.contains("Rp1,500,000") && text.contains("2027-01-01")
        );
        assert!(text.contains("3 days left"));
    }
}
