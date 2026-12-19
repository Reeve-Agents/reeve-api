# ADR-0002: Supabase Postgres for deployed storage; files for local work

- **Status:** Accepted
- **Date:** 2026-12-18 (recorded; the code predates it)
- **Decided by:** Hans

## Context
The API keeps stores (documents) and per-workspace ledgers. Locally, files under `REEVE_HOME` are enough. A deployment needs durable storage that survives restarts, plus a login backup for owners who lose their phone.

## Options
| Option | Gain | Cost | Reversible? |
|---|---|---|---|
| A. Supabase (Postgres + Auth magic link), free tier | One service for data and backup login; Rp0 | Free-tier limits; one more vendor | Yes, plain Postgres |
| B. Self-hosted Postgres | Full control | Ops work and a server bill | Yes |
| C. Files only | Simplest | Lost on redeploy | Yes |

## Decision
Option A, chosen by Hans in the questionnaire on 2026-12-18. Two tables (`reeve_docs`, `reeve_ledger`), TLS required: `apps/api/src/pg.ts:32`.

## Consequences
- Agents never write production data. Schema changes are asked with SQL and rollback, and logged in [migrations.md](../../04-data/migrations.md).
- Any paid Supabase tier needs Hans's approval (cap Rp0).
