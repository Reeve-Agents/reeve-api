# packages/builder

Checked against code: 2026-12-18 @ 13b85c9.

## Purpose
Turns an owner's plain-language SOP into executable rules in two phases. Phase 1 (`parseSop`) asks a model for structured rule cards plus clarifying questions. Phase 2 (`compile`) turns the rule cards into Python rules and the Builder's own tests, deterministically: the same rulebook always gives the same code. A deliberate defect can be injected to show that the Auditor catches Builder mistakes.

## Business rules
- None recorded yet.

## Code location
- Folder: `packages/builder/src/` (4 files, 696 lines)
- Files: `codegen-generic.ts`, `codegen-stock.ts`, `codegen.ts`, `index.ts`

## In and out
```mermaid
flowchart LR
  SOP[Owner SOP text] -->|LLM| P[parseSop]
  P --> RC[Rule cards + questions]
  RC --> C[compile]
  C --> PY[rules.py + tests]
  PY --> AU[Auditor]
```

## Data
None stored here. The API stores the rulebook and run.

## Config
Env names only; values live in the gitignored `.env`.
- None.

## Tests
- `packages/builder/test/builder.test.ts`

## Known failures
- The model's output must fit the flat schema in `packages/llm`; anything else is rejected before compile.

## Status
Live in the deployed API.

## History
- First commit: `2bce4c6 2026-10-20 Initial import from the reeve monorepo`
- Last change before this card: `ec79ccd 2026-11-22 feat(meko): Gotong Royong shared learning pool, Builder sharedHints, gotong:demo`
- Commits touching this folder: 3
- 2026-12-18: card written (docs protocol setup).
