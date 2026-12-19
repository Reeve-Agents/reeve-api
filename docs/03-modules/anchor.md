# packages/anchor

Checked against code: 2026-12-18 @ 13b85c9.

## Purpose
Publishes the ledger's Merkle root on a public testnet as proof that the ledger was not rewritten later. Each anchor is a zero-value transaction from the anchor wallet to itself; its data is `REEVE1`, the 32-byte root and the number of receipts. The anchor is proof only, never a payment. Optional foreign crypto checkout is a separate, unbuilt roadmap item (ADR-0005).

## Business rules
- [BR-010: Testnet crypto anchoring for proof](../01-business/business-rules.md)

## Code location
- Folder: `packages/anchor/src/` (1 files, 91 lines)
- Files: `index.ts`

## In and out
```mermaid
flowchart LR
  L[Ledger Merkle root] --> A[anchor]
  A -->|zero-value tx, data REEVE1 + root + count| C[Testnet chain]
  C -->|tx hash| R[Anchor entry in the ledger]
  V[Anyone with the explorer] -->|reads tx data| C
```

## Data
Writes one `anchor` entry to the ledger (see [receipts.md](receipts.md)). No tables of its own.

## Config
Env names only; values live in the gitignored `.env`.
- `REEVE_ANCHOR_CHAIN`
- `REEVE_ANCHOR_PRIVATE_KEY`
- `REEVE_ANCHOR_RPC_URL`

## Tests
- `packages/anchor/test/anchor.test.ts`

## Known failures
- Testnet RPC down or wallet without test funds: anchoring fails and the Rapor shows the root as local, not on-chain.
- Testnets only for now (`packages/anchor/src/index.ts:12`).

## Status
Live on testnet: the demo ledger root (119 receipts) was anchored on Monad testnet on 2026-11-23 (see repo `README.md`).

## History
- First commit: `2bce4c6 2026-10-20 Initial import from the reeve monorepo`
- Last change before this card: `2bce4c6 2026-10-20 Initial import from the reeve monorepo`
- Commits touching this folder: 1
- 2026-12-18: card written (docs protocol setup).
