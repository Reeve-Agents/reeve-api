//! T-DC-804, T-DC-805, T-CT-806: the approval deadline, with a fake clock.
//!
//! Every value here is invented. "T" is the moment the version was held; times are Unix seconds
//! passed in by the test, so no real clock is used.

use reeve_control::approval_hold::{
    reminder_text, ApprovalHolds, HoldError, HoldState, DEADLINE_SECS, REMINDER_LEAD_SECS,
    SYSTEM_CREDENTIAL,
};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::ledger_bridge::{decision_of, decisions_for, OwnerDecision};
use reeve_verify::validator::Facts;
use reeve_verify::{Gate, MockChat};
use reeve_workflow::copy::contains_jargon;

const T: u64 = 1_800_000_000;
const V1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const PASSKEY: &str = "passkey-K03";

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).expect("empty ledger opens")
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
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
    version: &str,
    from: u64,
    count: u64,
) -> u32 {
    (0..count)
        .filter(|i| holds.may_run(ledger, version, Some(from + i * 60)))
        .count() as u32
}

#[test]
fn open_at_23h59m59s_declined_with_receipt_at_24h00m00s() {
    let (mut l, s) = (ledger(), scanner());
    let mut holds = ApprovalHolds::in_memory();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();

    let parked = holds
        .sweep(&mut l, &s, Some(T + DEADLINE_SECS - 1))
        .unwrap();
    assert!(parked.is_empty());
    assert_eq!(holds.get(V1).unwrap().state, HoldState::Open);
    assert!(
        l.store().stored.is_empty(),
        "no receipt before the deadline"
    );

    let parked = holds.sweep(&mut l, &s, Some(T + DEADLINE_SECS)).unwrap();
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
        holds
            .sweep(&mut l, &s, Some(T + DEADLINE_SECS + i * 60))
            .unwrap();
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
    assert!(holds.sweep(&mut l, &s, late).is_err());
    assert_eq!(holds.get(V1).unwrap().state, HoldState::Open);
    holds.fail_saves = false;
    holds.sweep(&mut l, &s, late).unwrap();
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
    holds
        .decline(&mut l, &s, V2, PASSKEY, Some(T + 10))
        .unwrap();

    assert_eq!(ticks(&holds, &l, V1, T, 100), 0);
    drop(holds);

    // Restart: the list is read back from disk.
    let mut holds = ApprovalHolds::open(&path).unwrap();
    assert_eq!(holds.get(V1).unwrap().state, HoldState::Open);
    assert_eq!(ticks(&holds, &l, V1, T, 100), 0);
    assert_eq!(ticks(&holds, &l, V2, T, 100), 0, "declined runs 0 times");

    // Past the deadline and swept: parked, still 0.
    holds.sweep(&mut l, &s, Some(T + DEADLINE_SECS)).unwrap();
    drop(holds);
    let holds = ApprovalHolds::open(&path).unwrap();
    assert_eq!(holds.get(V1).unwrap().state, HoldState::Parked);
    assert_eq!(ticks(&holds, &l, V1, T + DEADLINE_SECS, 100), 0);
    assert_eq!(ticks(&holds, &l, V2, T + DEADLINE_SECS, 100), 0);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn an_approved_version_runs_and_stays_approved_after_a_restart() {
    let path = temp_file("approved");
    let (mut l, s) = (ledger(), scanner());
    let mut holds = ApprovalHolds::open(&path).unwrap();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();
    assert!(!holds.may_run(&l, V1, Some(T)));
    holds
        .approve(&mut l, &s, V1, PASSKEY, Some(T + 600))
        .unwrap();
    assert!(holds.may_run(&l, V1, Some(T + 601)));
    drop(holds);

    let holds = ApprovalHolds::open(&path).unwrap();
    assert_eq!(ticks(&holds, &l, V1, T + 700, 10), 10);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn a_hand_edited_hold_file_cannot_approve_a_version() {
    let path = temp_file("edited");
    let l = ledger();
    let mut holds = ApprovalHolds::open(&path).unwrap();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();
    drop(holds);
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("\"open\"", "\"approved\"")).unwrap();

    let holds = ApprovalHolds::open(&path).unwrap();
    assert_eq!(holds.get(V1).unwrap().state, HoldState::Approved);
    assert!(
        !holds.may_run(&l, V1, Some(T + 1)),
        "no approval receipt in the ledger, so no run"
    );
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn doubt_means_do_not_release() {
    let path = temp_file("doubt");
    let (mut l, s) = (ledger(), scanner());
    let mut holds = ApprovalHolds::open(&path).unwrap();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();
    holds
        .approve(&mut l, &s, V1, PASSKEY, Some(T + 60))
        .unwrap();

    // No clock.
    assert!(!holds.may_run(&l, V1, None));
    assert!(matches!(
        holds.sweep(&mut l, &s, None),
        Err(HoldError::ClockUnavailable)
    ));
    assert!(matches!(
        holds.hold("invoices", V2, None),
        Err(HoldError::ClockUnavailable)
    ));

    // A ledger that no longer verifies.
    let mut broken = l.store().stored.clone();
    broken[0]
        .fields_mut()
        .insert("rulebook_id".into(), "other".into());
    let tampered = Ledger::open(MemoryStore {
        stored: l.store().stored.clone(),
        fail_writes: false,
    })
    .unwrap();
    assert!(holds.may_run(&tampered, V1, Some(T + 61)));
    let mut tampered = tampered;
    tampered.store_mut().stored = broken;
    assert!(!holds.may_run(&tampered, V1, Some(T + 61)));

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
    assert!(holds.approve(&mut l, &s, V1, PASSKEY, Some(T + 5)).is_err());
    assert_eq!(holds.get(V1).unwrap().state, HoldState::Open);
    assert!(!holds.may_run(&l, V1, Some(T + 6)));
}

#[test]
fn an_item_changed_after_it_was_held_refuses_the_old_approval() {
    let (mut l, s) = (ledger(), scanner());
    let mut holds = ApprovalHolds::in_memory();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();
    holds.hold("rent-reminders", V2, Some(T + 100)).unwrap();
    assert_eq!(holds.get(V1).unwrap().state, HoldState::Replaced);

    let err = holds
        .approve(&mut l, &s, V1, PASSKEY, Some(T + 200))
        .unwrap_err();
    assert!(matches!(err, HoldError::NotOpen(HoldState::Replaced)));
    assert!(!holds.may_run(&l, V1, Some(T + 201)));
    assert!(l.store().stored.is_empty());

    let unknown = "3333333333333333333333333333333333333333333333333333333333333333";
    assert!(matches!(
        holds.approve(&mut l, &s, unknown, PASSKEY, Some(T + 200)),
        Err(HoldError::UnknownVersion)
    ));
    holds
        .approve(&mut l, &s, V2, PASSKEY, Some(T + 200))
        .unwrap();
    assert!(holds.may_run(&l, V2, Some(T + 201)));
}

#[test]
fn an_approval_at_the_deadline_is_refused() {
    let (mut l, s) = (ledger(), scanner());
    let mut holds = ApprovalHolds::in_memory();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();
    assert!(matches!(
        holds.approve(&mut l, &s, V1, PASSKEY, Some(T + DEADLINE_SECS)),
        Err(HoldError::PastDeadline)
    ));
    assert!(decisions_for(&l.store().stored, V1).is_empty());
    holds
        .approve(&mut l, &s, V1, PASSKEY, Some(T + DEADLINE_SECS - 1))
        .unwrap();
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

    holds.sweep(&mut l, &s, Some(T + DEADLINE_SECS)).unwrap();
    for i in 1..20 {
        holds
            .sweep(&mut l, &s, Some(T + DEADLINE_SECS + i * 3600))
            .unwrap();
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
    assert!(!holds.may_run(&l, V1, Some(T + 10 * DEADLINE_SECS)));
    assert_eq!(holds.holds().len(), 1);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn approved_and_declined_versions_leave_the_held_inbox() {
    let (mut l, s) = (ledger(), scanner());
    let mut holds = ApprovalHolds::in_memory();
    holds.hold("rent-reminders", V1, Some(T)).unwrap();
    holds.hold("invoices", V2, Some(T)).unwrap();
    holds.approve(&mut l, &s, V1, PASSKEY, Some(T + 1)).unwrap();
    holds.decline(&mut l, &s, V2, PASSKEY, Some(T + 2)).unwrap();
    assert!(holds.held_inbox().is_empty());
}
