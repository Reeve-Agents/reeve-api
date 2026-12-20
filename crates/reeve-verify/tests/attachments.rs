//! T-WF-808: a version cannot freeze without passing test and simulation results attached.
//!
//! Every value is invented. The recipe is the planter's sample, one example of a case.

use reeve_connectors::{approved_tools, pin_tools};
use reeve_verify::plant::sample_recipe;
use reeve_verify::{
    AttachmentError, Attachments, Bundle, Draft, FreezeError, Frozen, SimulationSummary, TestEntry,
    TestSummary, VersionStore, MAX_NOTE,
};
use serde_json::{json, Value};

const AT: &str = "2026-12-01T09:00:00.000Z";

fn bundle() -> Bundle {
    Bundle {
        recipe: serde_json::to_value(sample_recipe()).unwrap(),
        code: "fn remind(items) { /* synthetic */ }".into(),
        tests: vec![TestEntry {
            id: "t-a".into(),
            rule: "Remind from 3 days late".into(),
            input: json!({"days_late": 4, "paid": false}),
            expect: json!({"sent": 1}),
        }],
        tools: pin_tools(&approved_tools()).unwrap(),
    }
}

fn good(hash: &str) -> Attachments {
    Attachments::new(
        hash,
        TestSummary {
            total: 8,
            passed: 8,
            failed: 0,
        },
        SimulationSummary {
            runs: 10,
            passed: 10,
            failed: 0,
            note: "10 invented records, 0 messages sent".into(),
        },
        AT,
    )
}

fn draft_with(change: impl FnOnce(&mut Attachments)) -> Draft {
    let mut d = Draft::new(bundle());
    let mut a = good(&d.bundle_hash().unwrap());
    change(&mut a);
    d.attach(a);
    d
}

fn refused(d: &Draft) -> AttachmentError {
    match Frozen::freeze(d).unwrap_err() {
        FreezeError::Attachments(e) => e,
        other => panic!("expected an attachment refusal, got {other:?}"),
    }
}

#[test]
fn a_draft_with_passing_results_freezes_and_keeps_them() {
    let d = draft_with(|_| {});
    let frozen = Frozen::freeze(&d).unwrap();
    let a = frozen.attachments();
    assert_eq!(a.tests.total, 8);
    assert_eq!(a.tests.passed, 8);
    assert_eq!(a.simulation.runs, 10);
    assert_eq!(a.at, AT);
    assert_eq!(a.bundle_hash, frozen.hash());
}

#[test]
fn freezing_without_results_is_refused() {
    let d = Draft::new(bundle());
    assert_eq!(refused(&d), AttachmentError::Missing);
    let mut store = VersionStore::new();
    assert!(matches!(
        store.freeze(&d).unwrap_err(),
        FreezeError::Attachments(AttachmentError::Missing)
    ));
    assert!(store.hashes().is_empty(), "nothing was kept");
}

#[test]
fn a_failing_test_blocks_the_freeze() {
    let d = draft_with(|a| {
        a.tests.passed = 7;
        a.tests.failed = 1;
    });
    assert_eq!(refused(&d), AttachmentError::TestsFailed(1));
}

#[test]
fn a_failing_simulation_blocks_the_freeze() {
    let d = draft_with(|a| {
        a.simulation.passed = 8;
        a.simulation.failed = 2;
    });
    assert_eq!(refused(&d), AttachmentError::SimulationFailed(2));
}

#[test]
fn results_that_never_ran_do_not_count_as_a_pass() {
    let d = draft_with(|a| {
        a.tests = TestSummary {
            total: 0,
            passed: 0,
            failed: 0,
        }
    });
    assert_eq!(refused(&d), AttachmentError::NoTests);
    let d = draft_with(|a| a.simulation.runs = 0);
    // Zero runs is refused before the counts are compared.
    assert_eq!(refused(&d), AttachmentError::NoSimulation);
}

#[test]
fn counts_that_do_not_add_up_are_refused() {
    let d = draft_with(|a| a.tests.passed = 9);
    assert_eq!(refused(&d), AttachmentError::Inconsistent);
    let d = draft_with(|a| a.simulation.passed = 3);
    assert_eq!(refused(&d), AttachmentError::Inconsistent);
    let d = draft_with(|a| {
        a.tests.passed = u32::MAX;
        a.tests.failed = 2;
    });
    assert_eq!(refused(&d), AttachmentError::Inconsistent);
}

#[test]
fn a_missing_or_malformed_time_is_refused() {
    for bad in [
        "",
        "yesterday",
        "2026-12-01",
        "2026-12-01 09:00:00.000Z",
        "2026-12-01T09:00:00Z",
    ] {
        let d = draft_with(|a| a.at = bad.to_string());
        assert_eq!(refused(&d), AttachmentError::BadTime, "time {bad:?}");
    }
}

#[test]
fn the_simulation_note_is_one_short_plain_sentence() {
    let d = draft_with(|a| a.simulation.note = "  ".into());
    assert_eq!(refused(&d), AttachmentError::BadNote);
    let d = draft_with(|a| a.simulation.note = "x".repeat(MAX_NOTE + 1));
    assert_eq!(refused(&d), AttachmentError::BadNote);
    let d = draft_with(|a| a.simulation.note = "x".repeat(MAX_NOTE));
    assert!(Frozen::freeze(&d).is_ok());
}

#[test]
fn results_for_an_earlier_bundle_are_refused() {
    let mut d = draft_with(|_| {});
    d.bundle.code.push_str(" // edited after the checks ran");
    assert_eq!(refused(&d), AttachmentError::WrongBundle);
    // Running the checks again on the new bundle clears it.
    let fresh = good(&d.bundle_hash().unwrap());
    d.attach(fresh);
    assert!(Frozen::freeze(&d).is_ok());
    // Results copied from another bundle's hash are refused too.
    let d = draft_with(|a| a.bundle_hash = "0".repeat(64));
    assert_eq!(refused(&d), AttachmentError::WrongBundle);
}

#[test]
fn the_results_do_not_change_the_version_hash() {
    let a = Frozen::freeze(&draft_with(|_| {})).unwrap();
    let b = Frozen::freeze(&draft_with(|a| a.at = "2026-12-02T10:30:00.000Z".into())).unwrap();
    assert_eq!(a.hash(), b.hash());
    assert_eq!(a.hash(), bundle().hash().unwrap());
}

#[test]
fn results_travel_with_the_frozen_text_and_are_checked_again() {
    let frozen = Frozen::freeze(&draft_with(|_| {})).unwrap();
    let text = frozen.to_json();
    assert_eq!(Frozen::from_json(&text).unwrap(), frozen);

    let mut store = VersionStore::new();
    let hash = store.load(&text).unwrap();
    assert_eq!(
        store.get(&hash).unwrap().attachments(),
        frozen.attachments()
    );

    // Results edited to hide a failure after freezing.
    let mut v: Value = serde_json::from_str(&text).unwrap();
    v["attachments"]["tests"]["failed"] = json!(1);
    v["attachments"]["tests"]["passed"] = json!(7);
    assert!(matches!(
        Frozen::from_json(&v.to_string()).unwrap_err(),
        FreezeError::Attachments(AttachmentError::TestsFailed(1))
    ));

    // Results removed.
    let mut v: Value = serde_json::from_str(&text).unwrap();
    v.as_object_mut().unwrap().remove("attachments");
    assert!(matches!(
        Frozen::from_json(&v.to_string()).unwrap_err(),
        FreezeError::Attachments(AttachmentError::Missing)
    ));

    // Results for a different bundle.
    let mut v: Value = serde_json::from_str(&text).unwrap();
    v["attachments"]["bundle_hash"] = json!("f".repeat(64));
    assert!(matches!(
        Frozen::from_json(&v.to_string()).unwrap_err(),
        FreezeError::Attachments(AttachmentError::WrongBundle)
    ));

    // Results in a shape nobody can read.
    let mut v: Value = serde_json::from_str(&text).unwrap();
    v["attachments"] = json!("all good");
    assert_eq!(
        Frozen::from_json(&v.to_string()).unwrap_err(),
        FreezeError::Unreadable
    );
}

#[test]
fn a_new_draft_starts_without_results() {
    let mut store = VersionStore::new();
    let hash = store.freeze(&draft_with(|_| {})).unwrap();
    let draft = store.new_draft(&hash).unwrap();
    assert!(draft.attachments.is_none());
    assert_eq!(
        store.freeze(&draft).unwrap_err(),
        FreezeError::Attachments(AttachmentError::Missing)
    );
    assert_eq!(store.hashes(), [hash.as_str()]);
}

#[test]
fn every_refusal_has_a_plain_owner_message() {
    let all = [
        AttachmentError::Missing,
        AttachmentError::NoTests,
        AttachmentError::TestsFailed(2),
        AttachmentError::NoSimulation,
        AttachmentError::SimulationFailed(1),
        AttachmentError::Inconsistent,
        AttachmentError::BadTime,
        AttachmentError::BadNote,
        AttachmentError::WrongBundle,
    ];
    for e in all {
        let m = FreezeError::Attachments(e.clone()).owner_message();
        assert!(!m.is_empty());
        for jargon in ["hash", "json", "attachment", "bundle", "sha"] {
            assert!(!m.to_lowercase().contains(jargon), "{e:?}: {m}");
        }
    }
}
