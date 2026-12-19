# reeve-web: Owner app and studios

Checked against code: 2026-12-18 @ reeve-web eb6bfe9.

## Purpose

The screens owners use. One Vite + React app with four views: owner studio (`?view=studio`), owner app for phones (`?view=owner`), connect apps (`?view=apps`) and developer studio (`?view=studio-pro`). It talks only to reeve-api over `/api`.

## Business rules

None owned here. Rules live in [business rules](../01-business/business-rules.md) and are enforced in reeve-api.

## Code location

Repo `reeve-web`, branch `main`. 28 source files under `src/`.

## In and out

```mermaid
flowchart LR
  O[Owner] --> W[reeve-web]
  W -->|/api JSON| A[reeve-api]
  W -->|passkey ceremony| B[Browser WebAuthn]
  C[reeve-core views] --> W
```

## Data

No database. Session token in browser storage (`src/auth/session.ts`). Sample data in `src/owner/sample.ts`.

## Config

`VITE_APP_URL` (build time). No secrets: payment and model keys never reach this repo.

## Tests

No unit tests. CI runs typecheck and build. Browser checks are logged in [e2e-log](../status/e2e-log.md).

## Known failures

- Some owner screens still show Indonesian text; full English UI is [BL-003](../status/backlog.md).
- Works only when reeve-api answers on `/api`; offline it shows sample data.

## Status

Live on Vercel (`reeve-web-delta.vercel.app`) from `main`. Branch `feat/cost-meter-wa-link` (cost meter, WhatsApp link) is ready, not deployed.

## History

- 2026-10-20: imported from the original monorepo.
- Last change on `main`: 2026-11-23 Merge pull request #8 from Reeve-Agents/feat/jejak-composio-note (30 commits).
- 2026-12-18: card written.
