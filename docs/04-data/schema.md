# Data schema

Checked against code: 2026-12-18 @ 13b85c9.

**In short:** Reeve keeps each owner's whole workspace as one JSON document, plus an append-only ledger of receipts. In production both live in two tables in a hosted Postgres (`DATABASE_URL`). Production uses Supabase Postgres through its connection pooler ([ADR-0002](../02-architecture/decisions/ADR-0002-supabase-postgres.md)); the API runs on CreateOS and only connects to it. Confirmed 2026-12-20 with a read-only check: both tables exist and hold data. On a laptop they live in plain files.

## Where data lives

| Mode | When | Where |
|---|---|---|
| Postgres | `DATABASE_URL` is set (production) | Tables `reeve_docs` and `reeve_ledger` (`apps/api/src/pg.ts:31`) |
| Files | `DATABASE_URL` is not set (local, tests) | Folder `REEVE_HOME`, default `.reeve` (`apps/api/src/server.ts:22`) |

The choice is made once at startup (`apps/api/src/server.ts:44`). See [ADR-0002](../02-architecture/decisions/ADR-0002-supabase-postgres.md).

## Postgres tables

```mermaid
erDiagram
  reeve_docs {
    text id PK "accounts or ws:<workspace id>"
    jsonb data "the whole document"
    timestamptz updated_at
  }
  reeve_ledger {
    text workspace PK
    integer seq PK "position in the hash chain"
    jsonb entry "one receipt"
    timestamptz at
  }
```

- `reeve_docs`: one row per document. `accounts` is the account index; `ws:<id>` is one workspace's `StoreData`.
- `reeve_ledger`: one row per receipt, keyed by `(workspace, seq)`. Rows are only inserted, never updated, so each hash chain stays append-only.
- Row Level Security is on with no policies (`apps/api/src/pg.ts:34`). The Supabase public Data API cannot read or write these tables; only the server's database role can.
- Writes go through one queue in the order the API made them (`apps/api/src/pg.ts:38`). Bursts of saves to one document collapse into the latest snapshot.

## Workspace document (`StoreData`)

Defined at `apps/api/src/store.ts:86`.

| Field | What it holds |
|---|---|
| `ownerUserId` | Stable WebAuthn user handle (base64url) |
| `rulebooks` | Compiled rulebooks by id |
| `runs` | Audit runs and their verdicts |
| `operations` | Live rent-collection operations on a payment rail |
| `genericOperations` | Live generic-SOP operations through connectors |
| `datasets` | Owner records from a CSV upload or a connector read |
| `passkeys` | Registered passkeys (public keys only) |
| `usage` | Every model call (the cost meter); older stores have none |
| `railAccounts` | The owner's own sub-account per rail, so money settles there |
| `challenges` | Short-lived passkey challenges: registration, approvals, refunds |

## File mode

`apps/api/src/persistence.ts:20`: under `REEVE_HOME` there is `accounts.json`, the legacy `db.json` and `ledger.jsonl` for the first workspace, and `workspaces/<id>/` for every other one. Store files are written atomically (temp file, then rename).

## Limits

- **Single replica only.** Each workspace is held in memory after its first load (`apps/api/src/pg.ts:19`). Two API processes would each hold their own copy and overwrite each other. Tracked with the tick issue as [BL-004](../status/backlog.md), parked: deploy with exactly one replica.
- No personal data beyond what the owner enters. Tenant names are replaced before text leaves Reeve (BR-014 in [business rules](../01-business/business-rules.md)).

## Related

- [migrations](migrations.md)
- [security](../02-architecture/security.md)
