# packages/auditor

Checked against code: 2026-12-18 @ 13b85c9.

## Purpose
Checks the Builder's generated Python rules before an owner can approve them. It derives tests from the rulebook, plants deliberate defects (mutants) in the code and requires every one of them to be caught (`MIN_MUTATION_SCORE = 1`, `packages/auditor/src/index.ts:14`). Blocking findings fail the verdict; the owner sees every finding.

## Business rules
- None recorded yet.

## Code location
- Folder: `packages/auditor/src/` (6 files, 1243 lines)
- Files: `index.ts`, `mutate.ts`, `operators.ts`, `spec-generic.ts`, `spec-stock.ts`, `spec.ts`

## In and out
```mermaid
flowchart LR
  RB[Rulebook] --> P[prepareAudit]
  PY[rules.py from Builder] --> P
  P -->|job files| S[Sandbox run]
  S -->|results| D[decide]
  D --> V[Verdict: pass or blockers]
```

## Data
None stored here. The verdict is stored on the run record by the API (see [app-api.md](app-api.md)).

## Config
Env names only; values live in the gitignored `.env`.
- None.

## Tests
- `packages/auditor/test/auditor.test.ts`
- `packages/auditor/test/structural.test.ts`

## Known failures
- An equivalent mutant (no input can tell it apart) is left out and reported as info, not counted.
- Safety cards that can never take effect under a rulebook are reported, not blocked.

## Status
Live in the deployed API: 61 planted defects run in the CreateOS sandbox for the demo seed on 2026-11-23.

## History
- First commit: `2bce4c6 2026-10-20 Initial import from the reeve monorepo`
- Last change before this card: `b34027d 2026-11-22 feat(meko): SOP Discovery from a WhatsApp export and the payments sheet`
- Commits touching this folder: 3
- 2026-12-18: card written (docs protocol setup).
