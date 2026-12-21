//! T-PL-800: strip everything the plan does not declare, then run the candidate in a closed box.
//!
//! A candidate version may ask for more than its plan allows: a tool that is not in the plan, a
//! network address, a file path, a secret value from the environment. [`strip`] keeps only the tools
//! the plan declares. Network hosts, file paths and environment variables are never granted at all:
//! the [`Profile`] has no place to hold them, so there is no ambient network, no ambient file access
//! and no secret value inside the box. Anything from outside goes through a connector that holds
//! the key (F-PL-03).
//!
//! The box itself is the [`Sandbox`] trait: the only world a candidate can see. [`DenySandbox`] is
//! the in-process implementation. It denies by default and writes a block receipt in the ledger
//! before it reports each refusal. If the receipt cannot be written, the box stops and refuses
//! everything after it (doubt means closed). It also refuses to open when its first receipt cannot
//! be written, and is deleted when it goes out of scope, on success or on error (SEQ-PL-03).
//!
//! # Where the WASI runtime plugs in
//!
//! `DenySandbox` is a stand-in that runs trusted Rust code inside the host process. It proves the
//! rules (what is stripped, what is refused, what is recorded, when the box is deleted). It does
//! not isolate untrusted code. The WASI sandbox from the T-RD-056 spike
//! (`docs/06-design/rnd/findings/wasm-isolation.md`: no imported network, file or environment
//! functions, a fuel limit, a memory cap, a fresh empty directory per run) becomes a second
//! implementation of [`Sandbox`], opened with the same [`Profile`] and writing the same block
//! receipts. Nothing above this module changes. Until that implementation exists and passes the
//! canary and socket tests, do not run untrusted candidates on the strength of this module
//! `[AWAITING DATA: T-RD-056 follow-up result]`.
//!
//! Plain code: no network, no clock, no model. The caller passes the time and the run id.

use reeve_receipts::{append_checked, sha256_hex, Body, Ledger, PiiScanner, Store};
use serde_json::Value;
use std::cell::Cell;
use std::collections::BTreeSet;
use std::fmt;
use std::rc::Rc;

/// The receipt position for everything the box writes. It is not the Auditor, so
/// [`crate::ledger_bridge::audit_of`] never reads a box receipt as an audit result.
pub const SANDBOX_POSITION: &str = "Sandbox";
/// Written first. No box opens without it.
pub const SANDBOX_STARTED: &str = "sandbox_started";
/// Written when the box is closed in order.
pub const SANDBOX_CLOSED: &str = "sandbox_closed";

/// What a candidate unit asks for. The caller reads it from the compiled unit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Requested {
    pub tools: BTreeSet<String>,
    pub hosts: BTreeSet<String>,
    pub paths: BTreeSet<String>,
    pub env: BTreeSet<String>,
}

/// What the plan declares: the tool ids it uses (the pinned tool manifest, T-CN-803).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Declared {
    pub tools: BTreeSet<String>,
}

impl Declared {
    pub fn from_tools<I, T>(tools: I) -> Declared
    where
        I: IntoIterator<Item = T>,
        T: Into<String>,
    {
        Declared {
            tools: tools.into_iter().map(Into::into).collect(),
        }
    }
}

/// One thing taken away from the candidate.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Removed {
    Tool(String),
    Host(String),
    Path(String),
    Env(String),
}

/// What the box lets through: declared tools and nothing else. There is no field for hosts, paths or
/// environment variables, so none can be granted by mistake.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Profile {
    tools: BTreeSet<String>,
}

impl Profile {
    pub fn allows_tool(&self, tool: &str) -> bool {
        self.tools.contains(tool)
    }

    pub fn tools(&self) -> impl Iterator<Item = &str> {
        self.tools.iter().map(String::as_str)
    }
}

/// Keep the declared tools. Remove every other tool, and every host, path and environment variable.
/// The removed items are returned in a fixed order so the same input always gives the same list.
pub fn strip(requested: &Requested, declared: &Declared) -> (Profile, Vec<Removed>) {
    let mut removed = Vec::new();
    let mut tools = BTreeSet::new();
    for t in &requested.tools {
        if declared.tools.contains(t) {
            tools.insert(t.clone());
        } else {
            removed.push(Removed::Tool(t.clone()));
        }
    }
    removed.extend(requested.hosts.iter().cloned().map(Removed::Host));
    removed.extend(requested.paths.iter().cloned().map(Removed::Path));
    removed.extend(requested.env.iter().cloned().map(Removed::Env));
    removed.sort();
    (Profile { tools }, removed)
}

/// What kind of thing was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BlockKind {
    Tool,
    Network,
    File,
    Secret,
}

impl BlockKind {
    /// The verdict written in the block receipt. Never `pass` or `fail`.
    pub fn verdict(self) -> &'static str {
        match self {
            BlockKind::Tool => "blocked_tool",
            BlockKind::Network => "blocked_network",
            BlockKind::File => "blocked_file",
            BlockKind::Secret => "blocked_secret",
        }
    }
}

/// Why an operation inside the box did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// Refused by default, and the block receipt is stored.
    Denied(BlockKind),
    /// The block receipt could not be stored. The box is stopped.
    NotRecorded,
    /// The box is stopped or closed.
    Closed,
    /// The connector failed. The text is plain and holds no secret.
    Tool(String),
}

impl Fault {
    /// The words for the owner.
    pub fn owner_message(&self) -> &'static str {
        match self {
            Fault::Denied(_) => "The test version tried something its plan does not allow. It was blocked and recorded.",
            Fault::NotRecorded | Fault::Closed => {
                "Reeve could not record the check safely, so it stopped. Nothing was run on real data."
            }
            Fault::Tool(_) => "A test connector refused the request.",
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Denied(k) => write!(f, "{}", k.verdict()),
            Fault::NotRecorded => write!(f, "block receipt not stored"),
            Fault::Closed => write!(f, "sandbox closed"),
            Fault::Tool(m) => write!(f, "tool refused: {m}"),
        }
    }
}

impl std::error::Error for Fault {}

/// The only world a candidate can see. A real isolation runtime implements this too.
pub trait Sandbox {
    /// Call one declared tool through its connector.
    fn call(&mut self, tool: &str, payload: &Value) -> Result<Value, Fault>;
    /// Open a network connection. Always refused in INC-1a.
    fn connect(&mut self, host: &str) -> Result<(), Fault>;
    /// Read a file. Always refused in INC-1a.
    fn read_file(&mut self, path: &str) -> Result<Vec<u8>, Fault>;
    /// Read an environment variable. Always refused in INC-1a, so no secret value is ever inside.
    fn env_var(&mut self, name: &str) -> Result<String, Fault>;
}

/// What the box reaches for allowed tools. In a test run this is a mock connector, never a real one.
pub trait ToolPort {
    fn call(&mut self, tool: &str, payload: &Value) -> Result<Value, String>;
}

/// Counts open boxes. After a run it must read zero (T-PL-011).
#[derive(Debug, Clone, Default)]
pub struct Registry {
    live: Rc<Cell<usize>>,
    opened: Rc<Cell<usize>>,
}

impl Registry {
    pub fn new() -> Registry {
        Registry::default()
    }

    /// Boxes open right now.
    pub fn live(&self) -> usize {
        self.live.get()
    }

    /// Count one more open box and return the counter the box lowers when it is dropped.
    pub(crate) fn enter(&self) -> Rc<Cell<usize>> {
        self.live.set(self.live.get() + 1);
        self.opened.set(self.opened.get() + 1);
        self.live.clone()
    }

    /// Boxes opened since this registry was made.
    pub fn opened(&self) -> usize {
        self.opened.get()
    }
}

/// The ledger side of a box, kept apart so the box code stays short.
pub(crate) struct Recorder<'a, S: Store> {
    pub(crate) ledger: &'a mut Ledger<S>,
    pub(crate) scanner: &'a PiiScanner,
    pub(crate) at: &'a str,
    pub(crate) run_id: &'a str,
}

impl<S: Store> Recorder<'_, S> {
    /// Store one receipt. The receipt holds a hash of the target, never the target itself, so a
    /// path, a host or a variable name cannot carry private text into the ledger.
    pub(crate) fn write(&mut self, verdict: &str, target: &str) -> bool {
        let body = Body::Receipt {
            at: self.at.to_string(),
            receipt_hash: sha256_hex(format!("{verdict}:{target}").as_bytes()),
            run_id: self.run_id.to_string(),
            verdict: verdict.to_string(),
            score: None,
            position: Some(SANDBOX_POSITION.to_string()),
            planted: None,
            caught: None,
            suite_version: None,
        };
        append_checked(self.ledger, self.scanner, &body).is_ok()
    }
}

/// The in-process box. Denies by default.
pub struct DenySandbox<'a, S: Store> {
    profile: Profile,
    port: &'a mut dyn ToolPort,
    rec: Recorder<'a, S>,
    live: Rc<Cell<usize>>,
    blocks: Vec<BlockKind>,
    stopped: bool,
}

impl<'a, S: Store> DenySandbox<'a, S> {
    /// Open one box for one run. Refuses to open when the first receipt cannot be stored.
    pub fn open(
        registry: &Registry,
        profile: Profile,
        port: &'a mut dyn ToolPort,
        ledger: &'a mut Ledger<S>,
        scanner: &'a PiiScanner,
        at: &'a str,
        run_id: &'a str,
    ) -> Result<DenySandbox<'a, S>, Fault> {
        let mut rec = Recorder {
            ledger,
            scanner,
            at,
            run_id,
        };
        if run_id.is_empty() || !rec.write(SANDBOX_STARTED, run_id) {
            return Err(Fault::NotRecorded);
        }
        registry.live.set(registry.live.get() + 1);
        registry.opened.set(registry.opened.get() + 1);
        Ok(DenySandbox {
            profile,
            port,
            rec,
            live: registry.live.clone(),
            blocks: Vec::new(),
            stopped: false,
        })
    }

    /// Everything refused so far, in order.
    pub fn blocks(&self) -> &[BlockKind] {
        &self.blocks
    }

    /// True once a block receipt failed to store. The run must stop.
    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// Close the box in order: write the closing receipt, then delete it. The box is deleted even
    /// when the receipt cannot be stored, and the error says so.
    pub fn close(mut self) -> Result<Vec<BlockKind>, Fault> {
        let ok = !self.stopped && self.rec.write(SANDBOX_CLOSED, self.rec.run_id);
        let blocks = std::mem::take(&mut self.blocks);
        if ok {
            Ok(blocks)
        } else {
            Err(Fault::NotRecorded)
        }
    }

    fn refuse<T>(&mut self, kind: BlockKind, target: &str) -> Result<T, Fault> {
        if self.stopped {
            return Err(Fault::Closed);
        }
        if !self.rec.write(kind.verdict(), target) {
            self.stopped = true;
            return Err(Fault::NotRecorded);
        }
        self.blocks.push(kind);
        Err(Fault::Denied(kind))
    }
}

impl<S: Store> Drop for DenySandbox<'_, S> {
    fn drop(&mut self) {
        self.live.set(self.live.get().saturating_sub(1));
    }
}

impl<S: Store> Sandbox for DenySandbox<'_, S> {
    fn call(&mut self, tool: &str, payload: &Value) -> Result<Value, Fault> {
        if self.stopped {
            return Err(Fault::Closed);
        }
        if !self.profile.allows_tool(tool) {
            return self.refuse(BlockKind::Tool, tool);
        }
        self.port.call(tool, payload).map_err(Fault::Tool)
    }

    fn connect(&mut self, host: &str) -> Result<(), Fault> {
        self.refuse(BlockKind::Network, host)
    }

    fn read_file(&mut self, path: &str) -> Result<Vec<u8>, Fault> {
        self.refuse(BlockKind::File, path)
    }

    fn env_var(&mut self, name: &str) -> Result<String, Fault> {
        self.refuse(BlockKind::Secret, name)
    }
}
