//! T-AG-851: the Auditor suite for fee and notice rules.
//!
//! The generated test cases must pass for the real candidate and must catch every planted defect.
//! All dates are fake (the due date is 2027-01-01), the recipient is a made-up code, amounts are
//! whole minor units. Rent is one labelled example; invoices, bills and subscriptions work alike.

use reeve_builder::candidate::cases::{generate, run, Case, Report, Subject, RECIPIENT};
use reeve_builder::candidate::fee::{FeeAmount, FeeSpec, Rounding};
use reeve_builder::candidate::{compile_with, Bill, Candidate, NoticeSpec};
use reeve_builder::codegen::cards::Recipe;
use reeve_builder::codegen::Date;
use reeve_connectors::{approved_tools, pin_tools};
use reeve_verify::{Attachments, Draft, Frozen, SimulationSummary, TestSummary};
use serde_json::Value;

fn recipe(name: &str, conditions: &[&str]) -> Recipe {
    Recipe {
        name: name.into(),
        audience: "customers".into(),
        conditions: conditions.iter().map(|c| c.to_string()).collect(),
    }
}

fn fees() -> Vec<FeeSpec> {
    let fee = |name: &str, amount, grace_days, cap_minor| FeeSpec {
        name: name.into(),
        amount,
        grace_days,
        cap_minor,
    };
    vec![
        // 2.5% of the open balance, rounded half up, at most 100,000.
        fee(
            "Late fee",
            FeeAmount::Percent {
                basis_points: 250,
                rounding: Rounding::HalfUp,
            },
            3,
            100_000,
        ),
        fee("Flat fee", FeeAmount::Fixed { minor: 25_000 }, 0, 25_000),
        // A half-bill fee with a very high cap, so large balances stay below it.
        fee(
            "Half fee",
            FeeAmount::Percent {
                basis_points: 5_000,
                rounding: Rounding::Up,
            },
            2,
            9_007_199_254_740_991,
        ),
    ]
}

fn notices() -> Vec<NoticeSpec> {
    vec![
        NoticeSpec {
            recipe: recipe("Late notice", &["3 days late", "still unpaid"]),
            en: "Hello {recipient}, {amount} was due on {due_date} and is {days_late} days late."
                .into(),
            id: "Halo {recipient}, {amount} jatuh tempo {due_date} dan terlambat {days_late} hari."
                .into(),
        },
        NoticeSpec {
            recipe: recipe("Final notice", &["10 days late", "balance is positive"]),
            en: "Final notice for {recipient}: {amount} is still open.".into(),
            id: "Pemberitahuan terakhir untuk {recipient}: {amount} masih terbuka.".into(),
        },
    ]
}

fn candidate_for(fees: &[FeeSpec]) -> Candidate {
    let reminder = recipe(
        "First reminder",
        &["3 days before due date", "still unpaid"],
    );
    compile_with(&[reminder], fees, &notices()).unwrap()
}

fn candidate() -> Candidate {
    candidate_for(&fees())
}

fn cases() -> Vec<Case> {
    generate(&fees(), &notices())
}

fn due() -> Date {
    Date::parse("2027-01-01").unwrap()
}

// ---- the real candidate passes every case ----

#[test]
fn the_compiled_candidate_passes_every_generated_case() {
    let all = cases();
    let report = run(&all, &candidate());
    assert!(report.clean(), "failed: {:?}", report.failed);
    assert!(report.total >= 80, "only {} cases", report.total);
}

#[test]
fn the_cases_cover_every_edge_for_every_fee() {
    let ids: Vec<String> = cases().into_iter().map(|c| c.id).collect();
    for rule in 0..3 {
        for what in [
            "first-day-after-grace",
            "last-grace-day",
            "not-again",
            "paid",
            "empty-balance",
            "big-balance",
        ] {
            assert!(
                ids.contains(&format!("fee{rule}-{what}")),
                "fee{rule}-{what}"
            );
        }
    }
    for what in ["rounds-up-from-half", "rounds-down-below-half", "capped"] {
        assert!(ids.contains(&format!("fee0-{what}")), "{what}");
        assert!(
            !ids.contains(&format!("fee1-{what}")),
            "a flat fee has no {what}"
        );
    }
}

#[test]
fn case_ids_are_unique() {
    let mut ids: Vec<String> = cases().into_iter().map(|c| c.id).collect();
    let n = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), n);
}

// ---- parity with a plain reference on a grid ----

/// The percent fee by its definition, searched near the exact quotient (no division tricks).
fn oracle(balance: u64, basis_points: u64, rounding: Rounding, cap: u64) -> u64 {
    let exact = balance * basis_points; // the fee times 10,000
    let near = (exact / 10_000).saturating_sub(1);
    let fee = (near..near + 4)
        .find(|f| match rounding {
            Rounding::Down => (f + 1) * 10_000 > exact,
            Rounding::Up => f * 10_000 >= exact,
            Rounding::HalfUp => {
                20_000 * f <= 2 * exact + 10_000 && 2 * exact + 10_000 < 20_000 * (f + 1)
            }
        })
        .expect("a fee near the quotient");
    fee.min(cap)
}

#[test]
fn the_fee_matches_the_definition_on_a_grid_of_balances_and_days() {
    let c = candidate();
    for rounding in [Rounding::Down, Rounding::HalfUp, Rounding::Up] {
        let spec = FeeSpec {
            name: "Grid fee".into(),
            amount: FeeAmount::Percent {
                basis_points: 375,
                rounding,
            },
            grace_days: 2,
            cap_minor: 900,
        };
        let c = compile_with(&[], &[spec], &[]).unwrap();
        for balance in 1..=3_000u64 {
            let bill = Bill {
                due: due(),
                paid: false,
                balance_minor: balance,
            };
            for days_late in -2..=8i64 {
                let today = Date::from_days(due().to_days() + days_late);
                let got = c.fee(0, &bill, today);
                let want = (days_late == 3)
                    .then(|| oracle(balance, 375, rounding, 900))
                    .filter(|f| *f > 0);
                assert_eq!(
                    got, want,
                    "balance {balance}, day {days_late}, {rounding:?}"
                );
            }
        }
    }
    assert_eq!(c.fees.len(), 3);
}

// ---- planted defects ----

/// A copy of the candidate with one planted defect. Fault 0 to 2 change a stored number, the rest
/// change what the copy does.
enum Defect {
    WrongCap(Candidate),
    WrongRounding(Candidate),
    GraceOffByOne(Candidate),
    RepeatFee(Candidate),
    LooseFields(Candidate),
    FloatMath(Candidate),
}

impl Defect {
    fn inner(&self) -> &Candidate {
        match self {
            Defect::WrongCap(c)
            | Defect::WrongRounding(c)
            | Defect::GraceOffByOne(c)
            | Defect::RepeatFee(c)
            | Defect::LooseFields(c)
            | Defect::FloatMath(c) => c,
        }
    }
}

impl Subject for Defect {
    fn fee(&self, rule: usize, bill: &Bill, today: Date) -> Option<u64> {
        let c = self.inner();
        let rule_ref = &c.fees[rule];
        match self {
            Defect::RepeatFee(_) => {
                // Keeps drafting the fee every day after grace instead of once.
                let days_late = today.to_days() - bill.due.to_days();
                let first =
                    Date::from_days(bill.due.to_days() + i64::from(rule_ref.grace_days) + 1);
                let day = if days_late > i64::from(rule_ref.grace_days) {
                    first
                } else {
                    today
                };
                Subject::fee(c, rule, bill, day)
            }
            Defect::FloatMath(_) => {
                let fee = Subject::fee(c, rule, bill, today)?;
                match rule_ref.amount {
                    FeeAmount::Percent { basis_points, .. } => {
                        let f = (bill.balance_minor as f64 * f64::from(basis_points) / 10_000.0)
                            .round() as u64;
                        Some(f.min(rule_ref.cap_minor))
                    }
                    FeeAmount::Fixed { .. } => Some(fee),
                }
            }
            _ => Subject::fee(c, rule, bill, today),
        }
    }

    fn notice(&self, rule: usize, bill: &Bill, today: Date) -> Option<(String, String)> {
        Subject::notice(self.inner(), rule, bill, today)
    }

    fn accepts_notice(&self, en: &str, id: &str) -> bool {
        match self {
            // Accepts any text that is not empty, so an unknown field gets through.
            Defect::LooseFields(_) => !en.trim().is_empty() && !id.trim().is_empty(),
            _ => Subject::accepts_notice(self.inner(), en, id),
        }
    }
}

fn defect_report(defect: Defect) -> Report {
    run(&cases(), &defect)
}

fn mutated(f: impl Fn(&mut Candidate)) -> Candidate {
    let mut c = candidate();
    f(&mut c);
    c
}

#[test]
fn a_wrong_cap_is_caught() {
    let c = mutated(|c| c.fees.iter_mut().for_each(|f| f.cap_minor += 1));
    let r = defect_report(Defect::WrongCap(c));
    assert!(
        r.failed.iter().any(|id| id.ends_with("capped")),
        "{:?}",
        r.failed
    );
}

#[test]
fn a_wrong_rounding_is_caught() {
    let c = mutated(|c| {
        for f in &mut c.fees {
            if let FeeAmount::Percent { rounding, .. } = &mut f.amount {
                *rounding = if *rounding == Rounding::HalfUp {
                    Rounding::Down
                } else {
                    Rounding::HalfUp
                };
            }
        }
    });
    let r = defect_report(Defect::WrongRounding(c));
    assert!(
        r.failed.iter().any(|id| id.contains("rounds-")),
        "{:?}",
        r.failed
    );
}

#[test]
fn a_grace_period_off_by_one_is_caught() {
    for shift in [1i64, -1] {
        let c = mutated(|c| {
            for f in &mut c.fees {
                f.grace_days = u32::try_from((i64::from(f.grace_days) + shift).max(0)).unwrap();
            }
        });
        let r = defect_report(Defect::GraceOffByOne(c));
        assert!(
            r.failed
                .iter()
                .any(|id| id.ends_with("first-day-after-grace") || id.ends_with("last-grace-day")),
            "{:?}",
            r.failed
        );
    }
}

#[test]
fn a_fee_that_repeats_every_day_is_caught() {
    let r = defect_report(Defect::RepeatFee(candidate()));
    assert!(
        r.failed.iter().any(|id| id.ends_with("not-again")),
        "{:?}",
        r.failed
    );
}

#[test]
fn an_unknown_notice_field_that_gets_through_is_caught() {
    let r = defect_report(Defect::LooseFields(candidate()));
    assert!(
        r.failed.iter().any(|id| id.starts_with("text-")),
        "{:?}",
        r.failed
    );
}

#[test]
fn float_math_is_caught() {
    let r = defect_report(Defect::FloatMath(candidate()));
    assert!(
        r.failed.iter().any(|id| id.ends_with("big-balance")),
        "{:?}",
        r.failed
    );
}

// ---- same frozen bundle and hash path as reminders ----

fn bundle_for(fees: &[FeeSpec]) -> reeve_verify::Bundle {
    let all = generate(fees, &notices());
    candidate_for(fees).to_bundle(&all, pin_tools(&approved_tools()).unwrap())
}

fn ready(b: reeve_verify::Bundle) -> Draft {
    let mut d = Draft::new(b);
    let hash = d.bundle_hash().unwrap_or_default();
    d.attach(Attachments::new(
        &hash,
        TestSummary {
            total: 1,
            passed: 1,
            failed: 0,
        },
        SimulationSummary {
            runs: 10,
            passed: 10,
            failed: 0,
            note: "10 invented records, 0 messages sent".into(),
        },
        "2026-12-01T09:00:00.000Z",
    ));
    d
}

fn has_float(v: &Value) -> bool {
    match v {
        Value::Number(n) => n.is_f64(),
        Value::Array(a) => a.iter().any(has_float),
        Value::Object(o) => o.values().any(has_float),
        _ => false,
    }
}

#[test]
fn the_bundle_is_complete_has_no_floats_and_freezes_to_one_hash() {
    let b = bundle_for(&fees());
    b.check().unwrap();
    assert!(!has_float(&b.to_value()));
    assert_eq!(b.tests.len(), cases().len());
    let frozen = Frozen::freeze(&ready(b.clone())).unwrap();
    assert_eq!(frozen.hash(), b.hash().unwrap());
    assert_eq!(
        frozen.hash(),
        bundle_for(&fees()).hash().unwrap(),
        "same candidate, same hash"
    );
}

#[test]
fn one_changed_digit_in_a_fee_changes_the_hash() {
    let base = bundle_for(&fees()).hash().unwrap();
    for change in 0..3 {
        let mut f = fees();
        match change {
            0 => f[0].cap_minor += 1,
            1 => f[0].grace_days += 1,
            _ => f[1].amount = FeeAmount::Fixed { minor: 24_999 },
        }
        assert_ne!(bundle_for(&f).hash().unwrap(), base, "change {change}");
    }
}

#[test]
fn nothing_in_the_bundle_names_a_real_person() {
    let text = serde_json::to_string(&bundle_for(&fees()).to_value()).unwrap();
    assert!(text.contains(RECIPIENT));
    assert!(!text.contains('@'));
}

#[test]
fn a_cap_the_bundle_cannot_hold_is_refused_with_a_plain_reason() {
    let mut f = fees();
    f[0].cap_minor = 9_007_199_254_740_992;
    let err = compile_with(&[], &f, &[]).unwrap_err();
    let reason = err.reason().expect("a reason for the owner");
    assert!(reason.en.contains("too large"), "{}", reason.en);
    assert!(reason.id.contains("terlalu besar"), "{}", reason.id);
}
