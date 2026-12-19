# reeve-core: Shared domain model

Checked against code: 2026-12-18 @ reeve-core 9a7fe72.

## Purpose

Every other TypeScript repo depends on this one. It holds the zod schemas for rule cards and rulebooks, the domain packs (rent collection, minimarket, generic SOP), simulation views, the revision diff, operation records and the sample businesses under `fixtures/`. See [domain-packs](domain-packs.md).

## Business rules

None owned here. Rules live in [business rules](../01-business/business-rules.md) and are enforced in reeve-api.

## Code location

Repo `reeve-core`, branch `main`. 12 source files under `src/`.

## In and out

```mermaid
flowchart LR
  C[reeve-core] --> A[reeve-api]
  C --> W[reeve-web]
  C --> L[reeve-landing]
  C --> X[reeve-connectors]
```

## Data

Sample businesses as JSON and CSV files under `fixtures/` (kos-melati, minimarket, bimbel-cerdas). No database.

## Config

None.

## Tests

`test/packs.test.ts`, `test/revision.test.ts` (vitest).

## Known failures

- A schema change here breaks every consumer; change it in the same release as reeve-api and reeve-web.

## Status

Live (bundled into reeve-api and reeve-web builds).

## History

- 2026-10-20: imported from the original monorepo.
- Last change on `main`: 2026-11-13 Name the 13 Nov 2026 CreateOS runs in the sim fixtures (3 commits).
- 2026-12-18: card written.
