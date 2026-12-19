# packages/receipts

Checked against code: 2026-12-18 @ 13b85c9.

## Purpose
The proof layer. Canonical JSON so the same object always hashes the same, SHA-256 receipts for runs and decisions, a hash-chained append-only ledger, Merkle roots and inclusion proofs.

## Business rules
- [BR-016: Every decision leaves a verifiable receipt](../01-business/business-rules.md)

## Code location
- Folder: `packages/receipts/src/` (1 files, 242 lines)
- Files: `index.ts`

## In and out
```mermaid
flowchart LR
  EV[Run, decision, operation, anchor] --> CJ[Canonical JSON]
  CJ --> H[SHA-256]
  H --> LE[Ledger entry, chained to previous]
  LE --> MR[Merkle root]
  MR --> AN[Anchor on testnet]
```

## Data
Ledger entries: files under `REEVE_HOME` locally, or table `reeve_ledger` in Postgres (see [../04-data/schema.md](../04-data/schema.md)).

## Config
Env names only; values live in the gitignored `.env`.
- None.

## Tests
- `packages/receipts/test/receipts.test.ts`

## Known failures
- Odd tree levels duplicate the last node; verifiers must do the same.

## Status
Live in the deployed API.

## History
- First commit: `2bce4c6 2026-10-20 Initial import from the reeve monorepo`
- Last change before this card: `70f3337 2026-11-21 feat(crew): earned autonomy, Tanya usaha and a payment-plan bound`
- Commits touching this folder: 6
- 2026-12-18: card written (docs protocol setup).
