//! T-VF-851: hash chain links, write-ahead append, and a pause when the write fails.

use reeve_receipts::*;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

fn receipt(n: usize) -> Body {
    Body::Receipt {
        at: format!("2026-12-01T09:{n:02}:00.000Z"),
        receipt_hash: sha256_hex(n.to_string().as_bytes()),
        run_id: format!("run-{n:03}"),
        verdict: "pass".into(),
        score: None,
        position: None,
        planted: None,
        caught: None,
        suite_version: None,
    }
}

fn temp_file(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("reeve-receipts-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("ledger.jsonl")
}

#[test]
fn ten_receipts_link_each_prev_to_the_hash_before() {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    for n in 0..10 {
        ledger.append(&receipt(n)).unwrap();
    }
    let entries = ledger.store().stored.clone();
    assert_eq!(entries[0].prev(), Some("genesis"));
    for n in 1..10 {
        assert_eq!(entries[n].prev(), entries[n - 1].entry_hash());
        assert_eq!(entries[n].seq(), Some(n as i64));
    }
    assert_eq!(verify(&entries), Ok(()));
}

/// A store that writes a log line, so a test can see what happened before the send.
struct LoggedStore {
    inner: MemoryStore,
    log: Rc<RefCell<Vec<&'static str>>>,
}

impl Store for LoggedStore {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        self.inner.entries()
    }
    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        self.inner.write(entry)?;
        self.log.borrow_mut().push("stored");
        Ok(())
    }
}

#[test]
fn the_receipt_is_stored_before_the_send_runs() {
    let log = Rc::new(RefCell::new(vec![]));
    let mut ledger = Ledger::open(LoggedStore {
        inner: MemoryStore::default(),
        log: log.clone(),
    })
    .unwrap();
    let sent = ledger.write_ahead(&receipt(0), |entry| {
        log.borrow_mut().push("sent");
        entry.seq()
    });
    assert_eq!(sent, Ok(Some(0)));
    assert_eq!(*log.borrow(), vec!["stored", "sent"]);
}

#[test]
fn a_failed_write_means_zero_sends_and_a_pause() {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    ledger.append(&receipt(0)).unwrap();
    let mut sends = 0;

    // The store breaks only after the ledger is open.
    let mut broken = Ledger::open(MemoryStore {
        stored: ledger.store().stored.clone(),
        fail_writes: true,
    })
    .unwrap();
    let err = broken.write_ahead(&receipt(1), |_| sends += 1).unwrap_err();
    assert!(matches!(err, LedgerError::Write(_)));
    assert_eq!(err.owner_message(), "Reeve could not record this. Paused.");
    assert_eq!(sends, 0);
    assert!(broken.is_paused());
    assert_eq!(broken.store().stored.len(), 1);

    // Paused: even a healthy store is not written to until `resume`.
    broken.store_mut().fail_writes = false;
    assert_eq!(
        broken.write_ahead(&receipt(1), |_| sends += 1),
        Err(LedgerError::Paused)
    );
    assert_eq!(sends, 0);

    // After the cause is fixed the chain continues with no gap and no repeat.
    broken.resume().unwrap();
    broken.write_ahead(&receipt(1), |_| sends += 1).unwrap();
    assert_eq!(sends, 1);
    let entries = broken.store().stored.clone();
    assert_eq!(
        entries.iter().map(|e| e.seq().unwrap()).collect::<Vec<_>>(),
        vec![0, 1]
    );
    assert_eq!(verify(&entries), Ok(()));
}

#[test]
fn a_file_that_cannot_be_written_means_zero_sends() {
    let blocker = temp_file("blocked");
    std::fs::create_dir_all(blocker.parent().unwrap()).unwrap();
    std::fs::write(&blocker, "not a folder").unwrap();
    // The ledger path sits below a plain file, so the folder cannot be created.
    let mut ledger = Ledger::open(FileStore::new(blocker.join("inner/ledger.jsonl"))).unwrap();
    let mut sends = 0;
    assert!(matches!(
        ledger.write_ahead(&receipt(0), |_| sends += 1),
        Err(LedgerError::Write(_))
    ));
    assert_eq!(sends, 0);
    std::fs::remove_dir_all(blocker.parent().unwrap()).unwrap();
}

#[test]
fn the_file_ledger_survives_a_restart_and_a_one_byte_edit_is_found_at_receipt_3() {
    let path = temp_file("restart");
    {
        let mut ledger = Ledger::open(FileStore::new(&path)).unwrap();
        for n in 0..5 {
            ledger.append(&receipt(n)).unwrap();
        }
    }
    // Reopen: the chain continues, it does not start over.
    let mut ledger = Ledger::open(FileStore::new(&path)).unwrap();
    assert_eq!(ledger.append(&receipt(5)).unwrap().seq(), Some(5));
    assert_eq!(verify(&read_entries(&path).unwrap()), Ok(()));

    // Edit one byte inside receipt 3 (line 3, seq 2): the verdict "pass" becomes "pasS".
    let text = std::fs::read_to_string(&path).unwrap();
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    assert!(lines[2].contains("\"verdict\":\"pass\""));
    lines[2] = lines[2].replace("\"verdict\":\"pass\"", "\"verdict\":\"pasS\"");
    std::fs::write(&path, lines.join("\n") + "\n").unwrap();
    let b = verify(&read_entries(&path).unwrap()).unwrap_err();
    assert_eq!((b.index, b.seq), (2, Some(2)));
    // A broken ledger refuses to open for appending.
    assert!(matches!(
        Ledger::open(FileStore::new(&path)),
        Err(LedgerError::Broken(_))
    ));
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn a_half_written_line_is_reported_not_skipped() {
    let path = temp_file("half");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "{\"kind\":\"rec").unwrap();
    assert_eq!(
        read_entries(&path).unwrap_err(),
        StoreError::Corrupt { line: 1 }
    );
    assert!(matches!(
        Ledger::open(FileStore::new(&path)),
        Err(LedgerError::Read(_))
    ));
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

/// A step that was cut off after its first receipts is done again: the chain is the one it would
/// have been, and nothing else is taken for it.
#[test]
fn a_step_that_was_cut_off_is_done_again_without_a_second_receipt() {
    let all: Vec<Body> = (0..4).map(receipt).collect();
    let mut whole = Ledger::open(MemoryStore::default()).unwrap();
    for body in &all {
        whole.append(body).unwrap();
    }
    let whole = whole.store().entries().unwrap();
    for cut in 1..=4 {
        let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
        for body in &all[..cut] {
            ledger.append(body).unwrap();
        }
        // The step was receipts 2 to 4.
        ledger.expect_again(whole[1..cut].to_vec());
        for body in &all[1..] {
            ledger.append(body).unwrap();
        }
        assert_eq!(ledger.stop_expecting(), 0);
        assert_eq!(ledger.store().entries().unwrap(), whole, "cut {cut}");
    }
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    for body in &all[..3] {
        ledger.append(body).unwrap();
    }
    ledger.expect_again(whole[1..3].to_vec());
    assert!(matches!(
        ledger.append(&all[2]),
        Err(LedgerError::NotTheSame)
    ));
    assert_eq!(ledger.store().entries().unwrap().len(), 3);
    // It is no pause: afterwards the ledger goes on.
    assert_eq!(ledger.stop_expecting(), 2);
    ledger.append(&all[3]).unwrap();
    assert_eq!(ledger.store().entries().unwrap(), whole);
}
