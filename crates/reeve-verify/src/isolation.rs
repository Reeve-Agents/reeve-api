//! T-PL-901: candidate work runs only with the capabilities it declared, and only when an
//! enforcement layer is there to hold the line.
//!
//! [`Capabilities`] lists what one run may touch: file paths, network hosts and environment keys.
//! Everything else is denied. The gate ([`Isolation`]) checks each operation against the list before
//! the enforcement layer sees it, and writes a refusal receipt before it reports a refusal.
//!
//! The enforcement layer is the [`Enforcer`] trait. It is the part that stops the candidate from
//! reaching the machine by any other route. Hans chose a WASI runtime (wasmtime) on 2026-12-21. That
//! enforcer lives in `isolation_wasi`, behind the cargo feature `wasi-enforcer`, so the default build
//! does not carry it. The gate tests here use a fake. Untrusted candidates stay disabled until the
//! real enforcer is switched on after it passes the canary and socket tests.
//!
//! Fail closed (F-PL-03, SEQ-PL-03): with no enforcer, with an enforcer that cannot start, with a
//! first receipt that cannot be stored, or with an enforcer that stops during the run, nothing runs
//! and nothing is let through. The enforcer is stopped on every exit, including a drop.
//!
//! Plain code: no network, no clock, no model. The caller passes the time and the run id.

use crate::sandbox::{BlockKind, Fault, Recorder, Registry, SANDBOX_CLOSED, SANDBOX_STARTED};
use reeve_receipts::{Ledger, PiiScanner, Store};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::rc::Rc;

/// Written when no run can start because the enforcement layer is missing or did not start.
pub const ISOLATION_UNAVAILABLE: &str = "isolation_unavailable";
/// Written when the enforcement layer stops during a run. The run stops with it.
pub const ISOLATION_LOST: &str = "isolation_lost";

/// What one run may touch. Built from the plan's declared list, empty by default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// Absolute folder or file paths, each with its write flag. A grant covers the path and
    /// everything under it. Write also allows read.
    files: BTreeMap<String, bool>,
    /// Exact host names, lower case.
    hosts: BTreeSet<String>,
    /// Exact variable names. Names that look like secrets cannot be granted.
    env: BTreeSet<String>,
}

/// Why a grant was refused when the list was built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantError {
    Empty,
    NotAbsolute,
    /// A `..` step in a path.
    Traversal,
    /// A wildcard, space or path in a host name.
    BadHost,
    /// An environment name that looks like a key, token, password or secret.
    SecretName,
}

impl fmt::Display for GrantError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            GrantError::Empty => "empty grant",
            GrantError::NotAbsolute => "path must start with /",
            GrantError::Traversal => "path has a .. step",
            GrantError::BadHost => "host must be one exact name",
            GrantError::SecretName => "secret-like names cannot be granted",
        })
    }
}

impl std::error::Error for GrantError {}

/// Split a path into steps. `None` when it is not absolute or has a `..` step.
fn steps(path: &str) -> Result<Vec<&str>, GrantError> {
    if path.is_empty() {
        return Err(GrantError::Empty);
    }
    if !path.starts_with('/') {
        return Err(GrantError::NotAbsolute);
    }
    let parts: Vec<&str> = path
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if parts.contains(&"..") {
        return Err(GrantError::Traversal);
    }
    Ok(parts)
}

fn normalize_host(host: &str) -> Result<String, GrantError> {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if h.is_empty() {
        return Err(GrantError::Empty);
    }
    if h.contains(|c: char| c == '*' || c == '/' || c == ':' || c.is_whitespace()) {
        return Err(GrantError::BadHost);
    }
    Ok(h)
}

fn looks_secret(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD", "CREDENTIAL"]
        .iter()
        .any(|w| n.contains(w))
}

impl Capabilities {
    /// Nothing allowed.
    pub fn none() -> Capabilities {
        Capabilities::default()
    }

    /// Allow one path and everything under it. `write` also allows reading.
    pub fn grant_file(mut self, path: &str, write: bool) -> Result<Capabilities, GrantError> {
        let key = format!("/{}", steps(path)?.join("/"));
        let w = self.files.entry(key).or_insert(false);
        *w = *w || write;
        Ok(self)
    }

    /// Allow one exact host name.
    pub fn grant_host(mut self, host: &str) -> Result<Capabilities, GrantError> {
        self.hosts.insert(normalize_host(host)?);
        Ok(self)
    }

    /// Allow reading one exact, non-secret variable.
    pub fn grant_env(mut self, name: &str) -> Result<Capabilities, GrantError> {
        if name.is_empty() {
            return Err(GrantError::Empty);
        }
        if looks_secret(name) {
            return Err(GrantError::SecretName);
        }
        self.env.insert(name.to_string());
        Ok(self)
    }

    /// Every granted path with its write flag, for an enforcer that must mount them.
    pub fn file_grants(&self) -> impl Iterator<Item = (&str, bool)> {
        self.files.iter().map(|(p, w)| (p.as_str(), *w))
    }

    /// Every granted variable name.
    pub fn env_names(&self) -> impl Iterator<Item = &str> {
        self.env.iter().map(String::as_str)
    }

    /// True when the path, or a folder above it, is granted. A `..` step is never allowed.
    pub fn allows_file(&self, path: &str, write: bool) -> bool {
        let Ok(want) = steps(path) else { return false };
        self.files.iter().any(|(grant, can_write)| {
            let have: Vec<&str> = grant.split('/').filter(|p| !p.is_empty()).collect();
            want.starts_with(&have) && (!write || *can_write)
        })
    }

    pub fn allows_host(&self, host: &str) -> bool {
        normalize_host(host).is_ok_and(|h| self.hosts.contains(&h))
    }

    pub fn allows_env(&self, name: &str) -> bool {
        self.env.contains(name)
    }
}

/// One thing the candidate asks to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    ReadFile(String),
    WriteFile(String, Vec<u8>),
    Connect(String),
    ReadEnv(String),
}

impl Operation {
    fn kind(&self) -> BlockKind {
        match self {
            Operation::ReadFile(_) | Operation::WriteFile(..) => BlockKind::File,
            Operation::Connect(_) => BlockKind::Network,
            Operation::ReadEnv(_) => BlockKind::Secret,
        }
    }

    fn target(&self) -> &str {
        match self {
            Operation::ReadFile(t)
            | Operation::WriteFile(t, _)
            | Operation::Connect(t)
            | Operation::ReadEnv(t) => t,
        }
    }

    fn allowed_by(&self, caps: &Capabilities) -> bool {
        match self {
            Operation::ReadFile(p) => caps.allows_file(p, false),
            Operation::WriteFile(p, _) => caps.allows_file(p, true),
            Operation::Connect(h) => caps.allows_host(h),
            Operation::ReadEnv(n) => caps.allows_env(n),
        }
    }
}

/// The layer that really holds the line, such as a WASI runtime. The gate calls it only for
/// operations the plan declared, and tells it the full list at start so it can refuse the rest on
/// its own. Error texts are plain and hold no secret.
pub trait Enforcer {
    /// Apply the capabilities and get ready. An error means nothing runs.
    fn start(&mut self, caps: &Capabilities) -> Result<(), String>;
    /// Do one declared operation. Returns the bytes read, or nothing for a connect or a write.
    fn perform(&mut self, op: &Operation) -> Result<Vec<u8>, String>;
    /// Delete everything the run had. Called once on every exit.
    fn stop(&mut self);
}

/// Why a run did not start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    /// No enforcement layer is installed.
    Missing,
    /// The enforcement layer did not start.
    CouldNotStart(String),
    /// The first receipt could not be stored.
    NotRecorded,
}

impl StartError {
    /// The words for the owner.
    pub fn owner_message(&self) -> &'static str {
        "Reeve could not start the safe space for this work, so it did not run. Nothing was changed."
    }
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StartError::Missing => write!(f, "enforcer missing"),
            StartError::CouldNotStart(m) => write!(f, "enforcer did not start: {m}"),
            StartError::NotRecorded => write!(f, "start receipt not stored"),
        }
    }
}

impl std::error::Error for StartError {}

/// One isolated run. Only declared operations reach the enforcer.
pub struct Isolation<'a, E: Enforcer, S: Store> {
    caps: Capabilities,
    enforcer: E,
    rec: Recorder<'a, S>,
    live: Rc<Cell<usize>>,
    blocks: Vec<BlockKind>,
    stopped: bool,
    ended: bool,
}

impl<'a, E: Enforcer, S: Store> Isolation<'a, E, S> {
    /// Start one run. With no enforcer, or one that cannot start, nothing runs; a receipt says so
    /// when the ledger accepts it.
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        registry: &Registry,
        caps: Capabilities,
        enforcer: Option<E>,
        ledger: &'a mut Ledger<S>,
        scanner: &'a PiiScanner,
        at: &'a str,
        run_id: &'a str,
    ) -> Result<Isolation<'a, E, S>, StartError> {
        let mut rec = Recorder {
            ledger,
            scanner,
            at,
            run_id,
        };
        if run_id.is_empty() {
            return Err(StartError::NotRecorded);
        }
        let Some(mut enforcer) = enforcer else {
            rec.write(ISOLATION_UNAVAILABLE, run_id);
            return Err(StartError::Missing);
        };
        if let Err(why) = enforcer.start(&caps) {
            enforcer.stop();
            rec.write(ISOLATION_UNAVAILABLE, run_id);
            return Err(StartError::CouldNotStart(why));
        }
        if !rec.write(SANDBOX_STARTED, run_id) {
            enforcer.stop();
            return Err(StartError::NotRecorded);
        }
        Ok(Isolation {
            caps,
            enforcer,
            rec,
            live: registry.enter(),
            blocks: Vec::new(),
            stopped: false,
            ended: false,
        })
    }

    /// Everything refused so far, in order.
    pub fn blocks(&self) -> &[BlockKind] {
        &self.blocks
    }

    /// True once the run cannot continue safely.
    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// Ask for one operation. Undeclared work is refused and recorded before the refusal is
    /// reported. If that receipt cannot be stored, the run stops.
    pub fn perform(&mut self, op: Operation) -> Result<Vec<u8>, Fault> {
        if self.stopped {
            return Err(Fault::Closed);
        }
        if !op.allowed_by(&self.caps) {
            if !self.rec.write(op.kind().verdict(), op.target()) {
                self.halt();
                return Err(Fault::NotRecorded);
            }
            self.blocks.push(op.kind());
            return Err(Fault::Denied(op.kind()));
        }
        match self.enforcer.perform(&op) {
            Ok(bytes) => Ok(bytes),
            Err(_) => {
                self.rec.write(ISOLATION_LOST, self.rec.run_id);
                self.halt();
                Err(Fault::Closed)
            }
        }
    }

    /// Close in order: stop the enforcer, then write the closing receipt.
    pub fn close(mut self) -> Result<Vec<BlockKind>, Fault> {
        let ok = !self.stopped;
        self.halt();
        let ok = ok && self.rec.write(SANDBOX_CLOSED, self.rec.run_id);
        let blocks = std::mem::take(&mut self.blocks);
        if ok {
            Ok(blocks)
        } else {
            Err(Fault::NotRecorded)
        }
    }

    fn halt(&mut self) {
        self.stopped = true;
        if !self.ended {
            self.ended = true;
            self.enforcer.stop();
        }
    }
}

impl<E: Enforcer, S: Store> Drop for Isolation<'_, E, S> {
    fn drop(&mut self) {
        if !self.ended {
            self.ended = true;
            self.enforcer.stop();
        }
        self.live.set(self.live.get().saturating_sub(1));
    }
}
