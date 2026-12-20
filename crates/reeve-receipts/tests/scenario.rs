//! T-VF-850 and T-VF-851: the INC-1 scenario writes a receipt for every step, none of them holds
//! real personal data, and a ledger failure means nothing is sent. Everything below is invented
//! ("Contoh" means "example"). The sender is a mock. To rewrite the fixture after a deliberate change:
//! `REEVE_UPDATE_FIXTURES=1 cargo test -p reeve-receipts --test scenario`.

use reeve_receipts::*;
use std::path::PathBuf;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/06-design/rnd/fixtures/receipt-scenario-inc1.jsonl")
}

fn sender() -> MockSender {
    MockSender {
        fail_for: vec![demo_failing_phone()],
        ..MockSender::default()
    }
}

fn run_demo() -> (Vec<Entry>, Report, MockSender) {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let mut s = sender();
    let report = run_scenario(&mut ledger, &demo_customers(), &mut s).unwrap();
    (ledger.store().stored.clone(), report, s)
}

fn text(entries: &[Entry]) -> String {
    entries.iter().map(|e| e.line().unwrap() + "\n").collect()
}

fn field<'a>(e: &'a Entry, key: &str) -> Option<&'a str> {
    e.fields().get(key).and_then(|v| v.as_str())
}

#[test]
fn every_step_has_a_receipt_and_the_chain_verifies() {
    let (entries, report, _) = run_demo();
    assert_eq!(verify(&entries), Ok(()));
    assert_eq!(report.entries, entries.len());

    let lifecycle: Vec<&str> = entries
        .iter()
        .filter(|e| field(e, "kind") == Some("lifecycle"))
        .filter_map(|e| field(e, "event"))
        .collect();
    for event in [
        "schedule_started",
        "schedule_skipped",
        "validator_passed",
        "validator_failed",
        "outbox_staged",
        "outbox_undone",
    ] {
        assert!(
            lifecycle.contains(&event),
            "missing lifecycle event {event}"
        );
    }
    let operations: Vec<&str> = entries
        .iter()
        .filter(|e| field(e, "kind") == Some("operation"))
        .filter_map(|e| field(e, "event"))
        .collect();
    for event in [
        "send_started",
        "message_sent",
        "reply_received",
        "blocked",
        "exception_raised",
    ] {
        assert!(
            operations.contains(&event),
            "missing operation event {event}"
        );
    }
    for kind in ["approval", "decision", "receipt"] {
        assert!(
            entries.iter().any(|e| field(e, "kind") == Some(kind)),
            "missing {kind}"
        );
    }
    assert_eq!(
        field(entries.last().unwrap(), "kind"),
        Some("receipt"),
        "the run ends with its audit receipt"
    );
}

#[test]
fn each_customer_ends_as_planned() {
    let (_, report, s) = run_demo();
    assert_eq!(report.sent, vec!["K01"]);
    let not_sent: Vec<(&str, &str)> = report
        .not_sent
        .iter()
        .map(|(a, r)| (a.as_str(), r.as_str()))
        .collect();
    assert_eq!(
        not_sent,
        vec![
            ("K02", "quiet_hours"),
            ("K03", "amount_mismatch"),
            ("K04", "duplicate"),
            ("K05", "send_failed"),
        ]
    );
    // One message left, one send failed. The three skipped or stopped ones never reached the sender.
    assert_eq!(s.delivered.len(), 1);
    assert_eq!(s.attempts.len(), 2);
}

#[test]
fn no_real_name_phone_or_email_reaches_the_ledger() {
    let (entries, _, s) = run_demo();
    let customers = demo_customers();
    let scanner = PiiScanner::new(customers.iter().map(|c| c.name.as_str()));
    assert_eq!(scanner.scan_entries(&entries), vec![]);

    // The raw text too, so a field the scanner did not look at would still show up.
    let ledger_text = text(&entries).to_lowercase();
    for c in &customers {
        for secret in [&c.name, &c.phone, &c.email] {
            assert!(
                !ledger_text.contains(&secret.to_lowercase()),
                "the ledger holds a real value"
            );
        }
    }
    // The message to the customer does hold the real name: that is what a sender needs.
    assert!(s.delivered[0].1.contains("Sari Contoh"));
}

#[test]
fn aliases_are_stable_between_runs() {
    let (first, _, _) = run_demo();
    let (second, _, _) = run_demo();
    assert_eq!(text(&first), text(&second));

    let aliases = Aliases::new(demo_customers().iter().map(|c| c.name.as_str()));
    assert_eq!(aliases.alias("Sari Contoh").as_deref(), Some("K01"));
    assert_eq!(aliases.alias("Agus Contoh").as_deref(), Some("K05"));
    assert_eq!(aliases.alias("Nobody Contoh"), None);
}

#[test]
fn a_ledger_that_cannot_write_means_no_sends() {
    let mut ledger = Ledger::open(MemoryStore {
        fail_writes: true,
        ..MemoryStore::default()
    })
    .unwrap();
    let mut s = sender();
    let result = run_scenario(&mut ledger, &demo_customers(), &mut s);
    assert!(matches!(result, Err(GuardError::Ledger(_))));
    assert_eq!(s.attempts.len(), 0);
    assert!(ledger.is_paused());
}

/// A store that works for `ok_writes` writes, then refuses.
struct FailsAfter {
    inner: MemoryStore,
    ok_writes: usize,
}

impl Store for FailsAfter {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        self.inner.entries()
    }
    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        if self.ok_writes == 0 {
            return Err(StoreError::Io("write refused (test)".into()));
        }
        self.ok_writes -= 1;
        self.inner.write(entry)
    }
}

#[test]
fn whenever_the_ledger_fails_no_send_goes_out_unrecorded() {
    let total = run_demo().0.len();
    for ok_writes in 0..total {
        let mut ledger = Ledger::open(FailsAfter {
            inner: MemoryStore::default(),
            ok_writes,
        })
        .unwrap();
        let mut s = sender();
        let result = run_scenario(&mut ledger, &demo_customers(), &mut s);
        assert!(
            result.is_err(),
            "failing after {ok_writes} writes must stop the run"
        );
        let stored = ledger.store().inner.stored.clone();
        let started = stored
            .iter()
            .filter(|e| field(e, "event") == Some("send_started"))
            .count();
        assert_eq!(
            s.attempts.len(),
            started,
            "every send has its receipt first (failing after {ok_writes} writes)"
        );
        assert_eq!(verify(&stored), Ok(()));
    }
}

#[test]
fn a_leak_in_the_scenario_is_blocked() {
    let mut customers = demo_customers();
    // A careless invoice number that holds the real name: the gate must stop the run before any send.
    customers[0].invoice = "INV for Sari Contoh".into();
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    let mut s = sender();
    let result = run_scenario(&mut ledger, &customers, &mut s);
    assert!(matches!(result, Err(GuardError::RawPii(_))));
    assert_eq!(s.attempts.len(), 0);
}

#[test]
fn the_fixture_matches_and_verifies_from_disk() {
    let (entries, _, _) = run_demo();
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
