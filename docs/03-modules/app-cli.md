# apps/cli

Checked against code: 2026-12-18 @ 13b85c9.

## Purpose
Command-line tools for development and demos: run the pipeline on a sample SOP, seed the Meko demo workspace, check and use connectors, check sandbox egress, smoke-test payment rails, anchor the ledger, and benchmark token cost.

## Business rules
- [BR-020: Spending caps and the Rp0 rule](../01-business/business-rules.md)

## Code location
- Folder: `apps/cli/src/` (15 files, 1644 lines)
- Files: `anchor-now.ts`, `anchor-wallet.ts`, `connectors-check.ts`, `connectors-read.ts`, `connectors-send.ts`, `crew-demo.ts`, `egress-check.ts`, `gotong-demo.ts`, `groupbuy-demo.ts`, `main.ts`, `meko-seed.ts`, `rails-smoke.ts`, `seed-lib.ts`, `token-bench-lib.ts`, `token-bench.ts`

## In and out
```mermaid
flowchart LR
  DEV[Developer] --> CLI[apps/cli]
  CLI --> PIPE[pipeline]
  CLI -->|meko:seed| MK[Meko]
  CLI -->|anchor-now| CH[Testnet]
  CLI -->|rails-smoke| RL[Rails, test mode]
```

## Data
Writes to the same store as the API (`REEVE_HOME` or `DATABASE_URL` with `--ledger=pg`).

## Config
Env names only; values live in the gitignored `.env`.
- `COMPOSIO_CONSUMER_API_KEY`
- `REEVE_ENV_FILE`
- plus the provider, Meko, sandbox and anchor names listed in the other cards

## Tests
- `apps/cli/test/e2e.test.ts`
- `apps/cli/test/seed-lib.test.ts`
- `apps/cli/test/token-bench.test.ts`

## Known failures
- `meko:seed` with `--ledger=pg` writes to the hosted database. Writes to hosted data need Hans's approval (see `CLAUDE.md`).

## Status
Ready (developer tool, not deployed).

## History
- First commit: `2bce4c6 2026-10-20 Initial import from the reeve monorepo`
- Last change before this card: `af567d9 2026-11-23 feat(cli): seed books viewings on Google Calendar when it is connected`
- Commits touching this folder: 19
- 2026-12-18: card written (docs protocol setup).
