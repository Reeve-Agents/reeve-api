# reeve-landing: Landing page

Checked against code: 2026-12-18 @ reeve-landing 68e0e3e.

## Purpose

Public marketing page (Vite + React + GSAP). The live scenes draw real runs of the sample businesses from `@reeve/core/fixtures`. Design system: `MASTER.md` in that repo.

## Business rules

None owned here. Rules live in [business rules](../01-business/business-rules.md) and are enforced in reeve-api.

## Code location

Repo `reeve-landing`, branch `main`. 48 source files under `src/`.

## In and out

```mermaid
flowchart LR
  V[Visitor] --> L[reeve-landing]
  F[reeve-core fixtures] --> L
  L -->|Start link| W[reeve-web]
```

## Data

None. Static sample data in `src/data/`.

## Config

None at runtime.

## Tests

No unit tests. CI runs typecheck and build.

## Known failures

- Copy is written for the hackathon demo; the one-person-company story is not on the page yet ([BL-010](../status/backlog.md)).

## Status

Live on Vercel [AWAITING DATA: production URL].

## History

- 2026-10-20: imported from the original monorepo.
- Last change on `main`: 2026-11-13 Show the 13 Nov 2026 CreateOS run: 61/61 planted bugs caught (6 commits).
- 2026-12-18: card written.
