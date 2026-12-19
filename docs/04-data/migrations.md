# Migrations

Checked against code: 2026-12-18 @ 13b85c9.

**In short:** there are no migration files yet. The API creates its two tables at startup with `create table if not exists`. Any future change to the production database needs written SQL, a rollback, and Hans's approval first.

## Today

- Tables are created on boot (`apps/api/src/pg.ts:31`). This is safe because both statements are idempotent (running them twice changes nothing).
- Document shape changes happen inside the JSON (`reeve_docs.data`). New fields are optional, so old documents still load (example: `usage?` and `railAccounts?` in `apps/api/src/store.ts:98`).

## Rule for every future change

| Step | What |
|---|---|
| 1 | Write the SQL in `migrations/NNNN-<name>.sql` and the undo in `migrations/NNNN-<name>.down.sql` |
| 2 | Run both on a local Postgres and on a copy, never on production first |
| 3 | Ask Hans with the SQL, the rollback and the risk (D1: production schema change = ask) |
| 4 | Only after approval, apply to production and log it in [decisions](../status/decisions.md) |

Writing data rows by hand in production is forbidden (D1).

## Pending

| Item | State |
|---|---|
| Owner exceptions storage (held actions the owner resolves later) | [AWAITING DECISION: Hans] Not applied. Needs SQL + rollback first. |
