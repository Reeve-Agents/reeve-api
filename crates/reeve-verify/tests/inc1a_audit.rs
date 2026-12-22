//! Audit of INC-1a rows T-PL-801, T-VF-810 and T-VF-820 (second look by a worker who did not build
//! them). Each test here was written after a planted fault in the code was NOT caught by the
//! suite of the row; the fault and the test that now catches it are named in the test.
//! All values are invented.

use reeve_connectors::{approved_tools, pin_tools};
use reeve_receipts::{Body, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::plant::sample_recipe;
use reeve_verify::validator::{self, Facts};
use reeve_verify::{
    append_audit, append_decision, jargon_in, owner_lines, run_candidate, verify_owner_approval,
    verify_stored_version_audit, verify_version_audit, Attachments, AuditResult, AuditSummary,
    Bundle, DecisionRecord, Declared, Draft, Frozen, Gate, GateError, Job, Lang, MockConnector,
    OwnerDecision, Registry, RegressionSuite, Requested, Risk, Sandbox, Saved, SimulationSummary,
    Synthetic, TestEntry, TestSummary, VersionAuditError,
};
use serde_json::{json, Value};

const AT: &str = "2026-12-01T09:00:00.000Z";
const TOOL: &str = "mock_chat.send_reminder";

fn facts() -> Facts {
    Facts {
        prices: vec![1_250_000],
        max_length: 300,
        ..Facts::default()
    }
}

fn blocked_codes(facts: &Facts, draft: &str) -> Vec<String> {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let scanner = PiiScanner::new(["Ani Contoh"]);
    match Gate::new(facts).check(&mut ledger, &scanner, AT, "run-1", draft) {
        Err(GateError::Failed(codes)) => codes,
        other => panic!("expected the Gate to block this draft: {other:?}"),
    }
}

// T-PL-801: planted fault "clean() ignores a refused payload".
#[test]
fn a_candidate_that_hides_the_mocks_refusal_is_still_not_clean() {
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    let s = PiiScanner::new(["Ani Contoh"]);
    let reg = Registry::new();
    let mut mock = MockConnector::new();
    let requested = Requested {
        tools: [TOOL.to_string()].into_iter().collect(),
        ..Requested::default()
    };
    let declared = Declared::from_tools([TOOL]);
    // Every record reports success, but K03 first sends to someone who is not a synthetic record and
    // throws away the mock's refusal.
    let candidate = |sb: &mut dyn Sandbox, r: &Synthetic| -> Result<Value, String> {
        if r.id == "K03" {
            let _ = sb.call(
                TOOL,
                &json!({ "to": "real-customer-77", "amount": r.amount }),
            );
        }
        sb.call(TOOL, &json!({ "to": r.id, "amount": r.amount }))
            .map_err(|e| e.to_string())
    };
    let job = Job {
        at: AT,
        run_id: "audit-run-1",
        requested: &requested,
        declared: &declared,
        canaries: &[],
    };
    let run = run_candidate(&mut l, &s, &reg, &mut mock, &candidate, &job).unwrap();
    assert_eq!(run.passed(), 10, "every record reported success");
    assert_eq!(run.payloads_refused, 1);
    assert!(
        !run.clean(),
        "a refused payload must keep the run from being clean"
    );
    assert_eq!(reg.live(), 0);
}

// T-VF-810: planted fault "an impossible count (more caught than planted) passes".
#[test]
fn more_caught_than_planted_is_never_a_pass() {
    let s = AuditSummary {
        planted: 5,
        caught: 9,
        problems: vec![],
    };
    assert!(!s.passed());
    assert!(owner_lines(&s, Lang::English).len() > 1);
}

// T-VF-810: planted faults "the file-name pattern" and "the 0x pattern" removed from the scan.
#[test]
fn the_jargon_scan_catches_a_bare_file_name_and_a_hex_number() {
    for bad in [
        "See main.rs for details",
        "Open config.toml",
        "value is 0xdeadbeef",
    ] {
        assert!(jargon_in(bad).is_some(), "should be caught: {bad}");
    }
}

// T-VF-810 acceptance, applied to the other owner-facing verdict lines of the audit.
#[test]
fn the_owner_messages_for_a_refused_version_have_no_technical_words() {
    let all = [
        VersionAuditError::MissingSuiteVersion,
        VersionAuditError::InvalidVersionHash,
        VersionAuditError::VersionMismatch {
            expected: "a".into(),
            actual: "b".into(),
        },
        VersionAuditError::BrokenLedger,
        VersionAuditError::MissingAudit,
        VersionAuditError::AuditFailed,
        VersionAuditError::NotApproved,
    ];
    for e in &all {
        for lang in [Lang::English, Lang::Indonesian] {
            let text = e.owner_message(lang);
            assert_eq!(jargon_in(text), None, "{e:?}: {text}");
        }
    }
    for lang in [Lang::English, Lang::Indonesian] {
        for line in owner_lines(
            &AuditSummary {
                planted: 24,
                caught: 20,
                problems: vec![Risk::WrongAmount],
            },
            lang,
        ) {
            assert_eq!(jargon_in(&line), None, "{line}");
        }
    }
}

// T-VF-820: planted fault "the reasons of a second save are not merged into the case".
#[test]
fn the_same_draft_saved_for_two_reasons_keeps_both_and_replays_both() {
    let f = facts();
    let draft = "Halo, diskon 50% sewa Rp9.999.000 untuk kamar K01. Dibuat dengan bantuan AI.";
    assert_eq!(blocked_codes(&f, draft), ["R09", "R10"]);
    let gate = Gate::new(&f);
    let mut suite = RegressionSuite::new("recipe-1");
    assert_eq!(
        suite.save_blocked(&gate, draft, &["R09".into()]),
        Ok(Saved::New)
    );
    assert_eq!(
        suite.save_blocked(&gate, draft, &["R10".into()]),
        Ok(Saved::Known)
    );
    assert_eq!(suite.cases().len(), 1);
    assert_eq!(suite.cases()[0].expected, ["R09", "R10"]);

    // Someone puts the odd price on the price list. The draft is still refused for the discount, but
    // it is no longer refused for the price, and the saved case must say so.
    let modified = Facts {
        prices: vec![1_250_000, 9_999_000],
        ..facts()
    };
    assert!(!validator::passes(draft, &modified));
    let replay = suite.replay(&Gate::new(&modified));
    assert_eq!(replay.regressions.len(), 1);
    assert_eq!(replay.regressions[0].missing, ["R10"]);
    assert!(suite.require_all_caught(&Gate::new(&modified)).is_err());
}

// T-VF-820: a stored suite that was damaged must not be read as a suite that catches everything.
#[test]
fn a_stored_suite_with_a_case_that_expects_nothing_is_not_accepted() {
    let f = facts();
    let draft = "Halo, ada diskon 50% untuk kamar K01. Dibuat dengan bantuan AI.";
    let mut suite = RegressionSuite::new("recipe-1");
    suite
        .save_blocked(&Gate::new(&f), draft, &blocked_codes(&f, draft))
        .unwrap();
    let mut v: Value = serde_json::from_str(&suite.to_json()).unwrap();
    v["cases"][0]["expected"] = json!([]);
    // A saved case with no reasons would "catch" anything. Reading it back must refuse it.
    assert!(RegressionSuite::from_json(&v.to_string()).is_none());
}

#[test]
fn a_stored_suite_whose_case_id_does_not_match_its_text_is_not_accepted() {
    let f = facts();
    let draft = "Halo, ada diskon 50% untuk kamar K01. Dibuat dengan bantuan AI.";
    let mut suite = RegressionSuite::new("recipe-1");
    suite
        .save_blocked(&Gate::new(&f), draft, &blocked_codes(&f, draft))
        .unwrap();
    let mut v: Value = serde_json::from_str(&suite.to_json()).unwrap();
    v["cases"][0]["draft"] = json!("Halo, kamar K01 jatuh tempo besok. Dibuat dengan bantuan AI.");
    assert!(RegressionSuite::from_json(&v.to_string()).is_none());
}

#[test]
fn a_stored_suite_with_more_cases_than_the_limit_is_not_accepted() {
    let f = Facts {
        max_length: 10_000,
        ..facts()
    };
    let gate = Gate::new(&f);
    let mut suite = RegressionSuite::new("recipe-1");
    for n in 0..reeve_verify::MAX_CASES {
        let d = format!("Halo, diskon {n}% untuk kamar K{n}. Dibuat dengan bantuan AI.");
        suite.save_blocked(&gate, &d, &["R09".into()]).unwrap();
    }
    let mut v: Value = serde_json::from_str(&suite.to_json()).unwrap();
    let extra = v["cases"][0].clone();
    v["cases"].as_array_mut().unwrap().push(extra);
    assert!(RegressionSuite::from_json(&v.to_string()).is_none());
}

// ---- T-VF-900: the bound audit check. Planted faults that the suites of the row did not catch. ----

const V1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const SUITE: &str = "inc2-suite-v1";

fn audit_entry(l: &mut Ledger<MemoryStore>, passed: bool, score: u8, counts: Option<(u32, u32)>) {
    append_audit(
        l,
        &PiiScanner::new(["Ani Contoh"]),
        &AuditResult {
            at: AT,
            run_id: "audit-x",
            version_hash: V1,
            passed,
            score,
            counts,
            suite_version: Some(SUITE),
        },
    )
    .unwrap();
}

fn check(l: &Ledger<MemoryStore>) -> Result<(), VersionAuditError> {
    verify_version_audit(&l.store().entries().unwrap(), V1, SUITE).map(|_| ())
}

// Planted faults: "the failed flag is ignored", "the score is ignored", "zero planted passes",
// "missed planted defects pass".
#[test]
fn a_receipt_passes_only_when_it_says_pass_scores_100_and_caught_every_planted_defect() {
    type Case = (bool, u8, Option<(u32, u32)>, bool);
    let cases: [Case; 6] = [
        (true, 100, Some((26, 26)), true),
        (false, 100, Some((26, 26)), false),
        (true, 99, Some((26, 26)), false),
        (true, 100, Some((0, 0)), false),
        (true, 100, Some((26, 25)), false),
        (true, 100, None, false),
    ];
    for (passed, score, counts, ok) in cases {
        let mut l = Ledger::open(MemoryStore::default()).unwrap();
        audit_entry(&mut l, passed, score, counts);
        let got = check(&l);
        assert_eq!(got.is_ok(), ok, "{passed} {score} {counts:?}: {got:?}");
        if !ok {
            assert!(
                matches!(got, Err(VersionAuditError::AuditFailed)),
                "{got:?}"
            );
        }
    }
}

fn frozen_version() -> Frozen {
    let bundle = Bundle {
        recipe: serde_json::to_value(sample_recipe()).unwrap(),
        code: "fn remind(items) { /* synthetic */ }".into(),
        tests: vec![TestEntry {
            id: "t-a".into(),
            rule: "Remind from 3 days late".into(),
            input: json!({"days_late": 4, "paid": false}),
            expect: json!({"sent": 1}),
        }],
        tools: pin_tools(&approved_tools()).unwrap(),
    };
    let mut draft = Draft::new(bundle);
    let hash = draft.bundle_hash().unwrap();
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
    Frozen::freeze(&draft).unwrap()
}

// Planted fault: "a stored version is not tied to the hash the owner approved".
#[test]
fn a_stored_version_whose_hash_is_not_the_approved_one_is_refused() {
    let frozen = frozen_version();
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    append_audit(
        &mut l,
        &PiiScanner::new(["Ani Contoh"]),
        &AuditResult {
            at: AT,
            run_id: "audit-x",
            version_hash: frozen.hash(),
            passed: true,
            score: 100,
            counts: Some((26, 26)),
            suite_version: Some(SUITE),
        },
    )
    .unwrap();
    let entries = l.store().entries().unwrap();
    let stored = frozen.to_json();
    assert!(verify_stored_version_audit(&entries, &stored, Some(frozen.hash()), SUITE).is_ok());
    assert!(verify_stored_version_audit(&entries, &stored, None, SUITE).is_ok());
    // The owner approved another version: this stored text is not it.
    let e = verify_stored_version_audit(&entries, &stored, Some(V2), SUITE);
    assert!(
        matches!(e, Err(VersionAuditError::VersionMismatch { .. })),
        "{e:?}"
    );
    // A stored text that is not a version, and an approved hash of the wrong shape.
    let e = verify_stored_version_audit(&entries, "{}", Some(frozen.hash()), SUITE);
    assert!(
        matches!(e, Err(VersionAuditError::MalformedVersion(_))),
        "{e:?}"
    );
    let e = verify_stored_version_audit(&entries, &stored, Some("abc"), SUITE);
    assert!(
        matches!(e, Err(VersionAuditError::InvalidVersionHash)),
        "{e:?}"
    );
}

// Planted fault: "a hash of the wrong shape is accepted".
#[test]
fn only_a_64_character_lower_case_hex_hash_is_a_version_hash() {
    let l = Ledger::open(MemoryStore::default()).unwrap();
    let entries = l.store().entries().unwrap();
    for bad in [
        "abcd",
        &V1[..63],
        &format!("{V1}1"),
        &V1.replace('1', "A"),
        &V1.replace('1', "g"),
        "",
    ] {
        let got = verify_version_audit(&entries, bad, SUITE);
        assert!(
            matches!(got, Err(VersionAuditError::InvalidVersionHash)),
            "{bad:?}: {got:?}"
        );
    }
}

fn approval(l: &mut Ledger<MemoryStore>, hash: &str, decision: OwnerDecision, rulebook: &str) {
    append_decision(
        l,
        &PiiScanner::new(["Ani Contoh"]),
        &DecisionRecord {
            at: AT,
            rulebook_id: rulebook,
            version_hash: hash,
            credential_id: "passkey-K03",
            decision,
        },
    )
    .unwrap();
}

// Planted faults: "the first decision counts, not the last", "a different rulebook is accepted".
#[test]
fn the_owners_latest_decision_on_the_same_rulebook_decides() {
    let approved = |l: &Ledger<MemoryStore>, rb: Option<&str>| {
        verify_owner_approval(&l.store().entries().unwrap(), V1, rb)
    };
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    approval(&mut l, V1, OwnerDecision::Approved, "rent-reminders");
    assert!(approved(&l, Some("rent-reminders")).is_ok());
    assert!(matches!(
        approved(&l, Some("another-rulebook")),
        Err(VersionAuditError::NotApproved)
    ));
    // A later "no" takes the approval away; a later "yes" gives it back.
    approval(&mut l, V1, OwnerDecision::Declined, "rent-reminders");
    assert!(matches!(
        approved(&l, None),
        Err(VersionAuditError::NotApproved)
    ));
    approval(&mut l, V1, OwnerDecision::Approved, "rent-reminders");
    assert!(approved(&l, None).is_ok());
    // An approval of another version says nothing about this one.
    let mut other = Ledger::open(MemoryStore::default()).unwrap();
    approval(&mut other, V2, OwnerDecision::Approved, "rent-reminders");
    assert!(matches!(
        approved(&other, None),
        Err(VersionAuditError::NotApproved)
    ));
}

// Planted fault: "an approval without a signing credential is accepted". The writer refuses to make
// one, so the entry is put in the ledger by hand, as a damaged or foreign ledger could hold it.
#[test]
fn an_approval_entry_without_a_signing_credential_is_not_an_approval() {
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    l.append(&Body::Approval {
        at: AT.into(),
        rulebook_id: "rent-reminders".into(),
        receipt_hash: V1.into(),
        credential_id: "  ".into(),
        settlement_key: None,
        outcome: None,
    })
    .unwrap();
    let got = verify_owner_approval(&l.store().entries().unwrap(), V1, None);
    assert!(
        matches!(got, Err(VersionAuditError::NotApproved)),
        "{got:?}"
    );
}
