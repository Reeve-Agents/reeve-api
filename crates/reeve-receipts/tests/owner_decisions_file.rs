//! T-VF-811 Auditor check: the offline verifier exits 0 on the audit and owner-decision ledger
//! (written by `reeve-verify`, `tests/ledger_bridge.rs`) and fails on one changed byte.

use std::path::PathBuf;
use std::process::Command;

fn file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/06-design/rnd/fixtures/receipt-owner-decisions.jsonl")
}

#[test]
fn the_verify_command_accepts_the_ledger_and_fails_on_one_changed_byte() {
    let exe = env!("CARGO_BIN_EXE_verify-ledger");
    let out = Command::new(exe).arg(file()).output().unwrap();
    assert_eq!(out.status.code(), Some(0));

    let mut bytes = std::fs::read(file()).unwrap();
    // Change one byte inside the first score (91 becomes 92), a value that still parses.
    let at = bytes
        .windows(11)
        .position(|w| w == b"\"score\":91,")
        .expect("the fixture has the first audit score");
    bytes[at + 9] = b'2';
    let copy = std::env::temp_dir().join(format!(
        "reeve-owner-decisions-{}.jsonl",
        std::process::id()
    ));
    std::fs::write(&copy, bytes).unwrap();
    let out = Command::new(exe).arg(&copy).output().unwrap();
    std::fs::remove_file(&copy).ok();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains('0'),
        "names seq 0"
    );
}
