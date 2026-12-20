//! T-VF-815: no draft reaches the outbox or the mock chat without a Validator pass and a receipt.
//!
//! Every value here is invented. The pack check is the boarding-house amount, room and date check,
//! used as one example of a pack; the gate itself is the same for any kind of draft.

use reeve_packs::boarding_house::{fixture_records, verify_draft, Record};
use reeve_receipts::{Ledger, MemoryStore, PiiScanner};
use reeve_verify::validator::Facts;
use reeve_verify::{draft_hash, Gate, GateError, MockChat, Outbox};

const RUN: &str = "run-1";
const GOOD: &str =
    "Halo, sewa kamar K01 sebesar Rp1.250.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";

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

fn k01() -> Record {
    fixture_records().remove(0)
}

fn at(n: u32) -> String {
    format!("2026-12-01T09:{n:02}:00.000Z")
}

fn kinds(l: &Ledger<MemoryStore>) -> Vec<String> {
    l.store()
        .stored
        .iter()
        .map(|e| {
            let f = e.fields();
            let s = |k: &str| f.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            format!("{}:{}", s("kind"), s("event"))
        })
        .collect()
}

#[test]
fn a_checked_draft_is_staged_and_delivered() {
    let (f, rec) = (facts(), k01());
    let pack = move |t: &str| -> Vec<String> {
        verify_draft(t, &rec)
            .iter()
            .map(|m| m.class().id().to_string())
            .collect()
    };
    let mut gate = Gate::new(&f);
    gate.extra.push(&pack);
    let (mut l, s) = (ledger(), scanner());
    gate.check(&mut l, &s, &at(1), RUN, GOOD)
        .expect("good draft passes");
    let (mut outbox, mut chat) = (Outbox::default(), MockChat::default());
    outbox.stage(&mut l, &s, &at(2), RUN, GOOD).expect("staged");
    chat.deliver(&l, RUN, GOOD).expect("delivered");
    assert_eq!(outbox.staged(), [GOOD]);
    assert_eq!(chat.delivered(), [GOOD]);
    assert_eq!(
        kinds(&l),
        ["lifecycle:validator_passed", "lifecycle:outbox_staged"]
    );
}

#[test]
fn bypass_straight_to_the_outbox_fails_at_the_gate() {
    let (mut l, s) = (ledger(), scanner());
    let mut outbox = Outbox::default();
    let err = outbox.stage(&mut l, &s, &at(1), RUN, GOOD).unwrap_err();
    assert!(matches!(err, GateError::NoReceipt), "{err}");
    assert!(outbox.staged().is_empty());
    assert!(
        kinds(&l).is_empty(),
        "a refused draft writes no staged receipt"
    );
}

#[test]
fn bypass_straight_to_the_mock_chat_fails_at_the_gate() {
    let l = ledger();
    let mut chat = MockChat::default();
    assert!(matches!(
        chat.deliver(&l, RUN, GOOD),
        Err(GateError::NoReceipt)
    ));
    assert!(chat.delivered().is_empty());
}

#[test]
fn a_draft_that_failed_the_validator_cannot_move_on() {
    let f = facts();
    let bad = "Sewa Rp9.999.999 hari ini. Dibuat dengan bantuan AI.";
    let (mut l, s) = (ledger(), scanner());
    let err = Gate::new(&f)
        .check(&mut l, &s, &at(1), RUN, bad)
        .unwrap_err();
    assert!(
        matches!(&err, GateError::Failed(c) if c == &["R10"]),
        "{err}"
    );
    assert_eq!(kinds(&l), ["lifecycle:validator_failed"]);
    let mut outbox = Outbox::default();
    assert!(matches!(
        outbox.stage(&mut l, &s, &at(2), RUN, bad),
        Err(GateError::NoReceipt)
    ));
    let mut chat = MockChat::default();
    assert!(chat.deliver(&l, RUN, bad).is_err());
}

#[test]
fn a_pack_mismatch_blocks_even_when_the_validator_passes() {
    // The price 1.350.000 is in the catalog, so the Validator passes it, but K01 owes 1.250.000.
    let mut f = facts();
    f.prices.push(1_350_000);
    let wrong = "Halo, sewa kamar K01 sebesar Rp1.350.000 jatuh tempo 2027-01-01. Dibuat dengan bantuan AI.";
    let rec = k01();
    let pack = move |t: &str| -> Vec<String> {
        verify_draft(t, &rec)
            .iter()
            .map(|m| m.class().id().to_string())
            .collect()
    };
    let mut gate = Gate::new(&f);
    let (mut l, s) = (ledger(), scanner());
    gate.check(&mut l, &s, &at(1), RUN, wrong)
        .expect("fixed rules alone pass");
    gate.extra.push(&pack);
    let err = gate.check(&mut l, &s, &at(2), RUN, wrong).unwrap_err();
    assert!(
        matches!(err, GateError::Failed(ref c) if !c.is_empty()),
        "{err}"
    );
}

#[test]
fn a_draft_changed_after_the_check_is_refused() {
    let f = facts();
    let (mut l, s) = (ledger(), scanner());
    Gate::new(&f).check(&mut l, &s, &at(1), RUN, GOOD).unwrap();
    let edited = GOOD.replace("1.250.000", "1.260.000");
    let mut outbox = Outbox::default();
    assert!(matches!(
        outbox.stage(&mut l, &s, &at(2), RUN, &edited),
        Err(GateError::NoReceipt)
    ));
    assert_ne!(draft_hash(GOOD), draft_hash(&edited));
}

#[test]
fn a_receipt_from_another_run_does_not_count() {
    let f = facts();
    let (mut l, s) = (ledger(), scanner());
    Gate::new(&f)
        .check(&mut l, &s, &at(1), "run-1", GOOD)
        .unwrap();
    let mut chat = MockChat::default();
    assert!(matches!(
        chat.deliver(&l, "run-2", GOOD),
        Err(GateError::NoReceipt)
    ));
}

#[test]
fn a_tampered_ledger_is_not_trusted() {
    let f = facts();
    let (mut l, s) = (ledger(), scanner());
    Gate::new(&f).check(&mut l, &s, &at(1), RUN, GOOD).unwrap();
    // Change the run id inside the stored receipt: the chain no longer verifies.
    l.store_mut().stored[0]
        .fields_mut()
        .insert("run_id".into(), "run-9".into());
    let mut chat = MockChat::default();
    assert!(matches!(
        chat.deliver(&l, "run-9", GOOD),
        Err(GateError::LedgerUntrusted)
    ));
}

#[test]
fn the_failure_receipt_holds_a_code_not_the_draft() {
    let f = facts();
    let bad = "Hubungi Ani Contoh di 081200000001. Dibuat dengan bantuan AI.";
    let (mut l, s) = (ledger(), scanner());
    assert!(Gate::new(&f).check(&mut l, &s, &at(1), RUN, bad).is_err());
    let line = l.store().stored[0].line().unwrap();
    assert!(
        !line.contains("Ani Contoh") && !line.contains("0812"),
        "{line}"
    );
    assert!(line.contains("\"reason\":\"R24\""), "{line}");
}
