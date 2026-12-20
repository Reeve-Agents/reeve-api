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

## Public decision count and anchor leaves

The public decisions endpoint lists entries with `kind: decision` for its configured workspace (`packages/meko/src/trace.ts`, `apps/api/src/meko.ts`). It does not use a private or withheld flag. The seed also appends the Auditor's run as `kind: receipt` (`apps/cli/src/crew-demo.ts`); that entry is included as an anchor leaf but is not a decision in the public list. The anchor entry itself is not an anchor leaf (`packages/receipts/src/index.ts`). This is an entry-type distinction, not evidence of a withheld decision.

A local synthetic fixture demonstrates **2 anchor leaves and 1 public-list decision**: `npx vitest run packages/meko/test/public-decision-count.test.ts`. It uses a fake transport and does not access a database or paid service. The live 2026-11-23 data matches this rule exactly. Confirmed 2026-12-20 with a read-only count of `reeve_ledger` in the production database: 118 `decision` entries, 1 `receipt` entry (the Auditor run) and 1 `anchor` entry, 120 in total, all written 2026-11-23. So the anchor covers 119 leaves (118 decisions plus the audit receipt), and the public list shows the 118 decisions.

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
