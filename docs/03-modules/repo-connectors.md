# reeve-connectors: Connectors

Checked against code: 2026-12-18 @ reeve-connectors e77ea01.

## Purpose

Package `@reeve/connectors`. The broker calls outside tools only through this registry: Composio toolkits, any MCP server listed in `REEVE_MCP_SERVERS`, or a log-only connector when nothing is set up. It also reads records from CSV files and connected apps, and checks at build time that every tool a rulebook names exists.

## Business rules

None owned here. Rules live in [business rules](../01-business/business-rules.md) and are enforced in reeve-api.

## Code location

Repo `reeve-connectors`, branch `main`. 8 source files under `src/`.

## In and out

```mermaid
flowchart LR
  B[broker in reeve-api] --> R[connector registry]
  R --> CP[Composio]
  R --> M[MCP servers]
  R --> LO[log-only]
  CSV[CSV / app records] --> R
```

## Data

None stored. Reads CSV files given by the caller.

## Config

`COMPOSIO_API_KEY`, `COMPOSIO_CONSUMER_API_KEY`, `COMPOSIO_CONNECT_URL`, `COMPOSIO_USER_ID`, `REEVE_MCP_SERVERS`.

## Tests

`test/catalog.test.ts`, `test/connectors.test.ts`, `test/records.test.ts` (vitest).

## Known failures

- With no keys set, every tool falls back to log-only. That is safe, but a demo can look like it sent something when it did not. Check the receipt `connector` field.

## Status

Live (bundled into reeve-api).

## History

- 2026-10-20: imported from the original monorepo.
- Last change on `main`: 2026-10-20 Initial import from the reeve monorepo (1 commits).
- 2026-12-18: card written.
