//! R&D only: deny all imports except a single synthetic capability. No WASI yet.
use reeve_receipts::{Body, Ledger, LifecycleBody, LifecycleEvent, Store};
use wasmtime::{Config, Engine, Linker, Module, Store as WasmStore, StoreLimits, StoreLimitsBuilder};

pub fn run<S: Store>(ledger: &mut Ledger<S>, source: &str, grant: bool) -> Result<(), String> {
    let result = execute(source, grant);
    if result.is_err() {
        let body = Body::Lifecycle(LifecycleBody { at: "2026-12-21T00:00:00Z".into(), run_id: "synthetic-run".into(), event: LifecycleEvent::ValidatorFailed, operation_id: None, reason: Some("sandbox_blocked".into()), receipt_hash: None });
        ledger.append(&body).map_err(|_| "receipt unavailable".to_string())?;
    }
    result
}

fn execute(source: &str, grant: bool) -> Result<(), String> {
    let mut config = Config::new();
    config.consume_fuel(true);
    let engine = Engine::new(&config).map_err(|e| e.to_string())?;
    let module = Module::new(&engine, source).map_err(|e| e.to_string())?;
    let mut linker: Linker<StoreLimits> = Linker::new(&engine);
    if grant { linker.func_wrap("reeve", "example_handle", || -> i32 { 42 }).map_err(|e| e.to_string())?; }
    let limits = StoreLimitsBuilder::new().memory_size(1024 * 1024).instances(1).build();
    let mut store = WasmStore::new(&engine, limits);
    store.limiter(|s| s);
    store.set_fuel(10_000).map_err(|e| e.to_string())?;
    let instance = linker.instantiate(&mut store, &module).map_err(|e| e.to_string())?;
    instance.get_typed_func::<(), ()>(&mut store, "run").map_err(|e| e.to_string())?.call(&mut store, ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use reeve_receipts::MemoryStore;
    #[test]
    fn denies_imports_and_loop_and_records_refusals() {
        let mut ledger = Ledger::open(MemoryStore::default()).unwrap();
        for name in ["sock_open", "path_open", "environ_get"] {
            let source = format!("(module (import \"wasi_snapshot_preview1\" \"{name}\" (func)) (func (export \"run\")))");
            assert!(run(&mut ledger, &source, false).is_err());
        }
        assert!(run(&mut ledger, "(module (func (export \"run\") (loop br 0)))", false).is_err());
        assert!(run(&mut ledger, "(module (import \"reeve\" \"example_handle\" (func (result i32))) (func (export \"run\") call 0 drop))", true).is_ok());
        assert_eq!(ledger.store().entries().unwrap().len(), 4);
    }
}
