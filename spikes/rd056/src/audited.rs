//! R&D only: host-side WASI interception with durable receipts. Not a production sandbox.
//!
//! The older `run_wasi_recorded` only reads the guest's final return value, and a guest can
//! discard a denied call's error code and return zero. Here the host wraps every WASI function
//! that returns an error code. It reads the result itself, so the guest cannot hide it, and it
//! writes the receipt BEFORE the error code goes back to the guest. A declared host function
//! writes its own receipt BEFORE it runs. If any receipt cannot be stored, the guest is stopped.
//!
//! Untrusted execution stays disabled. This does not claim a production isolation boundary.
use reeve_receipts::{Body, Ledger, LifecycleBody, LifecycleEvent, Store};
use std::collections::HashMap;
use wasmtime::{
    Caller, Config, Engine, Func, Linker, Module, Store as WasmStore, StoreLimits,
    StoreLimitsBuilder, Val, ValType,
};
use wasmtime_wasi::{preview1, DirPerms, FilePerms, WasiCtxBuilder};

/// The only host function this spike can grant.
pub const DECLARED: &str = "example_handle";
const WASI: &str = "wasi_snapshot_preview1";
const FUEL: u64 = 10_000;

/// What one audited run left behind. The ledger always comes back, also after a stop.
pub struct AuditedRun<S: Store> {
    pub ledger: Ledger<S>,
    /// The guest's own return value. It is not the audit: the receipts are.
    pub result: Result<i32, String>,
    /// Declared host function calls that ran to the end. A call stopped by a failed receipt does not count.
    pub declared_calls: u32,
    /// WASI calls the host saw fail, counted from the host side.
    pub refusals: u32,
}

struct State<S: Store> {
    wasi: preview1::WasiP1Ctx,
    limits: StoreLimits,
    ledger: Ledger<S>,
    receipt_failed: bool,
    declared_calls: u32,
    refusals: u32,
    forwarders: HashMap<String, Func>,
}

impl<S: Store> State<S> {
    /// Write one receipt. A failure marks the run, so the caller must stop the guest.
    fn record(&mut self, event: LifecycleEvent, reason: String) -> Result<(), wasmtime::Error> {
        write(&mut self.ledger, event, &reason).map_err(|e| {
            self.receipt_failed = true;
            wasmtime::Error::msg(e)
        })
    }
}

fn write<S: Store>(
    ledger: &mut Ledger<S>,
    event: LifecycleEvent,
    reason: &str,
) -> Result<(), String> {
    ledger
        .append(&Body::Lifecycle(LifecycleBody {
            at: "2026-12-21T00:00:00Z".into(),
            run_id: "synthetic-run".into(),
            event,
            operation_id: None,
            reason: Some(reason.into()),
            receipt_hash: None,
        }))
        .map(|_| ())
        .map_err(|_| "receipt unavailable".to_string())
}

/// Run a guest with host-side receipts. `capabilities` may hold only `example_handle`.
pub fn run_wasi_audited<S: Store + Send + 'static>(
    mut ledger: Ledger<S>,
    source: &str,
    capabilities: &[&str],
) -> AuditedRun<S> {
    let stopped = |ledger, result: Result<i32, String>| AuditedRun {
        ledger,
        result,
        declared_calls: 0,
        refusals: 0,
    };
    if capabilities.iter().any(|c| *c != DECLARED) {
        let r = write(
            &mut ledger,
            LifecycleEvent::ValidatorFailed,
            "unknown_capability",
        );
        return stopped(ledger, r.and(Err("unknown capability".into())));
    }
    // The start receipt comes first. If it cannot be stored the guest never starts.
    if let Err(e) = write(
        &mut ledger,
        LifecycleEvent::ValidatorPassed,
        "sandbox_start",
    ) {
        return stopped(ledger, Err(e));
    }
    match execute(ledger, source, capabilities.contains(&DECLARED)) {
        Ok(run) => run,
        Err((ledger, e)) => stopped(ledger, Err(e)),
    }
}

type Failed<S> = (Ledger<S>, String);

fn execute<S: Store + Send + 'static>(
    ledger: Ledger<S>,
    source: &str,
    grant: bool,
) -> Result<AuditedRun<S>, Failed<S>> {
    let setup = |ledger: Ledger<S>, e: String| -> Failed<S> { (ledger, e) };
    let mut config = Config::new();
    config.consume_fuel(true);
    let engine = match Engine::new(&config) {
        Ok(e) => e,
        Err(e) => return Err(setup(ledger, e.to_string())),
    };
    let module = match Module::new(&engine, source) {
        Ok(m) => m,
        Err(e) => return Err(setup(ledger, e.to_string())),
    };
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => return Err(setup(ledger, e.to_string())),
    };
    let mut builder = WasiCtxBuilder::new();
    if let Err(e) = builder.preopened_dir(dir.path(), ".", DirPerms::all(), FilePerms::all()) {
        return Err(setup(ledger, e.to_string()));
    }
    let state = State {
        wasi: builder.build_p1(),
        limits: StoreLimitsBuilder::new()
            .memory_size(1024 * 1024)
            .instances(2)
            .build(),
        ledger,
        receipt_failed: false,
        declared_calls: 0,
        refusals: 0,
        forwarders: HashMap::new(),
    };
    let mut store = WasmStore::new(&engine, state);
    store.limiter(|s| &mut s.limits);
    let mut inner = Linker::<State<S>>::new(&engine);
    let mut outer = Linker::<State<S>>::new(&engine);
    let ready = (|| -> Result<Module, String> {
        store.set_fuel(FUEL).map_err(|e| e.to_string())?;
        preview1::add_to_linker_sync(&mut inner, |s: &mut State<S>| &mut s.wasi)
            .map_err(|e| e.to_string())?;
        let forwarder = wrap_wasi(&mut outer, &inner, &mut store)?;
        if grant {
            add_declared(&mut outer)?;
        }
        Module::new(&engine, forwarder).map_err(|e| e.to_string())
    })();
    let outcome = match ready {
        Err(e) => Err(e),
        Ok(forwarder) => outer
            .instantiate(&mut store, &module)
            .map_err(|e| e.to_string())
            .and_then(|instance| {
                // The forwarders exist only after the guest does: they borrow its memory.
                if let Some(memory) = instance.get_memory(&mut store, "memory") {
                    inner
                        .define(&store, "reeve_guest", "memory", memory)
                        .map_err(|e| e.to_string())?;
                    let fwd = inner
                        .instantiate(&mut store, &forwarder)
                        .map_err(|e| e.to_string())?;
                    let names: Vec<String> = forwarder
                        .exports()
                        .filter(|e| e.name() != "memory")
                        .map(|e| e.name().to_string())
                        .collect();
                    for name in names {
                        if let Some(f) = fwd.get_func(&mut store, &name) {
                            store.data_mut().forwarders.insert(name, f);
                        }
                    }
                }
                instance
                    .get_typed_func::<(), i32>(&mut store, "run")
                    .map_err(|e| e.to_string())
            })
            .map(|run| run.call(&mut store, ()).map_err(|e| format!("{e:?}"))),
    };
    let mut state = store.into_data();
    let result = match outcome {
        Err(e) => Err(e),
        Ok(_) if state.receipt_failed => Err("receipt unavailable".to_string()),
        Ok(Ok(code)) => Ok(code),
        Ok(Err(_)) => {
            // A trap (for example no fuel left). Record it; if that fails, say so.
            write(
                &mut state.ledger,
                LifecycleEvent::ValidatorFailed,
                "sandbox_blocked",
            )
            .and(Err("sandbox blocked".to_string()))
        }
    };
    Ok(AuditedRun {
        ledger: state.ledger,
        result,
        declared_calls: state.declared_calls,
        refusals: state.refusals,
    })
}

/// Replace every WASI function that returns an error code with a wrapper. The wrapper calls the
/// original, reads the code itself, and stores a receipt before the code reaches the guest.
///
/// Wasmtime gives a host function the guest's memory only when the guest calls it directly. So
/// the wrapper reaches the original through a tiny forwarder module that borrows the guest's
/// memory. This returns the forwarder's source.
fn wrap_wasi<S: Store + Send + 'static>(
    outer: &mut Linker<State<S>>,
    inner: &Linker<State<S>>,
    store: &mut WasmStore<State<S>>,
) -> Result<String, String> {
    let found: Vec<_> = inner
        .iter(&mut *store)
        .filter(|(module, _, _)| *module == WASI)
        .filter_map(|(_, name, ext)| ext.into_func().map(|f| (name.to_string(), f)))
        .collect();
    let mut imports = String::new();
    let mut exports = String::new();
    for (i, (name, original)) in found.into_iter().enumerate() {
        let ty = original.ty(&*store);
        let returns_code =
            ty.results().len() == 1 && matches!(ty.results().next(), Some(ValType::I32));
        if !returns_code {
            // For example proc_exit: it never returns a code. Pass it through untouched.
            outer
                .define(&*store, WASI, &name, original)
                .map_err(|e| e.to_string())?;
            continue;
        }
        let mut params = String::new();
        let mut args = String::new();
        for (n, p) in ty.params().enumerate() {
            let t = match p {
                ValType::I32 => "i32",
                ValType::I64 => "i64",
                ValType::F32 => "f32",
                ValType::F64 => "f64",
                _ => return Err("unsupported WASI parameter type".into()),
            };
            params.push_str(&format!(" (param {t})"));
            args.push_str(&format!(" local.get {n}"));
        }
        imports.push_str(&format!(
            "(import \"{WASI}\" \"{name}\" (func $f{i}{params} (result i32)))\n"
        ));
        exports.push_str(&format!(
            "(func (export \"{name}\"){params} (result i32){args} call $f{i})\n"
        ));
        let label = name.clone();
        outer
            .func_new(
                WASI,
                &name,
                ty,
                move |mut caller: Caller<'_, State<S>>, params: &[Val], results: &mut [Val]| {
                    let forward = caller
                        .data()
                        .forwarders
                        .get(&label)
                        .copied()
                        .ok_or_else(|| wasmtime::Error::msg("audit not ready"))?;
                    forward.call(&mut caller, params, results)?;
                    let code = results[0].unwrap_i32();
                    if code != 0 {
                        let state = caller.data_mut();
                        state.refusals += 1;
                        state.record(
                            LifecycleEvent::ValidatorFailed,
                            format!("wasi_refused:{label}:code_{code}"),
                        )?;
                    }
                    Ok(())
                },
            )
            .map_err(|e| e.to_string())?;
    }
    Ok(format!(
        "(module\n{imports}(import \"reeve_guest\" \"memory\" (memory 0))\n(export \"memory\" (memory 0))\n{exports})"
    ))
}

/// The declared host function. Its receipt is written first: no receipt, no call.
fn add_declared<S: Store + Send + 'static>(linker: &mut Linker<State<S>>) -> Result<(), String> {
    linker
        .func_wrap(
            "reeve",
            DECLARED,
            |mut caller: Caller<'_, State<S>>| -> Result<i32, wasmtime::Error> {
                let state = caller.data_mut();
                state.record(
                    LifecycleEvent::ValidatorPassed,
                    format!("capability_use:{DECLARED}"),
                )?;
                state.declared_calls += 1;
                Ok(42)
            },
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
}
