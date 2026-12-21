//! Typed business conditions (T-WF-921, F-WF-04, SEQ-WF-04). Plain code on typed fields, no model
//! call. Missing, mistyped or unreadable data never decides anything: the answer is `Held`, the
//! branch is not taken and the item stays open until the owner decides.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Deepest nesting of `All`, `Any` and `Not` a condition may have.
pub const MAX_DEPTH: usize = 8;
/// Largest day count a condition may compare against (about ten years).
pub const MAX_DAYS: i64 = 3650;

/// A calendar day with no time of day, counted from 1970-01-01.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day(i64);

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn month_len(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if is_leap(year) => 29,
        _ => 28,
    }
}

impl Day {
    /// A real calendar day, or `None` (month 13, 31 April, 29 February in a common year).
    pub fn ymd(year: i64, month: u32, day: u32) -> Option<Day> {
        if !(0..=9999).contains(&year) || !(1..=12).contains(&month) {
            return None;
        }
        if day == 0 || day > month_len(year, month) {
            return None;
        }
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (i64::from(month) + 9) % 12;
        let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Some(Day(era * 146_097 + doe - 719_468))
    }

    /// `YYYY-MM-DD` only.
    pub fn parse(text: &str) -> Option<Day> {
        let b = text.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
            return None;
        }
        let digits = |r: std::ops::Range<usize>| -> Option<u32> {
            let s = &text[r];
            if s.bytes().all(|c| c.is_ascii_digit()) {
                s.parse().ok()
            } else {
                None
            }
        };
        Day::ymd(i64::from(digits(0..4)?), digits(5..7)?, digits(8..10)?)
    }

    /// Whole days from `earlier` to `self` (negative when `self` is before it).
    pub fn days_after(self, earlier: Day) -> i64 {
        self.0 - earlier.0
    }
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let z = self.0 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

impl Serialize for Day {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Day {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Day, D::Error> {
        let text = String::deserialize(d)?;
        Day::parse(&text).ok_or_else(|| serde::de::Error::custom("not a real YYYY-MM-DD date"))
    }
}

/// What kind of data a field holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FieldKind {
    Date,
    /// Whole currency units. One currency per workflow, never mixed.
    Amount,
    Status,
}

impl FieldKind {
    fn word(self) -> &'static str {
        match self {
            FieldKind::Date => "a date",
            FieldKind::Amount => "an amount",
            FieldKind::Status => "a status",
        }
    }
}

/// One typed value read from the owner's data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Date(Day),
    Amount(i64),
    Status(String),
}

impl Value {
    fn kind(&self) -> FieldKind {
        match self {
            Value::Date(_) => FieldKind::Date,
            Value::Amount(_) => FieldKind::Amount,
            Value::Status(_) => FieldKind::Status,
        }
    }
}

/// The facts one check reads: today's date (None when the clock is unavailable) and the typed
/// fields that are known. A field that is not in the record is missing.
#[derive(Debug, Clone, Default)]
pub struct Record {
    today: Option<Day>,
    values: BTreeMap<String, Value>,
}

impl Record {
    pub fn new(today: Option<Day>) -> Record {
        Record {
            today,
            values: BTreeMap::new(),
        }
    }

    pub fn with(mut self, field: &str, value: Value) -> Record {
        self.values.insert(field.to_string(), value);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cmp {
    Lt,
    Le,
    Eq,
    Ge,
    Gt,
}

impl Cmp {
    fn holds(self, left: i64, right: i64) -> bool {
        match self {
            Cmp::Lt => left < right,
            Cmp::Le => left <= right,
            Cmp::Eq => left == right,
            Cmp::Ge => left >= right,
            Cmp::Gt => left > right,
        }
    }
}

/// A business condition. `DaysSince` reads "today minus the date": positive once the date is
/// past (5 means five days late), negative before it (-3 means three days before).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Condition {
    DaysSince { field: String, op: Cmp, days: i64 },
    DateIs { field: String, op: Cmp, date: Day },
    AmountIs { field: String, op: Cmp, amount: i64 },
    StatusIn { field: String, any_of: Vec<String> },
    All(Vec<Condition>),
    Any(Vec<Condition>),
    Not(Box<Condition>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConditionError {
    BadName(String),
    Empty,
    TooDeep,
    DaysOutOfRange(i64),
    /// The same field is used as two different kinds.
    TypeConflict(String),
}

fn slug_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Why a condition could not be decided.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum HeldReason {
    Missing(String),
    WrongType { field: String, expected: FieldKind },
    NoClock,
}

/// The condition could not be decided. No branch is taken and the item stays open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub reasons: Vec<HeldReason>,
}

fn spoken(field: &str) -> String {
    field.replace(['_', '-'], " ")
}

impl Held {
    /// The decision message for the owner, in plain words.
    pub fn owner_message(&self) -> String {
        let parts: Vec<String> = self
            .reasons
            .iter()
            .map(|r| match r {
                HeldReason::Missing(f) => format!("{} is missing", spoken(f)),
                HeldReason::WrongType { field, expected } => {
                    format!("{} is not {}", spoken(field), expected.word())
                }
                HeldReason::NoClock => "today's date is not available".to_string(),
            })
            .collect();
        format!(
            "Reeve could not decide: {}. Nothing was done and the item stays open.",
            parts.join(", ")
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Yes,
    No,
    Held(Held),
}

impl Condition {
    /// Check the shape, and return the fields it reads with their kinds.
    pub fn validate(&self) -> Result<BTreeMap<String, FieldKind>, ConditionError> {
        let mut fields = BTreeMap::new();
        self.walk(0, &mut fields)?;
        Ok(fields)
    }

    fn walk(
        &self,
        depth: usize,
        fields: &mut BTreeMap<String, FieldKind>,
    ) -> Result<(), ConditionError> {
        if depth > MAX_DEPTH {
            return Err(ConditionError::TooDeep);
        }
        let mut read = |field: &str, kind: FieldKind| -> Result<(), ConditionError> {
            if !slug_ok(field) {
                return Err(ConditionError::BadName(field.to_string()));
            }
            match fields.insert(field.to_string(), kind) {
                Some(old) if old != kind => Err(ConditionError::TypeConflict(field.to_string())),
                _ => Ok(()),
            }
        };
        match self {
            Condition::DaysSince { field, days, .. } => {
                if !(-MAX_DAYS..=MAX_DAYS).contains(days) {
                    return Err(ConditionError::DaysOutOfRange(*days));
                }
                read(field, FieldKind::Date)
            }
            Condition::DateIs { field, .. } => read(field, FieldKind::Date),
            Condition::AmountIs { field, .. } => read(field, FieldKind::Amount),
            Condition::StatusIn { field, any_of } => {
                if any_of.is_empty() {
                    return Err(ConditionError::Empty);
                }
                if let Some(bad) = any_of.iter().find(|s| !slug_ok(s)) {
                    return Err(ConditionError::BadName(bad.clone()));
                }
                read(field, FieldKind::Status)
            }
            Condition::All(items) | Condition::Any(items) => {
                if items.is_empty() {
                    return Err(ConditionError::Empty);
                }
                for c in items {
                    c.walk(depth + 1, fields)?;
                }
                Ok(())
            }
            Condition::Not(inner) => inner.walk(depth + 1, fields),
        }
    }

    /// Decide on typed fields. An invalid condition is refused. Data that is missing, of the wrong
    /// type, or a missing clock gives `Held`, never a guess. A part that cannot change the answer
    /// does not hold it: `All` with a definite `No`, or `Any` with a definite `Yes`, is decided.
    pub fn evaluate(&self, record: &Record) -> Result<Verdict, ConditionError> {
        self.validate()?;
        Ok(self.eval(record))
    }

    fn eval(&self, record: &Record) -> Verdict {
        match self {
            Condition::DaysSince { field, op, days } => {
                let Some(today) = record.today else {
                    return held(HeldReason::NoClock);
                };
                match date_of(record, field) {
                    Ok(due) => verdict(op.holds(today.days_after(due), *days)),
                    Err(r) => held(r),
                }
            }
            Condition::DateIs { field, op, date } => match date_of(record, field) {
                Ok(d) => verdict(op.holds(d.days_after(*date), 0)),
                Err(r) => held(r),
            },
            Condition::AmountIs { field, op, amount } => match record.values.get(field) {
                Some(Value::Amount(a)) => verdict(op.holds(*a, *amount)),
                other => held(unreadable(field, other, FieldKind::Amount)),
            },
            Condition::StatusIn { field, any_of } => match record.values.get(field) {
                Some(Value::Status(s)) => verdict(any_of.iter().any(|a| a == s)),
                other => held(unreadable(field, other, FieldKind::Status)),
            },
            Condition::Not(inner) => match inner.eval(record) {
                Verdict::Yes => Verdict::No,
                Verdict::No => Verdict::Yes,
                h => h,
            },
            Condition::All(items) => combine(items, record, Verdict::No, Verdict::Yes),
            Condition::Any(items) => combine(items, record, Verdict::Yes, Verdict::No),
        }
    }
}

fn verdict(b: bool) -> Verdict {
    if b {
        Verdict::Yes
    } else {
        Verdict::No
    }
}

fn held(reason: HeldReason) -> Verdict {
    Verdict::Held(Held {
        reasons: vec![reason],
    })
}

fn date_of(record: &Record, field: &str) -> Result<Day, HeldReason> {
    match record.values.get(field) {
        Some(Value::Date(d)) => Ok(*d),
        other => Err(unreadable(field, other, FieldKind::Date)),
    }
}

fn unreadable(field: &str, found: Option<&Value>, expected: FieldKind) -> HeldReason {
    match found {
        None => HeldReason::Missing(field.to_string()),
        Some(v) => {
            debug_assert_ne!(v.kind(), expected);
            HeldReason::WrongType {
                field: field.to_string(),
                expected,
            }
        }
    }
}

/// `decisive` ends the search (`No` for All, `Yes` for Any); `neutral` is the answer when every
/// part agrees with it.
fn combine(items: &[Condition], record: &Record, decisive: Verdict, neutral: Verdict) -> Verdict {
    let mut reasons = BTreeSet::new();
    for c in items {
        match c.eval(record) {
            v if v == decisive => return decisive,
            Verdict::Held(h) => reasons.extend(h.reasons),
            _ => {}
        }
    }
    if reasons.is_empty() {
        neutral
    } else {
        Verdict::Held(Held {
            reasons: reasons.into_iter().collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Day {
        Day::parse(s).unwrap()
    }
    fn late(op: Cmp, days: i64) -> Condition {
        Condition::DaysSince {
            field: "due_date".into(),
            op,
            days,
        }
    }
    fn rec(today: &str, due: &str) -> Record {
        Record::new(Some(d(today))).with("due_date", Value::Date(d(due)))
    }

    #[test]
    fn dates_are_real_calendar_days() {
        assert!(Day::parse("2028-02-29").is_some());
        assert!(Day::parse("2027-02-29").is_none());
        assert!(Day::parse("2100-02-29").is_none());
        assert!(Day::parse("2026-04-31").is_none());
        assert!(Day::parse("2026-13-01").is_none());
        assert!(Day::parse("2026-1-01").is_none());
        assert!(Day::parse("2026-12-2a").is_none());
        assert_eq!(d("1970-01-02").days_after(d("1970-01-01")), 1);
        assert_eq!(d("2027-01-01").days_after(d("2026-12-31")), 1);
        assert_eq!(d("2028-03-01").days_after(d("2028-02-28")), 2);
        assert_eq!(d("2026-12-21").to_string(), "2026-12-21");
    }

    #[test]
    fn boundary_days_late() {
        // "more than 5 days late": 5 days is not more, 6 is.
        let c = late(Cmp::Gt, 5);
        assert_eq!(
            c.evaluate(&rec("2026-12-06", "2026-12-01")),
            Ok(Verdict::No)
        );
        assert_eq!(
            c.evaluate(&rec("2026-12-07", "2026-12-01")),
            Ok(Verdict::Yes)
        );
        assert_eq!(
            c.evaluate(&rec("2026-11-30", "2026-12-01")),
            Ok(Verdict::No)
        );
        // Across a month, a year and a leap day.
        let c = late(Cmp::Eq, 3);
        assert_eq!(
            c.evaluate(&rec("2027-01-02", "2026-12-30")),
            Ok(Verdict::Yes)
        );
        // The leap day counts: 27 Feb to 1 Mar 2028 is 3 days, in 2027 it is 2.
        assert_eq!(
            c.evaluate(&rec("2028-03-01", "2028-02-27")),
            Ok(Verdict::Yes)
        );
        assert_eq!(
            c.evaluate(&rec("2027-03-01", "2027-02-27")),
            Ok(Verdict::No)
        );
        let c = late(Cmp::Eq, 2);
        assert_eq!(
            c.evaluate(&rec("2028-03-01", "2028-02-28")),
            Ok(Verdict::Yes)
        );
        // Before the date: three days before is -3.
        let c = late(Cmp::Eq, -3);
        assert_eq!(
            c.evaluate(&rec("2026-12-28", "2026-12-31")),
            Ok(Verdict::Yes)
        );
        // Le and Ge include the boundary.
        assert_eq!(
            late(Cmp::Ge, 5).evaluate(&rec("2026-12-06", "2026-12-01")),
            Ok(Verdict::Yes)
        );
        assert_eq!(
            late(Cmp::Le, 5).evaluate(&rec("2026-12-07", "2026-12-01")),
            Ok(Verdict::No)
        );
    }

    #[test]
    fn fixed_date_amount_and_status() {
        let r = Record::new(Some(d("2026-12-21")))
            .with("due_date", Value::Date(d("2026-12-31")))
            .with("balance", Value::Amount(500_000))
            .with("state", Value::Status("open".into()));
        let date = |op, s: &str| Condition::DateIs {
            field: "due_date".into(),
            op,
            date: d(s),
        };
        assert_eq!(date(Cmp::Eq, "2026-12-31").evaluate(&r), Ok(Verdict::Yes));
        assert_eq!(date(Cmp::Lt, "2026-12-31").evaluate(&r), Ok(Verdict::No));
        assert_eq!(date(Cmp::Le, "2026-12-31").evaluate(&r), Ok(Verdict::Yes));
        let amount = |op, a| Condition::AmountIs {
            field: "balance".into(),
            op,
            amount: a,
        };
        assert_eq!(amount(Cmp::Lt, 500_000).evaluate(&r), Ok(Verdict::No));
        assert_eq!(amount(Cmp::Le, 500_000).evaluate(&r), Ok(Verdict::Yes));
        assert_eq!(amount(Cmp::Gt, 499_999).evaluate(&r), Ok(Verdict::Yes));
        assert_eq!(amount(Cmp::Eq, 0).evaluate(&r), Ok(Verdict::No));
        let status = |s: &[&str]| Condition::StatusIn {
            field: "state".into(),
            any_of: s.iter().map(|x| x.to_string()).collect(),
        };
        assert_eq!(status(&["open", "late"]).evaluate(&r), Ok(Verdict::Yes));
        assert_eq!(status(&["paid"]).evaluate(&r), Ok(Verdict::No));
    }

    #[test]
    fn missing_data_holds_and_never_guesses() {
        let c = late(Cmp::Gt, 5);
        let Ok(Verdict::Held(h)) = c.evaluate(&Record::new(Some(d("2026-12-21")))) else {
            panic!("missing due date must hold");
        };
        assert_eq!(h.reasons, vec![HeldReason::Missing("due_date".into())]);
        assert_eq!(
            h.owner_message(),
            "Reeve could not decide: due date is missing. Nothing was done and the item stays open."
        );
        // No clock.
        let no_clock = Record::new(None).with("due_date", Value::Date(d("2026-12-01")));
        assert_eq!(
            c.evaluate(&no_clock),
            Ok(Verdict::Held(Held {
                reasons: vec![HeldReason::NoClock]
            }))
        );
        // Wrong type: an amount where a date is expected.
        let wrong = Record::new(Some(d("2026-12-21"))).with("due_date", Value::Amount(5));
        let Ok(Verdict::Held(h)) = c.evaluate(&wrong) else {
            panic!("wrong type must hold");
        };
        assert_eq!(h.owner_message(), "Reeve could not decide: due date is not a date. Nothing was done and the item stays open.");
        // A missing amount is not zero and a missing status is not "paid".
        let amount = Condition::AmountIs {
            field: "balance".into(),
            op: Cmp::Lt,
            amount: 100,
        };
        assert!(matches!(
            amount.evaluate(&Record::new(None)),
            Ok(Verdict::Held(_))
        ));
        let status = Condition::Not(Box::new(Condition::StatusIn {
            field: "state".into(),
            any_of: vec!["paid".into()],
        }));
        assert!(matches!(
            status.evaluate(&Record::new(None)),
            Ok(Verdict::Held(_))
        ));
    }

    /// Planted defect: an evaluator that reads a missing amount as 0 and a missing status as
    /// "not paid" decides things the data never said. The real one holds.
    #[test]
    fn planted_guessing_evaluator_is_caught() {
        fn guessing_amount_lt(rec: &Record, field: &str, limit: i64) -> bool {
            match rec.values.get(field) {
                Some(Value::Amount(a)) => *a < limit,
                _ => 0 < limit, // planted: missing becomes 0
            }
        }
        let empty = Record::new(Some(d("2026-12-21")));
        assert!(guessing_amount_lt(&empty, "balance", 100));
        let real = Condition::AmountIs {
            field: "balance".into(),
            op: Cmp::Lt,
            amount: 100,
        };
        assert!(matches!(real.evaluate(&empty), Ok(Verdict::Held(_))));
    }

    #[test]
    fn combining_parts_never_decides_on_a_guess() {
        let late5 = late(Cmp::Gt, 5);
        let small = Condition::AmountIs {
            field: "balance".into(),
            op: Cmp::Lt,
            amount: 500_000,
        };
        // Date is known and late, amount missing.
        let r = rec("2026-12-21", "2026-12-01");
        let both = Condition::All(vec![late5.clone(), small.clone()]);
        assert_eq!(
            both.evaluate(&r),
            Ok(Verdict::Held(Held {
                reasons: vec![HeldReason::Missing("balance".into())]
            }))
        );
        // A known "no" decides All even when another part is missing (it cannot change).
        let not_late = rec("2026-12-02", "2026-12-01");
        assert_eq!(both.evaluate(&not_late), Ok(Verdict::No));
        // A known "yes" decides Any; otherwise Any holds.
        let either = Condition::Any(vec![late5.clone(), small.clone()]);
        assert_eq!(either.evaluate(&r), Ok(Verdict::Yes));
        assert!(matches!(either.evaluate(&not_late), Ok(Verdict::Held(_))));
        // Not keeps a hold.
        assert!(matches!(
            Condition::Not(Box::new(small)).evaluate(&r),
            Ok(Verdict::Held(_))
        ));
    }

    #[test]
    fn invalid_conditions_are_refused() {
        assert_eq!(
            Condition::All(vec![]).evaluate(&Record::new(None)),
            Err(ConditionError::Empty)
        );
        assert_eq!(
            late(Cmp::Gt, 99_999).validate(),
            Err(ConditionError::DaysOutOfRange(99_999))
        );
        assert_eq!(
            Condition::AmountIs {
                field: "Bad Name".into(),
                op: Cmp::Eq,
                amount: 1
            }
            .validate(),
            Err(ConditionError::BadName("Bad Name".into()))
        );
        let conflict = Condition::All(vec![
            late(Cmp::Gt, 1),
            Condition::AmountIs {
                field: "due_date".into(),
                op: Cmp::Gt,
                amount: 1,
            },
        ]);
        assert_eq!(
            conflict.validate(),
            Err(ConditionError::TypeConflict("due_date".into()))
        );
        let mut deep = late(Cmp::Gt, 1);
        for _ in 0..=MAX_DEPTH {
            deep = Condition::Not(Box::new(deep));
        }
        assert_eq!(deep.validate(), Err(ConditionError::TooDeep));
        assert_eq!(
            Condition::StatusIn {
                field: "state".into(),
                any_of: vec![]
            }
            .validate(),
            Err(ConditionError::Empty)
        );
    }

    #[test]
    fn json_round_trip_and_unknown_shapes_fail() {
        let c = Condition::All(vec![
            late(Cmp::Gt, 5),
            Condition::StatusIn {
                field: "state".into(),
                any_of: vec!["open".into()],
            },
        ]);
        let text = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<Condition>(&text).unwrap(), c);
        assert!(serde_json::from_str::<Condition>(r#"{"RunAnything":{"field":"x"}}"#).is_err());
        assert!(serde_json::from_str::<Condition>(
            r#"{"DateIs":{"field":"x","op":"Eq","date":"2027-02-29"}}"#
        )
        .is_err());
        assert!(serde_json::from_str::<Condition>(
            r#"{"DateIs":{"field":"x","op":"Eq","date":"2028-02-29"}}"#
        )
        .is_ok());
    }
}
