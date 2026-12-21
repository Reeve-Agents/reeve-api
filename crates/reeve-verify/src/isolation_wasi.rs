//! T-PL-901: the real enforcer, a WASI runtime (wasmtime). Hans chose WASI over an OS sandbox on
//! 2026-12-21. It is compiled only with the cargo feature `wasi-enforcer`, so the default build
//! and small devices do not carry the runtime.
//!
//! What the guest gets, and nothing more:
//! - Files: only the folders declared in `Capabilities`, each mounted at its own absolute path.
//!   Read-only unless the grant says write. A grant must already be a real folder written in its
//!   canonical form (no symlink and no `..` in it), otherwise the enforcer refuses to start.
//!   `..` steps and symlinks that leave a mounted folder are refused by the runtime.
//! - Network: none. No socket call is linked, so a guest that imports one cannot start.
//! - Environment: empty, except the declared names that the host handed over with
//!   [`WasiEnforcer::with_env_values`]. The host's own environment is never inherited.
//! - CPU: a fuel budget plus a wall-clock watchdog. Memory: a hard cap. Output: a size cap.
//!
//! Any trap, missing capability, limit hit or nonzero exit is a [`Refusal`]. Through the
//! [`Enforcer`] trait that is an `Err`, so `Isolation` stores the refusal receipt and fails closed.
//!
//! Honest limits (see `docs/06-design/rnd/findings/wasm-isolation.md`): a guest can swallow a
//! denied error and still exit 0, so the receipt does not prove every attempt was seen, only that
//! nothing outside the grant happened; a blocking host call is not cut by the watchdog; the
//! runtime is pinned to the version the spike audited; evidence is from macOS only.

use crate::isolation::{Capabilities, Enforcer, Operation};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;
use wasmtime::{Config, Engine, Linker, Module, ResourceLimiter, Store, Trap};
use wasmtime_wasi::p2::pipe::{MemoryInputPipe, MemoryOutputPipe};
use wasmtime_wasi::preview1::{self, WasiP1Ctx};
use wasmtime_wasi::{DirPerms, FilePerms, I32Exit, WasiCtxBuilder};

/// Why a run was refused. Each one is a reason to stop and fail closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The enforcer could not be set up safely (bad grant, bad module, not started).
    Setup(String),
    /// The guest needs something that is not provided (a socket call, an unknown import).
    MissingCapability(String),
    /// The CPU budget (fuel or wall clock) ran out.
    CpuLimit,
    /// The guest asked for more memory than the cap, even if it ignored the refusal.
    MemoryLimit,
    /// The guest wrote more output than the cap.
    OutputLimit,
    /// The guest stopped with a nonzero exit code (for example after a denied call).
    Exit(i32),
    /// Any other trap.
    Trap(String),
}

impl Refusal {
    fn text(&self) -> String {
        match self {
            Refusal::Setup(m) => format!("setup refused: {m}"),
            Refusal::MissingCapability(m) => format!("missing capability: {m}"),
            Refusal::CpuLimit => "cpu limit reached".into(),
            Refusal::MemoryLimit => "memory limit reached".into(),
            Refusal::OutputLimit => "output limit reached".into(),
            Refusal::Exit(c) => format!("guest exited with code {c}"),
            Refusal::Trap(m) => format!("trap: {m}"),
        }
    }
}

/// The resource limits of one run.
#[derive(Debug, Clone)]
pub struct Limits {
    /// Wasm fuel units (roughly one per instruction).
    pub fuel: u64,
    /// Longest wall-clock time for one run.
    pub wall: Duration,
    /// Most linear memory the guest may hold, in bytes.
    pub memory_bytes: usize,
    /// Most bytes the guest may write to stdout.
    pub output_bytes: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            fuel: 200_000_000,
            wall: Duration::from_secs(10),
            memory_bytes: 16 * 1024 * 1024,
            output_bytes: 64 * 1024,
        }
    }
}

/// Runs one fixed guest module with the declared capabilities only.
pub struct WasiEnforcer {
    guest: Vec<u8>,
    limits: Limits,
    env_values: BTreeMap<String, String>,
    ready: Option<Ready>,
    last: Option<Refusal>,
}

struct Ready {
    engine: Engine,
    module: Module,
    mounts: Vec<(PathBuf, bool)>,
    env: Vec<(String, String)>,
}

struct State {
    wasi: WasiP1Ctx,
    cap: usize,
    denied: bool,
}

impl ResourceLimiter for State {
    fn memory_growing(
        &mut self,
        _current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        if desired > self.cap {
            self.denied = true;
            return Ok(false);
        }
        Ok(true)
    }

    fn table_growing(
        &mut self,
        _current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        if desired > 100_000 {
            self.denied = true;
            return Ok(false);
        }
        Ok(true)
    }
}

impl WasiEnforcer {
    /// `guest` is a wasm binary or WAT text. It is compiled when the enforcer starts.
    pub fn new(guest: Vec<u8>) -> WasiEnforcer {
        WasiEnforcer {
            guest,
            limits: Limits::default(),
            env_values: BTreeMap::new(),
            ready: None,
            last: None,
        }
    }

    pub fn with_limits(mut self, limits: Limits) -> WasiEnforcer {
        self.limits = limits;
        self
    }

    /// Values for environment names. A value reaches the guest only if its name is declared.
    pub fn with_env_values(mut self, values: BTreeMap<String, String>) -> WasiEnforcer {
        self.env_values = values;
        self
    }

    /// The reason of the last refused run, if any.
    pub fn last_refusal(&self) -> Option<&Refusal> {
        self.last.as_ref()
    }

    fn prepare(&self, caps: &Capabilities) -> Result<Ready, Refusal> {
        let mut mounts = Vec::new();
        for (path, write) in caps.file_grants() {
            mounts.push((checked_folder(path)?, write));
        }
        let mut config = Config::new();
        config.consume_fuel(true);
        config.epoch_interruption(true);
        let engine = Engine::new(&config).map_err(|e| Refusal::Setup(format!("{e:#}")))?;
        let module = Module::new(&engine, &self.guest)
            .map_err(|e| Refusal::Setup(format!("guest does not compile: {e:#}")))?;
        let env = caps
            .env_names()
            .filter_map(|n| self.env_values.get(n).map(|v| (n.to_string(), v.clone())))
            .collect();
        Ok(Ready {
            engine,
            module,
            mounts,
            env,
        })
    }

    /// Runs the guest once with these arguments and input, and returns what it wrote to stdout.
    pub fn run(&self, args: &[String], input: &[u8]) -> Result<Vec<u8>, Refusal> {
        let ready = self
            .ready
            .as_ref()
            .ok_or_else(|| Refusal::Setup("not started".into()))?;
        let mut builder = WasiCtxBuilder::new();
        // Deny by default: no inherited stdio, no env, no network, no folders. The pipe holds one
        // byte more than the cap, so a guest that writes past the cap is seen even if it ignores
        // the short write.
        let out = MemoryOutputPipe::new(self.limits.output_bytes + 1);
        builder
            .stdin(MemoryInputPipe::new(input.to_vec()))
            .stdout(out.clone())
            .args(args);
        for (k, v) in &ready.env {
            builder.env(k, v);
        }
        for (path, write) in &ready.mounts {
            let (dir, file) = if *write {
                (DirPerms::all(), FilePerms::all())
            } else {
                (DirPerms::READ, FilePerms::READ)
            };
            let guest_path = path.to_string_lossy().into_owned();
            builder
                .preopened_dir(path, &guest_path, dir, file)
                .map_err(|e| Refusal::Setup(format!("cannot mount a granted folder: {e:#}")))?;
        }
        let state = State {
            wasi: builder.build_p1(),
            cap: self.limits.memory_bytes,
            denied: false,
        };
        let mut store = Store::new(&ready.engine, state);
        store.limiter(|s| s);
        store
            .set_fuel(self.limits.fuel)
            .map_err(|e| Refusal::Setup(format!("{e:#}")))?;
        store.set_epoch_deadline(1);
        let mut linker: Linker<State> = Linker::new(&ready.engine);
        preview1::add_to_linker_sync(&mut linker, |s: &mut State| &mut s.wasi)
            .map_err(|e| Refusal::Setup(format!("{e:#}")))?;

        let engine = ready.engine.clone();
        let wall = self.limits.wall;
        let (done, watch) = mpsc::channel::<()>();
        let dog = std::thread::spawn(move || {
            if let Err(mpsc::RecvTimeoutError::Timeout) = watch.recv_timeout(wall) {
                engine.increment_epoch();
            }
        });
        let result = run_start(&mut store, &linker, &ready.module);
        drop(done);
        let _ = dog.join();

        let memory_denied = store.data().denied;
        match result {
            Err(e) if memory_denied => {
                let _ = e;
                Err(Refusal::MemoryLimit)
            }
            Err(e) => Err(e),
            // A guest may ignore a refused `memory.grow` and exit 0: that is still a limit hit.
            Ok(()) if memory_denied => Err(Refusal::MemoryLimit),
            Ok(()) => {
                let bytes = out.contents().to_vec();
                if bytes.len() > self.limits.output_bytes {
                    return Err(Refusal::OutputLimit);
                }
                Ok(bytes)
            }
        }
    }
}

fn run_start(
    store: &mut Store<State>,
    linker: &Linker<State>,
    module: &Module,
) -> Result<(), Refusal> {
    let instance = linker.instantiate(&mut *store, module).map_err(|e| {
        let text = format!("{e:#}");
        if text.contains("unknown import") || text.contains("has not been defined") {
            Refusal::MissingCapability(text)
        } else if text.contains("memory") && text.contains("limit") {
            Refusal::MemoryLimit
        } else {
            Refusal::Trap(text)
        }
    })?;
    let start = instance
        .get_typed_func::<(), ()>(&mut *store, "_start")
        .map_err(|e| Refusal::Setup(format!("guest has no _start: {e:#}")))?;
    match start.call(&mut *store, ()) {
        Ok(()) => Ok(()),
        Err(e) => {
            if let Some(exit) = e.downcast_ref::<I32Exit>() {
                return if exit.0 == 0 {
                    Ok(())
                } else {
                    Err(Refusal::Exit(exit.0))
                };
            }
            match e.downcast_ref::<Trap>() {
                Some(Trap::OutOfFuel) | Some(Trap::Interrupt) => Err(Refusal::CpuLimit),
                _ => {
                    let text = format!("{e:#}");
                    if text.contains("write beyond capacity") || text.contains("capacity") {
                        Err(Refusal::OutputLimit)
                    } else {
                        Err(Refusal::Trap(text))
                    }
                }
            }
        }
    }
}

/// A granted path must be a real folder already written in canonical form. A symlink or a `..`
/// anywhere in it is refused, so what the owner declared is exactly what the guest can reach.
fn checked_folder(path: &str) -> Result<PathBuf, Refusal> {
    let declared = PathBuf::from(path);
    if !declared.is_absolute() {
        return Err(Refusal::Setup(format!("grant {path} is not absolute")));
    }
    let canonical = std::fs::canonicalize(&declared)
        .map_err(|_| Refusal::Setup(format!("grant {path} does not exist")))?;
    let trimmed = path.trim_end_matches('/');
    if canonical.to_string_lossy() != trimmed {
        return Err(Refusal::Setup(format!(
            "grant {path} is not canonical (symlink or `..` in it)"
        )));
    }
    if !canonical.is_dir() {
        return Err(Refusal::Setup(format!("grant {path} is not a folder")));
    }
    Ok(canonical)
}

fn args_of(op: &Operation) -> (Vec<String>, Vec<u8>) {
    let guest = "guest".to_string();
    match op {
        Operation::ReadFile(p) => (vec![guest, "read".into(), p.clone()], Vec::new()),
        Operation::WriteFile(p, bytes) => (vec![guest, "write".into(), p.clone()], bytes.clone()),
        Operation::Connect(h) => (vec![guest, "connect".into(), h.clone()], Vec::new()),
        Operation::ReadEnv(n) => (vec![guest, "env".into(), n.clone()], Vec::new()),
    }
}

impl Enforcer for WasiEnforcer {
    fn start(&mut self, caps: &Capabilities) -> Result<(), String> {
        self.last = None;
        match self.prepare(caps) {
            Ok(ready) => {
                self.ready = Some(ready);
                Ok(())
            }
            Err(r) => {
                let text = r.text();
                self.last = Some(r);
                self.ready = None;
                Err(text)
            }
        }
    }

    fn perform(&mut self, op: &Operation) -> Result<Vec<u8>, String> {
        let (args, input) = args_of(op);
        match self.run(&args, &input) {
            Ok(out) => Ok(out),
            Err(r) => {
                let text = r.text();
                self.last = Some(r);
                Err(text)
            }
        }
    }

    fn stop(&mut self) {
        self.ready = None;
    }
}
