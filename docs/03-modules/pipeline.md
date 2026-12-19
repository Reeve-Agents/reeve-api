# packages/pipeline

Checked against code: 2026-12-18 @ 13b85c9.

## Purpose
Runs one attempt end to end: compile, audit, run everything in one sandbox, verdict, receipt. `runOperate` runs an approved rulebook over a month for the Operator. Also holds the sample scenarios (rent, minimarket, generic) and fixture paths.

## Business rules
- None recorded yet.

## Code location
- Folder: `packages/pipeline/src/` (6 files, 357 lines)
- Files: `index.ts`, `paths.ts`, `pipeline.ts`, `scenario-generic.ts`, `scenario-minimarket.ts`, `scenario.ts`

## In and out
```mermaid
flowchart LR
  RB[Rulebook] --> C[compile]
  C --> A[prepareAudit]
  A --> S[One sandbox job]
  S --> V[decide: verdict]
  V --> R[Receipt]
```

## Data
None stored here; the API stores runs and receipts.

## Config
Env names only; values live in the gitignored `.env`.
- None.

## Tests
- `packages/pipeline/test/generic.test.ts`
- `packages/pipeline/test/minimarket.test.ts`

## Known failures
- The sandbox must run the matching `reeve-runtime`; deploy `reeve-runtime` main before `reeve-api` (repo `README.md`).

## Status
Live in the deployed API.

## History
- First commit: `2bce4c6 2026-10-20 Initial import from the reeve monorepo`
- Last change before this card: `2bce4c6 2026-10-20 Initial import from the reeve monorepo`
- Commits touching this folder: 1
- 2026-12-18: card written (docs protocol setup).
