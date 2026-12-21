use reeve_receipts::backup::{manifest, restore, verify_backup, Refusal};
use std::{
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};
static COUNTER: AtomicUsize = AtomicUsize::new(0);
fn fixture() -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!(
        "reeve-backup-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&p).unwrap();
    fs::create_dir(p.join("source")).unwrap();
    fs::write(
        p.join("source/ledger.jsonl"),
        include_bytes!("../../../docs/06-design/rnd/fixtures/receipt-chain-20.jsonl"),
    )
    .unwrap();
    fs::write(p.join("source/state.txt"), b"synthetic state").unwrap();
    p
}
#[test]
fn clean_restore_and_idempotent_repeat() {
    let p = fixture();
    let m = manifest(&p.join("source")).unwrap();
    verify_backup(&p.join("source"), &m).unwrap();
    restore(&p.join("source"), &m, &p.join("restored")).unwrap();
    restore(&p.join("source"), &m, &p.join("restored")).unwrap();
    assert_eq!(
        fs::read(p.join("source/state.txt")).unwrap(),
        fs::read(p.join("restored/state.txt")).unwrap()
    );
    fs::remove_dir_all(p).unwrap();
}
#[test]
fn changed_missing_extra_and_busy_target_are_refused_before_restore() {
    let p = fixture();
    let source = p.join("source");
    let m = manifest(&source).unwrap();
    let target = p.join("target");
    fs::write(source.join("state.txt"), b"changed").unwrap();
    assert_eq!(restore(&source, &m, &target), Err(Refusal::Changed));
    assert!(!target.exists());
    fs::remove_file(source.join("state.txt")).unwrap();
    assert_eq!(verify_backup(&source, &m), Err(Refusal::Missing));
    fs::write(source.join("state.txt"), b"synthetic state").unwrap();
    fs::write(source.join("extra.txt"), b"extra").unwrap();
    assert_eq!(verify_backup(&source, &m), Err(Refusal::Extra));
    fs::remove_file(source.join("extra.txt")).unwrap();
    fs::create_dir(&target).unwrap();
    fs::write(target.join("existing.txt"), b"keep").unwrap();
    assert_eq!(restore(&source, &m, &target), Err(Refusal::TargetBusy));
    assert_eq!(fs::read(target.join("existing.txt")).unwrap(), b"keep");
    fs::remove_dir_all(p).unwrap();
}
#[test]
fn invalid_ledger_and_changed_manifest_are_refused() {
    let p = fixture();
    let source = p.join("source");
    let mut m = manifest(&source).unwrap();
    m.overall.clear();
    assert_eq!(verify_backup(&source, &m), Err(Refusal::BadManifest));
    fs::write(source.join("ledger.jsonl"), b"{}\n").unwrap();
    assert_eq!(manifest(&source), Err(Refusal::BadLedger));
    for reason in [
        Refusal::Missing,
        Refusal::Extra,
        Refusal::Changed,
        Refusal::BadManifest,
        Refusal::BadLedger,
        Refusal::TargetBusy,
        Refusal::InvalidName,
        Refusal::Io,
    ] {
        let (en, id) = reason.lines();
        assert!(!en.is_empty() && !id.is_empty());
    }
    fs::remove_dir_all(p).unwrap();
}
