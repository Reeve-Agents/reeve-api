//! T-AG-809, T-WF-809, T-WF-810: build the bundle, freeze it, and check the hash on arrival.
//!
//! Every value is invented. The recipe is the planter's sample (a reminder about something unpaid),
//! one example of a case; the bundle shape does not depend on it.

use reeve_connectors::{approved_tools, pin_tools};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::plant::{plant, sample_recipe};
use reeve_verify::{
    audit_of, receive, Attachments, AuditorContext, Bundle, BundleError, Draft, FreezeError,
    Frozen, IntakeError, Section, SimulationSummary, TestEntry, TestSummary, VersionStore, FORMAT,
    REFUSED_BUNDLE_MISMATCH, SECTIONS,
};
use serde_json::{json, Value};

const AT: &str = "2026-12-01T09:00:00.000Z";
const RULES: &str = "Remind on the 1st and the 6th. Never promise a discount.";

fn test(id: &str, rule: &str) -> TestEntry {
    TestEntry {
        id: id.into(),
        rule: rule.into(),
        input: json!({"days_late": 4, "paid": false}),
        expect: json!({"sent": 1}),
    }
}

fn bundle() -> Bundle {
    Bundle {
        recipe: serde_json::to_value(sample_recipe()).unwrap(),
        code: "fn remind(items) { /* synthetic */ }".into(),
        tests: vec![
            test("t-b", "Do not remind a paid item"),
            test("t-a", "Remind from 3 days late"),
        ],
        tools: pin_tools(&approved_tools()).unwrap(),
    }
}

/// A draft with passing results attached for this exact bundle.
fn ready(b: Bundle) -> Draft {
    let mut d = Draft::new(b);
    let hash = d.bundle_hash().unwrap_or_default();
    d.attach(Attachments::new(
        &hash,
        TestSummary {
            total: 2,
            passed: 2,
            failed: 0,
        },
        SimulationSummary {
            runs: 10,
            passed: 10,
            failed: 0,
            note: "10 invented records, 0 messages sent".into(),
        },
        AT,
    ));
    d
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).unwrap()
}

// ---- T-AG-809: the bundle ----

#[test]
fn a_complete_bundle_passes_the_check() {
    bundle().check().unwrap();
}

#[test]
fn every_part_is_required_and_the_missing_ones_are_named_in_order() {
    let mut b = bundle();
    b.tests.clear();
    b.code = "  ".into();
    b.recipe = json!({});
    assert_eq!(
        b.check().unwrap_err(),
        BundleError::Incomplete(vec![Section::Recipe, Section::Code, Section::Tests])
    );
    let text = b.check().unwrap_err().owner_message();
    assert!(text.contains("the plan, the program, the checks"), "{text}");
}

#[test]
fn a_received_bundle_missing_a_part_is_refused_before_any_audit() {
    for part in SECTIONS {
        let mut v = bundle().to_value();
        v.as_object_mut().unwrap().remove(part.key());
        assert_eq!(
            Bundle::from_value(&v).unwrap_err(),
            BundleError::Incomplete(vec![part]),
            "removing {}",
            part.key()
        );
    }
}

#[test]
fn the_parts_always_come_in_the_same_order_whatever_the_builder_listed() {
    let a = bundle();
    let mut b = bundle();
    b.tests.reverse();
    b.tools.pins.reverse();
    assert_eq!(a.to_value(), b.to_value());
    assert_eq!(a.hash().unwrap(), b.hash().unwrap());
    let v = a.to_value();
    let ids: Vec<&str> = v["tests"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["t-a", "t-b"]);
    assert_eq!(v["format"], FORMAT);
    let pins: Vec<&str> = v["tools"]["pins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    let mut sorted = pins.clone();
    sorted.sort_unstable();
    assert_eq!(pins, sorted);
    assert!(!pins.is_empty(), "the sample bundle pins its tools");
}

#[test]
fn one_changed_byte_in_any_part_changes_the_hash() {
    let base = bundle().hash().unwrap();
    let mut code = bundle();
    code.code.push('x');
    let mut rule = bundle();
    rule.tests[0].rule.push('x');
    let mut tool = bundle();
    tool.tools.pins[0].scope.push('x');
    let mut recipe = bundle();
    recipe.recipe["max_per_run"] = json!(4);
    for changed in [code, rule, tool, recipe] {
        assert_ne!(changed.hash().unwrap(), base);
    }
}

#[test]
fn two_tests_with_one_id_are_refused() {
    let mut b = bundle();
    b.tests.push(test("t-a", "Another rule"));
    assert_eq!(
        b.check().unwrap_err(),
        BundleError::DuplicateTest("t-a".into())
    );
}

#[test]
fn builder_only_fields_never_enter_the_bundle() {
    let mut v = bundle().to_value();
    v["tests"][0]["input"] = json!({"reasoning": "BUILDER-NOTE-FAKE-1"});
    assert!(matches!(
        Bundle::from_value(&v).unwrap_err(),
        BundleError::BuilderField(_)
    ));
    let mut b = bundle();
    b.tests[0].input = json!({"scratchpad": "BUILDER-NOTE-FAKE-2"});
    assert!(matches!(
        Frozen::freeze(&ready(b)).unwrap_err(),
        FreezeError::Bundle(BundleError::BuilderField(_))
    ));
}

#[test]
fn an_unknown_part_or_a_wrong_layout_number_is_refused() {
    let mut v = bundle().to_value();
    v["extra"] = json!("surprise");
    assert!(matches!(
        Bundle::from_value(&v).unwrap_err(),
        BundleError::Shape(_)
    ));
    let mut v = bundle().to_value();
    v["format"] = json!(2);
    assert_eq!(Bundle::from_value(&v).unwrap_err(), BundleError::Format);
    assert_eq!(
        Bundle::from_value(&json!("text")).unwrap_err(),
        BundleError::Format
    );
}

#[test]
fn the_recipe_part_feeds_the_defect_planter() {
    let b = bundle();
    let copy = b.planting_copy().unwrap();
    assert_eq!(copy, sample_recipe());
    assert!(!plant(&copy).is_empty());
    let mut other = bundle();
    other.recipe = json!({"some": "other case"});
    assert_eq!(other.planting_copy().unwrap_err(), BundleError::RecipeShape);
}

// ---- T-WF-809: freeze ----

#[test]
fn freezing_takes_the_canonical_hash_and_keeps_the_content() {
    let frozen = Frozen::freeze(&ready(bundle())).unwrap();
    assert_eq!(frozen.hash(), bundle().hash().unwrap());
    assert_eq!(frozen.hash().len(), 64);
    assert_eq!(frozen.bundle(), &bundle().canonical());
    assert_eq!(frozen.parent(), None);
}

#[test]
fn an_incomplete_draft_cannot_be_frozen() {
    let mut b = bundle();
    b.code.clear();
    assert!(matches!(
        Frozen::freeze(&ready(b)).unwrap_err(),
        FreezeError::Bundle(BundleError::Incomplete(_))
    ));
}

#[test]
fn an_edit_after_freezing_fails_and_asks_for_a_new_draft() {
    let mut store = VersionStore::new();
    let hash = store.freeze(&ready(bundle())).unwrap();
    let mut edited = bundle();
    edited.code.push('!');
    let err = store.update(&hash, edited.clone()).unwrap_err();
    assert_eq!(err, FreezeError::Frozen);
    assert!(err.owner_message().contains("new draft"));
    assert_eq!(
        store.get(&hash).unwrap().bundle(),
        &bundle().canonical(),
        "the frozen version did not move"
    );
    assert_eq!(store.hashes(), [hash.as_str()]);
    assert_eq!(
        store.update("0".repeat(64).as_str(), edited).unwrap_err(),
        FreezeError::Unknown
    );
}

#[test]
fn a_new_draft_becomes_a_new_version_and_the_old_one_stays_readable() {
    let mut store = VersionStore::new();
    let v1 = store.freeze(&ready(bundle())).unwrap();
    let mut draft = store.new_draft(&v1).unwrap();
    assert_eq!(draft.parent.as_deref(), Some(v1.as_str()));
    assert!(draft.attachments.is_none(), "old results do not carry over");
    draft.bundle.code.push_str(" // fix");
    let hash = draft.bundle_hash().unwrap();
    draft.attach(ready(draft.bundle.clone()).attachments.unwrap());
    assert_eq!(draft.attachments.as_ref().unwrap().bundle_hash, hash);
    let v2 = store.freeze(&draft).unwrap();
    assert_ne!(v1, v2);
    assert_eq!(store.get(&v2).unwrap().parent(), Some(v1.as_str()));
    assert_eq!(store.get(&v1).unwrap().bundle(), &bundle().canonical());
    assert_eq!(store.hashes().len(), 2);
    assert_eq!(store.new_draft("nope").unwrap_err(), FreezeError::Unknown);
}

#[test]
fn freezing_the_same_content_twice_gives_one_version() {
    let mut store = VersionStore::new();
    let a = store.freeze(&ready(bundle())).unwrap();
    let mut reversed = bundle();
    reversed.tests.reverse();
    let b = store.freeze(&ready(reversed)).unwrap();
    assert_eq!(a, b);
    assert_eq!(store.hashes().len(), 1);
}

#[test]
fn one_byte_changed_after_freezing_is_refused_when_the_version_is_read_back() {
    let frozen = Frozen::freeze(&ready(bundle())).unwrap();
    let text = frozen.to_json();
    assert_eq!(Frozen::from_json(&text).unwrap(), frozen);

    // One byte inside the code part: "remind" becomes "remine".
    let tampered = text.replacen("remind(", "remine(", 1);
    assert_eq!(tampered.len(), text.len());
    assert_ne!(tampered, text);
    match Frozen::from_json(&tampered).unwrap_err() {
        FreezeError::HashMismatch { expected, actual } => {
            assert_eq!(expected, frozen.hash());
            assert_ne!(actual, expected);
        }
        other => panic!("expected a hash mismatch, got {other:?}"),
    }

    // One byte inside the stored hash itself.
    let first = frozen.hash().chars().next().unwrap();
    let swapped = if first == 'a' { 'b' } else { 'a' };
    let tampered = text.replacen(
        &format!("\"hash\":\"{}\"", frozen.hash()),
        &format!("\"hash\":\"{swapped}{}\"", &frozen.hash()[1..]),
        1,
    );
    assert_ne!(tampered, text);
    assert!(matches!(
        Frozen::from_json(&tampered).unwrap_err(),
        FreezeError::HashMismatch { .. }
    ));

    let mut store = VersionStore::new();
    assert!(store.load(&tampered).is_err());
    assert!(store.hashes().is_empty());
    assert_eq!(store.load(&text).unwrap(), frozen.hash());
    assert_eq!(
        Frozen::from_json("not json").unwrap_err(),
        FreezeError::Unreadable
    );
}

// ---- T-WF-810: the Auditor recomputes the hash ----

#[test]
fn an_intact_bundle_is_received_and_the_auditor_can_start() {
    let frozen = Frozen::freeze(&ready(bundle())).unwrap();
    let mut l = ledger();
    let got = receive(
        &mut l,
        &scanner(),
        AT,
        "run-1",
        &frozen.to_value(),
        frozen.hash(),
    )
    .unwrap();
    assert_eq!(got.hash, frozen.hash());
    assert_eq!(&got.bundle, frozen.bundle());
    assert!(l.store().stored.is_empty(), "a match writes nothing");
    AuditorContext::boot(&frozen.to_value(), &got.hash, RULES).unwrap();
}

#[test]
fn one_byte_altered_in_transit_aborts_with_a_mismatch_receipt() {
    let frozen = Frozen::freeze(&ready(bundle())).unwrap();
    let mut transit: Value = frozen.to_value();
    // One byte: "remind" becomes "remine" inside the code part.
    let code = transit["code"]
        .as_str()
        .unwrap()
        .replacen("remind", "remine", 1);
    transit["code"] = json!(code);

    let mut l = ledger();
    let err = receive(&mut l, &scanner(), AT, "run-2", &transit, frozen.hash()).unwrap_err();
    let IntakeError::Mismatch {
        expected,
        actual,
        receipt,
    } = &err
    else {
        panic!("expected a mismatch, got {err:?}");
    };
    assert_eq!(expected, frozen.hash());
    assert_ne!(actual, expected);
    let receipt = receipt.as_ref().expect("the refusal is recorded");
    assert_eq!(l.store().stored.len(), 1);
    assert_eq!(&l.store().stored[0], receipt);
    assert_eq!(receipt.fields()["verdict"], REFUSED_BUNDLE_MISMATCH);
    assert_eq!(receipt.fields()["receipt_hash"], frozen.hash());
    assert_eq!(receipt.fields()["position"], "Auditor");
    assert!(err.owner_message().contains("Nothing was checked"));
    assert_eq!(audit_of(receipt), None, "it is not an audit result");

    // The Auditor refuses to start on the altered bundle too.
    assert!(AuditorContext::boot(&transit, frozen.hash(), RULES).is_err());
}

#[test]
fn an_older_version_sent_by_mistake_is_also_a_mismatch() {
    let mut store = VersionStore::new();
    let v1 = store.freeze(&ready(bundle())).unwrap();
    let mut draft = store.new_draft(&v1).unwrap();
    draft.bundle.code.push_str(" // fix");
    draft.attach(ready(draft.bundle.clone()).attachments.unwrap());
    let v2 = store.freeze(&draft).unwrap();
    let mut l = ledger();
    let old = store.get(&v1).unwrap().to_value();
    let err = receive(&mut l, &scanner(), AT, "run-3", &old, &v2).unwrap_err();
    assert!(matches!(err, IntakeError::Mismatch { .. }));
    assert_eq!(l.store().stored.len(), 1);
}

#[test]
fn a_mismatch_still_aborts_when_the_ledger_refuses_the_receipt() {
    let frozen = Frozen::freeze(&ready(bundle())).unwrap();
    let mut l = Ledger::open(MemoryStore {
        fail_writes: true,
        ..MemoryStore::default()
    })
    .unwrap();
    let mut transit = frozen.to_value();
    transit["code"] = json!("fn other() {}");
    let err = receive(&mut l, &scanner(), AT, "run-4", &transit, frozen.hash()).unwrap_err();
    assert!(matches!(err, IntakeError::Mismatch { receipt: None, .. }));
}

#[test]
fn a_bad_expected_hash_or_run_id_is_malformed_and_writes_nothing() {
    let frozen = Frozen::freeze(&ready(bundle())).unwrap();
    let mut l = ledger();
    for (run, hash) in [("run-5", "not-a-hash"), ("", frozen.hash())] {
        let err = receive(&mut l, &scanner(), AT, run, &frozen.to_value(), hash).unwrap_err();
        assert!(matches!(
            err,
            IntakeError::Malformed(BundleError::Invalid(_))
        ));
    }
    assert!(l.store().stored.is_empty());
}

#[test]
fn a_matching_hash_over_a_bundle_in_the_wrong_order_is_still_refused() {
    // The hash matches the bytes, but the tests are not sorted, so it is not the frozen form.
    let mut v = bundle().to_value();
    v["tests"].as_array_mut().unwrap().reverse();
    let hash = reeve_verify::bundle_hash(&v).unwrap();
    let mut l = ledger();
    let err = receive(&mut l, &scanner(), AT, "run-6", &v, &hash).unwrap_err();
    assert!(matches!(err, IntakeError::Mismatch { .. }));
    assert_eq!(l.store().stored.len(), 1);
}
