# Local receipt Merkle root: RQ-049

On 2026-12-21, Rust computed a root for 1,000 ordered synthetic receipt digests in a median of **0.326 ms**. The resulting 32 bytes matched the existing TypeScript Merkle root on the same input. This is a local computation, not an on-chain transaction, a proof of real-world data completeness, or a production benchmark.

## Method and result

| Measure | Result |
|---|---|
| Machine | Apple M5 MacBook, 16 GiB RAM, macOS 26.5.1 |
| Build | Rust 1.99.1, release profile, existing locked dependencies |
| Input | SHA-256 digests of 1,000 distinct synthetic receipt labels, in order; no real records |
| Calculation | One unmeasured warm-up, then 101 single-threaded in-process runs; median 326,167 ns |
| TypeScript match | Yes, byte for byte: same 1,000 input digests and the shared TypeScript-generated expected root |
| Smaller parity fixtures | Empty, single, 9 and 10 leaves also checked by both Rust and TypeScript tests |

The measured interval covers only the Rust root function, including its in-memory tree allocation. It excludes producing receipt digests, selecting a day's receipts, disk access, process startup, network, anchoring, proof generation and verification. Times depend on hardware and system activity. This was one laptop run, not a study of entry-level devices or battery impact. [AWAITING DATA: lower-end device performance, daily selection policy and end-to-end persistence cost.]

## Reproduce

1. Run `cargo run --release --locked -p reeve-receipts --example merkle_bench`. The example builds deterministic synthetic digests outside the timed interval, warms the function once and reports the median and root. It does not access the network or ledger.
2. Run `cargo test --workspace --locked` and `npx vitest run packages/receipts/test/merkle-rust-parity.test.ts`. Both implementations compare independently to the same TypeScript-generated vectors, including the 1,000-leaf input. `merkle-vectors.json` is a fixed fixture, not a live ledger.
3. For each ordered 32-byte digest, both implementations first hash its bytes, then hash the concatenated child digests at each level, duplicating the last child where a level is odd. Empty input hashes empty bytes. Rust accepts only valid 32-byte inputs; the TypeScript function accepts hex strings and its behavior on malformed input is not claimed as parity.

The existing TypeScript anchor selector includes receipt and decision leaves; this test does not implement selection or change the ledger API. INC-2 remains the stated scope. Whether the result justifies changing scope is [AWAITING DECISION: prioritize a complete, reviewed offline proof flow], because a microbenchmark alone is not a product or security assessment.
