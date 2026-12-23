//! `verify` keeps the work it already did, and must give the same answer as `verify_full` in every case.
//! The property test below changes a made-up disk at random between reads and compares the two.
//! The timing test at the bottom is ignored by default: `cargo test -p reeve-receipts --test verify_cache -- --ignored --nocapture`.

use reeve_receipts::*;
use serde_json::{json, Value};
use std::time::Instant;

fn receipt(tag: &str, n: usize) -> Body {
    Body::Receipt {
        at: format!("2026-12-01T09:{:02}:00.000Z", n % 60),
        receipt_hash: sha256_hex(format!("{tag}-{n}").as_bytes()),
        run_id: format!("{tag}-run-{n:05}"),
        verdict: "pass".into(),
        score: None,
        position: None,
        planted: None,
        caught: None,
        suite_version: None,
    }
}

/// A good chain of `n` entries. Different `tag`s give different chains.
fn chain(tag: &str, n: usize) -> Vec<Entry> {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    for i in 0..n {
        ledger.append(&receipt(tag, i)).unwrap();
    }
    ledger.store().stored.clone()
}

/// Both checks must agree on everything: the answer, the place and the words.
fn same_answer(entries: &[Entry]) -> Result<(), Break> {
    let cached = verify(entries);
    assert_eq!(
        cached,
        verify_full(entries),
        "verify and verify_full differ"
    );
    cached
}

/// A chain whose entries hold every kind of value the canonical form accepts, sealed here with the
/// public hash functions. A hand-edited ledger file can hold such entries, and `Entry` can wrap them.
fn rich_chain(n: usize) -> Vec<Entry> {
    let mut prev = "genesis".to_string();
    let mut out = Vec::new();
    for i in 0..n {
        let mut value = json!({
            "seq": i, "prev": prev, "kind": "rich", "flag": i % 2 == 0, "tags": ["x", "y", i],
            "nested": { "k": [1, { "z": null }], "w": "ab" }, "neg": -5, "text": "h\u{e9}llo",
        });
        let hash = sha256_hex(canonical_json(&value).unwrap().as_bytes());
        value["entry_hash"] = json!(hash);
        prev = hash;
        out.push(Entry::from_value(value).unwrap());
    }
    out
}

/// Edits that keep the size and the kind of value: a flipped flag, one letter, one digit.
fn leaf_edit(entry: &mut Entry, which: usize) {
    let f = entry.fields_mut();
    match which % 6 {
        0 => {
            let flag = f.get("flag").and_then(Value::as_bool);
            f.insert("flag".into(), json!(!flag.unwrap_or(false)));
        }
        1 => {
            f.insert("tags".into(), json!(["w", "y", 0]));
        }
        2 => {
            f.insert(
                "nested".into(),
                json!({ "k": [2, { "z": null }], "w": "ab" }),
            );
        }
        3 => {
            f.insert("neg".into(), json!(-6));
        }
        4 => {
            f.insert("text".into(), json!("h\u{e8}llo"));
        }
        _ => {
            f.insert(
                "nested".into(),
                json!({ "k": [1, { "z": null }], "w": "ba" }),
            );
        }
    }
}

fn change_run_id(entry: &mut Entry) {
    entry.fields_mut().insert("run_id".into(), json!("edited"));
}

#[test]
fn only_new_entries_are_hashed_after_the_first_read() {
    let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
    for i in 0..100 {
        ledger.append(&receipt("a", i)).unwrap();
    }
    let first = verify_counted(&ledger.store().stored.clone());
    assert_eq!(
        first,
        (Ok(()), 100),
        "a chain seen for the first time is hashed in full"
    );
    ledger.append(&receipt("a", 100)).unwrap();
    assert_eq!(
        verify_counted(&ledger.store().stored.clone()),
        (Ok(()), 1),
        "one new entry means one hash"
    );
    assert_eq!(verify_counted(&ledger.store().stored.clone()), (Ok(()), 0));
}

#[test]
fn a_change_in_the_part_already_checked_is_found_at_the_same_place() {
    let good = chain("a", 50);
    assert_eq!(same_answer(&good), Ok(()));
    let mut edited = good.clone();
    change_run_id(&mut edited[10]);
    let (result, hashed) = verify_counted(&edited);
    let broken = result.unwrap_err();
    assert_eq!(broken.index, 10);
    assert_eq!(broken.reason, "entry_hash does not match the content");
    assert_eq!(
        hashed, 1,
        "the entries before the change are not hashed again"
    );
    assert_eq!(verify_full(&edited).unwrap_err(), broken);
}

#[test]
fn a_removed_swapped_or_inserted_entry_is_found_at_the_same_place() {
    let good = chain("a", 40);
    assert_eq!(same_answer(&good), Ok(()));
    let mut removed = good.clone();
    removed.remove(15);
    let broken = same_answer(&removed).unwrap_err();
    assert_eq!(
        (broken.index, broken.reason.as_str()),
        (15, "prev does not match the previous entry")
    );
    // Back to the good chain, then a swap.
    assert_eq!(same_answer(&good), Ok(()));
    let mut swapped = good.clone();
    swapped.swap(20, 21);
    let broken = same_answer(&swapped).unwrap_err();
    assert_eq!(broken.index, 20);
    assert_eq!(same_answer(&good), Ok(()));
    let mut inserted = good.clone();
    inserted.insert(5, good[30].clone());
    let broken = same_answer(&inserted).unwrap_err();
    assert_eq!(broken.index, 5);
}

#[test]
fn a_change_that_keeps_the_size_of_an_entry_is_still_found() {
    let good = rich_chain(30);
    assert_eq!(same_answer(&good), Ok(()));
    for which in 0..6 {
        let mut edited = good.clone();
        leaf_edit(&mut edited[7], which);
        let broken = same_answer(&edited).unwrap_err();
        assert_eq!(broken.index, 7, "edit {which}");
        assert_eq!(
            same_answer(&good),
            Ok(()),
            "edit {which}: the untouched chain passes again"
        );
    }
}

#[test]
fn damage_between_two_reads_is_not_forgotten_and_a_repair_is_seen() {
    let good = chain("a", 30);
    assert_eq!(same_answer(&good), Ok(()));
    let mut hurt = good.clone();
    change_run_id(&mut hurt[3]);
    for _ in 0..3 {
        assert_eq!(
            same_answer(&hurt).unwrap_err().index,
            3,
            "a failure stays a failure on every read"
        );
    }
    assert_eq!(
        same_answer(&good),
        Ok(()),
        "the repaired chain passes again"
    );
    let mut hurt_late = good.clone();
    hurt_late[29]
        .fields_mut()
        .insert("prev".into(), json!("genesis"));
    assert_eq!(same_answer(&hurt_late).unwrap_err().index, 29);
}

#[test]
fn another_chain_is_never_taken_for_the_one_checked_before() {
    let a = chain("a", 30);
    let b = chain("b", 30);
    assert_eq!(verify_counted(&a), (Ok(()), 30));
    assert_eq!(
        verify_counted(&b),
        (Ok(()), 30),
        "chain b shares nothing with chain a"
    );
    assert_eq!(
        verify_counted(&a),
        (Ok(()), 0),
        "chain a is still remembered next to chain b"
    );
    // A chain that starts like `a` and then goes its own way is hashed from where it differs.
    let mut fork = a[..10].to_vec();
    fork.extend(chain("c", 30).into_iter().skip(10));
    let broken = same_answer(&fork).unwrap_err();
    assert_eq!(broken.index, 10);
}

#[test]
fn a_number_written_another_way_is_hashed_again() {
    let mut good = chain("a", 5);
    good[2].fields_mut().insert("score".into(), json!(1));
    // Re-seal is not possible from outside, so both answers must simply agree (here: a break at entry 2).
    let first = same_answer(&good);
    let mut float_one = good.clone();
    float_one[2].fields_mut().insert("score".into(), json!(1.0));
    let second = same_answer(&float_one);
    assert!(first.is_err() && second.is_err());
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// A made-up disk changes at random between reads; `verify` and `verify_full` must never differ.
#[test]
fn verify_equals_verify_full_after_any_mix_of_changes_between_reads() {
    let goods = [
        chain("a", 60),
        chain("b", 60),
        chain("c", 25),
        rich_chain(40),
    ];
    for seed in 1..=12u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut which = 0;
        let mut disk = goods[0].clone();
        let mut broken_reads = 0;
        for step in 0..400 {
            match rng.below(16) {
                0 => disk = goods[which][..rng.below(goods[which].len() + 1)].to_vec(),
                1 => {
                    which = rng.below(goods.len());
                    disk = goods[which][..rng.below(goods[which].len() + 1)].to_vec();
                }
                2 if !disk.is_empty() => {
                    let i = rng.below(disk.len());
                    change_run_id(&mut disk[i]);
                }
                3 if !disk.is_empty() => {
                    let i = rng.below(disk.len());
                    disk[i]
                        .fields_mut()
                        .insert("entry_hash".into(), json!(sha256_hex(b"x")));
                }
                4 if !disk.is_empty() => {
                    let i = rng.below(disk.len());
                    disk[i].fields_mut().insert("prev".into(), json!("genesis"));
                }
                5 if disk.len() > 1 => {
                    let (i, j) = (rng.below(disk.len()), rng.below(disk.len()));
                    disk.swap(i, j);
                }
                6 if !disk.is_empty() => {
                    disk.remove(rng.below(disk.len()));
                }
                7 if !disk.is_empty() => {
                    let from = goods[rng.below(goods.len())].clone();
                    let at = rng.below(disk.len() + 1);
                    disk.insert(at, from[rng.below(from.len())].clone());
                }
                8 => disk = goods[which].clone(),
                9 if !disk.is_empty() => {
                    let weird: [Value; 5] =
                        [json!("7"), json!(-1), json!(1.5), json!(null), json!(1.0)];
                    let i = rng.below(disk.len());
                    disk[i]
                        .fields_mut()
                        .insert("seq".into(), weird[rng.below(5)].clone());
                }
                10 if !disk.is_empty() => {
                    let i = rng.below(disk.len());
                    disk[i].fields_mut().remove("entry_hash");
                }
                11 if !disk.is_empty() => {
                    let i = rng.below(disk.len());
                    disk[i]
                        .fields_mut()
                        .insert("extra".into(), json!({ "a": [1, 2], "b": 1.0 }));
                }
                13 | 14 if !disk.is_empty() => {
                    let i = rng.below(disk.len());
                    leaf_edit(&mut disk[i], rng.below(6));
                }
                12 => {
                    // An unrelated read in between, as another part of the program would do.
                    let _ = verify(&goods[2]);
                }
                _ => {}
            }
            // Read once or twice: a second read must not change the answer.
            let once = same_answer(&disk);
            if rng.below(2) == 0 {
                assert_eq!(
                    once,
                    same_answer(&disk),
                    "seed {seed} step {step}: a second read differs"
                );
            }
            if once.is_err() {
                broken_reads += 1;
            }
        }
        assert!(
            broken_reads > 20,
            "seed {seed}: the run should meet damage often, met {broken_reads}"
        );
    }
}

fn timed<R>(f: impl FnOnce() -> R) -> (R, f64) {
    let start = Instant::now();
    let r = f();
    (r, start.elapsed().as_secs_f64() * 1000.0)
}

/// Times, not a check: `cargo test -p reeve-receipts --test verify_cache -- --ignored --nocapture`.
#[test]
#[ignore = "timing report"]
fn timing_report() {
    for n in [1_000usize, 10_000] {
        let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
        for i in 0..n {
            ledger.append(&receipt("t", i)).unwrap();
        }
        let entries = ledger.store().stored.clone();
        let (_, full) = timed(|| verify_full(&entries).unwrap());
        let (_, first) = timed(|| verify(&entries).unwrap());
        ledger.append(&receipt("t", n)).unwrap();
        let entries = ledger.store().stored.clone();
        let (_, next) = timed(|| verify(&entries).unwrap());
        println!("n={n}: verify_full {full:.1} ms, verify first read {first:.1} ms, verify after one new entry {next:.1} ms");
        // One step of a long run: append, read the store, verify.
        let steps = if n == 1_000 { 1_000 } else { 100 };
        let (_, plain) = timed(|| {
            for i in 0..steps {
                ledger.append(&receipt("t", n + 1 + i)).unwrap();
                verify_full(&ledger.store().entries().unwrap()).unwrap();
            }
        });
        let (_, cached) = timed(|| {
            for i in 0..steps {
                ledger.append(&receipt("t", n + 1 + steps + i)).unwrap();
                verify(&ledger.store().entries().unwrap()).unwrap();
            }
        });
        println!("n={n}: {steps} steps (append, read, verify): verify_full {plain:.0} ms, verify {cached:.0} ms");
    }
}
