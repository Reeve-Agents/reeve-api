//! T-VF-900: bind the audit suite to each workflow version (BP-8.3, F-VF-06, SEQ-VF-06, BR-031).
//!
//! Synthetic fixtures only. Tests verify that every changed workflow version (down to one byte in
//! code, recipe, tests, tools, or stored JSON) needs its own passing audit receipt and owner
//! approval before activation, and that missing/mismatched hashes, suite versions, or results fail
//! closed.

use reeve_connectors::{approved_tools, pin_tools};
use reeve_receipts::{verify, Body, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::plant::{sample_fixture, sample_recipe};
use reeve_verify::{
    append_decision, audit_version, jargon_in, verify_activation, verify_bundle_audit,
    verify_stored_version_audit, verify_version_audit, Attachments, Bundle, CheckSet,
    DecisionRecord, Draft, Frozen, Lang, OwnerDecision, Request, SimulationSummary, Status,
    TestEntry, TestSummary, VersionAuditError,
};
use serde_json::json;

const AT: &str = "2026-12-21T09:00:00.000Z";
const SUITE_V1: &str = "inc2-suite-v1";
const SUITE_V2: &str = "inc2-suite-v2";

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).expect("empty ledger opens")
}

fn base_bundle() -> Bundle {
    Bundle {
        recipe: serde_json::to_value(sample_recipe()).expect("recipe json"),
        code: "fn remind(items) { /* synthetic */ }".into(),
        tests: vec![TestEntry {
            id: "t-a".into(),
            rule: "Remind from 3 days late".into(),
            input: json!({"days_late": 4, "paid": false}),
            expect: json!({"sent": 1}),
        }],
        tools: pin_tools(&approved_tools()).expect("pins"),
    }
}

fn freeze_bundle(bundle: Bundle) -> Frozen {
    let mut draft = Draft::new(bundle);
    let hash = draft.bundle_hash().expect("bundle hash");
    draft.attach(Attachments::new(
        &hash,
        TestSummary {
            total: 1,
            passed: 1,
            failed: 0,
        },
        SimulationSummary {
            runs: 5,
            passed: 5,
            failed: 0,
            note: "5 invented records, 0 messages sent".into(),
        },
        AT,
    ));
    Frozen::freeze(&draft).expect("freeze")
}

fn full_suite() -> CheckSet {
    CheckSet::recorded(
        &sample_recipe(),
        vec![("the reminder run".to_string(), sample_fixture())],
    )
}

fn weak_suite() -> CheckSet {
    let mut f = sample_fixture();
    f.items.clear();
    CheckSet::recorded(&sample_recipe(), vec![("quiet".to_string(), f)])
}

fn approve(l: &mut Ledger<MemoryStore>, version_hash: &str) -> DecisionRecord<'static> {
    let rec = DecisionRecord {
        at: AT,
        rulebook_id: "rent-reminders",
        version_hash: Box::leak(version_hash.to_string().into_boxed_str()),
        credential_id: "passkey-K03",
        decision: OwnerDecision::Approved,
    };
    append_decision(l, &scanner(), &rec).expect("append approval");
    rec
}

#[test]
fn passing_bound_audit_and_approval_allow_activation() {
    let mut l = ledger();
    let frozen = freeze_bundle(base_bundle());
    let outcome = audit_version(
        &mut l,
        &scanner(),
        &frozen,
        &full_suite(),
        SUITE_V1,
        AT,
        "audit-v1",
    )
    .expect("audit runs");
    assert!(outcome.passed);
    assert_eq!(outcome.score, 100);
    assert!(outcome.planted > 0);
    assert_eq!(outcome.caught, outcome.planted);
    assert_eq!(outcome.suite_version, SUITE_V1);

    let approval = approve(&mut l, frozen.hash());
    let entries = l.store().entries().expect("entries");
    verify(&entries).expect("valid ledger");

    let bound = verify_activation(
        &entries,
        &frozen.to_json(),
        Some(frozen.hash()),
        SUITE_V1,
        Some("rent-reminders"),
    )
    .expect("activation passes");
    assert_eq!(bound.version_hash, frozen.hash());
    assert_eq!(bound.suite_version, SUITE_V1);

    let mut req = Request::new();
    req.start_audit(frozen.hash()).unwrap();
    req.finish_audit(true).unwrap();
    req.activate_verified(&l, &frozen, SUITE_V1, &approval)
        .expect("request activates");
    assert_eq!(req.status(), Status::Active);
}

#[test]
fn one_byte_change_in_any_bundle_section_or_stored_json_rejects_prior_audit() {
    let mut l = ledger();
    let v1 = freeze_bundle(base_bundle());
    audit_version(&mut l, &scanner(), &v1, &full_suite(), SUITE_V1, AT, "r1").unwrap();
    approve(&mut l, v1.hash());
    let entries = l.store().entries().unwrap();

    // 1) Mutate 1 byte in code.
    let mut b_code = base_bundle();
    b_code.code = "fn remind(items) { /* synthetid */ }".into();
    let v_code = freeze_bundle(b_code);
    assert_ne!(v_code.hash(), v1.hash());
    assert!(matches!(
        verify_stored_version_audit(&entries, &v_code.to_json(), None, SUITE_V1),
        Err(VersionAuditError::MissingAudit)
    ));
    assert!(matches!(
        verify_bundle_audit(&entries, v_code.bundle(), SUITE_V1),
        Err(VersionAuditError::MissingAudit)
    ));

    // 2) Mutate 1 byte in recipe.
    let mut b_recipe = base_bundle();
    b_recipe.recipe["grace_days"] = json!(1);
    let v_recipe = freeze_bundle(b_recipe);
    assert_ne!(v_recipe.hash(), v1.hash());
    assert!(matches!(
        verify_activation(&entries, &v_recipe.to_json(), None, SUITE_V1, None),
        Err(VersionAuditError::MissingAudit)
    ));

    // 3) Mutate 1 byte in tests.
    let mut b_tests = base_bundle();
    b_tests.tests[0].rule = "Remind from 4 days late".into();
    let v_tests = freeze_bundle(b_tests);
    assert!(matches!(
        verify_stored_version_audit(&entries, &v_tests.to_json(), None, SUITE_V1),
        Err(VersionAuditError::MissingAudit)
    ));

    // 4) Mutate 1 byte in pinned tools.
    let mut b_tools = base_bundle();
    b_tools.tools.pins[0].scope.push(' ');
    let v_tools = freeze_bundle(b_tools);
    assert!(matches!(
        verify_stored_version_audit(&entries, &v_tools.to_json(), None, SUITE_V1),
        Err(VersionAuditError::MissingAudit)
    ));

    // 5) Mutate 1 byte directly inside serialized stored JSON.
    let tampered = v1.to_json().replacen("synthetic", "synthetid", 1);
    assert!(matches!(
        verify_stored_version_audit(&entries, &tampered, Some(v1.hash()), SUITE_V1),
        Err(VersionAuditError::MalformedVersion(_))
    ));
    assert!(matches!(
        verify_activation(&entries, &tampered, Some(v1.hash()), SUITE_V1, None),
        Err(VersionAuditError::MalformedVersion(_))
    ));
}

#[test]
fn changed_version_needs_both_its_own_audit_and_new_approval() {
    let mut l = ledger();
    let v1 = freeze_bundle(base_bundle());
    audit_version(&mut l, &scanner(), &v1, &full_suite(), SUITE_V1, AT, "r1").unwrap();
    let a1 = approve(&mut l, v1.hash());

    let mut b2 = base_bundle();
    b2.code.push(' ');
    let v2 = freeze_bundle(b2);

    // Before v2 is audited: refused.
    assert!(matches!(
        verify_activation(
            &l.store().entries().unwrap(),
            &v2.to_json(),
            Some(v2.hash()),
            SUITE_V1,
            Some("rent-reminders"),
        ),
        Err(VersionAuditError::MissingAudit)
    ));

    // After v2 passes its own audit, v1's approval still cannot activate v2 (BR-031).
    audit_version(&mut l, &scanner(), &v2, &full_suite(), SUITE_V1, AT, "r2").unwrap();
    assert!(matches!(
        verify_activation(
            &l.store().entries().unwrap(),
            &v2.to_json(),
            Some(v2.hash()),
            SUITE_V1,
            Some("rent-reminders"),
        ),
        Err(VersionAuditError::NotApproved)
    ));

    let mut req = Request::new();
    req.start_audit(v2.hash()).unwrap();
    req.finish_audit(true).unwrap();
    assert!(matches!(
        req.activate_verified(&l, &v2, SUITE_V1, &a1),
        Err(VersionAuditError::NotApproved)
    ));

    // Once v2 has its own approval, activation succeeds.
    let a2 = approve(&mut l, v2.hash());
    verify_activation(
        &l.store().entries().unwrap(),
        &v2.to_json(),
        Some(v2.hash()),
        SUITE_V1,
        Some("rent-reminders"),
    )
    .expect("v2 activates with own audit and approval");
    req.activate_verified(&l, &v2, SUITE_V1, &a2)
        .expect("request activates for v2");
    assert_eq!(req.status(), Status::Active);
}

#[test]
fn missing_or_mismatched_hash_suite_version_or_result_fails_closed() {
    let mut l = ledger();
    let v1 = freeze_bundle(base_bundle());

    // Empty suite version refused at audit and verify time.
    assert!(matches!(
        audit_version(&mut l, &scanner(), &v1, &full_suite(), "  ", AT, "r0"),
        Err(VersionAuditError::MissingSuiteVersion)
    ));
    assert!(matches!(
        verify_version_audit(&l.store().entries().unwrap(), v1.hash(), ""),
        Err(VersionAuditError::MissingSuiteVersion)
    ));

    // Malformed / missing version hash refused.
    assert!(matches!(
        verify_version_audit(&l.store().entries().unwrap(), "not-a-hash", SUITE_V1),
        Err(VersionAuditError::InvalidVersionHash)
    ));

    // Unversioned receipt (suite_version: None) cannot satisfy a bound check.
    l.append(&Body::Receipt {
        at: AT.into(),
        receipt_hash: v1.hash().into(),
        run_id: "legacy".into(),
        verdict: "pass".into(),
        score: Some(100),
        position: Some("Auditor".into()),
        planted: Some(26),
        caught: Some(26),
        suite_version: None,
    })
    .unwrap();
    assert!(matches!(
        verify_version_audit(&l.store().entries().unwrap(), v1.hash(), SUITE_V1),
        Err(VersionAuditError::MissingAudit)
    ));

    // Receipt from a different suite version is rejected.
    audit_version(&mut l, &scanner(), &v1, &full_suite(), SUITE_V1, AT, "r1").unwrap();
    assert!(matches!(
        verify_version_audit(&l.store().entries().unwrap(), v1.hash(), SUITE_V2),
        Err(VersionAuditError::MissingAudit)
    ));

    // A later failing audit for the same (version, suite) supersedes the earlier pass.
    let fail = audit_version(&mut l, &scanner(), &v1, &weak_suite(), SUITE_V1, AT, "r2").unwrap();
    assert!(!fail.passed);
    assert!(matches!(
        verify_version_audit(&l.store().entries().unwrap(), v1.hash(), SUITE_V1),
        Err(VersionAuditError::AuditFailed)
    ));

    // Tampered ledger fails closed.
    let mut tampered = l.store().entries().unwrap();
    tampered[1]
        .fields_mut()
        .insert("verdict".into(), json!("tampered"));
    assert!(matches!(
        verify_version_audit(&tampered, v1.hash(), SUITE_V1),
        Err(VersionAuditError::BrokenLedger)
    ));

    // Write failure fails closed during audit_version.
    let mut broken = Ledger::open(MemoryStore {
        fail_writes: true,
        ..MemoryStore::default()
    })
    .unwrap();
    assert!(matches!(
        audit_version(
            &mut broken,
            &scanner(),
            &v1,
            &full_suite(),
            SUITE_V1,
            AT,
            "r3"
        ),
        Err(VersionAuditError::ReceiptSave(_))
    ));
}

#[test]
fn owner_messages_are_plain_in_english_and_indonesian() {
    let errors = [
        VersionAuditError::MissingSuiteVersion,
        VersionAuditError::InvalidVersionHash,
        VersionAuditError::BrokenLedger,
        VersionAuditError::MissingAudit,
        VersionAuditError::AuditFailed,
        VersionAuditError::NotApproved,
    ];
    for err in &errors {
        for lang in [Lang::English, Lang::Indonesian] {
            let msg = err.owner_message(lang);
            assert!(!msg.trim().is_empty());
            assert_eq!(jargon_in(msg), None, "jargon in {msg}");
        }
    }
}
