use reeve_api::workspace_store::{Checkpoint, Error, MemoryStore, WorkspaceStore};
use std::sync::{Arc, Barrier};

#[test]
fn scoped_round_trip_and_checkpoint_isolation() {
    let store = MemoryStore::default();
    assert_eq!(
        store
            .save("owner-a", "business", None, "draft")
            .unwrap()
            .revision,
        1
    );
    assert_eq!(
        store.read("owner-a", "business").unwrap().unwrap().state,
        "draft"
    );
    assert_eq!(store.read("owner-b", "business").unwrap(), None);
    assert_eq!(
        store
            .save("owner-b", "business", None, "other")
            .unwrap()
            .revision,
        1
    );
    assert_eq!(
        store
            .save("owner-a", "business", Some(1), "approved")
            .unwrap()
            .revision,
        2
    );
    assert_eq!(
        store.save("owner-a", "business", Some(1), "stale"),
        Err(Error::Conflict)
    );
    assert!(store
        .compare_checkpoint(
            "owner-a",
            "business",
            "run",
            "action",
            None,
            Checkpoint::Started
        )
        .unwrap());
    assert_eq!(
        store
            .checkpoint("owner-b", "business", "run", "action")
            .unwrap(),
        None
    );
    assert!(!store
        .compare_checkpoint(
            "owner-a",
            "business",
            "run",
            "action",
            None,
            Checkpoint::Started
        )
        .unwrap());
    assert!(store
        .compare_checkpoint(
            "owner-a",
            "business",
            "run",
            "action",
            Some(Checkpoint::Started),
            Checkpoint::Completed
        )
        .unwrap());
    assert_eq!(
        store.compare_checkpoint(
            "owner-a",
            "business",
            "run",
            "action",
            Some(Checkpoint::Completed),
            Checkpoint::Started
        ),
        Err(Error::Invalid)
    );
}
#[test]
fn concurrent_revision_updates_have_one_winner() {
    let store = Arc::new(MemoryStore::default());
    store.save("owner-a", "shop", None, "draft").unwrap();
    let gate = Arc::new(Barrier::new(3));
    let mut threads = vec![];
    for _ in 0..2 {
        let s = store.clone();
        let g = gate.clone();
        threads.push(std::thread::spawn(move || {
            g.wait();
            s.save("owner-a", "shop", Some(1), "next")
        }));
    }
    gate.wait();
    let results: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|r| **r == Err(Error::Conflict))
            .count(),
        1
    );
}

// A deliberately narrow parser for this migration's CREATE/DROP subset, not a PostgreSQL server.
#[test]
fn rollback_grammar_and_created_tables_match_exactly() {
    let up = include_str!("../../../migrations/0001-workspace-state.sql");
    let down = include_str!("../../../migrations/0001-workspace-state.down.sql");
    let created: std::collections::BTreeSet<_> = up
        .lines()
        .filter_map(|l| l.strip_prefix("CREATE TABLE "))
        .map(|l| l.strip_suffix(" (").expect("CREATE grammar"))
        .collect();
    let statements: Vec<_> = down
        .lines()
        .filter(|l| !l.starts_with("--") && !l.is_empty())
        .collect();
    assert_eq!(statements.first(), Some(&"BEGIN;"));
    assert_eq!(statements.last(), Some(&"COMMIT;"));
    let drops: Vec<_> = statements[1..statements.len() - 1]
        .iter()
        .map(|l| {
            l.strip_prefix("DROP TABLE ")
                .and_then(|s| s.strip_suffix(';'))
                .expect("DROP grammar")
        })
        .collect();
    let dropped: std::collections::BTreeSet<_> = drops.iter().copied().collect();
    assert_eq!(drops.len(), dropped.len());
    assert_eq!(created, dropped);
    assert_eq!(created.len(), 2);
    for name in created {
        assert!(name.starts_with("reeve_"));
        assert!(up.contains(&format!("ALTER TABLE {name} ENABLE ROW LEVEL SECURITY;")));
        assert!(up.contains(&format!("ALTER TABLE {name} FORCE ROW LEVEL SECURITY;")));
    }
}
