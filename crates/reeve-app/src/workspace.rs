//! The workspace folder (T-PL-950): what a restart finds again.
//!
//! | File | What is in it |
//! |---|---|
//! | `receipts.jsonl` | The receipt chain: what was approved, started, sent, stopped |
//! | `state.json` | Everything else, as the program last saved it |
//! | `state.previous.json` | The state before that |
//! | `reeve.lock` | Held by the running copy |
//!
//! **The fact that makes it safe:** the receipts are written first and win. The state says which
//! receipt it last knew, so a chain that lost its end is seen. What cannot be trusted stops the
//! program from doing anything; nothing is repaired by guessing.
//!
//! The first line of the state file describes the second one: format, how many receipts there
//! were, the last of them, and the SHA-256 of the second line. The hash finds damage, not a person
//! who changes the file on purpose. What a changed state can do is limited where it is used: no
//! message leaves without its receipts (`reeve_control::saved_work`).

use reeve_receipts::{sha256_hex, verify, Entry, FileStore, Ledger, Store, StoreError};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const RECEIPTS: &str = "receipts.jsonl";
const HALF_LINES: &str = "receipts.half-written";
const STATE: &str = "state.json";
const PREVIOUS: &str = "state.previous.json";
const NEXT: &str = "state.next";
const LOCK: &str = "reeve.lock";
const FORMAT: u32 = 1;

/// The receipts on disk, with a copy in memory: every step reads the whole chain several times.
/// The program is the only writer, because it holds the lock.
#[derive(Debug)]
pub struct Receipts {
    path: PathBuf,
    file: FileStore,
    known: Vec<Entry>,
    /// How long the file is when it holds exactly what is known.
    length: u64,
}

impl Receipts {
    pub fn known(&self) -> &[Entry] {
        &self.known
    }

    /// How long the file is when it holds exactly what is known.
    pub fn length(&self) -> u64 {
        self.length
    }
}

impl Store for Receipts {
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        Ok(self.known.clone())
    }

    fn write(&mut self, entry: &Entry) -> Result<(), StoreError> {
        let io = |e: io::Error| StoreError::Io(e.to_string());
        // What a failed write left behind was never confirmed. Without this the next receipt
        // would be glued to it, and the chain could not be read after a restart.
        if self.path.exists() && fs::metadata(&self.path).map_err(io)?.len() != self.length {
            cut(&self.path, self.length).map_err(io)?;
        }
        if !self.path.exists() {
            File::create(&self.path).map_err(io)?;
            only_for_the_owner(&self.path, 0o600).map_err(io)?;
        }
        self.file.write(entry)?;
        self.length = fs::metadata(&self.path).map_err(io)?.len();
        self.known.push(entry.clone());
        Ok(())
    }
}

fn cut(path: &Path, length: u64) -> io::Result<()> {
    let file = OpenOptions::new().write(true).open(path)?;
    file.set_len(length)?;
    file.sync_all()
}

/// Why the workspace was not opened at all.
#[derive(Debug)]
pub enum OpenError {
    /// Another copy of the program works in this folder.
    AlreadyOpen,
    /// The folder cannot be made, read or locked.
    Folder(io::Error),
}

/// Something the owner has to know about the start. Nothing here stops Reeve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// The last receipt was cut off while it was written. It was set aside.
    HalfReceipt,
    /// The state could not be read. The one before it is used.
    PreviousState,
}

/// Why nothing may be changed or sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Broken {
    /// The receipts cannot be read, or a receipt does not fit the one before it.
    Receipts,
    /// The state knows receipts that are not there.
    ReceiptsMissing,
    /// There are receipts, but no state that can be read.
    State,
}

/// The open folder. Dropping it lets another copy in.
#[derive(Debug)]
pub struct Workspace {
    folder: PathBuf,
    _lock: File,
}

/// What a start found.
pub struct Found<T> {
    pub workspace: Workspace,
    /// `Err` when nothing may be written: then the state is only for looking at.
    pub ledger: Result<Ledger<Receipts>, Broken>,
    /// `None` on a first start, or when no state can be read.
    pub state: Option<T>,
    pub notices: Vec<Notice>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Label {
    format: u32,
    receipts: usize,
    last_receipt: Option<String>,
    sha256: String,
}

/// What came of one state file.
enum Read<T> {
    Missing,
    Unreadable,
    Is(Label, T),
}

fn read_state<T: DeserializeOwned>(path: &Path) -> Read<T> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Read::Missing,
        Err(_) => return Read::Unreadable,
    };
    let parsed = text.split_once('\n').and_then(|(label, state)| {
        let label: Label = serde_json::from_str(label).ok()?;
        let state = state.strip_suffix('\n')?;
        (label.format == FORMAT && label.sha256 == sha256_hex(state.as_bytes()))
            .then(|| serde_json::from_str(state).ok())
            .flatten()
            .map(|state| (label, state))
    });
    match parsed {
        Some((label, state)) => Read::Is(label, state),
        None => Read::Unreadable,
    }
}

/// True when every receipt the state knew is still there.
fn fits(label: &Label, entries: &[Entry]) -> bool {
    match label.receipts.checked_sub(1) {
        None => label.last_receipt.is_none(),
        Some(last) => entries
            .get(last)
            .and_then(Entry::entry_hash)
            .is_some_and(|hash| Some(hash) == label.last_receipt.as_deref()),
    }
}

/// The receipts, without a half line at the end. `Ok(true)` when there was one.
fn read_receipts(folder: &Path) -> io::Result<(Result<Receipts, Broken>, bool)> {
    let path = folder.join(RECEIPTS);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    // A receipt counts once its whole line is on the disk, and the line ends with a line break.
    // So what follows the last break was never confirmed, and nothing was done because of it.
    let whole = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    let half = whole < bytes.len();
    let known: Option<Vec<Entry>> = std::str::from_utf8(&bytes[..whole]).ok().and_then(|text| {
        text.lines()
            .map(|l| serde_json::from_str(l).ok().and_then(Entry::from_value))
            .collect()
    });
    let Some(known) = known.filter(|known| verify(known).is_ok()) else {
        return Ok((Err(Broken::Receipts), false));
    };
    if half {
        let mut aside = OpenOptions::new()
            .create(true)
            .append(true)
            .open(folder.join(HALF_LINES))?;
        aside.write_all(&bytes[whole..])?;
        aside.write_all(b"\n")?;
        aside.sync_all()?;
        cut(&path, whole as u64)?;
    }
    let receipts = Receipts {
        file: FileStore::new(&path),
        path,
        known,
        length: whole as u64,
    };
    Ok((Ok(receipts), half))
}

#[cfg(unix)]
fn only_for_the_owner(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn only_for_the_owner(_path: &Path, _mode: u32) -> io::Result<()> {
    Ok(())
}

/// Tries for half a second: a copy that is just ending, or a program it was starting, can hold
/// the lock for a moment longer.
fn take(lock: &File) -> Result<(), OpenError> {
    let end = Instant::now() + Duration::from_millis(500);
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(()),
            Err(fs::TryLockError::Error(e)) => return Err(OpenError::Folder(e)),
            Err(fs::TryLockError::WouldBlock) if Instant::now() >= end => {
                return Err(OpenError::AlreadyOpen)
            }
            Err(fs::TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

impl Workspace {
    /// Opens the folder, or makes it. One copy at a time: the system lets go of the lock when the
    /// program ends, also when it is killed.
    pub fn open<T: DeserializeOwned>(folder: &Path) -> Result<Found<T>, OpenError> {
        fs::create_dir_all(folder).map_err(OpenError::Folder)?;
        only_for_the_owner(folder, 0o700).map_err(OpenError::Folder)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(folder.join(LOCK))
            .map_err(OpenError::Folder)?;
        only_for_the_owner(&folder.join(LOCK), 0o600).map_err(OpenError::Folder)?;
        take(&lock)?;
        let workspace = Workspace {
            folder: folder.to_path_buf(),
            _lock: lock,
        };
        let (receipts, half) = read_receipts(folder).map_err(OpenError::Folder)?;
        let mut notices = Vec::new();
        if half {
            notices.push(Notice::HalfReceipt);
        }
        let path = |name: &str| folder.join(name);
        let (state, first) = match read_state(&path(STATE)) {
            Read::Is(label, state) => (Some((label, state)), false),
            now => {
                let gone = matches!(now, Read::Missing);
                match read_state(&path(PREVIOUS)) {
                    Read::Is(label, state) => {
                        notices.push(Notice::PreviousState);
                        (Some((label, state)), false)
                    }
                    before => (None, gone && matches!(before, Read::Missing)),
                }
            }
        };
        let broken = match (&receipts, &state) {
            (Err(why), _) => Some(*why),
            (Ok(r), Some((label, _))) if !fits(label, &r.known) => Some(Broken::ReceiptsMissing),
            (Ok(_), Some(_)) => None,
            (Ok(r), None) if first && r.known.is_empty() && !half => None,
            (Ok(_), None) => Some(Broken::State),
        };
        let ledger = match (broken, receipts) {
            (Some(why), _) | (None, Err(why)) => Err(why),
            (None, Ok(receipts)) => Ledger::open(receipts).map_err(|_| Broken::Receipts),
        };
        Ok(Found {
            workspace,
            ledger,
            state: state.map(|(_, state)| state),
            notices,
        })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The files that a copy holds, as they are now: the state (with its first line), the receipts
    /// as far as they are confirmed, in practice the chat that stands for the outside world, and the
    /// files of the book that are on its list (`book/<hash>.jsonl`). One of these that is not there is
    /// not in the copy either: the owner was told of it at the start, and everything else is still
    /// worth a copy. Nothing is written while it reads: call it between two saves.
    pub fn copy_files(
        &self,
        receipts_length: u64,
        book: &[String],
    ) -> io::Result<Vec<(String, Vec<u8>)>> {
        let read = |name: &str| fs::read(self.folder.join(name));
        let mut files = vec![(STATE.to_string(), read(STATE)?)];
        let mut receipts = match read(RECEIPTS) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            other => other?,
        };
        receipts.truncate(usize::try_from(receipts_length).unwrap_or(usize::MAX));
        files.push((RECEIPTS.to_string(), receipts));
        for name in std::iter::once(crate::chat::FILE).chain(book.iter().map(String::as_str)) {
            match read(name) {
                Ok(bytes) => files.push((name.to_string(), bytes)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(files)
    }

    /// Saves the whole state. There is a whole state file at every moment: the new one is written
    /// beside the old one, synced, and then takes its name.
    pub fn save<T: Serialize>(&self, state: &T, receipts: &[Entry]) -> io::Result<()> {
        let state = serde_json::to_string(state)?;
        let label = serde_json::to_string(&Label {
            format: FORMAT,
            receipts: receipts.len(),
            last_receipt: receipts
                .last()
                .and_then(Entry::entry_hash)
                .map(String::from),
            sha256: sha256_hex(state.as_bytes()),
        })?;
        let path = |name: &str| self.folder.join(name);
        let next = path(NEXT);
        // Made new, so that it has the right rights from its first byte.
        match fs::remove_file(&next) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&next)?;
        only_for_the_owner(&next, 0o600)?;
        file.write_all(format!("{label}\n{state}\n").as_bytes())?;
        file.sync_all()?;
        if path(STATE).exists() {
            fs::copy(path(STATE), path("state.previous.next"))?;
            fs::rename(path("state.previous.next"), path(PREVIOUS))?;
        }
        fs::rename(&next, path(STATE))?;
        sync_folder(&self.folder)
    }
}

/// Makes the new names last through a power cut.
#[cfg(unix)]
fn sync_folder(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}

#[cfg(not(unix))]
fn sync_folder(_folder: &Path) -> io::Result<()> {
    Ok(())
}
