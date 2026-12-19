# apps/api

Checked against code: 2026-12-18 @ 13b85c9.

## Purpose
The HTTP API (Hono on Node) behind the web app. Accounts with passkey or magic-link sign-in, one workspace per account, SOP to rulebook to audit to approval, the Operator, the cost meter, the Meko public and owner routes, the Telegram webhook, the scheduler and the daily billing tick. About 90 routes.

## Business rules
- [BR-005: Rent is due on the 1st; reminders on days 3 and 10 late](../01-business/business-rules.md)
- [BR-009: Payments in test mode only; live keys are refused](../01-business/business-rules.md)
- [BR-015: The Ask agent is read-only](../01-business/business-rules.md)
- [BR-019: A failing scheduled operation pauses after 3 failures](../01-business/business-rules.md)
- [BR-020: Spending caps and the Rp0 rule](../01-business/business-rules.md)

## Code location
- Folder: `apps/api/src/` (13 files, 3173 lines)
- Files: `accounts.ts`, `app.ts`, `ask-llm.ts`, `meko-telegram.ts`, `meko-ticker.ts`, `meko.ts`, `operator-llm.ts`, `persistence.ts`, `pg.ts`, `scheduler.ts`, `server.ts`, `store.ts`, `usage.ts`

## In and out
```mermaid
flowchart LR
  WEB[reeve-web] -->|session| API[apps/api]
  TG[Telegram webhook] --> API
  CRON[Tick caller with secret] -->|/api/meko/tick| API
  API --> PIPE[pipeline, broker, crew]
  API --> DB[(Files or Postgres)]
  API --> MK[Meko]
```

## Data
Files under `REEVE_HOME`, or Postgres tables `reeve_docs` and `reeve_ledger` when `DATABASE_URL` is set (`apps/api/src/pg.ts:32`). See [../04-data/schema.md](../04-data/schema.md).

## Config
Env names only; values live in the gitignored `.env`.
- `COMPOSIO_USER_ID`
- `DATABASE_URL`
- `REEVE_API_PORT`
- `REEVE_ASK_LLM`
- `REEVE_ASK_LLM_DAILY`
- `REEVE_ASK_LLM_DAILY_PUBLIC`
- `REEVE_ASK_MODEL`
- `REEVE_HOME`
- `REEVE_JOURNAL`
- `REEVE_JOURNAL_SHEET_ID`
- `REEVE_MEKO_PUBLIC_ASK`
- `REEVE_MEKO_TICK`
- `REEVE_MEKO_WORKSPACE`
- `REEVE_OPERATOR_LLM`
- `REEVE_OPERATOR_MODEL`
- `REEVE_SCHEDULER`
- `REEVE_SCHEDULER_DAY_SECONDS`
- `REEVE_SCHEDULER_TICK_MS`
- `REEVE_SESSION_SECRET`
- `REEVE_TICK_SECRET`
- `REEVE_WEB_ORIGIN`
- `SUPABASE_SECRET_KEY`
- `SUPABASE_SERVICE_ROLE_KEY`
- `SUPABASE_URL`
- `TELEGRAM_BOT_TOKEN`
- `TELEGRAM_BOT_USERNAME`
- `TELEGRAM_WEBHOOK_SECRET`

## Tests
- `apps/api/test/accounts.test.ts`
- `apps/api/test/amend.test.ts`
- `apps/api/test/api.test.ts`
- `apps/api/test/ask-llm.test.ts`
- `apps/api/test/digest.test.ts`
- `apps/api/test/helpers.ts`
- `apps/api/test/meko-telegram.test.ts`
- `apps/api/test/meko-tick.test.ts`
- `apps/api/test/meko-ticker.test.ts`
- `apps/api/test/meko.test.ts`
- `apps/api/test/operator-llm.test.ts`
- `apps/api/test/scheduler.test.ts`
- `apps/api/test/subaccount.test.ts`
- `apps/api/test/usage.test.ts`
- `apps/api/test/whatsapp.test.ts`

## Known failures
- Single replica only: Postgres persistence keeps each workspace in memory (`apps/api/src/pg.ts:19`), and the tick assumes one instance (BL-004).
- Without `REEVE_TICK_SECRET` the tick routes are off; without `TELEGRAM_WEBHOOK_SECRET` the Telegram webhook is off.

## Status
Live on CreateOS for the demo (production backend). The cost-meter branch is ready, not deployed.

## History
- First commit: `2bce4c6 2026-10-20 Initial import from the reeve monorepo`
- Last change before this card: `753780a 2026-11-24 fix(journal): review fixes for the Sheets sync`
- Commits touching this folder: 23
- 2026-12-18: card written (docs protocol setup).
