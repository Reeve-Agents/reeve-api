use reeve_workflow::checkpoint::{run_once, Checkpoints, Next, State};
use reeve_workflow::checkpoint_file::FileCheckpoints;
use std::sync::atomic::{AtomicUsize, Ordering};

static SERIAL: AtomicUsize = AtomicUsize::new(0);
fn path() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "reeve-checkpoint-test-{}-{}",
        std::process::id(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir(&dir).unwrap();
    dir.join("state.json")
}

#[test]
fn restart_holds_unknown_outcome_and_never_repeats_completed_action() {
    let p = path();
    let mut store = FileCheckpoints::create(&p).unwrap();
    let mut calls = 0;
    assert_eq!(
        run_once(&mut store, "run", "invoice", || {
            calls += 1;
            false
        })
        .unwrap(),
        Next::HoldForReview
    );
    drop(store);
    let mut store = FileCheckpoints::open(&p).unwrap();
    assert_eq!(
        run_once(&mut store, "run", "invoice", || {
            calls += 1;
            true
        })
        .unwrap(),
        Next::HoldForReview
    );
    assert_eq!(calls, 1);
    assert_eq!(
        run_once(&mut store, "run", "bill", || true).unwrap(),
        Next::Continue
    );
    drop(store);
    let mut store = FileCheckpoints::open(&p).unwrap();
    assert_eq!(
        run_once(&mut store, "run", "bill", || panic!("duplicate")).unwrap(),
        Next::Continue
    );
    std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
}

#[test]
fn corruption_missing_file_and_stale_temp_never_enable_a_retry() {
    let p = path();
    let mut store = FileCheckpoints::create(&p).unwrap();
    assert!(store
        .compare_and_set("run", "bill", State::Ready, State::Started)
        .unwrap());
    std::fs::write(
        p.parent().unwrap().join(".reeve-checkpoint-stale.tmp"),
        b"partial",
    )
    .unwrap();
    drop(store);
    assert_eq!(
        FileCheckpoints::open(&p)
            .unwrap()
            .load("run", "bill")
            .unwrap(),
        State::Started
    );
    std::fs::write(&p, b"{\"payload\":").unwrap();
    assert!(FileCheckpoints::open(&p).is_err());
    std::fs::remove_file(&p).unwrap();
    assert!(FileCheckpoints::open(&p).is_err());
    std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
}
