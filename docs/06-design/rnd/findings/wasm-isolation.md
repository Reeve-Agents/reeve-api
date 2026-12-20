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

## Host-side audit integration still open

The current preview 1 linker is installed directly by `spikes/rd056/src/lib.rs`; the host function returns a value without writing a capability-use receipt, and `run_wasi_recorded` interprets only the guest's final result. A guest can discard a denied call's errno and return zero, so the existing test of a guest-reported error does not establish the requested property. Host-side wrappers need to observe each relevant WASI result independently of guest behavior and write a durable receipt before permitting further guest effects. A successful declared host function likewise needs its own write-ahead receipt. The prototype has not established either guarantee; the cause is a missing integration, not evidence that Wasmtime cannot support it.

The eventual `reeve-verify::sandbox::Sandbox` implementation must consume the stripped profile, expose only its declared tools, write and persist each refusal through the same ledger, and fail closed if a receipt fails. It also needs to establish how the running store accesses the ledger safely without relying on a guest-reported status, and test discarded errors and receipt write failures. OS hardening and other-platform evidence remain open. Keep untrusted execution disabled until these checks pass.
