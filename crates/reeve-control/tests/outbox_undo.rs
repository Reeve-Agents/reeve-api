//! T-CT-852: undo inside the 10-minute window, and the refusal after it.
//!
//! The cases mirror the TypeScript outbox tests (`packages/crew/test/outbox.test.ts:25-62`):
//! undo at 09:59 cancels for real, undo at 10:01 is refused. Rust adds the exact boundaries
//! (`T-1s` and `T+1s`). Every value is invented and every clock is a fixed fake. The reminder is a
//! rent reminder, one example of a message; the same undo serves an invoice, a bill or a post.

use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{
    IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox, StageRequest, UndoRefused,
    UNDO_WINDOW_SECS,
};
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::validator::Facts;
use reeve_verify::{Gate, Lang};

const RUN: &str = "run-1";
const TEXT: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000001";
/// A fixed fake "now".
const NOW: u64 = 1_795_000_000;
const DUE: u64 = NOW + UNDO_WINDOW_SECS;

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn checked_ledger() -> Ledger<MemoryStore> {
    let mut l = Ledger::open(MemoryStore::default()).expect("empty ledger opens");
    let facts = Facts {
        prices: vec![1_250_000],
        max_length: 300,
        ..Facts::default()
    };
    Gate::new(&facts)
        .check(&mut l, &scanner(), "2026-12-01T09:00:00.000Z", RUN, TEXT)
        .expect("the sample draft passes");
    l
}

fn parts(alias: &str) -> KeyParts {
    KeyParts {
        workflow_id: "rent-reminders".into(),
        version_hash: VERSION.into(),
        tenant_alias: alias.into(),
        action_class: ActionClass::OutboundMessage,
        due_slot: "2027-01".into(),
    }
}

fn stage(ob: &mut Outbox, l: &mut Ledger<MemoryStore>, alias: &str) -> IdempotencyKey {
    let req = StageRequest {
        run_id: RUN,
        parts: parts(alias),
        text: TEXT,
        supplied_key: None,
        origin: Origin::Auto(Level::Do),
    };
    ob.stage(l, &scanner(), Some(NOW), &req)
        .expect("stages")
        .key()
        .clone()
}

fn count_event(l: &Ledger<MemoryStore>, event: &str) -> usize {
    l.store()
        .entries()
        .unwrap()
        .iter()
        .filter(|e| e.fields().get("event").and_then(|v| v.as_str()) == Some(event))
        .count()
}

/// A stand-in sender: it sends every item the outbox says is due and counts. The real mock
/// connector arrives in T-CN-850; here it only proves that an undone item is never offered.
fn sweep(ob: &Outbox, now: u64) -> usize {
    ob.due(now).len()
}

fn undo(
    ob: &mut Outbox,
    l: &mut Ledger<MemoryStore>,
    now: u64,
    key: &IdempotencyKey,
    level: Level,
) -> Result<reeve_control::outbox::Undone, UndoRefused> {
    ob.undo(l, &scanner(), Some(now), key, level)
}

#[test]
fn undo_at_0959_cancels_for_real_and_sends_nothing() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    let done = undo(&mut ob, &mut l, NOW + 599, &key, Level::Do).expect("undo works");
    assert_eq!(done.key, key);
    assert_eq!(ob.get(&key).unwrap().status, ItemStatus::Undone);
    // Mock sends stay at 0, now and long after the window.
    assert_eq!(sweep(&ob, NOW + 599), 0);
    assert_eq!(sweep(&ob, DUE), 0);
    assert_eq!(sweep(&ob, DUE + 86_400), 0);
    // One "undone" receipt, one "staged" receipt, chain still verifies.
    assert_eq!(count_event(&l, "outbox_undone"), 1);
    assert_eq!(count_event(&l, "outbox_staged"), 1);
    assert!(verify(&l.store().entries().unwrap()).is_ok());
    assert!(ob.audit().is_empty());
}

#[test]
fn the_undo_receipt_names_the_item_and_the_run_and_holds_no_text() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    undo(&mut ob, &mut l, NOW + 10, &key, Level::Do).unwrap();
    let entries = l.store().entries().unwrap();
    let e = entries
        .iter()
        .find(|e| e.fields().get("event").and_then(|v| v.as_str()) == Some("outbox_undone"))
        .expect("undone receipt");
    let f = e.fields();
    let text_of = |k: &str| f.get(k).and_then(|v| v.as_str());
    assert_eq!(text_of("kind"), Some("lifecycle"));
    assert_eq!(text_of("operation_id"), Some(key.as_str()));
    assert_eq!(text_of("run_id"), Some(RUN));
    assert_eq!(text_of("reason"), Some("undo"));
    assert!(
        !format!("{f:?}").contains("Halo"),
        "no message text in the receipt"
    );
}

#[test]
fn undo_drops_the_class_one_level_and_stops_at_ask() {
    let cases = [
        (Level::Do, Level::DoAndReport),
        (Level::DoAndReport, Level::AskIfUnusual),
        (Level::AskIfUnusual, Level::Ask),
        (Level::Ask, Level::Ask),
    ];
    for (before, after) in cases {
        let mut l = checked_ledger();
        let mut ob = Outbox::new();
        let key = stage(&mut ob, &mut l, "t-01");
        let done = undo(&mut ob, &mut l, NOW + 1, &key, before).unwrap();
        assert_eq!(done.level_before, before);
        assert_eq!(done.level_after, after, "{before:?}");
        assert_eq!(before.one_lower(), after);
    }
}

/// The exact edges, as in the TypeScript outbox: allowed while `now < due`, refused from `due`.
#[test]
fn boundary_one_second_before_and_after_the_window() {
    // T-1s: allowed.
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    assert!(undo(&mut ob, &mut l, DUE - 1, &key, Level::Do).is_ok());

    // Exactly at the due time: refused (the window has closed; TS `due_at <= now`).
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    let err = undo(&mut ob, &mut l, DUE, &key, Level::Do).unwrap_err();
    assert!(matches!(err, UndoRefused::TooLate));

    // T+1s (10:01 in the card wording): refused, the item stays staged and goes out once.
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    let err = undo(&mut ob, &mut l, DUE + 1, &key, Level::Do).unwrap_err();
    assert!(matches!(err, UndoRefused::TooLate));
    assert_eq!(ob.get(&key).unwrap().status, ItemStatus::Staged);
    assert_eq!(sweep(&ob, DUE + 1), 1, "left to be sent");
    assert_eq!(
        count_event(&l, "outbox_undone"),
        0,
        "a refusal writes no receipt"
    );
}

#[test]
fn undo_at_1001_is_a_plain_refusal() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    let err = undo(&mut ob, &mut l, NOW + 601, &key, Level::Do).unwrap_err();
    assert_eq!(
        err.owner_message(Lang::Indonesian),
        "Sudah terkirim, tidak bisa dibatalkan."
    );
    assert_eq!(
        err.owner_message(Lang::English),
        "Already sent, it can no longer be cancelled."
    );
}

#[test]
fn undoing_twice_or_an_unknown_item_is_refused_with_the_typescript_words() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    undo(&mut ob, &mut l, NOW + 10, &key, Level::Do).unwrap();
    // A second undo is refused and writes nothing; the level does not drop twice.
    let again = undo(&mut ob, &mut l, NOW + 11, &key, Level::DoAndReport).unwrap_err();
    assert!(matches!(again, UndoRefused::AlreadyUndone));
    assert_eq!(again.owner_message(Lang::Indonesian), "Sudah dibatalkan.");
    // Also after the window: "already cancelled" wins over "already sent", as in TypeScript.
    let later = undo(&mut ob, &mut l, DUE + 60, &key, Level::DoAndReport).unwrap_err();
    assert!(matches!(later, UndoRefused::AlreadyUndone));
    assert_eq!(count_event(&l, "outbox_undone"), 1);

    let other = IdempotencyKey::derive(&parts("t-99")).unwrap();
    let missing = undo(&mut ob, &mut l, NOW, &other, Level::Do).unwrap_err();
    assert!(matches!(missing, UndoRefused::Missing));
    assert_eq!(
        missing.owner_message(Lang::Indonesian),
        "Item ini tidak ditemukan."
    );
}

#[test]
fn undoing_one_message_leaves_the_others_alone() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let a = stage(&mut ob, &mut l, "t-01");
    let b = stage(&mut ob, &mut l, "t-02");
    undo(&mut ob, &mut l, NOW + 5, &a, Level::Do).unwrap();
    assert_eq!(ob.get(&b).unwrap().status, ItemStatus::Staged);
    let due = ob.due(DUE);
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].key, b);
}

#[test]
fn an_undone_message_cannot_be_staged_again_in_the_same_slot() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    undo(&mut ob, &mut l, NOW + 5, &key, Level::Do).unwrap();
    let req = StageRequest {
        run_id: RUN,
        parts: parts("t-01"),
        text: TEXT,
        supplied_key: None,
        origin: Origin::Auto(Level::Do),
    };
    let again = ob.stage(&mut l, &scanner(), Some(NOW + 6), &req).unwrap();
    assert!(matches!(again, reeve_control::outbox::Queued::Duplicate(_)));
    assert_eq!(ob.get(&key).unwrap().status, ItemStatus::Undone);
    assert_eq!(sweep(&ob, DUE + 1), 0);
}

#[test]
fn a_failed_receipt_write_leaves_the_item_staged_and_the_ledger_paused() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    l.store_mut().fail_writes = true;
    let err = undo(&mut ob, &mut l, NOW + 5, &key, Level::Do).unwrap_err();
    assert!(matches!(err, UndoRefused::Receipt(_)));
    assert!(err.owner_message(Lang::English).contains("Not cancelled"));
    assert_eq!(ob.get(&key).unwrap().status, ItemStatus::Staged);
    // The ledger stays paused after a failed write, so a second try is refused the same way and
    // the message is still held, never sent by accident.
    l.store_mut().fail_writes = false;
    let again = undo(&mut ob, &mut l, NOW + 6, &key, Level::Do).unwrap_err();
    assert!(matches!(again, UndoRefused::Receipt(_)));
    assert_eq!(ob.get(&key).unwrap().status, ItemStatus::Staged);
    assert_eq!(count_event(&l, "outbox_undone"), 0);
}

#[test]
fn no_clock_means_no_undo() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    let err = ob
        .undo(&mut l, &scanner(), None, &key, Level::Do)
        .unwrap_err();
    assert!(matches!(err, UndoRefused::ClockUnavailable));
    assert_eq!(ob.get(&key).unwrap().status, ItemStatus::Staged);
}

#[test]
fn an_item_with_no_staged_receipt_in_the_ledger_is_not_undone() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let key = stage(&mut ob, &mut l, "t-01");
    // A different, empty ledger: the staged receipt is not there.
    let mut other = Ledger::open(MemoryStore::default()).unwrap();
    let err = undo(&mut ob, &mut other, NOW + 5, &key, Level::Do).unwrap_err();
    assert!(matches!(err, UndoRefused::LedgerUntrusted));
    assert_eq!(ob.get(&key).unwrap().status, ItemStatus::Staged);
}

#[test]
fn owner_messages_are_plain_and_free_of_technical_words() {
    let errs = [
        UndoRefused::Missing,
        UndoRefused::AlreadyUndone,
        UndoRefused::TooLate,
        UndoRefused::ClockUnavailable,
        UndoRefused::LedgerUntrusted,
    ];
    for e in &errs {
        for lang in [Lang::English, Lang::Indonesian] {
            let m = e.owner_message(lang).to_lowercase();
            assert!(!m.is_empty());
            for bad in ["idem_", "ledger", "receipt", "outbox", "hash", "key"] {
                assert!(!m.contains(bad), "{m}");
            }
        }
    }
}

#[test]
fn level_one_lower_is_a_strict_step_down_until_ask() {
    assert_eq!(Level::Do.one_lower(), Level::DoAndReport);
    assert_eq!(Level::DoAndReport.one_lower(), Level::AskIfUnusual);
    assert_eq!(Level::AskIfUnusual.one_lower(), Level::Ask);
    assert_eq!(Level::Ask.one_lower(), Level::Ask);
}

#[test]
fn the_undo_source_has_no_clock_or_random_source() {
    let src = include_str!("../src/outbox.rs");
    let code: String = src
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    for word in [
        "SystemTime",
        "Instant",
        "UNIX_EPOCH",
        "rand::",
        "thread_rng",
        "getrandom",
        "Uuid",
        "uuid::",
        "::now(",
    ] {
        assert!(!code.contains(word), "outbox.rs must not use {word}");
    }
}
