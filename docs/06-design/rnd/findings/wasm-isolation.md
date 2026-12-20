# Candidate isolation spike, preliminary

The initial test uses Wasmtime 36.0.2 without WASI on an Apple M5 laptop. It rejects modules that import the tested network, filesystem or environment functions because no such imports are linked. An endless loop runs out of fuel. One synthetic explicitly linked host function runs successfully. These are narrow import-resolution checks, not a full test of WASI or a production security boundary. The guest does not receive a temporary directory or stdio. Its linear memory is capped at 1 MiB in the experiment.

The four refusals are appended to an in-memory receipt store. This does not establish durable block recording. Unknown capabilities, parent environment canaries, host-file read and outside-directory write scenarios require dedicated tests using the intended WASI configuration. Failures to record a receipt stop the operation in the prototype, but the durable store path remains untested. T-PL-800 remains TODO.

Cold start and peak memory: [AWAITING DATA: repeatable measurements]. macOS: tested locally only as described. Linux, Windows and Android: [AWAITING DATA: platform tests]. OS hardening, compiler and runtime vulnerabilities, resource exhaustion outside linear memory, host-function validation and tenant isolation require further evaluation. Do not run untrusted candidates in production on the strength of this spike.

Run `cargo test --manifest-path spikes/rd056/Cargo.toml`. The experiment has no network, filesystem or environment imports and makes no external calls.
