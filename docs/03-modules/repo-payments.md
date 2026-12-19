# reeve-payments: Payment rails

Checked against code: 2026-12-18 @ reeve-payments 817f44c.

## Purpose

Package `@reeve/rails`. One `PaymentRail` interface with three rails: Stripe, Xendit and a mock. Test mode only: live keys are refused. Only the broker in reeve-api holds these keys; they never reach the sandbox or the web app.

## Business rules

None owned here. Rules live in [business rules](../01-business/business-rules.md) and are enforced in reeve-api.

## Code location

Repo `reeve-payments`, branch `main`. 6 source files under `src/`.

## In and out

```mermaid
flowchart LR
  B[broker in reeve-api] --> P[PaymentRail]
  P --> S[Stripe test]
  P --> X[Xendit test]
  P --> M[mock]
  S -->|webhook| A[reeve-api]
  X -->|webhook| A
```

## Data

None stored. Payment state lives in reeve-api `railAccounts` and the ledger ([schema](../04-data/schema.md)).

## Config

`STRIPE_SECRET_KEY`, `STRIPE_WEBHOOK_SECRET`, `XENDIT_SECRET_KEY`, `XENDIT_WEBHOOK_TOKEN`.

## Tests

`test/rails.test.ts` (vitest).

## Known failures

- Stripe does not serve Indonesian accounts; Xendit is the rail for Indonesian users. Do not route around the country limit.
- Bill rail and webhook URL are not set in production yet (see [tracker](../status/tracker.md)).

## Status

Live in test mode (bundled into reeve-api).

## History

- 2026-10-20: imported from the original monorepo.
- Last change on `main`: 2026-11-11 feat(xendit): send for-user-id so payments settle in the merchant's sub-account (2 commits).
- 2026-12-18: card written.
