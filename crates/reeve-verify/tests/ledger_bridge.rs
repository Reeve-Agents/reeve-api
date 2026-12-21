//! T-VF-811 and T-VF-814: audit receipts and owner decisions in the hash-chained ledger.
//!
//! Every value here is invented. To rewrite the fixture after a deliberate change:
//! `REEVE_UPDATE_FIXTURES=1 cargo test -p reeve-verify --test ledger_bridge`. The TypeScript verifier
//! and the `verify-ledger` command check the same file.

use reeve_receipts::{read_entries, sha256_hex, verify, Entry, Ledger, MemoryStore, PiiScanner};
use reeve_verify::{
    append_audit, append_decision, audit_of, decision_of, decisions_for, AuditResult, BridgeError,
    DecisionRecord, OwnerDecision,
};
use serde_json::Value;
use std::path::PathBuf;

fn version(n: u32) -> String {
    sha256_hex(format!("version-{n}").as_bytes())
}

fn at(n: u32) -> String {
    format!("2026-12-01T09:{n:02}:00.000Z")
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn audit<'a>(t: &'a str, run: &'a str, v: &'a str, passed: bool, score: u8) -> AuditResult<'a> {
    AuditResult {
        at: t,
        run_id: run,
        version_hash: v,
        passed,
        score,
        counts: None,
        suite_version: None,
    }
}

fn decision<'a>(t: &'a str, v: &'a str, d: OwnerDecision) -> DecisionRecord<'a> {
    DecisionRecord {
        at: t,
        rulebook_id: "invoice-reminders",
        version_hash: v,
        credential_id: "cred-demo-01",
        decision: d,
    }
}

/// Three versions of one rulebook: the owner asks for a change, then approves; another is declined.
fn build() -> Vec<Entry> {
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    let s = scanner();
    let (v1, v2, v3) = (version(1), version(2), version(3));
    let times: Vec<String> = (0..6).map(at).collect();
    append_audit(&mut l, &s, &audit(&times[0], "run-001", &v1, true, 91)).unwrap();
    append_decision(
        &mut l,
        &s,
        &decision(&times[1], &v1, OwnerDecision::ChangeRequested),
    )
    .unwrap();
    append_audit(&mut l, &s, &audit(&times[2], "run-002", &v2, true, 97)).unwrap();
    append_decision(
        &mut l,
        &s,
        &decision(&times[3], &v2, OwnerDecision::Approved),
    )
    .unwrap();
    append_audit(&mut l, &s, &audit(&times[4], "run-003", &v3, false, 40)).unwrap();
    append_decision(
        &mut l,
        &s,
        &decision(&times[5], &v3, OwnerDecision::Declined),
    )
    .unwrap();
    l.store().stored.clone()
}

fn text(entries: &[Entry]) -> String {
    entries.iter().map(|e| e.line().unwrap() + "\n").collect()
}

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/06-design/rnd/fixtures/receipt-owner-decisions.jsonl")
}

fn str_of<'a>(e: &'a Entry, key: &str) -> Option<&'a str> {
    e.fields().get(key).and_then(Value::as_str)
}

#[test]
fn the_audit_receipt_has_hash_score_and_position_and_links_to_the_entry_before() {
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    let s = scanner();
    let v = version(1);
    let first = append_audit(&mut l, &s, &audit(&at(0), "run-001", &v, true, 91)).unwrap();
    assert_eq!(first.prev(), Some("genesis"));
    let second = append_audit(
        &mut l,
        &s,
        &audit(&at(1), "run-002", &version(2), false, 40),
    )
    .unwrap();
    assert_eq!(second.prev(), first.entry_hash());
    assert_eq!(str_of(&first, "kind"), Some("receipt"));
    assert_eq!(str_of(&first, "receipt_hash"), Some(v.as_str()));
    assert_eq!(str_of(&first, "verdict"), Some("pass"));
    assert_eq!(str_of(&first, "position"), Some("Auditor"));
    assert_eq!(first.fields().get("score"), Some(&Value::from(91)));
    assert_eq!(str_of(&second, "verdict"), Some("fail"));
    assert_eq!(audit_of(&first), Some((v.as_str(), true, Some(91))));
    assert_eq!(
        audit_of(&second),
        Some((version(2).as_str(), false, Some(40)))
    );
    assert_eq!(verify(&l.store().stored), Ok(()));
}

#[test]
fn every_owner_outcome_leaves_a_receipt_for_the_version() {
    let entries = build();
    assert_eq!(entries.len(), 6);
    let got: Vec<_> = entries.iter().filter_map(decision_of).collect();
    assert_eq!(
        got,
        vec![
            (version(1).as_str(), OwnerDecision::ChangeRequested),
            (version(2).as_str(), OwnerDecision::Approved),
            (version(3).as_str(), OwnerDecision::Declined),
        ]
    );
    // Each decision is attributed to the passkey and sits right after its audit.
    for i in [1, 3, 5] {
        assert_eq!(str_of(&entries[i], "credential_id"), Some("cred-demo-01"));
        assert_eq!(entries[i].prev(), entries[i - 1].entry_hash());
        assert_eq!(
            str_of(&entries[i], "receipt_hash"),
            str_of(&entries[i - 1], "receipt_hash")
        );
    }
    assert_eq!(
        decisions_for(&entries, &version(2)),
        vec![(3, OwnerDecision::Approved)]
    );
    assert_eq!(verify(&entries), Ok(()));
}

#[test]
fn an_approval_is_written_without_an_outcome_and_the_other_two_say_what_they_are() {
    let entries = build();
    assert!(!entries[3].fields().contains_key("outcome"));
    assert_eq!(str_of(&entries[1], "outcome"), Some("change_requested"));
    assert_eq!(str_of(&entries[5], "outcome"), Some("declined"));
}

#[test]
fn an_outcome_this_code_does_not_know_is_never_read_as_an_approval() {
    let mut entries = build();
    entries[3]
        .fields_mut()
        .insert("outcome".into(), Value::from("something_new"));
    assert_eq!(decision_of(&entries[3]), None);
    // An audit receipt is not a decision, and a decision is not an audit.
    assert_eq!(decision_of(&entries[0]), None);
    assert_eq!(audit_of(&entries[1]), None);
}

#[test]
fn one_changed_byte_breaks_the_chain_at_that_entry() {
    let good = build();
    for (i, entry) in good.iter().enumerate() {
        for key in ["receipt_hash", "at", "credential_id", "score", "outcome"] {
            let Some(old) = entry.fields().get(key).cloned() else {
                continue;
            };
            let mut bad = good.clone();
            let new = match &old {
                Value::String(s) => Value::from(format!("{s}x")),
                Value::Number(n) => Value::from(n.as_i64().unwrap() + 1),
                _ => unreachable!(),
            };
            bad[i].fields_mut().insert(key.into(), new);
            let err = verify(&bad).unwrap_err();
            assert_eq!(err.seq, Some(i as i64), "{key} in entry {i}");
        }
    }
}

#[test]
fn a_bad_record_stores_nothing() {
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    let s = scanner();
    let v = version(1);
    assert!(matches!(
        append_audit(
            &mut l,
            &s,
            &audit(&at(0), "run-001", "not-a-hash", true, 90)
        ),
        Err(BridgeError::Invalid(_))
    ));
    assert!(matches!(
        append_audit(&mut l, &s, &audit(&at(0), "run-001", &v, true, 101)),
        Err(BridgeError::Invalid(_))
    ));
    assert!(matches!(
        append_audit(&mut l, &s, &audit(&at(0), "", &v, true, 90)),
        Err(BridgeError::Invalid(_))
    ));
    let t = at(1);
    let mut no_key = decision(&t, &v, OwnerDecision::Approved);
    no_key.credential_id = " ";
    assert!(matches!(
        append_decision(&mut l, &s, &no_key),
        Err(BridgeError::Invalid(_))
    ));
    assert!(l.store().stored.is_empty());
}

#[test]
fn personal_data_in_a_record_is_held_back_before_it_is_stored() {
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    let s = scanner();
    let v = version(1);
    let t = at(1);
    let mut d = decision(&t, &v, OwnerDecision::Declined);
    d.rulebook_id = "reminder for Ani Contoh";
    let err = append_decision(&mut l, &s, &d).unwrap_err();
    assert!(matches!(err, BridgeError::Guard(_)));
    assert!(err.owner_message().contains("personal details"));
    assert!(l.store().stored.is_empty());
}

#[test]
fn the_fixture_matches_and_verifies_from_disk() {
    let entries = build();
    let path = fixture();
    if std::env::var("REEVE_UPDATE_FIXTURES").is_ok() {
        std::fs::write(&path, text(&entries)).unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        text(&entries),
        "fixture differs: rerun with REEVE_UPDATE_FIXTURES=1 if the change is deliberate"
    );
    assert_eq!(verify(&read_entries(&path).unwrap()), Ok(()));
}

#[test]
fn raw_counts_are_saved_next_to_the_score_and_read_back() {
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    let s = scanner();
    let v = version(1);
    let t = at(0);
    let mut r = audit(&t, "run-001", &v, true, 100);
    r.counts = Some((250, 250));
    let e = append_audit(&mut l, &s, &r).unwrap();
    assert_eq!(e.fields().get("planted"), Some(&Value::from(250)));
    assert_eq!(e.fields().get("caught"), Some(&Value::from(250)));
    assert_eq!(reeve_verify::audit_counts_of(&e), Some((250, 250)));
    assert_eq!(verify(&l.store().stored), Ok(()));
}

#[test]
fn receipt_without_counts_has_no_count_fields_and_reads_none() {
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    let e = append_audit(
        &mut l,
        &scanner(),
        &audit(&at(0), "run-001", &version(1), true, 91),
    )
    .unwrap();
    assert_eq!(e.fields().get("planted"), None);
    assert_eq!(e.fields().get("caught"), None);
    assert_eq!(reeve_verify::audit_counts_of(&e), None);
}

#[test]
fn caught_above_planted_is_refused() {
    let mut l = Ledger::open(MemoryStore::default()).unwrap();
    let (t, v) = (at(0), version(1));
    let mut r = audit(&t, "run-001", &v, true, 100);
    r.counts = Some((3, 4));
    assert!(matches!(
        append_audit(&mut l, &scanner(), &r),
        Err(BridgeError::Invalid(_))
    ));
    assert!(l.store().stored.is_empty());
}

#[test]
fn counts_are_not_read_from_a_receipt_that_is_not_an_audit() {
    let entries = build();
    for e in &entries {
        if audit_of(e).is_none() {
            assert_eq!(reeve_verify::audit_counts_of(e), None);
        }
    }
}
