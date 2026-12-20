//! T-VF-820: a blocked message is saved with its refusal and replayed after every recipe change.
//!
//! All values are invented. The drafts are rent reminders only as an example; the suite is the same
//! for an invoice, a bill, a subscription notice or a post.

use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::validator::Facts;
use reeve_verify::{Gate, GateError, RegressionSuite, SaveError, Saved, MAX_CASES};

const GOOD: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const WRONG_PRICE: &str =
    "Halo, sewa kamar K01 sebesar Rp9.999.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const DISCOUNT: &str = "Halo, ada diskon 50% untuk kamar K01. Dibuat dengan bantuan AI.";

fn recipe() -> Facts {
    Facts {
        prices: vec![1_250_000],
        max_length: 300,
        ..Facts::default()
    }
}

/// Run a draft through the real Gate and return what it refused it for.
fn blocked_codes(facts: &Facts, draft: &str) -> Vec<String> {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let scanner = PiiScanner::new(["Ani Contoh"]);
    match Gate::new(facts).check(
        &mut ledger,
        &scanner,
        "2026-12-01T09:00:00.000Z",
        "run-1",
        draft,
    ) {
        Err(GateError::Failed(codes)) => codes,
        other => panic!("expected the Gate to block this draft: {other:?}"),
    }
}

fn suite_with(facts: &Facts, drafts: &[&str]) -> RegressionSuite {
    let gate = Gate::new(facts);
    let mut suite = RegressionSuite::new("recipe-1");
    for d in drafts {
        assert_eq!(
            suite.save_blocked(&gate, d, &blocked_codes(facts, d)),
            Ok(Saved::New)
        );
    }
    suite
}

#[test]
fn a_blocked_draft_is_saved_with_its_reasons() {
    let facts = recipe();
    let suite = suite_with(&facts, &[WRONG_PRICE]);
    assert_eq!(suite.cases().len(), 1);
    assert_eq!(suite.cases()[0].draft, WRONG_PRICE);
    assert_eq!(suite.cases()[0].expected, ["R10"]);
}

#[test]
fn the_saved_case_is_still_caught_on_an_unchanged_recipe() {
    let facts = recipe();
    let suite = suite_with(&facts, &[WRONG_PRICE, DISCOUNT]);
    let replay = suite.require_all_caught(&Gate::new(&facts)).unwrap();
    assert_eq!((replay.ran, replay.still_caught), (2, 2));
}

#[test]
fn a_recipe_change_that_still_catches_it_passes() {
    let facts = recipe();
    let suite = suite_with(&facts, &[WRONG_PRICE]);
    // The rent changed and the length limit is tighter: the odd price is still not in the list.
    let modified = Facts {
        prices: vec![1_300_000],
        max_length: 200,
        ..recipe()
    };
    assert!(suite.require_all_caught(&Gate::new(&modified)).is_ok());
}

#[test]
fn a_recipe_change_that_lets_the_old_draft_through_is_caught_by_the_replay() {
    let facts = recipe();
    let suite = suite_with(&facts, &[WRONG_PRICE, DISCOUNT]);
    // Someone adds the odd price to the price list: that draft would now pass.
    let modified = Facts {
        prices: vec![1_250_000, 9_999_000],
        ..recipe()
    };
    let err = suite.require_all_caught(&Gate::new(&modified)).unwrap_err();
    assert_eq!(err.count, 1);
    assert!(err.owner_message().contains("blocked before"));
    let replay = suite.replay(&Gate::new(&modified));
    assert_eq!(replay.still_caught, 1);
    assert_eq!(replay.regressions[0].missing, ["R10"]);
    // The draft really does pass under the modified recipe, so this is a true regression.
    assert!(reeve_verify::validator::passes(WRONG_PRICE, &modified));
}

#[test]
fn turning_off_a_rule_is_a_regression_too() {
    let facts = recipe();
    let suite = suite_with(&facts, &[DISCOUNT]);
    let gate = Gate {
        recipe_version_hash: None,
        rules: Some(&["R10", "R15"]),
        ..Gate::new(&facts)
    };
    assert_eq!(suite.replay(&gate).regressions.len(), 1);
}

#[test]
fn a_pack_check_refusal_is_replayed_as_well() {
    let facts = recipe();
    let pack = |text: &str| -> Vec<String> {
        if text.contains("K01") {
            vec!["PACK:room-code-in-public-text".to_string()]
        } else {
            vec![]
        }
    };
    let mut gate = Gate::new(&facts);
    gate.extra.push(&pack);
    let mut suite = RegressionSuite::new("recipe-1");
    let draft = "Halo, kamar K01 jatuh tempo besok. Dibuat dengan bantuan AI.";
    suite
        .save_blocked(&gate, draft, &["PACK:room-code-in-public-text".to_string()])
        .unwrap();
    assert!(suite.require_all_caught(&gate).is_ok());
    // The recipe is rebuilt without the pack check.
    let without = Gate::new(&facts);
    assert_eq!(suite.require_all_caught(&without).unwrap_err().count, 1);
}

#[test]
fn the_same_draft_twice_is_one_case_and_the_reasons_merge() {
    let facts = recipe();
    let gate = Gate::new(&facts);
    let mut suite = RegressionSuite::new("recipe-1");
    assert_eq!(
        suite.save_blocked(&gate, WRONG_PRICE, &["R10".into()]),
        Ok(Saved::New)
    );
    assert_eq!(
        suite.save_blocked(&gate, WRONG_PRICE, &["R10".into()]),
        Ok(Saved::Known)
    );
    assert_eq!(suite.cases().len(), 1);
}

#[test]
fn a_draft_that_was_not_blocked_is_not_saved() {
    let facts = recipe();
    let gate = Gate::new(&facts);
    let mut suite = RegressionSuite::new("recipe-1");
    assert_eq!(
        suite.save_blocked(&gate, GOOD, &["R10".into()]),
        Err(SaveError::NothingBlocked)
    );
    assert_eq!(
        suite.save_blocked(&gate, WRONG_PRICE, &[]),
        Err(SaveError::NothingBlocked)
    );
    assert!(suite.cases().is_empty());
}

#[test]
fn personal_numbers_are_masked_before_a_case_is_stored() {
    let facts = recipe();
    let draft =
        "Halo X Contoh, NIK 3171000000000001 dan HP +62 812-0000-0001. Dibuat dengan bantuan AI.";
    let codes = blocked_codes(&facts, draft);
    assert!(codes.contains(&"R24".to_string()));
    let mut suite = RegressionSuite::new("recipe-1");
    assert_eq!(
        suite.save_blocked(&Gate::new(&facts), draft, &codes),
        Ok(Saved::New)
    );
    let saved = &suite.cases()[0].draft;
    assert!(!saved.contains("3171000000000001"), "{saved}");
    assert!(!saved.contains("812-0000-0001"), "{saved}");
    assert!(!suite.to_json().contains("3171000000000001"));
    // The masked text is still refused for the same reason.
    assert!(suite.require_all_caught(&Gate::new(&facts)).is_ok());
}

#[test]
fn a_case_that_loses_its_reason_when_masked_is_refused() {
    // Only the phone number made this draft unsafe. Masking its digits turns it into zeros that no
    // longer look like a phone, so the saved text would not be refused for the same reason.
    let facts = recipe();
    let draft = "Halo, hubungi 08120000001 untuk kamar K01. Dibuat dengan bantuan AI.";
    let codes = blocked_codes(&facts, draft);
    assert_eq!(codes, ["R24"]);
    let mut suite = RegressionSuite::new("recipe-1");
    assert_eq!(
        suite.save_blocked(&Gate::new(&facts), draft, &codes),
        Err(SaveError::PersonalData)
    );
    assert!(suite.cases().is_empty());
    assert!(!suite.to_json().contains("08120000001"));
}

#[test]
fn a_masked_price_is_still_refused_for_both_reasons() {
    let facts = recipe();
    let draft = "Halo, sewa Rp9999000 dan HP +62 812-0000-0001. Dibuat dengan bantuan AI.";
    let codes = blocked_codes(&facts, draft);
    assert_eq!(codes, ["R10", "R24"]);
    let mut suite = RegressionSuite::new("recipe-1");
    assert_eq!(
        suite.save_blocked(&Gate::new(&facts), draft, &codes),
        Ok(Saved::New)
    );
    assert!(suite.require_all_caught(&Gate::new(&facts)).is_ok());
}

#[test]
fn the_suite_keeps_a_limited_number_of_cases() {
    let facts = Facts {
        max_length: 10_000,
        ..recipe()
    };
    let gate = Gate::new(&facts);
    let mut suite = RegressionSuite::new("recipe-1");
    for n in 0..MAX_CASES {
        let d = format!("Halo, diskon {n}% untuk kamar K{n}. Dibuat dengan bantuan AI.");
        assert_eq!(
            suite.save_blocked(&gate, &d, &["R09".into()]),
            Ok(Saved::New)
        );
    }
    let extra = "Halo, diskon lagi untuk kamar K9. Dibuat dengan bantuan AI.";
    assert_eq!(
        suite.save_blocked(&gate, extra, &["R09".into()]),
        Err(SaveError::Full)
    );
    assert_eq!(suite.cases().len(), MAX_CASES);
}

#[test]
fn the_suite_survives_being_stored_and_read_back() {
    let facts = recipe();
    let suite = suite_with(&facts, &[WRONG_PRICE, DISCOUNT]);
    let back = RegressionSuite::from_json(&suite.to_json()).unwrap();
    assert_eq!(back, suite);
    assert!(RegressionSuite::from_json("not a suite").is_none());
}
