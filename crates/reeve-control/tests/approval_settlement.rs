use reeve_control::approval_hold::{ApprovalHolds, HoldState};
use reeve_control::approval_settlement::Settlements;
use reeve_receipts::{verify, FileStore, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::OwnerDecision;
use std::sync::Arc;

const OLD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const NEW: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const TIME: u64 = 1_800_000_000;
fn scanner() -> PiiScanner {
    PiiScanner::default()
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
    let service = Arc::new(mem());
    service.hold("invoice", OLD, TIME).unwrap();
    let threads: Vec<_> = (0..2)
        .map(|_| {
            let s = service.clone();
            std::thread::spawn(move || {
                s.answer(
                    &scanner(),
                    OLD,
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
    assert!(service.may_run(OLD, TIME + 2));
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
        assert!(!service.may_run(OLD, TIME + 4));
        assert!(!service.may_run(NEW, TIME + 4));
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
    let mut holds = ApprovalHolds::open(&holds_path).unwrap();
    holds.hold("invoice", OLD, Some(TIME)).unwrap();
    holds.fail_saves = true;
    let service =
        Settlements::open(holds, Ledger::open(FileStore::new(&ledger_path)).unwrap()).unwrap();
    assert!(service
        .answer(
            &scanner(),
            OLD,
            "test-passkey",
            TIME + 1,
            OwnerDecision::Approved
        )
        .is_err());
    assert!(service
        .answer(
            &scanner(),
            OLD,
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
    assert!(recovered.may_run(OLD, TIME + 2));
    assert!(recovered
        .answer(
            &scanner(),
            OLD,
            "test-passkey",
            TIME + 3,
            OwnerDecision::Approved
        )
        .is_err());
    let (holds, ledger) = recovered.into_parts().unwrap();
    assert_eq!(holds.get(OLD).unwrap().state, HoldState::Approved);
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
    let service = mem();
    service.hold("invoice", OLD, TIME).unwrap();
    assert!(service
        .expire(&scanner(), Some(TIME + DEADLINE_SECS - 1))
        .unwrap()
        .is_empty());
    service
        .answer(
            &scanner(),
            OLD,
            "test-passkey",
            TIME + DEADLINE_SECS - 1,
            OwnerDecision::Approved,
        )
        .unwrap();
    assert!(service
        .expire(&scanner(), Some(TIME + DEADLINE_SECS))
        .unwrap()
        .is_empty());
    assert!(service.may_run(OLD, TIME + DEADLINE_SECS));
    assert!(service
        .answer(
            &scanner(),
            OLD,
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
    assert!(!service.may_run(OLD, TIME + DEADLINE_SECS + 1));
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
    assert!(!service.may_run(OLD, TIME + DEADLINE_SECS + 1));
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
