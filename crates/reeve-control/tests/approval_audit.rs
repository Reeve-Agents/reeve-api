//! Audit of the approval path (T-CT-804, T-VF-814): what the owner is told when they answer a
//! question that is already answered, and the same answers with a restart at every point.

mod common;
use common::restart::{check_restarts, RestartWorld};
use reeve_connectors::{approved_tools, pin_tools};
use reeve_control::approval_hold::{ApprovalHolds, HoldError, HoldState, DEADLINE_SECS};
use reeve_control::approval_settlement::{SettlementError, Settlements};
use reeve_control::p2_card::P2Block;
use reeve_receipts::{append_checked, Body, FileStore, Ledger, PiiScanner, Store};
use reeve_verify::ledger_bridge::{decision_body, DecisionRecord};
use reeve_verify::plant::{sample_fixture, sample_recipe};
use reeve_verify::{
    audit_version, Attachments, Bundle, CheckSet, Draft, Frozen, Lang, OwnerDecision,
    SimulationSummary, TestEntry, TestSummary,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

const AT: u64 = 1_800_000_000;

fn folder() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("reeve-approval-audit-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The service as it is built after a start: only the two files are remembered.
fn open(dir: &std::path::Path) -> Settlements<FileStore> {
    Settlements::open(
        ApprovalHolds::open(dir.join("holds.json")).unwrap(),
        Ledger::open(FileStore::new(dir.join("ledger.jsonl"))).unwrap(),
    )
    .unwrap()
}

fn answer(
    service: &Settlements<FileStore>,
    version: &str,
    now: u64,
    decision: OwnerDecision,
) -> Result<(), HoldError> {
    service
        .answer(
            &PiiScanner::default(),
            version,
            "test-passkey",
            now,
            decision,
        )
        .map_err(|e| match e {
            SettlementError::Hold(e) => e,
            other => panic!("{other:?}"),
        })
}

const SUITE: &str = "suite-v1";

fn frozen() -> Frozen {
    let mut draft = Draft::new(Bundle {
        recipe: serde_json::to_value(sample_recipe()).unwrap(),
        code: "fn remind(items) { /* v1 */ }".into(),
        tests: vec![TestEntry {
            id: "t-a".into(),
            rule: "Remind from 3 days late".into(),
            input: serde_json::json!({"days_late": 4, "paid": false}),
            expect: serde_json::json!({"sent": 1}),
        }],
        tools: pin_tools(&approved_tools()).unwrap(),
    });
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
            note: "5 invented records".into(),
        },
        "2026-12-21T08:00:00.000Z",
    ));
    Frozen::freeze(&draft).unwrap()
}

fn audited_ledger(path: PathBuf, frozen: &Frozen) -> Ledger<FileStore> {
    let mut ledger = Ledger::open(FileStore::new(path)).unwrap();
    let suite = CheckSet::recorded(
        &sample_recipe(),
        vec![("the reminder run".into(), sample_fixture())],
    );
    audit_version(
        &mut ledger,
        &PiiScanner::default(),
        frozen,
        &suite,
        SUITE,
        "2026-12-21T08:01:00Z",
        "r1",
    )
    .unwrap();
    ledger
}

/// What the owner reads must not say the version is still waiting when it is not.
fn says_it_waits(e: &HoldError) -> bool {
    e.owner_message().contains("stays on hold")
        || e.owner_message_indonesian().contains("tetap ditahan")
        || e.owner_message().contains("Nothing was released")
        || e.owner_message_indonesian().contains("Tidak ada tindakan")
}

#[test]
fn a_second_answer_says_what_the_first_one_did() {
    let version = "a".repeat(64);
    for (first, word) in [
        (OwnerDecision::Approved, "already approved"),
        (OwnerDecision::Declined, "already said no"),
        (OwnerDecision::ChangeRequested, "already asked for a change"),
    ] {
        let service = open(&folder());
        service.hold("rent-reminders", &version, AT).unwrap();
        answer(&service, &version, AT + 1, first).unwrap();
        let again = answer(&service, &version, AT + 2, OwnerDecision::Declined).unwrap_err();
        assert!(
            again.owner_message().contains(word),
            "{}",
            again.owner_message()
        );
        assert!(!again.owner_message_indonesian().contains("belum dapat"));
    }
    // A card for a version that a newer one replaced.
    let service = open(&folder());
    service.hold("rent-reminders", &version, AT).unwrap();
    service
        .hold("rent-reminders", &"b".repeat(64), AT + 1)
        .unwrap();
    let old = answer(&service, &version, AT + 2, OwnerDecision::Approved).unwrap_err();
    assert!(
        old.owner_message().contains("newer version"),
        "{}",
        old.owner_message()
    );
}

#[test]
fn an_answer_that_is_written_down_is_not_called_still_waiting() {
    let dir = folder();
    let version = "a".repeat(64);
    let service = open(&dir);
    service.hold("rent-reminders", &version, AT).unwrap();
    // The hold list cannot be saved for a moment; the receipt still can.
    std::fs::create_dir(dir.join("holds.tmp")).unwrap();
    let first = answer(&service, &version, AT + 1, OwnerDecision::Approved).unwrap_err();
    assert!(!says_it_waits(&first), "{}", first.owner_message());
    std::fs::remove_dir(dir.join("holds.tmp")).unwrap();
    // The owner changes their mind. The yes is already on record, and they are told so.
    let second = answer(&service, &version, AT + 2, OwnerDecision::Declined).unwrap_err();
    assert!(matches!(second, HoldError::NotOpen(HoldState::Approved)));
    assert!(!says_it_waits(&second), "{}", second.owner_message());
}

#[test]
fn a_card_for_an_approved_version_does_not_say_nothing_runs() {
    let block = P2Block::NotOpen(HoldState::Approved);
    assert!(!block.owner_message(Lang::English).contains("Nothing runs"));
    assert!(!block
        .owner_message(Lang::Indonesian)
        .contains("Tidak ada yang berjalan"));
}

#[test]
fn a_second_yes_written_by_someone_else_does_not_let_the_version_run() {
    let dir = folder();
    let stored = frozen();
    let service = Settlements::open(
        ApprovalHolds::open(dir.join("holds.json")).unwrap(),
        audited_ledger(dir.join("ledger.jsonl"), &stored),
    )
    .unwrap();
    service.hold("rent-reminders", stored.hash(), AT).unwrap();
    answer(&service, stored.hash(), AT + 1, OwnerDecision::Approved).unwrap();
    assert!(service.may_run(&stored.to_json(), stored.hash(), SUITE, Some(AT + 2)));
    let (holds, mut ledger) = service.into_parts().unwrap();
    // The same receipt once more, as a second writer on the same files would leave it.
    let first = ledger.store().entries().unwrap().pop().unwrap();
    let mut body = decision_body(&DecisionRecord {
        at: "2027-01-15T15:00:00+07:00",
        rulebook_id: "rent-reminders",
        version_hash: stored.hash(),
        credential_id: "test-passkey",
        decision: OwnerDecision::Approved,
    })
    .unwrap();
    if let Body::Approval { settlement_key, .. } = &mut body {
        *settlement_key = first.fields()["settlement_key"].as_str().map(String::from);
    }
    append_checked(&mut ledger, &PiiScanner::default(), &body).unwrap();
    assert!(!holds.may_run(
        &ledger,
        &stored.to_json(),
        stored.hash(),
        SUITE,
        Some(AT + 3)
    ));
}

#[derive(Debug, Clone, Copy)]
enum Step {
    Hold(char, u64),
    Answer(char, OwnerDecision, u64),
    Expire(u64),
}

struct World(PathBuf, Settlements<FileStore>);

impl RestartWorld for World {
    type Step = Step;

    fn new() -> World {
        let dir = folder();
        let service = open(&dir);
        World(dir, service)
    }

    fn restarted(self) -> World {
        let World(dir, service) = self;
        drop(service);
        let service = open(&dir);
        World(dir, service)
    }

    fn step(&mut self, step: &Step) -> Vec<String> {
        let version = |c: char| c.to_string().repeat(64);
        match *step {
            Step::Hold(c, at) => vec![format!(
                "{:?}",
                self.1.hold("rent", &version(c), at).is_ok()
            )],
            Step::Answer(c, decision, at) => {
                let said = answer(&self.1, &version(c), at, decision);
                vec![said.map_or_else(|e| e.owner_message().to_string(), |()| "saved".into())]
            }
            Step::Expire(at) => self
                .1
                .expire(&PiiScanner::default(), Some(at))
                .unwrap()
                .iter()
                .map(|v| format!("expired {}", &v[..1]))
                .collect(),
        }
    }

    /// Every decision on record, in order.
    fn open(&self) -> Vec<String> {
        let ledger = FileStore::new(self.0.join("ledger.jsonl"));
        ledger
            .entries()
            .unwrap()
            .iter()
            .filter_map(reeve_verify::decision_of)
            .map(|(version, decision)| format!("{} {decision:?}", &version[..1]))
            .collect()
    }
}

#[test]
fn late_double_and_stale_answers_go_the_same_with_a_restart_at_any_point() {
    use OwnerDecision::{Approved, ChangeRequested, Declined};
    check_restarts::<World>(
        &[
            Step::Hold('a', AT),
            Step::Answer('a', Declined, AT + 1),
            Step::Answer('a', Approved, AT + 2),
            Step::Hold('b', AT + 3),
            Step::Hold('c', AT + 4),
            Step::Answer('b', Approved, AT + 5),
            Step::Answer('c', Approved, AT + 6),
            Step::Answer('c', ChangeRequested, AT + 7),
            Step::Hold('d', AT + 8),
            Step::Answer('d', Approved, AT + 8 + DEADLINE_SECS),
            Step::Expire(AT + 9 + DEADLINE_SECS),
            Step::Answer('d', Approved, AT + 10 + DEADLINE_SECS),
        ],
        &[],
    );
}
