//! T-VF-852: the Auditor parity suite. Ten fixture chains, five written by Rust and five by
//! TypeScript, from the bodies in `auditor-parity/bodies.json`. Each side must verify all ten, rebuild
//! each one from its bodies to the same bytes, and find every mutation or swap. The TypeScript twin is
//! `packages/receipts/test/auditor-parity.test.ts`. Synthetic data only. To rewrite the Rust-built
//! files after a deliberate change: `REEVE_UPDATE_FIXTURES=1 cargo test -p reeve-receipts --test auditor_parity`.

use reeve_receipts::*;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/06-design/rnd/fixtures/auditor-parity")
}

struct Chain {
    name: String,
    builder: String,
    bodies: Vec<Value>,
}

fn chains() -> Vec<Chain> {
    let text = std::fs::read_to_string(dir().join("bodies.json")).unwrap();
    let all: Value = serde_json::from_str(&text).unwrap();
    all["chains"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| Chain {
            name: c["name"].as_str().unwrap().into(),
            builder: c["builder"].as_str().unwrap().into(),
            bodies: c["bodies"].as_array().unwrap().clone(),
        })
        .collect()
}

fn rebuild(chain: &Chain) -> Vec<Entry> {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    for value in &chain.bodies {
        let body: Body = serde_json::from_value(value.clone()).unwrap();
        // Nothing may be dropped or renamed on the way through the Rust types.
        assert_eq!(
            &serde_json::to_value(&body).unwrap(),
            value,
            "{}",
            chain.name
        );
        ledger.append(&body).unwrap();
    }
    ledger.store().stored.clone()
}

fn as_text(entries: &[Entry]) -> String {
    entries.iter().map(|e| e.line().unwrap() + "\n").collect()
}

fn file(chain: &Chain) -> PathBuf {
    dir().join(format!("{}.jsonl", chain.name))
}

fn field<'a>(e: &'a Entry, key: &str) -> Option<&'a str> {
    e.fields().get(key).and_then(|v| v.as_str())
}

#[test]
fn there_are_ten_chains_from_both_builders() {
    let all = chains();
    assert_eq!(all.len(), 10);
    assert_eq!(all.iter().filter(|c| c.builder == "rust").count(), 5);
    assert_eq!(all.iter().filter(|c| c.builder == "ts").count(), 5);
}

#[test]
fn every_chain_is_rebuilt_to_the_same_bytes_and_verifies() {
    for chain in chains() {
        let built = rebuild(&chain);
        assert_eq!(built.len(), chain.bodies.len());
        assert_eq!(verify(&built), Ok(()), "{}", chain.name);
        let path = file(&chain);
        if chain.builder == "rust" && std::env::var("REEVE_UPDATE_FIXTURES").is_ok() {
            std::fs::write(&path, as_text(&built)).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            as_text(&built),
            "{}: bytes differ (written by {}); rerun with REEVE_UPDATE_FIXTURES=1 only if the change is deliberate",
            chain.name,
            chain.builder
        );
        assert_eq!(
            verify(&read_entries(&path).unwrap()),
            Ok(()),
            "{}",
            chain.name
        );
    }
}

#[test]
fn the_verify_command_accepts_all_ten_and_names_the_break_in_a_copy() {
    let exe = env!("CARGO_BIN_EXE_verify-ledger");
    for chain in chains() {
        let out = Command::new(exe).arg(file(&chain)).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{}", chain.name);
    }
    // One byte changed in entry 3 of one chain.
    let chain = &chains()[7];
    let text = std::fs::read_to_string(file(chain)).unwrap();
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    lines[3] = lines[3].replacen("K01", "K02", 1);
    let tampered = std::env::temp_dir().join("reeve-auditor-parity-tampered.jsonl");
    std::fs::write(&tampered, lines.join("\n") + "\n").unwrap();
    let out = Command::new(exe).arg(&tampered).output().unwrap();
    std::fs::remove_file(&tampered).ok();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains('3'),
        "the message names seq 3"
    );
}

/// Change one value so the type stays the same.
fn mutated(value: &Value) -> Value {
    match value {
        Value::String(s) => Value::String(format!("{s}x")),
        Value::Number(n) => Value::from(n.as_i64().unwrap() + 1),
        other => panic!("unexpected field value {other}"),
    }
}

#[test]
fn any_change_to_any_chain_is_found_at_the_changed_entry() {
    let mut cases = 0;
    for chain in chains() {
        let good = rebuild(&chain);
        for i in 0..good.len() {
            let keys: Vec<String> = good[i].fields().keys().cloned().collect();
            for key in &keys {
                let mut bad = good.clone();
                let new = mutated(&bad[i].fields()[key]);
                bad[i].fields_mut().insert(key.clone(), new);
                assert_eq!(
                    verify(&bad).unwrap_err().index,
                    i,
                    "{} changed {key} of {i}",
                    chain.name
                );
                let mut bad = good.clone();
                bad[i].fields_mut().remove(key);
                assert_eq!(
                    verify(&bad).unwrap_err().index,
                    i,
                    "{} removed {key} of {i}",
                    chain.name
                );
                cases += 2;
            }
        }
        for i in 0..good.len() {
            for j in i + 1..good.len() {
                let mut bad = good.clone();
                bad.swap(i, j);
                assert_eq!(
                    verify(&bad).unwrap_err().index,
                    i,
                    "{} swapped {i} and {j}",
                    chain.name
                );
                cases += 1;
            }
        }
    }
    assert!(cases > 3000, "only {cases} cases ran");
}

#[test]
fn the_ten_chains_between_them_use_every_kind_and_event() {
    let mut kinds = BTreeSet::new();
    let mut operations = BTreeSet::new();
    let mut lifecycle = BTreeSet::new();
    for chain in chains() {
        for e in rebuild(&chain) {
            let kind = field(&e, "kind").unwrap().to_string();
            let event = field(&e, "event").map(String::from);
            match (kind.as_str(), event) {
                ("operation", Some(ev)) => operations.insert(ev),
                ("lifecycle", Some(ev)) => lifecycle.insert(ev),
                _ => false,
            };
            kinds.insert(kind);
        }
    }
    assert_eq!(
        kinds.into_iter().collect::<Vec<_>>(),
        [
            "anchor",
            "approval",
            "decision",
            "lifecycle",
            "operation",
            "receipt"
        ]
    );
    assert_eq!(operations.len(), 14, "{operations:?}");
    assert_eq!(lifecycle.len(), 6, "{lifecycle:?}");
}
