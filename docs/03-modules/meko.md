# packages/meko

Checked against code: 2026-12-18 @ 13b85c9.

## Purpose
Connects Reeve to Meko, the context engine used for ContextCon. Every agent turn is written as a Meko trace with its reasoning; names are replaced by pseudonyms before text leaves Reeve; and `verifyDecision` recomputes a decision's hashes against its receipt so anyone can check that Meko and the ledger agree.

## Business rules
- [BR-014: Names are replaced before text leaves Reeve](../01-business/business-rules.md)
- [BR-016: Every decision leaves a verifiable receipt](../01-business/business-rules.md)

## Code location
- Folder: `packages/meko/src/` (6 files, 834 lines)
- Files: `client.ts`, `fake.ts`, `index.ts`, `pseudonym.ts`, `trace.ts`, `verify.ts`

## In and out
```mermaid
flowchart LR
  CR[Crew turn] --> PS[Pseudonymiser]
  PS --> TR[Trace writer]
  TR -->|MCP| MK[Meko local or Cloud]
  MK --> VF[verifyDecision]
  LG[Ledger receipt] --> VF
  VF --> OK[Match or mismatch]
```

## Data
Traces live in Meko (workspace set by `REEVE_MEKO_WORKSPACE`). Nothing stored locally besides the pseudonym map in memory.

## Config
Env names only; values live in the gitignored `.env`.
- `MEKO_API_KEY`
- `MEKO_BIN`
- `MEKO_DATAPACK_ID`
- `MEKO_MCP_URL`
- `MEKO_TOKEN`
- `REEVE_MEKO_SHARED_WAIT_MS`

## Tests
- `packages/meko/test/live.test.ts`
- `packages/meko/test/trace.test.ts`

## Known failures
- Meko Cloud unreachable: the public routes return the last known state; live tests are skipped without `MEKO_API_KEY`.

## Status
Live: demo workspace seeded on Meko Cloud on 2026-11-23.

## History
- First commit: `e6137cc 2026-11-21 feat(meko): traced agent turns on Meko, tamper-evident both ways`
- Last change before this card: `4445792 2026-11-23 fix(meko): one bestAnchor helper so the Rapor and the Jejak page name the same anchor`
- Commits touching this folder: 7
- 2026-12-18: card written (docs protocol setup).
