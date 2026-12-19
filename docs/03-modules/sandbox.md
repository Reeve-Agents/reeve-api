# packages/sandbox

Checked against code: 2026-12-18 @ 13b85c9.

## Purpose
Runs a job bundle (files plus a command) in isolation and returns its result file and log. `LocalSandbox` runs on this machine for development; `CreateOSSandbox` runs in a CreateOS microVM with deny-by-default network egress.

## Business rules
- None recorded yet.

## Code location
- Folder: `packages/sandbox/src/` (1 files, 215 lines)
- Files: `index.ts`

## In and out
```mermaid
flowchart LR
  JB[Job bundle: files + argv] --> SF[sandboxFromEnv]
  SF --> LS[LocalSandbox]
  SF --> CS[CreateOS microVM]
  CS -->|egress allowlist only| NET[Network]
  LS & CS --> RES[Result JSON + log]
```

## Data
None stored.

## Config
Env names only; values live in the gitignored `.env`.
- `CREATEOS_API_KEY`
- `CREATEOS_PROJECT_API_KEY`
- `REEVE_CREATEOS_EGRESS`
- `REEVE_SANDBOX`

## Tests
- None.

## Known failures
- CreateOS Free plan allows 1 concurrent sandbox; the API queues jobs one at a time (`apps/api/src/server.ts:30`).

## Status
Live: CreateOS microVM used by the deployed API.

## History
- First commit: `2bce4c6 2026-10-20 Initial import from the reeve monorepo`
- Last change before this card: `2bce4c6 2026-10-20 Initial import from the reeve monorepo`
- Commits touching this folder: 1
- 2026-12-18: card written (docs protocol setup).
