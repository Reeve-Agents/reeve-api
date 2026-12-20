//! T-VF-809, T-AG-810, T-AG-811 and T-VF-812: the failed-audit loop.
//!
//! Every value here is invented. The Auditor and the Builder are mocks; nothing calls a model.

use reeve_receipts::{sha256_hex, verify, Ledger, MemoryStore, PiiScanner};
use reeve_verify::plant::{defects, sample_fixture};
use reeve_verify::Risk;
use reeve_verify::{
    complete, drive, jargon_in, leaks, AuditSummary, AuditorPort, Builder, Config, DecisionRecord,
    Feedback, Lang, Next, OwnerDecision, Request, RunInfo, Status, Stop, TransitionError,
    MAX_ROUNDS,
};
use serde_json::{json, Value};

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).unwrap()
}

fn hash(n: u32) -> String {
    sha256_hex(format!("version-{n}").as_bytes())
}

fn good() -> AuditSummary {
    AuditSummary {
        planted: 26,
        caught: 26,
        problems: vec![],
    }
}

fn bad() -> AuditSummary {
    AuditSummary {
        planted: 26,
        caught: 24,
        problems: vec![
            Risk::WrongDateOrLimit,
            Risk::WrongWording,
            Risk::WrongDateOrLimit,
        ],
    }
}

fn approval<'a>(v: &'a str, d: OwnerDecision, cred: &'a str) -> DecisionRecord<'a> {
    DecisionRecord {
        at: "2026-12-01T10:00:00.000Z",
        rulebook_id: "invoice-reminders",
        version_hash: v,
        credential_id: cred,
        decision: d,
    }
}

/// A Builder that makes a new version each time and keeps what it was told.
#[derive(Default)]
struct MockBuilder {
    builds: u32,
    told: Vec<Value>,
}

impl Builder for MockBuilder {
    fn build(&mut self, feedback: Option<&Feedback>) -> String {
        self.builds += 1;
        if let Some(f) = feedback {
            self.told.push(f.to_value());
        }
        hash(self.builds)
    }
}

/// An Auditor that gives the planned results in order, then the last one forever.
struct MockAuditor {
    plan: Vec<AuditSummary>,
    audits: u32,
}

impl MockAuditor {
    fn new(plan: Vec<AuditSummary>) -> MockAuditor {
        MockAuditor { plan, audits: 0 }
    }
}

impl AuditorPort for MockAuditor {
    fn audit(&mut self, _version_hash: &str) -> AuditSummary {
        let i = (self.audits as usize).min(self.plan.len() - 1);
        self.audits += 1;
        self.plan[i].clone()
    }
}

fn config(withheld: Vec<String>) -> Config<'static> {
    Config {
        at: "2026-12-01T09:00:00.000Z",
        run_id: "run-001",
        lang: Lang::English,
        withheld,
    }
}

/// Everything the Auditor keeps from the Builder: planted-defect ids and fixture values.
fn withheld() -> Vec<String> {
    let mut w: Vec<String> = defects().iter().map(|d| d.op.to_string()).collect();
    for item in sample_fixture().items {
        w.push(item.id);
        w.push(item.name);
    }
    w
}

// ---------- T-VF-809: no audit ends silently ----------

#[test]
fn a_pass_gives_a_verdict_and_a_receipt() {
    let mut l = ledger();
    let v = hash(1);
    let run = RunInfo {
        at: "2026-12-01T09:00:00.000Z",
        run_id: "run-001",
        version_hash: &v,
    };
    let done = complete(&mut l, &scanner(), &run, &good(), Lang::English);
    assert!(done.passed());
    assert!(!done.lines().is_empty());
    assert!(done.receipt().is_some());
    assert_eq!(l.store().stored.len(), 1);
    verify(&l.store().stored).unwrap();
}

#[test]
fn a_fail_gives_a_verdict_and_a_receipt_too() {
    let mut l = ledger();
    let v = hash(1);
    let run = RunInfo {
        at: "2026-12-01T09:00:00.000Z",
        run_id: "run-001",
        version_hash: &v,
    };
    let done = complete(&mut l, &scanner(), &run, &bad(), Lang::English);
    assert!(!done.passed());
    assert!(!done.lines().is_empty());
    assert!(done.saved());
    verify(&l.store().stored).unwrap();
}

#[test]
fn an_audit_with_nothing_planted_still_gets_both() {
    let mut l = ledger();
    let v = hash(1);
    let run = RunInfo {
        at: "2026-12-01T09:00:00.000Z",
        run_id: "run-001",
        version_hash: &v,
    };
    let empty = AuditSummary {
        planted: 0,
        caught: 0,
        problems: vec![],
    };
    let done = complete(&mut l, &scanner(), &run, &empty, Lang::Indonesian);
    assert!(!done.passed());
    assert!(!done.lines().is_empty());
    assert!(done.saved());
}

#[test]
fn verdict_lines_are_plain_in_both_languages() {
    for lang in [Lang::English, Lang::Indonesian] {
        for summary in [good(), bad()] {
            let mut l = ledger();
            let v = hash(1);
            let run = RunInfo {
                at: "2026-12-01T09:00:00.000Z",
                run_id: "run-001",
                version_hash: &v,
            };
            let done = complete(&mut l, &scanner(), &run, &summary, lang);
            for line in done.lines() {
                assert_eq!(jargon_in(line), None, "jargon in: {line}");
            }
        }
    }
}

#[test]
fn an_unsaved_receipt_is_never_a_pass() {
    let mut l = Ledger::open(MemoryStore {
        fail_writes: true,
        ..MemoryStore::default()
    })
    .unwrap();
    let v = hash(1);
    let run = RunInfo {
        at: "2026-12-01T09:00:00.000Z",
        run_id: "run-001",
        version_hash: &v,
    };
    let done = complete(&mut l, &scanner(), &run, &good(), Lang::English);
    assert!(!done.passed(), "a pass nobody can prove must not count");
    assert!(!done.saved());
    assert!(done.lines().iter().any(|l| l.contains("could not save")));
    // The owner still gets a verdict.
    assert!(done.lines().len() > 1);
}

#[test]
fn consecutive_receipts_chain() {
    let mut l = ledger();
    for n in 1..=3 {
        let v = hash(n);
        let id = format!("run-{n}");
        let run = RunInfo {
            at: "2026-12-01T09:00:00.000Z",
            run_id: &id,
            version_hash: &v,
        };
        assert!(complete(&mut l, &scanner(), &run, &bad(), Lang::English).saved());
    }
    assert_eq!(l.store().stored.len(), 3);
    verify(&l.store().stored).unwrap();
}

// ---------- T-AG-810: the state machine ----------

#[test]
fn draft_audit_failed_audit_draft() {
    let mut r = Request::new();
    assert_eq!(r.status(), Status::Draft);
    r.start_audit(&hash(1)).unwrap();
    assert_eq!(r.status(), Status::Audit);
    assert_eq!(r.finish_audit(false).unwrap(), Status::FailedAudit);
    assert_eq!(r.after_failure().unwrap(), Next::Repair { round: 2 });
    assert_eq!(r.status(), Status::Draft);
}

#[test]
fn status_names_match_the_plan() {
    assert_eq!(Status::Draft.name(), "Draft");
    assert_eq!(Status::Audit.name(), "AUDIT");
    assert_eq!(Status::FailedAudit.name(), "FAILED AUDIT");
}

#[test]
fn moves_out_of_order_are_refused() {
    let mut r = Request::new();
    assert!(matches!(
        r.finish_audit(true),
        Err(TransitionError::WrongStatus { .. })
    ));
    assert!(matches!(
        r.after_failure(),
        Err(TransitionError::WrongStatus { .. })
    ));
    r.start_audit(&hash(1)).unwrap();
    assert!(matches!(
        r.start_audit(&hash(2)),
        Err(TransitionError::WrongStatus { .. })
    ));
    assert!(matches!(
        r.after_failure(),
        Err(TransitionError::WrongStatus { .. })
    ));
    assert_eq!(r.status(), Status::Audit);
    assert_eq!(r.rounds(), 1);
}

#[test]
fn a_failed_audit_cannot_go_live() {
    let mut r = Request::new();
    let v = hash(1);
    r.start_audit(&v).unwrap();
    r.finish_audit(false).unwrap();
    let ok = approval(&v, OwnerDecision::Approved, "cred-demo-01");
    assert!(matches!(
        r.activate(&ok),
        Err(TransitionError::WrongStatus { .. })
    ));
    assert_ne!(r.status(), Status::Active);
}

#[test]
fn a_pass_alone_does_not_activate() {
    let mut r = Request::new();
    let v = hash(1);
    r.start_audit(&v).unwrap();
    r.finish_audit(true).unwrap();
    assert_eq!(r.status(), Status::Passed);
    for bad_approval in [
        approval(&v, OwnerDecision::Declined, "cred-demo-01"),
        approval(&v, OwnerDecision::ChangeRequested, "cred-demo-01"),
        approval(&v, OwnerDecision::Approved, "  "),
        approval(&hash(2), OwnerDecision::Approved, "cred-demo-01"),
    ] {
        assert_eq!(r.activate(&bad_approval), Err(TransitionError::NotApproved));
        assert_eq!(r.status(), Status::Passed);
    }
    r.activate(&approval(&v, OwnerDecision::Approved, "cred-demo-01"))
        .unwrap();
    assert_eq!(r.status(), Status::Active);
}

#[test]
fn the_owner_cannot_approve_a_version_that_was_not_audited() {
    let mut r = Request::new();
    r.start_audit(&hash(1)).unwrap();
    r.finish_audit(false).unwrap();
    r.after_failure().unwrap();
    r.start_audit(&hash(2)).unwrap();
    r.finish_audit(true).unwrap();
    // Approving the first (failed) version does not activate the second.
    let first = hash(1);
    let old = approval(&first, OwnerDecision::Approved, "cred-demo-01");
    assert_eq!(r.activate(&old), Err(TransitionError::NotApproved));
}

// ---------- T-AG-811: three rounds ----------

#[test]
fn the_cap_is_three() {
    assert_eq!(MAX_ROUNDS, 3);
}

#[test]
fn the_third_failure_goes_to_the_owner() {
    let mut r = Request::new();
    for round in 1..=3u32 {
        r.start_audit(&hash(round)).unwrap();
        r.finish_audit(false).unwrap();
        let next = r.after_failure().unwrap();
        if round < 3 {
            assert_eq!(next, Next::Repair { round: round + 1 });
        } else {
            assert_eq!(next, Next::OwnerDecision);
        }
    }
    assert_eq!(r.status(), Status::OwnerDecision);
    assert!(r.start_audit(&hash(4)).is_err(), "no 4th automated round");
    assert_eq!(r.rounds(), 3);
}

#[test]
fn an_always_failing_auditor_stops_at_exactly_three_rounds() {
    let mut l = ledger();
    let mut b = MockBuilder::default();
    let mut a = MockAuditor::new(vec![bad()]);
    let out = drive(&mut l, &scanner(), &mut b, &mut a, &config(withheld()));
    assert_eq!(out.stop, Stop::OwnerDecision);
    assert_eq!(out.status, Status::OwnerDecision);
    assert_eq!(out.rounds, 3);
    assert_eq!(b.builds, 3, "no 4th build");
    assert_eq!(a.audits, 3);
    assert_eq!(out.reports.len(), 3);
    assert!(out.reports.iter().all(|r| r.saved() && !r.passed()));
    assert_eq!(l.store().stored.len(), 3);
    verify(&l.store().stored).unwrap();
    // The Builder was told twice: before round 2 and before round 3.
    assert_eq!(b.told.len(), 2);
    assert_eq!(out.feedback_sent.len(), 2);
}

#[test]
fn the_owner_is_told_in_plain_words_when_the_cap_is_reached() {
    for lang in [Lang::English, Lang::Indonesian] {
        for stop in [
            Stop::Passed,
            Stop::OwnerDecision,
            Stop::NotSaved,
            Stop::FeedbackBlocked,
        ] {
            let line = stop.owner_line(lang);
            assert!(!line.is_empty());
            assert_eq!(jargon_in(line), None, "jargon in: {line}");
        }
    }
}

#[test]
fn fail_fail_pass_stops_after_three_without_the_owner_decision() {
    let mut l = ledger();
    let mut b = MockBuilder::default();
    let mut a = MockAuditor::new(vec![bad(), bad(), good()]);
    let out = drive(&mut l, &scanner(), &mut b, &mut a, &config(withheld()));
    assert_eq!(out.stop, Stop::Passed);
    assert_eq!(out.status, Status::Passed);
    assert_eq!(out.rounds, 3);
    assert_eq!(b.builds, 3);
    assert!(out.reports.last().unwrap().passed());
    verify(&l.store().stored).unwrap();
}

#[test]
fn a_first_pass_needs_no_repair() {
    let mut l = ledger();
    let mut b = MockBuilder::default();
    let mut a = MockAuditor::new(vec![good()]);
    let out = drive(&mut l, &scanner(), &mut b, &mut a, &config(withheld()));
    assert_eq!(out.stop, Stop::Passed);
    assert_eq!(out.rounds, 1);
    assert!(b.told.is_empty());
    assert!(out.feedback_sent.is_empty());
}

#[test]
fn a_ledger_that_cannot_save_stops_the_loop() {
    let mut l = Ledger::open(MemoryStore {
        fail_writes: true,
        ..MemoryStore::default()
    })
    .unwrap();
    let mut b = MockBuilder::default();
    let mut a = MockAuditor::new(vec![good()]);
    let out = drive(&mut l, &scanner(), &mut b, &mut a, &config(withheld()));
    assert_eq!(out.stop, Stop::NotSaved);
    assert_eq!(out.status, Status::Audit, "nothing moved on");
    assert_eq!(b.builds, 1);
    assert!(!out.reports[0].passed());
}

#[test]
fn each_round_has_its_own_receipt_run_id() {
    let mut l = ledger();
    let mut b = MockBuilder::default();
    let mut a = MockAuditor::new(vec![bad()]);
    drive(&mut l, &scanner(), &mut b, &mut a, &config(withheld()));
    let text = format!("{:?}", l.store().stored);
    for n in 1..=3 {
        assert!(text.contains(&format!("run-001-r{n}")), "missing round {n}");
    }
}

// ---------- T-VF-812: the Builder never sees the Auditor's secrets ----------

#[test]
fn feedback_names_the_failed_business_checks() {
    let f = Feedback::from_summary(&bad(), 2);
    assert_eq!(f.round(), 2);
    let names: Vec<&str> = f.problems().iter().map(|p| p.check.as_str()).collect();
    assert_eq!(
        names,
        vec!["WrongDateOrLimit", "WrongWording"],
        "each once, in order"
    );
    let v = f.to_value();
    assert_eq!(v["round"], json!(2));
    assert_eq!(v["failed"].as_array().unwrap().len(), 2);
}

#[test]
fn a_failure_with_no_known_risk_still_tells_the_builder_something() {
    let s = AuditSummary {
        planted: 26,
        caught: 20,
        problems: vec![],
    };
    let f = Feedback::from_summary(&s, 2);
    assert_eq!(f.problems().len(), 1);
    assert_eq!(f.problems()[0].check, "Unexplained");
}

#[test]
fn what_the_builder_receives_holds_no_planted_defect_and_no_test_input() {
    let mut l = ledger();
    let mut b = MockBuilder::default();
    // The risks cover several classes, so most of the vocabulary is exercised.
    let all_risks = AuditSummary {
        planted: 26,
        caught: 10,
        problems: vec![
            Risk::WrongDateOrLimit,
            Risk::WrongDecision,
            Risk::BrokenPolicy,
            Risk::WrongConnection,
            Risk::WrongWording,
            Risk::WrongTiming,
            Risk::MissingStep,
        ],
    };
    let mut a = MockAuditor::new(vec![all_risks]);
    let out = drive(&mut l, &scanner(), &mut b, &mut a, &config(withheld()));
    assert_eq!(out.stop, Stop::OwnerDecision);
    assert!(!b.told.is_empty());
    for payload in &b.told {
        let text = payload.to_string().to_lowercase();
        for op in defects().iter().map(|d| d.op) {
            assert!(!text.contains(op), "planted defect id in feedback: {op}");
        }
        for item in sample_fixture().items {
            assert!(
                !text.contains(&item.id.to_lowercase()),
                "fixture id in feedback"
            );
            assert!(
                !text.contains(&item.name.to_lowercase()),
                "fixture name in feedback"
            );
        }
        for word in ["mutant", "mutation", "seed", "planted", "fixture"] {
            assert!(!text.contains(word), "{word} in feedback");
        }
    }
}

#[test]
fn feedback_has_only_the_agreed_fields() {
    let v = Feedback::from_summary(&bad(), 2).to_value();
    let mut keys: Vec<&String> = v.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, vec!["failed", "round"]);
    for p in v["failed"].as_array().unwrap() {
        let mut k: Vec<&String> = p.as_object().unwrap().keys().collect();
        k.sort();
        assert_eq!(k, vec!["check", "what"]);
    }
}

#[test]
fn the_scan_finds_withheld_values_anywhere_in_a_payload() {
    let w = vec!["threshold_up".to_string(), "Item Contoh 7".to_string()];
    let clean = json!({"round": 2, "failed": [{"check": "WrongAmount", "what": "x"}]});
    assert!(leaks(&clean, &w).is_empty());
    let in_value = json!({"failed": [{"what": "see THRESHOLD_UP here"}]});
    assert_eq!(leaks(&in_value, &w), vec!["threshold_up".to_string()]);
    let in_key = json!({"item contoh 7": 1});
    assert_eq!(leaks(&in_key, &w), vec!["Item Contoh 7".to_string()]);
    let nested = json!({"a": [[{"b": "Item Contoh 7"}]]});
    assert_eq!(leaks(&nested, &w).len(), 1);
    // An empty withheld value never matches everything.
    assert!(leaks(&clean, &["".to_string(), "  ".to_string()]).is_empty());
}

#[test]
fn a_leak_blocks_the_repair() {
    let mut l = ledger();
    let mut b = MockBuilder::default();
    let mut a = MockAuditor::new(vec![bad()]);
    // Pretend a business sentence happens to hold a withheld value.
    let cfg = config(vec!["wrongdateorlimit".to_string()]);
    let out = drive(&mut l, &scanner(), &mut b, &mut a, &cfg);
    assert_eq!(out.stop, Stop::FeedbackBlocked);
    assert_eq!(b.builds, 1, "the Builder was never sent back");
    assert!(b.told.is_empty());
    assert!(out.feedback_sent.is_empty());
    assert_eq!(out.reports.len(), 1);
}

#[test]
fn the_receipt_saves_the_raw_catch_count() {
    let mut l = ledger();
    let v = hash(1);
    let run = RunInfo {
        at: "2026-12-01T09:00:00.000Z",
        run_id: "run-001",
        version_hash: &v,
    };
    let done = complete(&mut l, &scanner(), &run, &bad(), Lang::English);
    assert!(done.saved());
    assert_eq!(
        reeve_verify::audit_counts_of(&l.store().stored[0]),
        Some((26, 24))
    );
}
