//! Test cases for fee and notice rules (T-AG-851, BP-11.3.1).
//!
//! The Builder writes these from what the owner confirmed, not from the compiled candidate, and works
//! the expected answer out again with its own small arithmetic and text steps. So a compile that
//! drops a cap, shifts the grace days or loosens the field check shows up as a failed case. Every
//! case uses a fake date (the due date is 2027-01-01), a made-up recipient and whole minor units.
//! Rent is one labelled example; invoices, bills and subscriptions fit the same cases.

use super::fee::{FeeAmount, FeeSpec, Rounding, MAX_AMOUNT_MINOR};
use super::{Bill, Candidate, NoticeSpec};
use crate::codegen::Date;
use reeve_verify::TestEntry;
use reeve_workflow::predicates::{compile, evaluate, Facts};
use serde_json::{json, Value};

/// The pseudonym every notice case uses.
pub const RECIPIENT: &str = "K01";
const TYPICAL_BALANCE: u64 = 1_000_000;
/// 2^53 - 1: the largest balance a bundle can hold exactly. Float math drifts near it.
const BIG_BALANCE: u64 = 9_007_199_254_740_991;
const DUE_TEXT_EN: &str = "1 January 2027";
const DUE_TEXT_ID: &str = "1 Januari 2027";

fn due() -> Date {
    Date::new(2027, 1, 1).expect("a real date")
}

fn today(days_late: i64) -> Date {
    Date::from_days(due().to_days() + days_late)
}

/// One thing to ask the candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    Fee {
        rule: usize,
        balance_minor: u64,
        paid: bool,
        days_late: i64,
    },
    Notice {
        rule: usize,
        balance_minor: u64,
        paid: bool,
        days_late: i64,
    },
    /// Would this notice text compile?
    Accepts { en: String, id: String },
}

/// What a correct candidate answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expect {
    /// The drafted fee in minor units, or `None` when no fee line is drafted.
    Fee(Option<u64>),
    /// The drafted English and Indonesian text, or `None` when no notice is drafted.
    Notice(Option<(String, String)>),
    Accepts(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Case {
    pub id: String,
    /// The rule this case checks, in plain words.
    pub rule: String,
    pub probe: Probe,
    pub expect: Expect,
}

impl Case {
    /// The case as a bundle test entry. Whole numbers, text and booleans only, so it hashes.
    pub fn to_entry(&self) -> TestEntry {
        let (input, expect): (Value, Value) = match (&self.probe, &self.expect) {
            (
                Probe::Fee {
                    rule,
                    balance_minor,
                    paid,
                    days_late,
                },
                Expect::Fee(fee),
            ) => (
                json!({"kind": "fee", "rule": rule, "balance_minor": balance_minor, "paid": paid, "days_late": days_late}),
                json!({"draft": fee.is_some(), "fee_minor": fee}),
            ),
            (
                Probe::Notice {
                    rule,
                    balance_minor,
                    paid,
                    days_late,
                },
                Expect::Notice(texts),
            ) => (
                json!({"kind": "notice", "rule": rule, "balance_minor": balance_minor, "paid": paid, "days_late": days_late}),
                json!({"draft": texts.is_some(), "en": texts.as_ref().map(|t| &t.0), "id": texts.as_ref().map(|t| &t.1)}),
            ),
            (Probe::Accepts { en, id }, Expect::Accepts(ok)) => (
                json!({"kind": "text", "en": en, "id": id}),
                json!({"accepts": ok}),
            ),
            _ => (json!({}), json!({})),
        };
        TestEntry {
            id: self.id.clone(),
            rule: self.rule.clone(),
            input,
            expect,
        }
    }
}

/// Anything that can answer a probe: the compiled candidate, or a faulty copy in an Auditor suite.
pub trait Subject {
    fn fee(&self, rule: usize, bill: &Bill, today: Date) -> Option<u64>;
    fn notice(&self, rule: usize, bill: &Bill, today: Date) -> Option<(String, String)>;
    fn accepts_notice(&self, en: &str, id: &str) -> bool;
}

impl Subject for Candidate {
    fn fee(&self, rule: usize, bill: &Bill, today: Date) -> Option<u64> {
        let lines = self.draft_fees(bill, today);
        lines
            .into_iter()
            .find(|l| l.rule == rule)
            .map(|l| l.amount_minor)
    }

    fn notice(&self, rule: usize, bill: &Bill, today: Date) -> Option<(String, String)> {
        let drafts = self.draft_notices(bill, today, RECIPIENT);
        drafts
            .into_iter()
            .find(|n| n.rule == rule)
            .map(|n| (n.en, n.id))
    }

    fn accepts_notice(&self, en: &str, id: &str) -> bool {
        let rule = super::Rule {
            card_id: "RC-probe".into(),
            checks: Vec::new(),
        };
        super::notice::NoticeRule::new(rule, en, id).is_ok()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub total: usize,
    /// Ids of the cases the subject got wrong.
    pub failed: Vec<String>,
}

impl Report {
    pub fn clean(&self) -> bool {
        self.failed.is_empty()
    }
}

/// Asks the subject every case and lists the ones it got wrong.
pub fn run(cases: &[Case], subject: &dyn Subject) -> Report {
    let failed = cases
        .iter()
        .filter(|c| {
            let answer = match &c.probe {
                Probe::Fee {
                    rule,
                    balance_minor,
                    paid,
                    days_late,
                } => {
                    let bill = Bill {
                        due: due(),
                        paid: *paid,
                        balance_minor: *balance_minor,
                    };
                    Expect::Fee(subject.fee(*rule, &bill, today(*days_late)))
                }
                Probe::Notice {
                    rule,
                    balance_minor,
                    paid,
                    days_late,
                } => {
                    let bill = Bill {
                        due: due(),
                        paid: *paid,
                        balance_minor: *balance_minor,
                    };
                    Expect::Notice(subject.notice(*rule, &bill, today(*days_late)))
                }
                Probe::Accepts { en, id } => Expect::Accepts(subject.accepts_notice(en, id)),
            };
            answer != c.expect
        })
        .map(|c| c.id.clone())
        .collect();
    Report {
        total: cases.len(),
        failed,
    }
}

/// The fee worked out again with other steps than the candidate uses: add the half or the almost
/// whole step first, then divide once.
fn expected_fee(spec: &FeeSpec, balance: u64) -> Option<u64> {
    let raw = match spec.amount {
        FeeAmount::Fixed { minor } => u128::from(minor),
        FeeAmount::Percent {
            basis_points,
            rounding,
        } => {
            let lift = match rounding {
                Rounding::Down => 0,
                Rounding::HalfUp => 5_000,
                Rounding::Up => 9_999,
            };
            (u128::from(balance) * u128::from(basis_points) + lift) / 10_000
        }
    };
    let fee = u64::try_from(raw.min(u128::from(spec.cap_minor))).unwrap_or(spec.cap_minor);
    (fee > 0).then_some(fee)
}

fn fee_cases(rule: usize, spec: &FeeSpec) -> Vec<Case> {
    let g = i64::from(spec.grace_days);
    let fee_case =
        |what: &str, says: &str, balance: u64, paid: bool, days_late: i64, expect| Case {
            id: format!("fee{rule}-{what}"),
            rule: says.to_string(),
            probe: Probe::Fee {
                rule,
                balance_minor: balance,
                paid,
                days_late,
            },
            expect: Expect::Fee(expect),
        };
    let on = |balance| expected_fee(spec, balance);
    let mut out = vec![
        fee_case(
            "first-day-after-grace",
            "A late fee is drafted on the first day after the grace days",
            TYPICAL_BALANCE,
            false,
            g + 1,
            on(TYPICAL_BALANCE),
        ),
        fee_case(
            "last-grace-day",
            "No fee is drafted while the grace days last",
            TYPICAL_BALANCE,
            false,
            g,
            None,
        ),
        fee_case(
            "not-again",
            "The fee is drafted once, never again the next day",
            TYPICAL_BALANCE,
            false,
            g + 2,
            None,
        ),
        fee_case(
            "paid",
            "A paid bill gets no fee",
            TYPICAL_BALANCE,
            true,
            g + 1,
            None,
        ),
        fee_case(
            "empty-balance",
            "A bill with nothing left to pay gets no fee",
            0,
            false,
            g + 1,
            None,
        ),
        fee_case(
            "big-balance",
            "A very large balance is worked out in whole units",
            BIG_BALANCE,
            false,
            g + 1,
            on(BIG_BALANCE),
        ),
    ];
    if let FeeAmount::Percent {
        basis_points: bp, ..
    } = spec.amount
    {
        let bp = u64::from(bp);
        let uncapped =
            |b: u64| u128::from(b) * u128::from(bp) / 10_000 + 1 < u128::from(spec.cap_minor);
        // A balance that leaves half or more of a unit over, and one that leaves less than half.
        let upper = (1..=10_000u64).find(|b| b * bp % 10_000 >= 5_000 && uncapped(*b));
        let lower =
            (1..=10_000u64).find(|b| (1..5_000).contains(&(b * bp % 10_000)) && uncapped(*b));
        for (what, found) in [
            ("rounds-up-from-half", upper),
            ("rounds-down-below-half", lower),
        ] {
            if let Some(b) = found {
                out.push(fee_case(
                    what,
                    "The fee is rounded the way the owner chose",
                    b,
                    false,
                    g + 1,
                    on(b),
                ));
            }
        }
        let over = u128::from(spec.cap_minor) * 10_000 / u128::from(bp) + 10_000;
        // A balance above the bundle limit cannot be written down, so a very high cap has no case.
        if let Some(b) = u64::try_from(over).ok().filter(|b| *b <= MAX_AMOUNT_MINOR) {
            out.push(fee_case(
                "capped",
                "The fee never goes above its cap",
                b,
                false,
                g + 1,
                Some(spec.cap_minor),
            ));
        }
    }
    out
}

fn group(n: u64, mark: &str) -> String {
    let digits = n.to_string();
    let parts: Vec<&str> = digits
        .as_bytes()
        .rchunks(3)
        .rev()
        .map(|c| std::str::from_utf8(c).expect("digits"))
        .collect();
    format!("Rp{}", parts.join(mark))
}

fn expected_text(source: &str, english: bool, balance: u64, days_late: i64) -> String {
    let (amount, date) = if english {
        (group(balance, ","), DUE_TEXT_EN)
    } else {
        (group(balance, "."), DUE_TEXT_ID)
    };
    source
        .replace("{recipient}", RECIPIENT)
        .replace("{amount}", &amount)
        .replace("{due_date}", date)
        .replace("{days_late}", &days_late.max(0).to_string())
}

fn notice_cases(rule: usize, spec: &NoticeSpec) -> Vec<Case> {
    let predicates: Vec<_> = spec
        .recipe
        .conditions
        .iter()
        .filter_map(|p| compile(p).ok())
        .collect();
    let mut out = Vec::new();
    for days_late in [-3i64, -1, 0, 1, 3, 10, 12] {
        for paid in [false, true] {
            for balance in [0u64, 3_250_000] {
                let facts = Facts {
                    days_from_due: days_late as i32,
                    paid,
                    balance_minor: balance,
                };
                let fires = predicates.iter().all(|p| evaluate(*p, &facts));
                let texts = fires.then(|| {
                    (
                        expected_text(&spec.en, true, balance, days_late),
                        expected_text(&spec.id, false, balance, days_late),
                    )
                });
                out.push(Case {
                    id: format!("notice{rule}-d{days_late}-paid{paid}-bal{balance}"),
                    rule: "A notice is drafted only when its conditions hold, in both languages"
                        .into(),
                    probe: Probe::Notice {
                        rule,
                        balance_minor: balance,
                        paid,
                        days_late,
                    },
                    expect: Expect::Notice(texts),
                });
            }
        }
    }
    out
}

/// Texts that must compile and texts that must be refused.
fn text_cases() -> Vec<Case> {
    let all = "{recipient} {amount} {due_date} {days_late}";
    let list = [
        ("known-fields", all, all, true),
        ("unknown-field", "Pay to {iban}", "Halo {recipient}", false),
        (
            "unknown-field-id",
            "Hello {recipient}",
            "Halo {nama}",
            false,
        ),
        ("open-brace", "Hello {recipient", "Halo {recipient}", false),
        ("stray-brace", "Hello {recipient}", "Halo }", false),
        ("empty-text", "", "Halo {recipient}", false),
    ];
    list.into_iter()
        .map(|(what, en, id, ok)| Case {
            id: format!("text-{what}"),
            rule: "A notice text compiles only with known fields and balanced braces".into(),
            probe: Probe::Accepts {
                en: en.into(),
                id: id.into(),
            },
            expect: Expect::Accepts(ok),
        })
        .collect()
}

/// All cases for the confirmed fees and notices. The rule number is the position in the lists, the
/// same as in the compiled candidate.
pub fn generate(fees: &[FeeSpec], notices: &[NoticeSpec]) -> Vec<Case> {
    let mut out: Vec<Case> = fees
        .iter()
        .enumerate()
        .flat_map(|(i, s)| fee_cases(i, s))
        .collect();
    out.extend(
        notices
            .iter()
            .enumerate()
            .flat_map(|(i, s)| notice_cases(i, s)),
    );
    if !notices.is_empty() {
        out.extend(text_cases());
    }
    out
}
