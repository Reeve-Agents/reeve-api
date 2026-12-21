//! T-DP-921 with KEP-21: the finance example's money kinds against the autonomy policy.
//! The hard-ask list lives in `reeve-control` (`limits::classify_step`). This test checks that the
//! example agrees with it, so refunds, late fees and acceptance decisions are listed in one place.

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
fn fees_and_refunds_are_on_the_hard_ask_list_and_instalments_are_routine_money() {
    for k in MoneyKind::ALL {
        let expected = if k.never_rises() {
            ActionClass::AlwaysAsk
        } else {
            ActionClass::MoneyChange
        };
        assert_eq!(classify_step(k.step_words()), expected, "{}", k.code());
    }
}

#[test]
fn the_example_agrees_with_the_policy_for_every_kind() {
    let p = Policy::default();
    for k in MoneyKind::ALL {
        let class = classify_step(k.step_words());
        // What the pack says is the most a kind may reach is what the policy gives that class.
        assert_eq!(as_level(k.highest()), p.ceiling(class), "{}", k.code());
        assert_eq!(p.ceiling(class), class.max_level(), "{}", k.code());
    }
}

#[test]
fn by_default_fees_and_refunds_stay_at_ask_and_instalments_reach_ask_if_unusual() {
    let p = Policy::default();
    for k in MoneyKind::ALL {
        let top = p.ceiling(classify_step(k.step_words()));
        if k.never_rises() {
            assert_eq!(top, Level::Ask, "{} must stay at ask", k.code());
        } else {
            assert_eq!(top, Level::AskIfUnusual, "{}", k.code());
        }
        assert!(
            top <= Level::AskIfUnusual,
            "no money kind reaches do-and-report or do"
        );
    }
}

#[test]
fn a_wider_ceiling_request_never_lifts_any_kind_above_the_limit() {
    for asked in [Level::AskIfUnusual, Level::DoAndReport, Level::Do] {
        let p = Policy::default().with_money_ceiling(asked);
        for k in MoneyKind::ALL {
            let top = p.ceiling(classify_step(k.step_words()));
            assert!(top <= as_level(k.highest()), "{} {asked:?}", k.code());
        }
    }
}
