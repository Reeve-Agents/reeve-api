//! Append-only, hash-chained ledger with a write-ahead append. Mirrors `Ledger` in `packages/receipts`.
//!
//! Each entry holds the body fields plus `seq`, `prev` (the previous `entry_hash`, or `"genesis"`)
//! and `entry_hash` (SHA-256 of the canonical JSON of everything except `entry_hash`).
//!
//! Write-ahead: [`Ledger::write_ahead`] stores the receipt first and only then runs the send. If the
//! write fails, the send never runs, the ledger pauses, and the caller shows the owner
//! [`PAUSED_MESSAGE`]. One writer per ledger is assumed (same as the TypeScript file ledger).

use crate::body::Body;
use crate::canonical::{canonical_json, sha256_hex, CanonicalError};
use serde_json::{Map, Value};
use std::collections::VecDeque;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// What the owner sees when a receipt could not be stored (same words as `LEDGER_PAUSED` in the broker).
pub const PAUSED_MESSAGE: &str = "Reeve could not record this. Paused.";

const GENESIS: &str = "genesis";

/// One stored line: body fields plus `seq`, `prev` and `entry_hash`. Any JSON object can be wrapped,
/// so a verifier can read (and reject) a file that someone edited.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry(Map<String, Value>);

impl Entry {
    pub fn from_value(value: Value) -> Option<Entry> {
        match value {
            Value::Object(map) => Some(Entry(map)),
            _ => None,
        }
    }

    pub fn seq(&self) -> Option<i64> {
        self.0.get("seq").and_then(Value::as_i64)
    }

    pub fn prev(&self) -> Option<&str> {
        self.0.get("prev").and_then(Value::as_str)
    }

    pub fn entry_hash(&self) -> Option<&str> {
        self.0.get("entry_hash").and_then(Value::as_str)
    }

    pub fn fields(&self) -> &Map<String, Value> {
        &self.0
    }

    /// For tests and tools that must build a damaged chain. A damaged entry fails [`verify`].
    pub fn fields_mut(&mut self) -> &mut Map<String, Value> {
        &mut self.0
    }

    /// The stored line (canonical JSON, no newline).
    pub fn line(&self) -> Result<String, CanonicalError> {
        canonical_json(&Value::Object(self.0.clone()))
    }

    fn seal(body: &Body, seq: i64, prev: &str) -> Result<Entry, CanonicalError> {
        let Ok(Value::Object(mut map)) = serde_json::to_value(body) else {
            unreachable!("a body always serialises to an object")
        };
        map.insert("seq".into(), seq.into());
        map.insert("prev".into(), prev.into());
        let hash = sha256_hex(canonical_json(&Value::Object(map.clone()))?.as_bytes());
        map.insert("entry_hash".into(), hash.into());
        Ok(Entry(map))
    }

    /// Hash of every field except `entry_hash`.
    fn computed_hash(&self) -> Result<String, CanonicalError> {
        let mut rest = self.0.clone();
        rest.remove("entry_hash");
        Ok(sha256_hex(canonical_json(&Value::Object(rest))?.as_bytes()))
    }
}

/// Why the chain stopped checking out at one entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Break {
    /// Position in the list, counting from 0.
    pub index: usize,
    /// The `seq` the entry claims, as TypeScript `verify()` reports it. It is not always the
    /// position: after a swap or an edit of `seq` the two differ. `None` if the entry has no whole-number `seq`.
    pub seq: Option<i64>,
    pub reason: String,
}

impl fmt::Display for Break {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.seq {
            Some(seq) => write!(
                f,
                "chain broken at seq {seq} (entry {}): {}",
                self.index, self.reason
            ),
            None => write!(
                f,
                "chain broken at entry {} (no seq): {}",
                self.index, self.reason
            ),
        }
    }
}

/// Recompute the chain. `Ok` if intact, else the first entry that does not match.
/// Same rule as TypeScript `Ledger.verify()`: `prev` must equal the previous `entry_hash`, and
/// `entry_hash` must equal the hash of the entry without it. A cut-off tail is not detectable here.
///
/// The answer is always the one [`verify_full`] gives. Work already done is kept (see [`verify_counted`]):
/// the entries are compared by content with the chain this thread checked last, and only the entries
/// after the first difference are hashed again. An entry that was changed, removed, swapped or inserted
/// anywhere differs by content, so it is hashed again and found at the same place with the same words.
pub fn verify(entries: &[Entry]) -> Result<(), Break> {
    verify_counted(entries).0
}

/// [`verify`] and the number of entries that were hashed for it (the rest matched what was checked before).
pub fn verify_counted(entries: &[Entry]) -> (Result<(), Break>, usize) {
    CHECKED.with(|cell| {
        let mut chains = cell.borrow_mut();
        let mut best: Option<(usize, usize)> = None;
        for (i, chain) in chains.iter().enumerate() {
            let same = chain
                .iter()
                .zip(entries)
                .take_while(|(a, b)| same_entry(a, b))
                .count();
            if same > 0 && best.is_none_or(|(_, most)| same > most) {
                best = Some((i, same));
            }
        }
        let (mut chain, start) = match best {
            Some((i, same)) => (chains.remove(i), same),
            None => (Vec::new(), 0),
        };
        // Everything before `start` is equal to entries that passed this check, so it passes again.
        chain.truncate(start);
        let mut prev = chain
            .last()
            .and_then(Entry::entry_hash)
            .unwrap_or(GENESIS)
            .to_string();
        let mut hashed = 0;
        let mut result = Ok(());
        for (index, entry) in entries.iter().enumerate().skip(start) {
            hashed += 1;
            match check_entry(index, entry, &prev) {
                Ok(hash) => prev = hash,
                Err(broken) => {
                    result = Err(broken);
                    break;
                }
            }
            if chain.len() < MAX_KEPT {
                chain.push(entry.clone());
            }
        }
        if !chain.is_empty() {
            chains.insert(0, chain);
            chains.truncate(MAX_CHAINS);
        }
        (result, hashed)
    })
}

/// The plain check: every entry is hashed again, nothing is remembered. [`verify`] must always give
/// the same answer; this is the one to compare it with.
pub fn verify_full(entries: &[Entry]) -> Result<(), Break> {
    let mut prev = GENESIS.to_string();
    for (index, entry) in entries.iter().enumerate() {
        prev = check_entry(index, entry, &prev)?;
    }
    Ok(())
}

/// One entry against the hash of the one before it. Returns the entry's own hash.
fn check_entry(index: usize, entry: &Entry, prev: &str) -> Result<String, Break> {
    let broken = |reason: &str| Break {
        index,
        seq: entry.seq(),
        reason: reason.to_string(),
    };
    if entry.prev() != Some(prev) {
        return Err(broken("prev does not match the previous entry"));
    }
    match entry.computed_hash() {
        Ok(hash) if entry.entry_hash() == Some(hash.as_str()) => Ok(hash),
        Ok(_) => Err(broken("entry_hash does not match the content")),
        Err(e) => Err(broken(&e.to_string())),
    }
}

/// How many chains a thread remembers, and how long each may be (a longer one is checked in full each time).
const MAX_CHAINS: usize = 4;
const MAX_KEPT: usize = 200_000;

thread_local! {
    /// Chains that passed (or the passed start of a chain that broke), newest first.
    static CHECKED: std::cell::RefCell<Vec<Vec<Entry>>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Same content, field for field. Stricter than `==`: a number must also be the same kind, so `1` and
/// `1.0` differ and are hashed again. Any doubt means "different".
fn same_entry(a: &Entry, b: &Entry) -> bool {
    a.entry_hash() == b.entry_hash() && same_map(a.fields(), b.fields())
}

fn same_map(a: &Map<String, Value>, b: &Map<String, Value>) -> bool {
    // Both maps list their keys in the same order when they are equal; a different order only means "hash again".
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|((k, x), (l, y))| k == l && same_value(x, y))
}

fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Number(x), Value::Number(y)) => {
            if x.is_u64() && y.is_u64() {
                x.as_u64() == y.as_u64()
            } else if x.is_i64() && y.is_i64() && !x.is_u64() && !y.is_u64() {
                x.as_i64() == y.as_i64()
            } else if x.is_f64() && y.is_f64() {
                x.as_f64().map(f64::to_bits) == y.as_f64().map(f64::to_bits)
            } else {
                false
            }
        }
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same_value(p, q))
        }
        (Value::Object(x), Value::Object(y)) => same_map(x, y),
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    Io(String),
    /// A stored line that is not a JSON object, e.g. a half-written line after a crash.
    Corrupt {
        line: usize,
    },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Io(e) => write!(f, "ledger store error: {e}"),
            StoreError::Corrupt { line } => write!(f, "ledger line {line} is not a JSON object"),
        }
    }
}

impl std::error::Error for StoreError {}

/// Where entries live. `write` returns `Ok` only when the entry is durable.
pub trait Store {
    fn entries(&self) -> Result<Vec<Entry>, StoreError>;
    fn write(&mut self, entry: &Entry) -> Result<(), StoreError>;
}

/// In memory. `fail_writes` makes every write fail, to test the pause.
#[derive(Debug, Default)]
pub struct MemoryStore {
    pub stored: Vec<Entry>,
    pub fail_writes: bool,
}

impl Store for MemoryStore {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        Ok(self.stored.clone())
    }

    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        if self.fail_writes {
            return Err(StoreError::Io("write refused (test)".into()));
        }
        self.stored.push(entry.clone());
        Ok(())
    }
}

/// JSON lines file, like the TypeScript file ledger. Each entry is written in one call and synced to disk.
#[derive(Debug)]
pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    pub fn new(path: impl Into<PathBuf>) -> FileStore {
        FileStore { path: path.into() }
    }
}

/// Read a ledger file. A missing file is an empty ledger. Empty lines are skipped.
pub fn read_entries(path: &Path) -> Result<Vec<Entry>, StoreError> {
    if !path.exists() {
        return Ok(vec![]);
    }
    let text = fs::read_to_string(path).map_err(|e| StoreError::Io(e.to_string()))?;
    text.split('\n')
        .enumerate()
        .filter(|(_, line)| !line.is_empty())
        .map(|(i, line)| {
            serde_json::from_str::<Value>(line)
                .ok()
                .and_then(Entry::from_value)
                .ok_or(StoreError::Corrupt { line: i + 1 })
        })
        .collect()
}

impl Store for FileStore {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        read_entries(&self.path)
    }

    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        let io = |e: std::io::Error| StoreError::Io(e.to_string());
        let mut line = entry.line().map_err(|e| StoreError::Io(e.to_string()))?;
        line.push('\n');
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(io)?;
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(io)?;
        file.write_all(line.as_bytes()).map_err(io)?;
        file.sync_all().map_err(io)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerError {
    /// An earlier write failed. Nothing is recorded or sent until [`Ledger::resume`] succeeds.
    Paused,
    /// This write failed. The ledger is now paused.
    Write(StoreError),
    /// The store could not be read.
    Read(StoreError),
    /// The stored chain does not verify, so nothing is appended to it.
    Broken(Break),
    /// The body holds a number that TypeScript and Rust do not hash the same way.
    Canonical(CanonicalError),
    /// A step that was cut off is done again, and it is not the step whose receipts are there
    /// ([`Ledger::expect_again`]). Nothing was stored.
    NotTheSame,
}

impl LedgerError {
    /// The words for the owner. Technical detail stays in `Display`.
    pub fn owner_message(&self) -> &'static str {
        PAUSED_MESSAGE
    }
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LedgerError::Paused => write!(f, "{PAUSED_MESSAGE} (an earlier write failed)"),
            LedgerError::Write(e) => write!(f, "{PAUSED_MESSAGE} ({e})"),
            LedgerError::Read(e) => write!(f, "ledger could not be read: {e}"),
            LedgerError::Broken(b) => write!(f, "{b}"),
            LedgerError::Canonical(e) => write!(f, "{e}"),
            LedgerError::NotTheSame => write!(f, "not the step whose receipts are there"),
        }
    }
}

impl std::error::Error for LedgerError {}

pub struct Ledger<S: Store> {
    store: S,
    last: Option<(i64, String)>,
    paused: bool,
    /// Stored receipts of a step that is done again, the next one first.
    again: VecDeque<Entry>,
}

impl<S: Store> Ledger<S> {
    /// Open a store. The stored chain must verify, or nothing can be appended to it.
    pub fn open(store: S) -> Result<Ledger<S>, LedgerError> {
        let last = Self::load_tail(&store)?;
        Ok(Ledger {
            store,
            last,
            paused: false,
            again: VecDeque::new(),
        })
    }

    fn load_tail(store: &S) -> Result<Option<(i64, String)>, LedgerError> {
        let entries = store.entries().map_err(LedgerError::Read)?;
        verify(&entries).map_err(LedgerError::Broken)?;
        match entries.last() {
            None => Ok(None),
            Some(e) => match (e.seq(), e.entry_hash()) {
                (Some(seq), Some(hash)) => Ok(Some((seq, hash.to_string()))),
                _ => Err(LedgerError::Broken(Break {
                    index: entries.len() - 1,
                    seq: e.seq(),
                    reason: "last entry has no seq".into(),
                })),
            },
        }
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    /// Mutable access to the store, for tests and for swapping a repaired disk in. Writes made here skip the chain.
    pub fn store_mut(&mut self) -> &mut S {
        &mut self.store
    }

    /// Store the entry for `body` and return it. Returns `Ok` only after the store says it is durable.
    pub fn append(&mut self, body: &Body) -> Result<Entry, LedgerError> {
        if self.paused {
            return Err(LedgerError::Paused);
        }
        if let Some(there) = self.again.front() {
            let same = Entry::seal(body, there.seq().unwrap_or(-1), there.prev().unwrap_or(""))
                .map_err(LedgerError::Canonical)?;
            if same.entry_hash() != there.entry_hash() {
                return Err(LedgerError::NotTheSame);
            }
            return Ok(self.again.pop_front().expect("it is there"));
        }
        let (seq, prev) = match &self.last {
            Some((seq, hash)) => (seq + 1, hash.as_str()),
            None => (0, GENESIS),
        };
        let entry = Entry::seal(body, seq, prev).map_err(LedgerError::Canonical)?;
        if let Err(e) = self.store.write(&entry) {
            self.paused = true;
            return Err(LedgerError::Write(e));
        }
        self.last = Some((
            seq,
            entry
                .entry_hash()
                .expect("sealed entries have a hash")
                .to_string(),
        ));
        Ok(entry)
    }

    /// A program ended in the middle of a step, after these receipts of it were stored. The step is
    /// done again from its start: as long as it asks for exactly these, nothing is stored a second
    /// time. Another receipt than the next one is refused ([`LedgerError::NotTheSame`]). After the
    /// last of them it goes on as always.
    pub fn expect_again(&mut self, receipts: Vec<Entry>) {
        self.again = receipts.into();
    }

    /// The step is over. How many of its receipts it did not ask for.
    pub fn stop_expecting(&mut self) -> usize {
        std::mem::take(&mut self.again).len()
    }

    /// Write-ahead: store the receipt, then run `send`. If the receipt cannot be stored, `send` is
    /// never called (0 sends) and the error says so. `send` gets the stored entry.
    pub fn write_ahead<R>(
        &mut self,
        body: &Body,
        send: impl FnOnce(&Entry) -> R,
    ) -> Result<R, LedgerError> {
        let entry = self.append(body)?;
        Ok(send(&entry))
    }

    /// Leave the pause after the cause is fixed. Re-reads the store (a failed write may have left a
    /// partial line) and checks the chain again before it accepts new entries.
    pub fn resume(&mut self) -> Result<(), LedgerError> {
        self.last = Self::load_tail(&self.store)?;
        self.paused = false;
        Ok(())
    }
}
