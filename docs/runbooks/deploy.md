# Deploy

Checked against code: 2026-12-18 @ 13b85c9.

**In short:** a merge to `main` of `reeve-api` is live about 90 seconds later, by itself (KEP-25). The green "check" is the gate. Settings, env and database changes still need Hans, and the checklist below is for those and for the other repositories.

## After a merge that touches the live server

This holds for changes to `apps/api`, `packages/` or `runtime/`.

1. Merge one such change at a time.
2. Within three minutes, open `/api/meko/public/status` on the live address. It must answer 200 with `"ledger_intact":true`.
3. If it does not, merge a revert at once, check again, and tell the orchestrator.

## Where things run

| Part | Host | From |
|---|---|---|
| API (`apps/api`) | CreateOS project, port 8787, one replica | `reeve-api` `main` |
| Python runtime | Inside the API bundle (`runtime/` submodule), runs in CreateOS microVMs | `reeve-runtime` `main` |
| Owner app and studios | Vercel | `reeve-web` `main` |
| Landing page | Vercel | `reeve-landing` `main` |
| Database | Hosted Postgres via `DATABASE_URL` | see [schema](../04-data/schema.md) |

## Order

```mermaid
flowchart LR
  A[Tests green on the release branch] --> B[Hans approves settings, env or database changes]
  B --> C[reeve-runtime main]
  C --> D[reeve-api]
  D --> E[reeve-web]
  E --> F[Smoke check]
  F --> G[Log in CHANGELOG and tracker]
```

Deploy `reeve-runtime` main before `reeve-api`: the API's Auditor needs the runtime that reports `inline_sources`, or every verdict fails with `JOB_FAILED`.

## Checklist

1. `npm run typecheck`, `npm test`, `npm run test:py`, `npm run check` all pass. Numbers written in the [tracker](../status/tracker.md).
2. Ask Hans with: what changes, which env names change (names only), the rollback plan.
3. CreateOS free plan runs one app container at a time: once the new build is ready, put the old deployment to sleep in the dashboard (Deployments, the deployment's menu).
4. Set env vars on the project settings and on the environment; a retriggered deployment keeps the settings of the one it copies.
5. Required env names: `DATABASE_URL`, `REEVE_WEB_ORIGIN`, `REEVE_SANDBOX`, `CREATEOS_API_KEY` or `CREATEOS_PROJECT_API_KEY`, `SUPABASE_URL`, `SUPABASE_SECRET_KEY`, `REEVE_SESSION_SECRET`, plus the parser, rail and connector keys that should be live. Full list: `.env.example`.
6. Smoke check: open the web app, sign in with the test account, open the decision trace page, run "Cek" on one decision.
7. Record the deploy in [CHANGELOG](../../CHANGELOG.md) and mark the tracker item DEPLOYED. VERIFIED only after the smoke check passes.

## Freeze

No deploys from 15 Jan 2027 00:00 to 18 Jan 2027 15:00 WIB (set for ContextCon judging; under review in DECISION #4 of the tracker), except a fix Hans asks for.

## If it goes wrong

Follow [rollback](rollback.md).
