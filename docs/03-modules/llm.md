# packages/llm

Checked against code: 2026-12-18 @ 13b85c9.

## Purpose
Model providers behind one interface: Anthropic, OpenAI-compatible services and an offline fixture. The model only turns SOP text into structured rule cards (and, when enabled, words messages and reads replies); it never sees tenant data in the Builder path and never writes executable code. Also holds the flat output schemas and the usage meter that prices every call in USD and IDR.

## Business rules
- None recorded yet.

## Code location
- Folder: `packages/llm/src/` (10 files, 1005 lines)
- Files: `anthropic.ts`, `flat-generic.ts`, `flat-stock.ts`, `flat.ts`, `index.ts`, `openai-compatible.ts`, `provider.ts`, `registry.ts`, `schemas.ts`, `usage.ts`

## In and out
```mermaid
flowchart LR
  B[Builder / Operator / Ask] --> REG[Provider registry]
  REG --> AN[Anthropic]
  REG --> OC[OpenAI-compatible]
  REG --> FX[Fixture, offline]
  AN & OC -->|usage block| U[Usage meter: USD, IDR]
```

## Data
Usage records are written by the API to `usage` in the workspace document (`apps/api/src/store.ts:98`).

## Config
Env names only; values live in the gitignored `.env`.
- `REEVE_LLM`
- `REEVE_MODEL`
- `REEVE_OPENAI_*`
- `REEVE_PRICE_OVERRIDES`
- `REEVE_USD_IDR`
- `REEVE_USD_IDR_DATE`
- `ANTHROPIC_API_KEY`
- `ANTHROPIC_AUTH_TOKEN`
- provider keys and models listed in `.env.example`

## Tests
- `packages/llm/test/flat.test.ts`
- `packages/llm/test/providers.test.ts`
- `packages/llm/test/usage.test.ts`

## Known failures
- Unknown model price: cost is recorded as `null`, not guessed. Add the price with `REEVE_PRICE_OVERRIDES`.

## Status
Live in the deployed API.

## History
- First commit: `2bce4c6 2026-10-20 Initial import from the reeve monorepo`
- Last change before this card: `ec79ccd 2026-11-22 feat(meko): Gotong Royong shared learning pool, Builder sharedHints, gotong:demo`
- Commits touching this folder: 4
- 2026-12-18: card written (docs protocol setup).
