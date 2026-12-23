//! T-CT-850: staging validated reminders once, with a key built only from declared fields.
//!
//! Every value here is invented. The reminder text is a rent reminder, one example of a message;
//! the outbox is the same for an invoice, a bill, a subscription notice or a post.

use reeve_control::limits::{ActionClass, Level};
use reeve_control::outbox::{
    audit_items, class_name, AuditProblem, IdempotencyKey, ItemStatus, KeyParts, Origin, Outbox,
    OutboxError, OutboxItem, Queued, StageRequest, KEY_PREFIX, UNDO_WINDOW_SECS,
};
use reeve_receipts::{verify, Ledger, MemoryStore, PiiScanner, Store};
use reeve_verify::validator::Facts;
use reeve_verify::{draft_hash, Gate};

const RUN: &str = "run-1";
const TEXT: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
const VERSION: &str = "0000000000000000000000000000000000000000000000000000000000000001";
/// A fixed fake "now": 2026-12-01 09:00:00 WIB.
const NOW: u64 = 1_795_000_000;

fn facts() -> Facts {
    Facts {
        prices: vec![1_250_000],
        max_length: 300,
        ..Facts::default()
    }
}

fn ledger() -> Ledger<MemoryStore> {
    Ledger::open(MemoryStore::default()).expect("empty ledger opens")
}

fn scanner() -> PiiScanner {
    PiiScanner::new(["Ani Contoh"])
}

fn parts(alias: &str, slot: &str) -> KeyParts {
    KeyParts {
        workflow_id: "rent-reminders".into(),
        version_hash: VERSION.into(),
        tenant_alias: alias.into(),
        action_class: ActionClass::OutboundMessage,
        due_slot: slot.into(),
    }
}

/// A ledger where `TEXT` passed the check for `RUN`.
fn checked_ledger() -> Ledger<MemoryStore> {
    let mut l = ledger();
    let f = facts();
    Gate::new(&f)
        .check(&mut l, &scanner(), "2026-12-01T09:00:00.000Z", RUN, TEXT)
        .expect("the sample draft passes");
    l
}

fn req<'a>(p: KeyParts, text: &'a str, key: Option<&'a str>) -> StageRequest<'a> {
    StageRequest {
        run_id: RUN,
        parts: p,
        text,
        supplied_key: key,
        origin: Origin::Auto(Level::Do),
    }
}

fn staged_count(l: &Ledger<MemoryStore>) -> usize {
    l.store()
        .stored
        .iter()
        .filter(|e| e.fields().get("event").and_then(|v| v.as_str()) == Some("outbox_staged"))
        .count()
}

#[test]
fn the_same_reminder_twice_makes_one_entry() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let r = req(parts("t-01", "2027-01"), TEXT, None);
    let first = ob.stage(&mut l, &scanner(), Some(NOW), &r).unwrap();
    let second = ob.stage(&mut l, &scanner(), Some(NOW + 30), &r).unwrap();
    assert!(matches!(first, Queued::New(_)));
    assert!(matches!(second, Queued::Duplicate(_)));
    assert_eq!(first.key(), second.key());
    assert_eq!(ob.items().len(), 1);
    // The duplicate wrote nothing: one staged receipt.
    assert_eq!(staged_count(&l), 1);
    assert!(ob.audit().is_empty());
    assert!(verify(&l.store().entries().unwrap()).is_ok());
}

#[test]
fn different_people_or_slots_are_different_entries() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    for (alias, slot) in [
        ("t-01", "2027-01"),
        ("t-02", "2027-01"),
        ("t-01", "2027-02"),
    ] {
        let q = ob
            .stage(
                &mut l,
                &scanner(),
                Some(NOW),
                &req(parts(alias, slot), TEXT, None),
            )
            .unwrap();
        assert!(matches!(q, Queued::New(_)), "{alias} {slot}");
    }
    assert_eq!(ob.items().len(), 3);
    assert_eq!(staged_count(&l), 3);
    assert!(ob.audit().is_empty());
}

#[test]
fn the_window_is_ten_minutes_and_the_item_waits() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let q = ob
        .stage(
            &mut l,
            &scanner(),
            Some(NOW),
            &req(parts("t-01", "2027-01"), TEXT, None),
        )
        .unwrap();
    let item = ob.get(q.key()).unwrap();
    assert_eq!(UNDO_WINDOW_SECS, 10 * 60);
    assert_eq!(item.staged_at, NOW);
    assert_eq!(item.due_at, NOW + 600);
    assert_eq!(item.status, ItemStatus::Staged);
    assert_eq!(item.text, TEXT);
    assert_eq!(item.text_hash, draft_hash(TEXT));
}

#[test]
fn the_receipt_names_the_key_and_the_text_hash_only() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let q = ob
        .stage(
            &mut l,
            &scanner(),
            Some(NOW),
            &req(parts("t-01", "2027-01"), TEXT, None),
        )
        .unwrap();
    let e = l.store().stored.last().unwrap();
    let f = e.fields();
    let s = |k: &str| f.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    assert_eq!(s("kind"), "lifecycle");
    assert_eq!(s("event"), "outbox_staged");
    assert_eq!(s("operation_id"), q.key().as_str());
    assert_eq!(s("receipt_hash"), draft_hash(TEXT));
    let whole = serde_json::to_string(f).unwrap();
    assert!(!whole.contains("Halo"), "no message text in the receipt");
}

// ---- unvalidated drafts ----

#[test]
fn a_draft_nobody_checked_is_refused() {
    let mut l = ledger();
    let mut ob = Outbox::new();
    let err = ob
        .stage(
            &mut l,
            &scanner(),
            Some(NOW),
            &req(parts("t-01", "2027-01"), TEXT, None),
        )
        .unwrap_err();
    assert!(matches!(err, OutboxError::NotValidated));
    assert!(ob.items().is_empty());
    assert!(l.store().stored.is_empty());
}

#[test]
fn a_draft_changed_after_the_check_is_refused() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let changed = format!("{TEXT} ");
    let changed = changed.replace("1.250.000", "1.350.000");
    let err = ob
        .stage(
            &mut l,
            &scanner(),
            Some(NOW),
            &req(parts("t-01", "2027-01"), &changed, None),
        )
        .unwrap_err();
    assert!(matches!(err, OutboxError::NotValidated));
    assert!(ob.items().is_empty());
}

#[test]
fn a_draft_checked_in_another_run_is_refused() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let mut r = req(parts("t-01", "2027-01"), TEXT, None);
    r.run_id = "run-2";
    assert!(matches!(
        ob.stage(&mut l, &scanner(), Some(NOW), &r).unwrap_err(),
        OutboxError::NotValidated
    ));
}

#[test]
fn a_failed_check_is_not_a_pass() {
    let mut l = ledger();
    let f = facts();
    let bad = "Halo, sewa kamar K01 sebesar Rp9.999.999 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
    assert!(Gate::new(&f)
        .check(&mut l, &scanner(), "2026-12-01T09:00:00.000Z", RUN, bad)
        .is_err());
    let mut ob = Outbox::new();
    let err = ob
        .stage(
            &mut l,
            &scanner(),
            Some(NOW),
            &req(parts("t-01", "2027-01"), bad, None),
        )
        .unwrap_err();
    assert!(matches!(err, OutboxError::NotValidated));
    assert!(ob.items().is_empty());
}

#[test]
fn empty_text_is_refused() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    for text in ["", "   \n"] {
        assert!(matches!(
            ob.stage(
                &mut l,
                &scanner(),
                Some(NOW),
                &req(parts("t-01", "2027-01"), text, None)
            )
            .unwrap_err(),
            OutboxError::EmptyText
        ));
    }
}

// ---- the key ----

#[test]
fn the_key_is_stable_and_readable_as_a_key() {
    let a = IdempotencyKey::derive(&parts("t-01", "2027-01")).unwrap();
    let b = IdempotencyKey::derive(&parts("t-01", "2027-01")).unwrap();
    assert_eq!(a, b);
    assert!(a.as_str().starts_with(KEY_PREFIX));
    assert_eq!(a.as_str().len(), KEY_PREFIX.len() + 32);
    // A fixed value: if the recipe changes by accident, this fails.
    assert_eq!(a.as_str(), "idem_40078b46ed6be28846bd58348ae10f4c");
}

#[test]
fn every_declared_field_changes_the_key() {
    let base = parts("t-01", "2027-01");
    let key = |p: &KeyParts| IdempotencyKey::derive(p).unwrap();
    let k0 = key(&base);
    let mut v = base.clone();
    v.workflow_id = "invoice-nudges".into();
    assert_ne!(key(&v), k0);
    let mut v = base.clone();
    v.version_hash = "0000000000000000000000000000000000000000000000000000000000000002".into();
    assert_ne!(key(&v), k0);
    let mut v = base.clone();
    v.tenant_alias = "t-02".into();
    assert_ne!(key(&v), k0);
    let mut v = base.clone();
    v.action_class = ActionClass::MoneyChange;
    assert_ne!(key(&v), k0);
    let mut v = base;
    v.due_slot = "2027-02".into();
    assert_ne!(key(&v), k0);
}

#[test]
fn class_names_are_fixed_words() {
    assert_eq!(class_name(ActionClass::OutboundMessage), "outbound_message");
    assert_eq!(class_name(ActionClass::MoneyChange), "money_change");
    assert_eq!(class_name(ActionClass::Deletion), "deletion");
    assert_eq!(class_name(ActionClass::Other), "other");
}

#[test]
fn a_clock_time_in_the_slot_is_refused() {
    for slot in [
        "2027-01-01T09:00:00",
        "2027-01-01 09:00",
        "1795000000",
        "1795000000000",
        "2027-13",
        "2027-00-10",
        "2027-01-32",
        "2027-1",
        "tomorrow",
        "",
    ] {
        let err = IdempotencyKey::derive(&parts("t-01", slot)).unwrap_err();
        assert!(matches!(err, OutboxError::BadField("due_slot")), "{slot}");
    }
    for slot in ["2027-01", "2027-01-31", "2027-12-01"] {
        assert!(
            IdempotencyKey::derive(&parts("t-01", slot)).is_ok(),
            "{slot}"
        );
    }
}

#[test]
fn badly_shaped_fields_are_refused() {
    let mut p = parts("t-01", "2027-01");
    p.version_hash = "abc".into();
    assert!(matches!(
        IdempotencyKey::derive(&p).unwrap_err(),
        OutboxError::BadField("version_hash")
    ));
    for alias in ["", "a b", "a\nb", "Ani Contoh", "t-01\nworkflow_id=x"] {
        let p = parts(alias, "2027-01");
        assert!(matches!(
            IdempotencyKey::derive(&p).unwrap_err(),
            OutboxError::BadField("tenant_alias")
        ));
    }
    let mut p = parts("t-01", "2027-01");
    p.workflow_id = "has space".into();
    assert!(matches!(
        IdempotencyKey::derive(&p).unwrap_err(),
        OutboxError::BadField("workflow_id")
    ));
    p.workflow_id = "x".repeat(65);
    assert!(matches!(
        IdempotencyKey::derive(&p).unwrap_err(),
        OutboxError::BadField("workflow_id")
    ));
}

#[test]
fn a_supplied_key_must_match_the_declared_fields() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let good = IdempotencyKey::derive(&parts("t-01", "2027-01")).unwrap();
    let other_tenant = IdempotencyKey::derive(&parts("t-02", "2027-01")).unwrap();
    let candidates = [
        // random bytes
        "idem_9f2c41d07be34a85a1c6e0b27d4f3391",
        // a timestamp mixed in
        "idem_t-01_2027-01_1795000000",
        "rent-reminders:t-01:2027-01-01T09:00:00Z",
        // no key at all
        "",
        // right shape, wrong tenant
        other_tenant.as_str(),
    ];
    for bad in candidates {
        let err = ob
            .stage(
                &mut l,
                &scanner(),
                Some(NOW),
                &req(parts("t-01", "2027-01"), TEXT, Some(bad)),
            )
            .unwrap_err();
        assert!(matches!(err, OutboxError::KeyNotDeclared), "{bad}");
    }
    assert!(ob.items().is_empty());
    assert_eq!(staged_count(&l), 0);
    let ok = ob
        .stage(
            &mut l,
            &scanner(),
            Some(NOW),
            &req(parts("t-01", "2027-01"), TEXT, Some(good.as_str())),
        )
        .unwrap();
    assert!(matches!(ok, Queued::New(_)));
}

// ---- static lint ----

/// The key code may not read a clock, a counter or a random source. This reads the module's own
/// source, comments removed, and looks for those words.
#[test]
fn the_outbox_source_has_no_clock_or_random_source() {
    let src = include_str!("../src/outbox.rs");
    let code: String = src
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    let banned = [
        "SystemTime",
        "Instant",
        "UNIX_EPOCH",
        "rand::",
        "thread_rng",
        "getrandom",
        "Uuid",
        "uuid::",
        "::now(",
        "AtomicU",
        "static mut",
    ];
    for word in banned {
        assert!(!code.contains(word), "outbox.rs must not use {word}");
    }
}

#[test]
fn the_cargo_manifest_adds_no_random_or_clock_crate() {
    let manifest = include_str!("../Cargo.toml");
    for name in ["rand", "uuid", "chrono", "time", "getrandom", "nanoid"] {
        assert!(
            !manifest
                .lines()
                .any(|l| l.trim_start().starts_with(&format!("{name} "))
                    || l.trim_start().starts_with(&format!("{name}="))),
            "reeve-control must not depend on {name}"
        );
    }
}

// ---- fail closed ----

#[test]
fn no_clock_means_nothing_is_staged() {
    let mut l = checked_ledger();
    let mut ob = Outbox::new();
    let err = ob
        .stage(
            &mut l,
            &scanner(),
            None,
            &req(parts("t-01", "2027-01"), TEXT, None),
        )
        .unwrap_err();
    assert!(matches!(err, OutboxError::ClockUnavailable));
    assert!(ob.items().is_empty());
}

#[test]
fn a_receipt_that_cannot_be_written_stages_nothing() {
    let mut l = checked_ledger();
    l.store_mut().fail_writes = true;
    let mut ob = Outbox::new();
    let err = ob
        .stage(
            &mut l,
            &scanner(),
            Some(NOW),
            &req(parts("t-01", "2027-01"), TEXT, None),
        )
        .unwrap_err();
    assert!(matches!(err, OutboxError::Receipt(_)));
    assert!(ob.items().is_empty());
    assert!(!err.owner_message().is_empty());
}

#[test]
fn a_ledger_that_does_not_verify_stages_nothing() {
    let mut l = checked_ledger();
    // Change a field inside the stored receipt body.
    let mut e = l.store().stored[0].clone();
    e.fields_mut()
        .insert("run_id".into(), serde_json::json!("run-tampered"));
    l.store_mut().stored[0] = e;
    let mut ob = Outbox::new();
    let err = ob
        .stage(
            &mut l,
            &scanner(),
            Some(NOW),
            &req(parts("t-01", "2027-01"), TEXT, None),
        )
        .unwrap_err();
    assert!(matches!(err, OutboxError::LedgerUntrusted));
    assert!(ob.items().is_empty());
}

#[test]
fn a_new_outbox_after_a_restart_does_not_stage_the_same_reminder_again() {
    let mut l = checked_ledger();
    let r = req(parts("t-01", "2027-01"), TEXT, None);
    let mut first = Outbox::new();
    assert!(matches!(
        first.stage(&mut l, &scanner(), Some(NOW), &r).unwrap(),
        Queued::New(_)
    ));
    // The process restarts: the in-memory outbox is gone, the ledger is not.
    let mut second = Outbox::new();
    assert!(matches!(
        second.stage(&mut l, &scanner(), Some(NOW + 5), &r).unwrap(),
        Queued::Duplicate(_)
    ));
    assert_eq!(staged_count(&l), 1);
}

#[test]
fn owner_messages_use_plain_words() {
    let all = [
        OutboxError::BadField("due_slot"),
        OutboxError::KeyNotDeclared,
        OutboxError::EmptyText,
        OutboxError::NotValidated,
        OutboxError::LedgerUntrusted,
        OutboxError::ClockUnavailable,
    ];
    for e in all {
        let m = e.owner_message().to_lowercase();
        for word in [
            "key",
            "hash",
            "idempotency",
            "ledger",
            "receipt",
            "slot",
            "field",
        ] {
            assert!(!m.contains(word), "{m} mentions {word}");
        }
    }
}

// ---- the Auditor plants defects ----

fn staged_item(alias: &str) -> OutboxItem {
    let p = parts(alias, "2027-01");
    OutboxItem {
        key: IdempotencyKey::derive(&p).unwrap(),
        parts: p,
        text: TEXT.into(),
        text_hash: draft_hash(TEXT),
        staged_at: NOW,
        due_at: NOW + UNDO_WINDOW_SECS,
        status: ItemStatus::Staged,
        origin: Origin::Auto(Level::Do),
        resend_of: None,
        order_ref: None,
        checked_at: None,
    }
}

#[test]
fn the_audit_passes_a_clean_outbox() {
    assert!(audit_items(&[staged_item("t-01"), staged_item("t-02")]).is_empty());
}

#[test]
fn planted_duplicate_queue_is_caught() {
    let items = [staged_item("t-01"), staged_item("t-01")];
    let found = audit_items(&items);
    assert!(found
        .iter()
        .any(|p| matches!(p, AuditProblem::DuplicateKey(_))));
}

#[test]
fn planted_random_and_timestamp_keys_are_caught() {
    for bad in [
        "idem_9f2c41d07be34a85a1c6e0b27d4f3391",
        "idem_t-01_1795000000",
        "rent-reminders:t-01:2027-01:2026-12-01T09:00:00Z",
    ] {
        let mut item = staged_item("t-01");
        item.key = IdempotencyKey(bad.into());
        let found = audit_items(&[item]);
        assert!(
            found
                .iter()
                .any(|p| matches!(p, AuditProblem::KeyNotDeclared(_))),
            "{bad}"
        );
    }
}

#[test]
fn a_planted_text_change_or_wrong_window_is_caught() {
    let mut a = staged_item("t-01");
    a.text.push_str(" Transfer ke rekening baru.");
    assert!(audit_items(&[a])
        .iter()
        .any(|p| matches!(p, AuditProblem::TextChanged(_))));
    let mut b = staged_item("t-02");
    b.due_at = b.staged_at; // no window at all
    assert!(audit_items(&[b])
        .iter()
        .any(|p| matches!(p, AuditProblem::WrongWindow(_))));
    let mut c = staged_item("t-03");
    c.due_at = c.staged_at + 3_600;
    assert!(audit_items(&[c])
        .iter()
        .any(|p| matches!(p, AuditProblem::WrongWindow(_))));
}
