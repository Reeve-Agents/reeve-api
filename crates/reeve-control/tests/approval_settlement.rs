use reeve_connectors::{approved_tools, pin_tools};
use reeve_control::approval_hold::{ApprovalHolds, HoldState};
use reeve_control::approval_settlement::Settlements;
use reeve_receipts::{verify, FileStore, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::plant::{sample_fixture, sample_recipe};
use reeve_verify::{
    audit_version, Attachments, Bundle, CheckSet, Draft, Frozen, OwnerDecision, SimulationSummary,
    TestEntry, TestSummary,
};
use std::sync::Arc;

const SUITE: &str = "suite-v1";
const OLD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const NEW: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const TIME: u64 = 1_800_000_000;
fn scanner() -> PiiScanner {
    PiiScanner::default()
}
fn frozen_version(code: &str) -> Frozen {
    let bundle = Bundle {
        recipe: serde_json::to_value(sample_recipe()).unwrap(),
        code: code.into(),
        tests: vec![TestEntry {
            id: "t-a".into(),
            rule: "Remind from 3 days late".into(),
            input: serde_json::json!({"days_late": 4, "paid": false}),
            expect: serde_json::json!({"sent": 1}),
        }],
        tools: pin_tools(&approved_tools()).unwrap(),
    };
    let mut draft = Draft::new(bundle);
    let h = draft.bundle_hash().unwrap();
    draft.attach(Attachments::new(
        &h,
        TestSummary {
            total: 1,
            passed: 1,
            failed: 0,
        },
        SimulationSummary {
            runs: 5,
            passed: 5,
            failed: 0,
            note: "5 invented records".into(),
        },
        "2026-12-21T08:00:00.000Z",
    ));
    Frozen::freeze(&draft).unwrap()
}
fn audited_ledger<S: Store>(store: S, frozen: &Frozen) -> Ledger<S> {
    let mut ledger = Ledger::open(store).unwrap();
    let suite = CheckSet::recorded(
        &sample_recipe(),
        vec![("the reminder run".into(), sample_fixture())],
    );
    audit_version(
        &mut ledger,
        &scanner(),
        frozen,
        &suite,
        SUITE,
        "2026-12-21T08:01:00Z",
        "r1",
    )
    .unwrap();
    ledger
}
fn mem() -> Settlements<MemoryStore> {
    Settlements::open(
        ApprovalHolds::in_memory(),
        Ledger::open(MemoryStore::default()).unwrap(),
    )
    .unwrap()
}

#[test]
fn concurrent_answers_settle_once_and_record_refusal() {
    let frozen = frozen_version("fn remind(items) { /* v1 */ }");
    let stored = frozen.to_json();
    let service = Arc::new(
        Settlements::open(
            ApprovalHolds::in_memory(),
            audited_ledger(MemoryStore::default(), &frozen),
        )
        .unwrap(),
    );
    service.hold("invoice", frozen.hash(), TIME).unwrap();
    let threads: Vec<_> = (0..2)
        .map(|_| {
            let s = service.clone();
            let h = frozen.hash().to_string();
            std::thread::spawn(move || {
                s.answer(
                    &scanner(),
                    &h,
                    "test-passkey",
                    TIME + 1,
                    OwnerDecision::Approved,
                )
                .is_ok()
            })
        })
        .collect();
    assert_eq!(
        threads
            .into_iter()
            .map(|t| t.join().unwrap())
            .filter(|v| *v)
            .count(),
        1
    );
    assert!(service.may_run(&stored, frozen.hash(), SUITE, Some(TIME + 2)));
    assert!(!service.may_run(&stored, frozen.hash(), "suite-v2", Some(TIME + 2)));
    assert!(!service.may_run(&stored, frozen.hash(), SUITE, None));
    let (_, ledger) = Arc::try_unwrap(service).ok().unwrap().into_parts().unwrap();
    let entries = ledger.store().entries().unwrap();
    verify(&entries).unwrap();
    assert_eq!(
        entries
            .iter()
            .filter(|e| e.fields().get("settlement_key").is_some())
            .count(),
        1
    );
    assert_eq!(
        entries
            .iter()
            .filter(
                |e| e.fields().get("reason").and_then(|v| v.as_str()) == Some("approval_not_open")
            )
            .count(),
        1
    );
}

#[test]
fn edited_version_refuses_old_and_change_or_decline_never_activate() {
    for decision in [OwnerDecision::Declined, OwnerDecision::ChangeRequested] {
        let service = mem();
        service.hold("invoice", OLD, TIME).unwrap();
        service.hold("invoice", NEW, TIME + 1).unwrap();
        assert!(service
            .answer(
                &scanner(),
                OLD,
                "test-passkey",
                TIME + 2,
                OwnerDecision::Approved
            )
            .is_err());
        service
            .answer(&scanner(), NEW, "test-passkey", TIME + 3, decision)
            .unwrap();
        assert!(!service.may_run("", OLD, SUITE, Some(TIME + 4)));
        assert!(!service.may_run("", NEW, SUITE, Some(TIME + 4)));
        let (holds, ledger) = service.into_parts().unwrap();
        assert_eq!(holds.get(OLD).unwrap().state, HoldState::Replaced);
        assert_eq!(
            holds.get(NEW).unwrap().state,
            if decision == OwnerDecision::Declined {
                HoldState::Declined
            } else {
                HoldState::ChangeRequested
            }
        );
        assert_eq!(
            ledger
                .store()
                .entries()
                .unwrap()
                .iter()
                .filter(|e| e.fields().get("settlement_key").is_some())
                .count(),
            1
        );
    }
}

#[test]
fn restart_reconciles_a_receipt_when_cache_save_failed() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("reeve-settlement-{unique}"));
    std::fs::create_dir(&dir).unwrap();
    let holds_path = dir.join("holds.json");
    let ledger_path = dir.join("ledger.jsonl");
    let frozen = frozen_version("fn remind(items) { /* v1 */ }");
    let stored = frozen.to_json();
    let mut holds = ApprovalHolds::open(&holds_path).unwrap();
    holds.hold("invoice", frozen.hash(), Some(TIME)).unwrap();
    holds.fail_saves = true;
    let service =
        Settlements::open(holds, audited_ledger(FileStore::new(&ledger_path), &frozen)).unwrap();
    assert!(service
        .answer(
            &scanner(),
            frozen.hash(),
            "test-passkey",
            TIME + 1,
            OwnerDecision::Approved
        )
        .is_err());
    assert!(service
        .answer(
            &scanner(),
            frozen.hash(),
            "test-passkey",
            TIME + 2,
            OwnerDecision::Approved
        )
        .is_err());
    drop(service);
    let recovered = Settlements::open(
        ApprovalHolds::open(&holds_path).unwrap(),
        Ledger::open(FileStore::new(&ledger_path)).unwrap(),
    )
    .unwrap();
    assert!(recovered.may_run(&stored, frozen.hash(), SUITE, Some(TIME + 2)));
    assert!(recovered
        .answer(
            &scanner(),
            frozen.hash(),
            "test-passkey",
            TIME + 3,
            OwnerDecision::Approved
        )
        .is_err());
    let (holds, ledger) = recovered.into_parts().unwrap();
    assert_eq!(holds.get(frozen.hash()).unwrap().state, HoldState::Approved);
    assert_eq!(
        ledger
            .store()
            .entries()
            .unwrap()
            .iter()
            .filter(|e| e.fields().get("settlement_key").is_some())
            .count(),
        1
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn expiry_boundary_and_approved_hold() {
    use reeve_control::approval_hold::DEADLINE_SECS;
    let frozen = frozen_version("fn remind(items) { /* v1 */ }");
    let stored = frozen.to_json();
    let service = Settlements::open(
        ApprovalHolds::in_memory(),
        audited_ledger(MemoryStore::default(), &frozen),
    )
    .unwrap();
    service.hold("invoice", frozen.hash(), TIME).unwrap();
    assert!(service
        .expire(&scanner(), Some(TIME + DEADLINE_SECS - 1))
        .unwrap()
        .is_empty());
    service
        .answer(
            &scanner(),
            frozen.hash(),
            "test-passkey",
            TIME + DEADLINE_SECS - 1,
            OwnerDecision::Approved,
        )
        .unwrap();
    assert!(service
        .expire(&scanner(), Some(TIME + DEADLINE_SECS))
        .unwrap()
        .is_empty());
    assert!(service.may_run(&stored, frozen.hash(), SUITE, Some(TIME + DEADLINE_SECS)));
    assert!(service
        .answer(
            &scanner(),
            frozen.hash(),
            "test-passkey",
            TIME + DEADLINE_SECS,
            OwnerDecision::Approved
        )
        .is_err());
    let service = mem();
    service.hold("invoice", OLD, TIME).unwrap();
    assert_eq!(
        service
            .expire(&scanner(), Some(TIME + DEADLINE_SECS))
            .unwrap(),
        vec![OLD]
    );
    assert!(service
        .expire(&scanner(), Some(TIME + DEADLINE_SECS + 1))
        .unwrap()
        .is_empty());
    assert!(service
        .answer(
            &scanner(),
            OLD,
            "test-passkey",
            TIME + DEADLINE_SECS + 1,
            OwnerDecision::Approved
        )
        .is_err());
    assert!(!service.may_run("", OLD, SUITE, Some(TIME + DEADLINE_SECS + 1)));
    assert!(service.expire(&scanner(), None).is_err());
}

#[test]
fn restart_recovers_expiry_after_cache_save_failure() {
    use reeve_control::approval_hold::DEADLINE_SECS;
    let dir = std::env::temp_dir().join(format!("reeve-expiry-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let holds_path = dir.join("holds.json");
    let ledger_path = dir.join("ledger.jsonl");
    let mut holds = ApprovalHolds::open(&holds_path).unwrap();
    holds.hold("invoice", OLD, Some(TIME)).unwrap();
    holds.fail_saves = true;
    let service =
        Settlements::open(holds, Ledger::open(FileStore::new(&ledger_path)).unwrap()).unwrap();
    assert!(service
        .expire(&scanner(), Some(TIME + DEADLINE_SECS))
        .is_err());
    drop(service);
    let service = Settlements::open(
        ApprovalHolds::open(&holds_path).unwrap(),
        Ledger::open(FileStore::new(&ledger_path)).unwrap(),
    )
    .unwrap();
    assert!(!service.may_run("", OLD, SUITE, Some(TIME + DEADLINE_SECS + 1)));
    assert!(service
        .expire(&scanner(), Some(TIME + DEADLINE_SECS + 1))
        .unwrap()
        .is_empty());
    assert!(service
        .answer(
            &scanner(),
            OLD,
            "test-passkey",
            TIME + DEADLINE_SECS + 1,
            OwnerDecision::Approved
        )
        .is_err());
    let (holds, ledger) = service.into_parts().unwrap();
    assert_eq!(holds.get(OLD).unwrap().state, HoldState::Parked);
    assert_eq!(
        ledger
            .store()
            .entries()
            .unwrap()
            .iter()
            .filter(|e| e.fields().get("settlement_key").is_some())
            .count(),
        1
    );
    std::fs::remove_dir_all(dir).unwrap();
}
