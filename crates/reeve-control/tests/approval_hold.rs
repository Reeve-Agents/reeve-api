//! T-DC-804, T-DC-805, T-CT-806: the approval deadline, with a fake clock.
//!
//! Every value here is invented. "T" is the moment the version was held; times are Unix seconds
//! passed in by the test, so no real clock is used.

use reeve_connectors::{approved_tools, pin_tools};
use reeve_control::approval_hold::{
    reminder_text, ApprovalHolds, HoldError, HoldState, DEADLINE_SECS, REMINDER_LEAD_SECS,
    SYSTEM_CREDENTIAL,
};
use reeve_control::approval_settlement::{SettlementError, Settlements};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::ledger_bridge::{decision_of, decisions_for, OwnerDecision};
use reeve_verify::plant::{sample_fixture, sample_recipe};
use reeve_verify::validator::Facts;
use reeve_verify::{
    audit_version, Attachments, Bundle, CheckSet, Draft, Frozen, Gate, MockChat, SimulationSummary,
    TestEntry, TestSummary,
};
use reeve_workflow::copy::contains_jargon;

const T: u64 = 1_800_000_000;
const SUITE: &str = "suite-v1";
const V1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const PASSKEY: &str = "passkey-K03";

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

fn record_audit<S: Store>(ledger: &mut Ledger<S>, scanner: &PiiScanner, frozen: &Frozen) {
    let suite = CheckSet::recorded(
        &sample_recipe(),
        vec![("the reminder run".into(), sample_fixture())],
    );
    audit_version(
        ledger,
        scanner,
        frozen,
        &suite,
        SUITE,
        "2026-12-21T08:01:00Z",
        "r1",
    )
    .unwrap();
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).expect("empty ledger opens")
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn settle(
    holds: &mut ApprovalHolds,
    ledger: &mut Ledger<MemoryStore>,
    scanner: &PiiScanner,
    version: &str,
    now: Option<u64>,
    decision: OwnerDecision,
) -> Result<(), SettlementError> {
    let now = now.ok_or(SettlementError::Hold(HoldError::ClockUnavailable))?;
    let held = std::mem::take(holds);
    let chain = std::mem::replace(ledger, self::ledger());
    let service = Settlements::open(held, chain).expect("trusted ledger opens");
    let result = service.answer(scanner, version, PASSKEY, now, decision);
    (*holds, *ledger) = service.into_parts().expect("lock available");
    result
}

fn sweep(
    holds: &mut ApprovalHolds,
    ledger: &mut Ledger<MemoryStore>,
    scanner: &PiiScanner,
    now: Option<u64>,
) -> Result<Vec<String>, SettlementError> {
    let held = std::mem::take(holds);
    let chain = std::mem::replace(ledger, self::ledger());
    let service = Settlements::open(held, chain).expect("trusted ledger opens");
    let result = service.expire(scanner, now);
    (*holds, *ledger) = service.into_parts().expect("lock available");
    result
}

fn facts() -> Facts {
    Facts {
        max_length: 300,
        ..Facts::default()
    }
}

fn temp_file(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("reeve-hold-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("holds.json")
}

/// What a scheduler tick would do: run only what `may_run` allows. Returns how many runs happened.
fn ticks(
    holds: &ApprovalHolds,
    ledger: &Ledger<MemoryStore>,
    stored: &str,
    version: &str,
    from: u64,
    count: u64,
) -> u32 {
    (0..count)
        .filter(|i| holds.may_run(ledger, stored, version, SUITE, Some(from + i * 60)))
        .count() as u32
}

#[test]
fn open_at_23h59m59s_declined_with_receipt_at_24h00m00s() {
    let (mut l, s) = (ledger(), scanner());
    let mut holds = ApprovalHolds::in_memory();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();

    let parked = sweep(&mut holds, &mut l, &s, Some(T + DEADLINE_SECS - 1)).unwrap();
    assert!(parked.is_empty());
    assert_eq!(holds.get(V1).unwrap().state, HoldState::Open);
    assert!(
        l.store().stored.is_empty(),
        "no receipt before the deadline"
    );

    let parked = sweep(&mut holds, &mut l, &s, Some(T + DEADLINE_SECS)).unwrap();
    assert_eq!(parked, vec![V1.to_string()]);
    assert_eq!(holds.get(V1).unwrap().state, HoldState::Parked);

    assert_eq!(l.store().stored.len(), 1);
    let entry = &l.store().stored[0];
    assert_eq!(decision_of(entry), Some((V1, OwnerDecision::Declined)));
    assert_eq!(
        entry.fields().get("credential_id").and_then(|v| v.as_str()),
        Some(SYSTEM_CREDENTIAL),
        "a timeout is not shown as the owner's own decline"
    );
}

#[test]
fn a_second_sweep_writes_no_second_receipt() {
    let (mut l, s) = (ledger(), scanner());
    let mut holds = ApprovalHolds::in_memory();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();
    for i in 0..5 {
        sweep(&mut holds, &mut l, &s, Some(T + DEADLINE_SECS + i * 60)).unwrap();
    }
    assert_eq!(l.store().stored.len(), 1);
}

#[test]
fn a_receipt_whose_save_failed_is_not_written_twice() {
    let (mut l, s) = (ledger(), scanner());
    let mut holds = ApprovalHolds::in_memory();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();
    holds.fail_saves = true;
    let late = Some(T + DEADLINE_SECS);
    assert!(sweep(&mut holds, &mut l, &s, late).is_err());
    assert_eq!(holds.get(V1).unwrap().state, HoldState::Open);
    holds.fail_saves = false;
    sweep(&mut holds, &mut l, &s, late).unwrap();
    assert_eq!(l.store().stored.len(), 1);
    assert_eq!(holds.get(V1).unwrap().state, HoldState::Parked);
}

#[test]
fn unapproved_versions_run_zero_times_across_restarts_and_ticks() {
    let path = temp_file("restart");
    let (mut l, s) = (ledger(), scanner());
    let mut holds = ApprovalHolds::open(&path).unwrap();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();
    holds.hold("invoices", V2, Some(T)).unwrap();
    settle(
        &mut holds,
        &mut l,
        &s,
        V2,
        Some(T + 10),
        OwnerDecision::Declined,
    )
    .unwrap();

    assert_eq!(ticks(&holds, &l, "", V1, T, 100), 0);
    drop(holds);

    // Restart: the list is read back from disk.
    let mut holds = ApprovalHolds::open(&path).unwrap();
    assert_eq!(holds.get(V1).unwrap().state, HoldState::Open);
    assert_eq!(ticks(&holds, &l, "", V1, T, 100), 0);
    assert_eq!(
        ticks(&holds, &l, "", V2, T, 100),
        0,
        "declined runs 0 times"
    );

    // Past the deadline and swept: parked, still 0.
    sweep(&mut holds, &mut l, &s, Some(T + DEADLINE_SECS)).unwrap();
    drop(holds);
    let holds = ApprovalHolds::open(&path).unwrap();
    assert_eq!(holds.get(V1).unwrap().state, HoldState::Parked);
    assert_eq!(ticks(&holds, &l, "", V1, T + DEADLINE_SECS, 100), 0);
    assert_eq!(ticks(&holds, &l, "", V2, T + DEADLINE_SECS, 100), 0);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn an_approved_version_runs_and_stays_approved_after_a_restart() {
    let path = temp_file("approved");
    let frozen = frozen_version("fn remind(items) { /* synthetic */ }");
    let stored = frozen.to_json();
    let (mut l, s) = (ledger(), scanner());
    record_audit(&mut l, &s, &frozen);
    let mut holds = ApprovalHolds::open(&path).unwrap();
    holds
        .hold("rent-reminders", frozen.hash(), Some(T))
        .unwrap();
    assert!(!holds.may_run(&l, &stored, frozen.hash(), SUITE, Some(T)));
    settle(
        &mut holds,
        &mut l,
        &s,
        frozen.hash(),
        Some(T + 600),
        OwnerDecision::Approved,
    )
    .unwrap();
    assert!(holds.may_run(&l, &stored, frozen.hash(), SUITE, Some(T + 601)));
    drop(holds);

    let holds = ApprovalHolds::open(&path).unwrap();
    assert_eq!(ticks(&holds, &l, &stored, frozen.hash(), T + 700, 10), 10);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn a_hand_edited_hold_file_cannot_approve_a_version() {
    let path = temp_file("edited");
    let frozen = frozen_version("fn remind(items) { /* synthetic */ }");
    let stored = frozen.to_json();
    let (mut l, s) = (ledger(), scanner());
    record_audit(&mut l, &s, &frozen);
    let mut holds = ApprovalHolds::open(&path).unwrap();
    holds
        .hold("rent-reminders", frozen.hash(), Some(T))
        .unwrap();
    drop(holds);
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("\"open\"", "\"approved\"")).unwrap();

    let holds = ApprovalHolds::open(&path).unwrap();
    assert_eq!(holds.get(frozen.hash()).unwrap().state, HoldState::Approved);
    assert!(
        !holds.may_run(&l, &stored, frozen.hash(), SUITE, Some(T + 1)),
        "no approval receipt in the ledger, so no run"
    );
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn doubt_means_do_not_release() {
    let path = temp_file("doubt");
    let frozen = frozen_version("fn remind(items) { /* synthetic */ }");
    let stored = frozen.to_json();
    let (mut l, s) = (ledger(), scanner());
    record_audit(&mut l, &s, &frozen);
    let mut holds = ApprovalHolds::open(&path).unwrap();
    holds
        .hold("rent-reminders", frozen.hash(), Some(T))
        .unwrap();
    settle(
        &mut holds,
        &mut l,
        &s,
        frozen.hash(),
        Some(T + 60),
        OwnerDecision::Approved,
    )
    .unwrap();

    // No clock.
    assert!(!holds.may_run(&l, &stored, frozen.hash(), SUITE, None));
    assert!(matches!(
        sweep(&mut holds, &mut l, &s, None),
        Err(SettlementError::Hold(HoldError::ClockUnavailable))
    ));
    assert!(matches!(
        holds.hold("invoices", V2, None),
        Err(HoldError::ClockUnavailable)
    ));

    // A ledger that no longer verifies.
    let mut broken = l.store().stored.clone();
    broken[1]
        .fields_mut()
        .insert("rulebook_id".into(), "other".into());
    let tampered = Ledger::open(MemoryStore {
        stored: l.store().stored.clone(),
        fail_writes: false,
    })
    .unwrap();
    assert!(holds.may_run(&tampered, &stored, frozen.hash(), SUITE, Some(T + 61)));
    let mut tampered = tampered;
    tampered.store_mut().stored = broken;
    assert!(!holds.may_run(&tampered, &stored, frozen.hash(), SUITE, Some(T + 61)));

    // A hold file that cannot be read.
    std::fs::write(&path, "not json").unwrap();
    assert!(ApprovalHolds::open(&path).is_err());
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn storage_down_changes_nothing() {
    let (mut l, s) = (ledger(), scanner());
    let mut holds = ApprovalHolds::in_memory();
    holds.fail_saves = true;
    assert!(holds.hold("rent-reminders", V1, Some(T)).is_err());
    assert!(holds.holds().is_empty());
    holds.fail_saves = false;
    holds.hold("rent-reminders", V1, Some(T)).unwrap();
    holds.fail_saves = true;
    assert!(settle(
        &mut holds,
        &mut l,
        &s,
        V1,
        Some(T + 5),
        OwnerDecision::Approved
    )
    .is_err());
    assert_eq!(holds.get(V1).unwrap().state, HoldState::Open);
    assert!(!holds.may_run(&l, "", V1, SUITE, Some(T + 6)));
}

#[test]
fn an_item_changed_after_it_was_held_refuses_the_old_approval() {
    let f1 = frozen_version("fn remind(items) { /* v1 */ }");
    let f2 = frozen_version("fn remind(items) { /* v2 */ }");
    let (mut l, s) = (ledger(), scanner());
    record_audit(&mut l, &s, &f1);
    record_audit(&mut l, &s, &f2);
    let mut holds = ApprovalHolds::in_memory();
    holds.hold("rent-reminders", f1.hash(), Some(T)).unwrap();
    holds
        .hold("rent-reminders", f2.hash(), Some(T + 100))
        .unwrap();
    assert_eq!(holds.get(f1.hash()).unwrap().state, HoldState::Replaced);

    let err = settle(
        &mut holds,
        &mut l,
        &s,
        f1.hash(),
        Some(T + 200),
        OwnerDecision::Approved,
    )
    .unwrap_err();
    assert!(matches!(
        err,
        SettlementError::Hold(HoldError::NotOpen(HoldState::Replaced))
    ));
    assert!(!holds.may_run(&l, &f1.to_json(), f1.hash(), SUITE, Some(T + 201)));
    assert!(decisions_for(&l.store().stored, f1.hash()).is_empty());

    let unknown = "3333333333333333333333333333333333333333333333333333333333333333";
    assert!(matches!(
        settle(
            &mut holds,
            &mut l,
            &s,
            unknown,
            Some(T + 200),
            OwnerDecision::Approved
        ),
        Err(SettlementError::Hold(HoldError::UnknownVersion))
    ));
    settle(
        &mut holds,
        &mut l,
        &s,
        f2.hash(),
        Some(T + 200),
        OwnerDecision::Approved,
    )
    .unwrap();
    assert!(holds.may_run(&l, &f2.to_json(), f2.hash(), SUITE, Some(T + 201)));
}

#[test]
fn an_approval_at_the_deadline_is_refused() {
    let (mut l, s) = (ledger(), scanner());
    let mut holds = ApprovalHolds::in_memory();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();
    assert!(matches!(
        settle(
            &mut holds,
            &mut l,
            &s,
            V1,
            Some(T + DEADLINE_SECS),
            OwnerDecision::Approved
        ),
        Err(SettlementError::Hold(HoldError::NotOpen(HoldState::Parked)))
    ));
    assert_eq!(
        decisions_for(&l.store().stored, V1).last().unwrap().1,
        OwnerDecision::Declined
    );
    assert!(!holds.may_run(&l, "", V1, SUITE, Some(T + DEADLINE_SECS)));
}

#[test]
fn at_most_one_reminder_before_the_deadline() {
    let (mut l, s, f) = (ledger(), scanner(), facts());
    let gate = Gate::new(&f);
    let mut chat = MockChat::default();
    let mut holds = ApprovalHolds::in_memory();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();
    let remind_from = T + DEADLINE_SECS - REMINDER_LEAD_SECS;

    // Too early: nothing goes out.
    let early = holds
        .send_due_reminders(&mut chat, &mut l, &s, &gate, Some(remind_from - 1))
        .unwrap();
    assert!(early.is_empty());
    assert!(chat.delivered().is_empty());

    // Every minute of the last hour: exactly one message in total.
    let mut sent = 0;
    for minute in 0..60 {
        let now = remind_from + minute * 60;
        sent += holds
            .send_due_reminders(&mut chat, &mut l, &s, &gate, Some(now))
            .unwrap()
            .len();
    }
    assert_eq!(sent, 1);
    assert_eq!(chat.delivered().len(), 1);

    // After the deadline: none, and the sweep parks it.
    let late = Some(T + DEADLINE_SECS + 1);
    assert!(holds
        .send_due_reminders(&mut chat, &mut l, &s, &gate, late)
        .unwrap()
        .is_empty());
    assert_eq!(chat.delivered().len(), 1);
}

#[test]
fn a_reminder_that_fails_is_not_sent_again() {
    let (mut l, s) = (ledger(), scanner());
    // A limit too short for the text makes the checks in front of the chat refuse it.
    let f = Facts {
        max_length: 10,
        ..Facts::default()
    };
    let gate = Gate::new(&f);
    let mut chat = MockChat::default();
    let mut holds = ApprovalHolds::in_memory();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();
    let now = Some(T + DEADLINE_SECS - 600);
    assert!(holds
        .send_due_reminders(&mut chat, &mut l, &s, &gate, now)
        .is_err());
    assert!(holds
        .send_due_reminders(&mut chat, &mut l, &s, &gate, now)
        .unwrap()
        .is_empty());
    assert!(chat.delivered().is_empty());
}

#[test]
fn the_reminder_says_only_what_it_must() {
    let (mut l, s, f) = (ledger(), scanner(), facts());
    let gate = Gate::new(&f);
    let mut chat = MockChat::default();
    let mut holds = ApprovalHolds::in_memory();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();
    holds
        .send_due_reminders(&mut chat, &mut l, &s, &gate, Some(T + DEADLINE_SECS - 1800))
        .unwrap();
    let text = chat.delivered()[0].clone();
    assert_eq!(text, reminder_text(holds.get(V1).unwrap()));
    assert!(contains_jargon(&text).is_none(), "{text}");
    assert!(!text.contains("Rp"), "no amounts");
    assert!(!text.contains("rent-reminders"), "no rulebook name");
    assert!(!text.contains(&V1[..12]), "no version id");
    assert!(s.scan_str(&text).is_empty(), "nothing private in the text");
}

#[test]
fn after_expiry_the_version_is_parked_in_the_held_inbox_never_deleted() {
    let path = temp_file("parked");
    let (mut l, s) = (ledger(), scanner());
    let mut holds = ApprovalHolds::open(&path).unwrap();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();

    let before = holds.held_inbox();
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].state, HoldState::Open);

    sweep(&mut holds, &mut l, &s, Some(T + DEADLINE_SECS)).unwrap();
    for i in 1..20 {
        sweep(&mut holds, &mut l, &s, Some(T + DEADLINE_SECS + i * 3600)).unwrap();
    }
    drop(holds);
    let holds = ApprovalHolds::open(&path).unwrap();
    let inbox = holds.held_inbox();
    assert_eq!(inbox.len(), 1, "still there after 20 sweeps and a restart");
    assert_eq!(inbox[0].state, HoldState::Parked);
    assert_eq!(inbox[0].version_hash, V1);
    assert_eq!(inbox[0].title, "Parked, not live");
    assert!(contains_jargon(&inbox[0].note).is_none());
    assert!(contains_jargon(inbox[0].title).is_none());
    assert!(!holds.may_run(&l, "", V1, SUITE, Some(T + 10 * DEADLINE_SECS)));
    assert_eq!(holds.holds().len(), 1);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn approved_and_declined_versions_leave_the_held_inbox() {
    let (mut l, s) = (ledger(), scanner());
    let mut holds = ApprovalHolds::in_memory();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();
    holds.hold("invoices", V2, Some(T)).unwrap();
    settle(
        &mut holds,
        &mut l,
        &s,
        V1,
        Some(T + 1),
        OwnerDecision::Approved,
    )
    .unwrap();
    settle(
        &mut holds,
        &mut l,
        &s,
        V2,
        Some(T + 2),
        OwnerDecision::Declined,
    )
    .unwrap();
    assert!(holds.held_inbox().is_empty());
}

#[test]
fn an_approval_without_a_settlement_receipt_cannot_activate_a_hold() {
    use reeve_verify::ledger_bridge::{append_decision, DecisionRecord};
    let path = temp_file("unsettled-approval");
    let frozen = frozen_version("fn remind(items) { /* synthetic */ }");
    let stored = frozen.to_json();
    let mut chain = ledger();
    record_audit(&mut chain, &scanner(), &frozen);
    let mut holds = ApprovalHolds::open(&path).unwrap();
    holds.hold("invoice", frozen.hash(), Some(T)).unwrap();
    drop(holds);
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("\"open\"", "\"approved\"")).unwrap();
    append_decision(
        &mut chain,
        &scanner(),
        &DecisionRecord {
            at: "2027-01-01T00:00:00.000Z",
            rulebook_id: "invoice",
            version_hash: frozen.hash(),
            credential_id: PASSKEY,
            decision: OwnerDecision::Approved,
        },
    )
    .unwrap();
    let holds = ApprovalHolds::open(&path).unwrap();
    assert!(!holds.may_run(&chain, &stored, frozen.hash(), SUITE, Some(T + 1)));
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn may_run_rejects_unaudited_or_mutated_workflow_versions_and_suite_bump() {
    let frozen = frozen_version("fn remind(items) { /* synthetic */ }");
    let stored = frozen.to_json();

    let mut l = ledger();
    let s = scanner();
    let mut holds = ApprovalHolds::in_memory();
    holds
        .hold("rent-reminders", frozen.hash(), Some(T))
        .unwrap();
    settle(
        &mut holds,
        &mut l,
        &s,
        frozen.hash(),
        Some(T + 1),
        OwnerDecision::Approved,
    )
    .unwrap();

    // Approved without audit receipt: may_run refuses with localized owner reason.
    assert!(!holds.may_run(&l, &stored, frozen.hash(), SUITE, Some(T + 2)));
    let err = holds
        .check_may_run(&l, &stored, frozen.hash(), SUITE, Some(T + 2))
        .unwrap_err();
    assert!(err.owner_message().contains("not passed"));
    assert!(err.owner_message_indonesian().contains("belum lolos"));

    // Write passing bound audit receipt: now allowed.
    record_audit(&mut l, &s, &frozen);
    assert!(holds.may_run(&l, &stored, frozen.hash(), SUITE, Some(T + 2)));

    // Suite version bump refuses until re-audited for suite-v2.
    assert!(!holds.may_run(&l, &stored, frozen.hash(), "suite-v2", Some(T + 2)));
    let suite = CheckSet::recorded(
        &sample_recipe(),
        vec![("the reminder run".into(), sample_fixture())],
    );
    audit_version(
        &mut l,
        &s,
        &frozen,
        &suite,
        "suite-v2",
        "2026-12-21T08:02:00Z",
        "r2",
    )
    .unwrap();
    assert!(holds.may_run(&l, &stored, frozen.hash(), "suite-v2", Some(T + 2)));

    // 1-byte mutation in stored version: refused with localized owner reason.
    let tampered = stored.replacen("synthetic", "synthetid", 1);
    assert!(!holds.may_run(&l, &tampered, frozen.hash(), "suite-v2", Some(T + 2)));
    let err = holds
        .check_may_run(&l, &tampered, frozen.hash(), "suite-v2", Some(T + 2))
        .unwrap_err();
    assert!(err.owner_message().contains("changed"));
    assert!(err.owner_message_indonesian().contains("berubah"));
}
