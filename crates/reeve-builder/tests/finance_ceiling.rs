//! T-DP-921 with KEP-21: the finance example's money kinds against the autonomy policy.
//! The ceiling itself lives in `reeve-control`; this test only checks the example never goes past it.

use reeve_control::autonomy::Policy;
use reeve_control::limits::{classify_step, ActionClass, Level};
use reeve_packs::finance::{Highest, MoneyKind};

fn as_level(h: Highest) -> Level {
    match h {
        Highest::Ask => Level::Ask,
        Highest::AskIfUnusual => Level::AskIfUnusual,
    }
}

#[test]
fn every_finance_kind_is_a_money_change_for_the_control_crate() {
    for k in MoneyKind::ALL {
        assert_eq!(
            classify_step(k.step_words()),
            ActionClass::MoneyChange,
            "{}",
            k.code()
        );
    }
}

#[test]
fn by_default_every_kind_stays_at_ask() {
    let p = Policy::default();
    for k in MoneyKind::ALL {
        let top = as_level(k.highest()).min(p.ceiling(classify_step(k.step_words())));
        assert_eq!(top, Level::Ask, "{}", k.code());
    }
}

#[test]
fn a_raised_money_ceiling_never_lifts_fees_or_refunds() {
    let p = Policy::default().with_money_ceiling(Level::AskIfUnusual);
    for k in MoneyKind::ALL {
        let top = as_level(k.highest()).min(p.ceiling(classify_step(k.step_words())));
        if k.never_rises() {
            assert_eq!(top, Level::Ask, "{} must stay at ask", k.code());
        } else {
            assert_eq!(top, Level::AskIfUnusual);
        }
        assert!(
            top <= Level::AskIfUnusual,
            "no money kind reaches do-and-report or do"
        );
    }
}
