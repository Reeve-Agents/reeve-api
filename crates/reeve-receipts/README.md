# reeve-receipts

The receipt ledger in Rust (T-VF-851, T-VF-852). A library, no UI framework. The TypeScript
`packages/receipts` stays the reference until this crate passes the same Auditor suites (ADR-0006, KEP-12).

## What it does

- `canonical_json` and `sha256_hex`: the same bytes and hashes as `packages/receipts/src/index.ts`.
- `Ledger::append`: links each receipt to the one before (`prev`, `seq`, `entry_hash`). It returns `Ok` only after the store says the entry is durable.
- `Ledger::write_ahead(body, send)`: stores the receipt first and runs `send` after. If the write fails, `send` runs 0 times, the ledger pauses, and `LedgerError::owner_message()` is "Reeve could not record this. Paused.". `resume()` re-reads the store and continues without a gap or a repeat.
- `verify`: finds the first broken entry and reports its position (`index`) and the seq it claims.
- `verify-ledger <file.jsonl>`: exit 0 intact, 1 broken (names the first bad seq), 2 unreadable.

## Tests

```
cargo test --workspace --locked
npx vitest run packages/receipts/test/rust-parity.test.ts
```

Shared fixtures are in `docs/06-design/rnd/fixtures/`: `canonical-vectors.json` (made with the TypeScript code) and
`receipt-chain-20.jsonl` (made by Rust, synthetic data only). To rewrite the chain after a deliberate change:
`REEVE_UPDATE_FIXTURES=1 cargo test -p reeve-receipts --test parity`.

## Where the TypeScript rules were open to reading

1. **Key order.** JavaScript sorts keys by UTF-16 code units, Rust strings by UTF-8 bytes. The crate sorts by UTF-16 so characters outside the first plane (emoji) order the same.
2. **Numbers.** Only whole numbers up to 2^53-1 are accepted. A fraction or a larger number is an error, not a guess. `1.0`, `1e2` and `-0` become `1`, `100` and `0`, as in JavaScript.
3. **Lone surrogates.** JavaScript accepts a JSON string with a half emoji; Rust JSON parsing refuses it. Such a ledger line is reported as corrupt.
4. **What `verify` reports.** TypeScript returns the seq the broken entry claims, not its position. After a swap or an edited `seq` the two differ, so Rust returns both (`Break.index`, `Break.seq`) and the parity tests compare the claimed seq.
5. **No continuity check.** TypeScript does not check that seq counts up, and cannot see a cut-off tail. Rust copies this on purpose (a test shows it). A published anchor or an off-box copy covers the tail (`check_tail`, see "A cut-off tail" below).
6. **Durability.** TypeScript `append` returns before a remote store is durable (`durable()` waits). In Rust `Store::write` returns `Ok` only when durable, so `append` is the write-ahead point.
7. **File text.** Rust writes each line with sorted keys. TypeScript writes insertion order. Both hash the same, because the hash uses the canonical form.
8. **Lifecycle kinds.** The TypeScript schema had no kind for schedule start/skip, validator check, or outbox stage/undo. Decision (orchestrator): one new kind `lifecycle` with an `event` name (`schedule_started`, `schedule_skipped`, `validator_passed`, `validator_failed`, `outbox_staged`, `outbox_undone`), added to TypeScript first and mirrored in `src/body.rs`. Lifecycle entries are not Merkle leaves; only receipts and decisions are. Rail actions stay `operation` events.
9. **Tail truncation.** See note 5 and "A cut-off tail" below (T-VF-853).

## A cut-off tail

A ledger that lost its last entries still passes `verify`: every entry links to the one before it, and nothing says how many there should be. **Without a published anchor or an off-box copy, a cut-off tail cannot be seen. Nobody can tell a complete ledger from one that lost its last entries.** The owner text for this case says so in plain words (`NO_EVIDENCE_EN`, `NO_EVIDENCE_ID` in `src/tail.rs`), and `check_tail` returns `NoEvidence` instead of guessing.

With something kept elsewhere, `check_tail(entries, &[Evidence])` (`src/tail.rs`) verifies the chain, then compares:

| Evidence | What it sees | What it cannot see |
| --- | --- | --- |
| Off-box copy (a full copy of the ledger from another machine) | Every kind of entry. Reports how many entries are missing. | Entries written after the copy was made. |
| Published anchor (Merkle root and leaf count) | Missing receipts and decisions. Reports how many are gone. | A cut that only removed lifecycle or operation entries, because only receipts and decisions are leaves (note 8). Entries written after the anchor. |

- Answers: `Cut` (with `missing`, `expected`, `found`), `Intact`, `Diverged` (something already written was changed, which is worse than a short tail), `ChainBroken` and `NoEvidence`. With several pieces of evidence the worst answer wins.
- A ledger that is longer than the evidence is normal: the copy or anchor is older.
- Nothing is fetched or published here. The caller passes in the anchor values and the copy it already holds.
- Tests: `tests/tail.rs`. The Auditor check removes the last 3 entries of the 20-entry chain and expects `3/3` reported, for a copy and for an anchor.

## Privacy gate

`PiiScanner` looks at every string of a body or a stored entry for known real names, emails, phone numbers, 16-digit ID numbers and card-shaped numbers. `append_checked` and `write_ahead_checked` refuse a body with a finding, so nothing is stored and nothing is sent. A finding names the field and the kind, never the text. Names are found only when the scanner is given them; numbers and emails are found by shape (the same shapes as `packages/meko/src/pseudonym.ts`). `tests/privacy.rs` plants 10 strings and expects 10 of 10 caught (T-VF-850).

## INC-1 scenario

`run_scenario` (`src/scenario.rs`) writes one "send invoice reminders" run for five invented customers: one sent, one skipped for quiet hours, one stopped by the amount check, one undone by the owner, one whose send fails. Invoices are only the example; bills, subscriptions or posts follow the same steps. Real names, phones and emails stay in the input and in the message handed to the mock sender. The ledger gets aliases (`K01`..), short codes and hashes, through the privacy gate and the write-ahead append. `tests/scenario.rs` checks that every step has a receipt, that the raw ledger text holds no real value, that a ledger failure at any of the 19 write points leaves no unrecorded send (T-VF-851), and writes `docs/06-design/rnd/fixtures/receipt-scenario-inc1.jsonl`, which `packages/receipts/test/rust-scenario.test.ts` verifies with the TypeScript ledger.

## Auditor parity suite

Ten chains (119 entries) cover every body kind, all 14 operation events, all 6 lifecycle events, anchors, odd text (quotes, accents, emoji, control characters, CJK, Arabic, a 300-character string), extreme numbers (0, negative, 9007199254740991) and a 50-entry mixed chain. The bodies are in `docs/06-design/rnd/fixtures/auditor-parity/bodies.json`. Chains 1 to 5 were written by Rust, chains 6 to 10 by TypeScript, so each side also reads the other's output.

- Both sides rebuild every chain from its bodies and match the committed `.jsonl` file byte for byte.
- Both sides verify all ten; the `verify-ledger` command exits 0 on each and exits 1, naming the entry, on a one-byte change.
- Thousands of single-field changes, removals and additions, and every swap of two entries, are found by both sides.
- Rust: `tests/auditor_parity.rs`. TypeScript: `packages/receipts/test/auditor-parity.test.ts`.
- To rewrite a side's files after a deliberate change: `REEVE_UPDATE_FIXTURES=1` with the Rust test or the TypeScript test.
- Result at the time of writing: no mismatch between Rust and TypeScript on any of the ten.

## Not done yet

- T-VF-851: the P2 pause card. The library returns the error; showing the card is left for the app increment.
- One writer per ledger file is assumed; there is no file lock.
