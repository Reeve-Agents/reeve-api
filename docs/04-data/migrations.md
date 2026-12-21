# Migrations

Checked against code: 2026-12-18 @ 13b85c9.

**In short:** the API creates its existing tables at startup; the proposed migration below has not been applied. Any future change to the production database needs written SQL, a rollback, and Hans's approval first.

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

## T-PL-900: workspace and checkpoints

**Not applied, awaiting Hans.** RLS is enabled and forced with no policies, so ordinary access is denied until an owner-scoped policy and authenticated binding are reviewed. Privileged roles that bypass RLS need separate controls. Rollback destroys the two tables and all their rows. The memory implementation is not a PostgreSQL adapter. SQL parsing in the automated test is limited to the CREATE/DROP subset and does not validate PostgreSQL execution. No database was accessed.

Forward (`migrations/0001-workspace-state.sql`):

```sql
-- NOT APPLIED. Awaiting Hans. RLS has no policies, so application access is denied.
BEGIN;
CREATE TABLE reeve_workspace_state (
    owner_scope text NOT NULL,
    workspace_key text NOT NULL,
    revision bigint NOT NULL CHECK (revision >= 1),
    state jsonb NOT NULL,
    PRIMARY KEY (owner_scope, workspace_key)
);
ALTER TABLE reeve_workspace_state ENABLE ROW LEVEL SECURITY;
ALTER TABLE reeve_workspace_state FORCE ROW LEVEL SECURITY;
CREATE TABLE reeve_workspace_checkpoints (
    owner_scope text NOT NULL,
    workspace_key text NOT NULL,
    run_key text NOT NULL,
    action_key text NOT NULL,
    state text NOT NULL CHECK (state IN ('started', 'completed')),
    PRIMARY KEY (owner_scope, workspace_key, run_key, action_key)
);
ALTER TABLE reeve_workspace_checkpoints ENABLE ROW LEVEL SECURITY;
ALTER TABLE reeve_workspace_checkpoints FORCE ROW LEVEL SECURITY;
COMMIT;
```

Rollback (`migrations/0001-workspace-state.down.sql`):

```sql
-- NOT APPLIED. Awaiting Hans. This destroys all rows in both tables.
BEGIN;
DROP TABLE reeve_workspace_checkpoints;
DROP TABLE reeve_workspace_state;
COMMIT;
```
