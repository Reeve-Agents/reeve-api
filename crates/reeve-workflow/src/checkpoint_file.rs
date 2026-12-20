//! Single-process durable checkpoints. Multiple processes require an external lock.
use crate::checkpoint::{Checkpoints, State};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize)]
struct Record {
    run: String,
    action: String,
    state: State,
}
#[derive(Serialize, Deserialize)]
struct Envelope {
    payload: String,
    digest: String,
}

/// Open only an existing store; a missing or damaged store never means a new run.
pub struct FileCheckpoints {
    path: PathBuf,
}
impl FileCheckpoints {
    pub fn create(path: impl AsRef<Path>) -> io::Result<Self> {
        let _guard = LOCK
            .lock()
            .map_err(|_| io::Error::other("checkpoint lock"))?;
        let path = path.as_ref().to_path_buf();
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        f.write_all(&encode(&[])?)?;
        f.sync_all()?;
        sync_parent(&path)?;
        Ok(Self { path })
    }
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let store = Self {
            path: path.as_ref().to_path_buf(),
        };
        let _guard = LOCK
            .lock()
            .map_err(|_| io::Error::other("checkpoint lock"))?;
        store.read()?;
        Ok(store)
    }
    fn read(&self) -> io::Result<Vec<Record>> {
        let bytes = fs::read(&self.path)?;
        let envelope: Envelope = serde_json::from_slice(&bytes).map_err(invalid)?;
        if digest(envelope.payload.as_bytes()) != envelope.digest {
            return Err(invalid("checksum"));
        }
        serde_json::from_str(&envelope.payload).map_err(invalid)
    }
    fn write(&self, records: &[Record]) -> io::Result<()> {
        let parent = self
            .path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        // The global lock serializes writers in this process. Never reuse a stale temp file.
        let mut temp = None;
        for n in 0..1000 {
            let p = parent.join(format!(".reeve-checkpoint-{}-{n}.tmp", std::process::id()));
            match OpenOptions::new().write(true).create_new(true).open(&p) {
                Ok(f) => {
                    temp = Some((p, f));
                    break;
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        let (p, mut f) = temp.ok_or_else(|| io::Error::other("no temporary slot"))?;
        let result = (|| {
            f.write_all(&encode(records)?)?;
            f.sync_all()?;
            fs::rename(&p, &self.path)?;
            sync_parent(&self.path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&p);
        }
        result
    }
}
fn invalid(e: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn encode(records: &[Record]) -> io::Result<Vec<u8>> {
    let payload = serde_json::to_string(records).map_err(invalid)?;
    serde_json::to_vec(&Envelope {
        digest: digest(payload.as_bytes()),
        payload,
    })
    .map_err(invalid)
}
fn sync_parent(path: &Path) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::File::open(parent)?.sync_all()
}
impl Checkpoints for FileCheckpoints {
    type Error = io::Error;
    fn load(&self, run: &str, action: &str) -> io::Result<State> {
        let _guard = LOCK
            .lock()
            .map_err(|_| io::Error::other("checkpoint lock"))?;
        Ok(self
            .read()?
            .iter()
            .find(|r| r.run == run && r.action == action)
            .map_or(State::Ready, |r| r.state))
    }
    fn compare_and_set(
        &mut self,
        run: &str,
        action: &str,
        expected: State,
        replacement: State,
    ) -> io::Result<bool> {
        let _guard = LOCK
            .lock()
            .map_err(|_| io::Error::other("checkpoint lock"))?;
        let mut records = self.read()?;
        let record = records
            .iter_mut()
            .find(|r| r.run == run && r.action == action);
        if record.as_ref().map_or(State::Ready, |r| r.state) != expected {
            return Ok(false);
        }
        if let Some(r) = record {
            r.state = replacement;
        } else {
            records.push(Record {
                run: run.into(),
                action: action.into(),
                state: replacement,
            });
        }
        self.write(&records)?;
        Ok(true)
    }
}
