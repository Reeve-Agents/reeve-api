# Candidate isolation spike, preliminary

The initial test uses Wasmtime 36.0.2 without WASI on an Apple M5 laptop. It rejects modules that import the tested network, filesystem or environment functions because no such imports are linked. An endless loop runs out of fuel. One synthetic explicitly linked host function runs successfully. These are narrow import-resolution checks, not a full test of WASI or a production security boundary. The guest does not receive a temporary directory or stdio. Its linear memory is capped at 1 MiB in the experiment.

The four refusals are appended to an in-memory receipt store. This does not establish durable block recording. Unknown capabilities, parent environment canaries, host-file read and outside-directory write scenarios require dedicated tests using the intended WASI configuration. Failures to record a receipt stop the operation in the prototype, but the durable store path remains untested. T-PL-800 remains TODO.

Cold start and peak memory: [AWAITING DATA: repeatable measurements]. macOS: tested locally only as described. Linux, Windows and Android: [AWAITING DATA: platform tests]. OS hardening, compiler and runtime vulnerabilities, resource exhaustion outside linear memory, host-function validation and tenant isolation require further evaluation. Do not run untrusted candidates in production on the strength of this spike.

Run `cargo test --manifest-path spikes/rd056/Cargo.toml`. The experiment has no network, filesystem or environment imports and makes no external calls.

## WASI follow-up, partial

The follow-up adds Wasmtime WASI preview 1, with one fresh temporary directory preopened as `.`, empty guest environment, no inherited stdio, and default socket address denial. The guest test creates a file in that directory; `../outside` and `/outside` return an error. Other tests observe zero environment entries and a refused memory growth beyond 1 MiB. The baseline no-WASI fuel test still passes. A separate wrapper rejects a nonempty, unsupported capability list before instantiation, records that block with FileStore, reopens and verifies the ledger, and refuses to start when its initial receipt cannot be written.

Important limits: this does not yet prove a parent canary, an existing host file read, socket attempts, or the complete allowed host-function path under WASI. A WASI call may return an error to the guest without trapping, and this experiment does not record such an error as a block receipt. The error-return tests therefore do not satisfy the requested receipt requirement. It does not harden the host process against runtime or compiler flaws. T-RD-056 and T-PL-800 remain TODO.

On an Apple M5, a release build of `spikes/rd056/examples/timing.rs` made 20 new engines, compiled and instantiated a tiny no-op guest, with fresh WASI context and temp directory each time. Median was 354 microseconds within one already running process; this is not process cold start. `/usr/bin/time -l` reported 12,779,520 bytes peak RSS for the whole benchmark process. Results are one run, not a device baseline. Linux, Windows and Android remain [AWAITING DATA: tests and measurements].

## Follow-up: reported errors only

Additional synthetic tests confirm an existing outside file cannot be opened by absolute path, a parent canary is absent from the guest environment, and an unavailable socket creation import fails instantiation. A declared synthetic host function succeeds after an admission receipt. A guest that returns its WASI error causes a durable failure receipt that survives reopening.

A guest controls its return value and may suppress an error. The wrapper does not observe every WASI denial and must not be used as an audit boundary. The existing FileStore assumes one writer. Independent host-side WASI interception, per-call receipts and a separate allowed-capability-use receipt remain open. T-RD-056 and T-PL-800 remain TODO. No production isolation is claimed.

## Host-side audit integration, first attempt in the spike

The current preview 1 linker is installed directly by `spikes/rd056/src/lib.rs`; the host function returns a value without writing a capability-use receipt, and `run_wasi_recorded` interprets only the guest's final result. A guest can discard a denied call's errno and return zero, so the existing test of a guest-reported error does not establish the requested property. Host-side wrappers need to observe each relevant WASI result independently of guest behavior and write a durable receipt before permitting further guest effects. A successful declared host function likewise needs its own write-ahead receipt. `run_wasi_recorded` still has that gap. The newer `spikes/rd056/src/audited.rs` (below) closes it for the cases it covers. The earlier gap was a missing integration, not evidence that Wasmtime cannot support it.


### Result: host-side interception and write-ahead receipts (spike only)

`run_wasi_audited` in `spikes/rd056/src/audited.rs` does the following. It is research code. It is not a production isolation claim, and untrusted execution stays disabled.

- **Host sees the result, not the guest.** Every WASI function that returns an error code is wrapped. The wrapper calls the real function, reads the code itself, and writes a refusal receipt (`wasi_refused:<function>:code_<n>`) before the code goes back to the guest.
- **Write-ahead for a declared function.** The one granted host function (`example_handle`) writes its `capability_use` receipt first. If that write fails, the function does not run.
- **Fail closed.** The start receipt is written before the guest starts. If any receipt cannot be stored, the guest is stopped with "receipt unavailable" and the next effect never happens. The ledger comes back to the caller after every outcome.
- **How the wrapper calls the real function.** Wasmtime hands a host function the guest's memory only when the guest calls it directly. A wrapper that calls the real function itself failed with "missing required memory export". The spike fixes this with a small generated forwarder module that borrows the guest's memory.

Tests (`spikes/rd056/tests/audited.rs`, run with `cargo test --manifest-path spikes/rd056/Cargo.toml`):

| Required check | Test | Result |
| --- | --- | --- |
| Guest drops a denied call's error and returns zero, receipt still exists | `a_guest_that_discards_a_denied_error_still_leaves_a_refusal_receipt` (also reopens the file ledger and verifies the chain) | pass |
| Receipt write failure stops the guest | `a_receipt_write_failure_stops_the_guest_before_its_next_effect` (later declared call never runs) | pass |
| Write-ahead for a declared function | `a_declared_host_function_writes_its_receipt_before_it_runs`, `no_receipt_means_the_declared_function_does_not_run` | pass |
| Start receipt first | `a_failed_start_receipt_means_the_guest_never_starts` | pass |

Honest limits, none of them solved:

- Only failed calls (non-zero code) and the declared function are receipted. A successful WASI effect is not receipted one by one. Routine failures (for example a harmless probe) will also leave receipts, so a production filter is still to be designed.
- A guest whose start section calls WASI is stopped ("audit not ready"), because the forwarders need the guest's memory, which exists only after it starts. The guest must also export `memory`.
- The receipt timestamp and run id are synthetic in the spike. One writer, one file store. No concurrency test.
- Measured on one macOS machine only. `[AWAITING DATA: Linux and Windows results]`, and OS-level hardening is still open.
- T-RD-056 and T-PL-800 stay TODO: the real `reeve-verify::sandbox::Sandbox` is not built on this yet.

The eventual `reeve-verify::sandbox::Sandbox` implementation must consume the stripped profile, expose only its declared tools, write and persist each refusal through the same ledger, and fail closed if a receipt fails. It also needs to establish how the running store accesses the ledger safely without relying on a guest-reported status, and test discarded errors and receipt write failures. OS hardening and other-platform evidence remain open. Keep untrusted execution disabled until these checks pass.

## Follow-up: real enforcer (T-PL-904, follow-up of T-PL-901, 2026-12-21)

Hans chose the WASI runtime (wasmtime) as the real enforcer. It is built as `crates/reeve-verify/src/isolation_wasi.rs` behind the cargo feature `wasi-enforcer` and pinned to the spike-audited wasmtime `=36.0.2`.

- **Capability mapping.** No network is ever given, even for a declared host. The environment is empty except declared names. A folder is mounted only when it already exists, is a real directory and is already in canonical form; a symlink, missing path, file or non-canonical path stops the start. Read-only or write follows the declaration.
- **Limits.** Fuel, a wall-clock watchdog (epoch) and a memory cap through the resource limiter. A refused memory growth counts as a refusal even when the guest ignores the answer and exits 0. Output over its cap is a refusal.
- **Fail closed.** Any trap, limit hit, bad grant or missing capability returns an error to the gate, which writes the `ISOLATION_LOST` receipt and stops the run.
- **Tests** (`crates/reeve-verify/tests/isolation_wasi.rs`, 10): denied file read, denied write outside a declared folder, symlink escape, denied network, denied environment, endless loop stopped by fuel and by the clock, memory bomb stopped, declared read works, plus a planted twin that grants too much and must fail the suite.
- **Cost of the feature**, measured in a scratch release build (opt-level s, LTO, stripped): without it 286,096 bytes and 10.3 s clean build; with it 5,259,440 bytes and 134 s. The default build is unchanged.

Honest limits, none of them solved:

- A blocking host call is not interrupted by the watchdog.
- A guest that swallows a denied error code is stopped from the effect but that attempt is not receipted (same limit as the spike).
- Measured on one macOS machine. `[AWAITING DATA: Linux and Windows results]`.
- wasmtime stays at 36.0.2 until a bump is audited as a separate task.
- No production claim: untrusted execution stays disabled until the enforcer is switched on after the canary and socket tests pass on the target systems.
