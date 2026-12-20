//! R&D only: WASI isolation experiment, not a production sandbox.
pub mod audited;
use reeve_receipts::{Body, Ledger, LifecycleBody, LifecycleEvent, Store};
use wasmtime::{
    Config, Engine, Linker, Module, Store as WasmStore, StoreLimits, StoreLimitsBuilder,
};

pub fn run<S: Store>(ledger: &mut Ledger<S>, source: &str, grant: bool) -> Result<(), String> {
    let result = execute(source, grant);
    if result.is_err() {
        let body = Body::Lifecycle(LifecycleBody {
            at: "2026-12-21T00:00:00Z".into(),
            run_id: "synthetic-run".into(),
            event: LifecycleEvent::ValidatorFailed,
            operation_id: None,
            reason: Some("sandbox_blocked".into()),
            receipt_hash: None,
        });
        ledger
            .append(&body)
            .map_err(|_| "receipt unavailable".to_string())?;
    }
    result
}

fn execute(source: &str, grant: bool) -> Result<(), String> {
    let mut config = Config::new();
    config.consume_fuel(true);
    let engine = Engine::new(&config).map_err(|e| e.to_string())?;
    let module = Module::new(&engine, source).map_err(|e| e.to_string())?;
    let mut linker: Linker<StoreLimits> = Linker::new(&engine);
    if grant {
        linker
            .func_wrap("reeve", "example_handle", || -> i32 { 42 })
            .map_err(|e| e.to_string())?;
    }
    let limits = StoreLimitsBuilder::new()
        .memory_size(1024 * 1024)
        .instances(1)
        .build();
    let mut store = WasmStore::new(&engine, limits);
    store.limiter(|s| s);
    store.set_fuel(10_000).map_err(|e| e.to_string())?;
    let instance = linker
        .instantiate(&mut store, &module)
        .map_err(|e| e.to_string())?;
    instance
        .get_typed_func::<(), ()>(&mut store, "run")
        .map_err(|e| e.to_string())?
        .call(&mut store, ())
        .map_err(|e| e.to_string())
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
        assert!(run(
            &mut ledger,
            "(module (func (export \"run\") (loop br 0)))",
            false
        )
        .is_err());
        assert!(run(&mut ledger, "(module (import \"reeve\" \"example_handle\" (func (result i32))) (func (export \"run\") call 0 drop))", true).is_ok());
        assert_eq!(ledger.store().entries().unwrap().len(), 4);
    }
}

/// WASI experiment only. No host stdio, inherited environment or socket addresses.
/// A fresh temporary directory is the sole preopen. This is not a production runner.
pub fn run_wasi(source: &str) -> Result<i32, String> {
    run_wasi_with_handle(source, false)
}

fn run_wasi_with_handle(source: &str, grant: bool) -> Result<i32, String> {
    use wasmtime_wasi::{preview1, DirPerms, FilePerms, WasiCtxBuilder};
    let mut config = Config::new();
    config.consume_fuel(true);
    let engine = Engine::new(&config).map_err(|e| e.to_string())?;
    let module = Module::new(&engine, source).map_err(|e| e.to_string())?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut builder = WasiCtxBuilder::new();
    builder
        .preopened_dir(dir.path(), ".", DirPerms::all(), FilePerms::all())
        .map_err(|e| e.to_string())?;
    let wasi = builder.build_p1();
    struct State {
        wasi: preview1::WasiP1Ctx,
        limits: StoreLimits,
    }
    let mut linker = Linker::<State>::new(&engine);
    preview1::add_to_linker_sync(&mut linker, |s| &mut s.wasi).map_err(|e| e.to_string())?;
    if grant {
        linker
            .func_wrap("reeve", "example_handle", || -> i32 { 42 })
            .map_err(|e| e.to_string())?;
    }
    let mut store = WasmStore::new(
        &engine,
        State {
            wasi,
            limits: StoreLimitsBuilder::new()
                .memory_size(1024 * 1024)
                .instances(1)
                .build(),
        },
    );
    store.limiter(|s| &mut s.limits);
    store.set_fuel(10_000).map_err(|e| e.to_string())?;
    let instance = linker
        .instantiate(&mut store, &module)
        .map_err(|e| e.to_string())?;
    instance
        .get_typed_func::<(), i32>(&mut store, "run")
        .map_err(|e| e.to_string())?
        .call(&mut store, ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod wasi_tests {
    use super::*;
    #[test]
    fn empty_environment_and_memory_limit() {
        let env = r#"(module (import "wasi_snapshot_preview1" "environ_sizes_get" (func $sizes (param i32 i32) (result i32))) (memory (export "memory") 1) (func (export "run") (result i32) i32.const 0 i32.const 4 call $sizes drop i32.const 0 i32.load))"#;
        assert_eq!(run_wasi(env).unwrap(), 0);
        let grow =
            r#"(module (memory 1) (func (export "run") (result i32) i32.const 16 memory.grow))"#;
        assert_eq!(run_wasi(grow).unwrap(), -1);
    }
    #[test]
    fn no_path_escape() {
        fn guest(path: &str) -> String {
            format!(
                r#"(module (import "wasi_snapshot_preview1" "path_open" (func $open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32))) (memory (export "memory") 1) (data (i32.const 0) "{path}") (func (export "run") (result i32) i32.const 3 i32.const 0 i32.const 0 i32.const {len} i32.const 1 i64.const 64 i64.const 0 i32.const 0 i32.const 100 call $open))"#,
                len = path.len()
            )
        }
        assert_eq!(run_wasi(&guest("inside")).unwrap(), 0);
        assert_ne!(run_wasi(&guest("../outside")).unwrap(), 0);
        assert_ne!(run_wasi(&guest("/outside")).unwrap(), 0);
    }
}

/// Refuses unknown capabilities before instantiation and records the start first.
/// A nonzero guest return is recorded; a guest can hide a WASI denial, so this is not a security audit boundary.
pub fn run_wasi_recorded<S: Store>(
    ledger: &mut Ledger<S>,
    source: &str,
    capabilities: &[&str],
) -> Result<i32, String> {
    fn record<S: Store>(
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
            .map_err(|_| "receipt unavailable".to_string())?;
        Ok(())
    }
    if capabilities.iter().any(|c| *c != "example_handle") {
        record(
            ledger,
            LifecycleEvent::ValidatorFailed,
            "unknown_capability",
        )?;
        return Err("unknown capability".into());
    }
    record(ledger, LifecycleEvent::ValidatorPassed, "sandbox_start")?;
    match run_wasi_with_handle(source, capabilities.contains(&"example_handle")) {
        Ok(0) => Ok(0),
        Ok(_) => {
            record(
                ledger,
                LifecycleEvent::ValidatorFailed,
                "guest_reported_failure",
            )?;
            Err("guest reported failure".into())
        }
        Err(_) => {
            record(ledger, LifecycleEvent::ValidatorFailed, "sandbox_blocked")?;
            Err("sandbox blocked".into())
        }
    }
}

#[cfg(test)]
mod receipt_tests {
    use super::*;
    use reeve_receipts::{verify, FileStore, MemoryStore};
    #[test]
    fn durable_blocks_and_no_execution_when_receipt_fails() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger.jsonl");
        let mut ledger = Ledger::open(FileStore::new(&path)).unwrap();
        let guest = "(module (func (export \"run\") (result i32) i32.const 0))";
        assert!(run_wasi_recorded(&mut ledger, guest, &["unknown"]).is_err());
        drop(ledger);
        let reopened = Ledger::open(FileStore::new(&path)).unwrap();
        let entries = reopened.store().entries().unwrap();
        assert_eq!(entries.len(), 1);
        verify(&entries).unwrap();
        let mut failed = Ledger::open(MemoryStore {
            fail_writes: true,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            run_wasi_recorded(&mut failed, guest, &[]),
            Err("receipt unavailable".into())
        );
    }
}

#[cfg(test)]
mod additional_tests {
    use super::*;
    use reeve_receipts::{verify, FileStore};
    #[test]
    fn reported_denial_leaves_durable_receipt() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger");
        let mut ledger = Ledger::open(FileStore::new(&path)).unwrap();
        let guest = r#"(module (import "wasi_snapshot_preview1" "path_open" (func $open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32))) (memory (export "memory") 1) (data (i32.const 0) "../outside") (func (export "run") (result i32) i32.const 3 i32.const 0 i32.const 0 i32.const 10 i32.const 0 i64.const 2 i64.const 0 i32.const 0 i32.const 100 call $open))"#;
        assert!(run_wasi_recorded(&mut ledger, guest, &[]).is_err());
        drop(ledger);
        let entries = Ledger::open(FileStore::new(path))
            .unwrap()
            .store()
            .entries()
            .unwrap();
        assert_eq!(entries.len(), 2);
        verify(&entries).unwrap();
    }
    #[test]
    fn parent_canary_is_not_in_guest_environment() {
        std::env::set_var("REEVE_CANARY", "example-not-secret");
        let guest = r#"(module (import "wasi_snapshot_preview1" "environ_sizes_get" (func $sizes (param i32 i32) (result i32))) (import "wasi_snapshot_preview1" "environ_get" (func $get (param i32 i32) (result i32))) (memory (export "memory") 1) (func (export "run") (result i32) i32.const 0 i32.const 4 call $sizes drop i32.const 8 i32.const 32 call $get drop i32.const 0 i32.load))"#;
        let result = run_wasi(guest);
        std::env::remove_var("REEVE_CANARY");
        assert_eq!(result.unwrap(), 0);
    }
    #[test]
    fn existing_host_file_is_not_accessible() {
        let outside = tempfile::NamedTempFile::new().unwrap();
        let path = outside.path().to_str().unwrap();
        let guest = format!(
            r#"(module (import "wasi_snapshot_preview1" "path_open" (func $open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32))) (memory (export "memory") 1) (data (i32.const 0) "{path}") (func (export "run") (result i32) i32.const 3 i32.const 0 i32.const 0 i32.const {length} i32.const 0 i64.const 2 i64.const 0 i32.const 0 i32.const 200 call $open))"#,
            length = path.len()
        );
        assert_ne!(run_wasi(&guest).unwrap(), 0);
    }
    #[test]
    fn socket_creation_import_is_unavailable() {
        let guest = r#"(module (import "wasi_snapshot_preview1" "sock_open" (func $open)) (func (export "run") (result i32) i32.const 0))"#;
        assert!(run_wasi(guest).is_err());
    }
}

#[cfg(test)]
mod capability_test {
    use super::*;
    use reeve_receipts::{verify, FileStore};
    #[test]
    fn declared_handle_succeeds_and_start_is_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ledger");
        let mut ledger = Ledger::open(FileStore::new(&path)).unwrap();
        let guest = r#"(module (import "reeve" "example_handle" (func $call (result i32))) (func (export "run") (result i32) call $call i32.const 42 i32.ne))"#;
        assert_eq!(
            run_wasi_recorded(&mut ledger, guest, &["example_handle"]),
            Ok(0)
        );
        drop(ledger);
        let reopened = Ledger::open(FileStore::new(path)).unwrap();
        let entries = reopened.store().entries().unwrap();
        assert_eq!(entries.len(), 1);
        verify(&entries).unwrap();
    }
}
