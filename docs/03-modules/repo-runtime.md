# reeve-runtime: Python agent runtime

Checked against code: 2026-12-18 @ reeve-runtime 0f03d7d.

## Purpose

Standard-library Python (3.9+) that runs compiled rules inside the sandbox. reeve-api bundles `reeve_runtime/` with the compiled `rules.py` and runs `python3 -m reeve_runtime.job` (audit) or `python3 -m reeve_runtime.operate` (live runs). It is the `runtime/` git submodule of reeve-api.

## Business rules

None owned here. Rules live in [business rules](../01-business/business-rules.md) and are enforced in reeve-api.

## Code location

Repo `reeve-runtime`, branch `main`. 9 source files under `reeve_runtime/`.

## In and out

```mermaid
flowchart LR
  P[pipeline in reeve-api] -->|bundle + rules.py| S[sandbox]
  S --> J[reeve_runtime.job]
  S --> O[reeve_runtime.operate]
  J -->|events JSON| P
  O -->|actions JSON| P
```

## Data

Reads the job bundle; writes JSON to stdout. No network, no database.

## Config

None. It must run with no keys.

## Tests

`tests/test_engine.py`, `tests/test_job.py` (unittest). Run from reeve-api with `npm run test:py`.

## Known failures

- Docstrings in `reeve_runtime/dispatch.py` and `reeve_runtime/stock_engine.py` point to an old doc path ([BL-005](../status/backlog.md)).
- Deploy reeve-runtime `main` before reeve-api, or the submodule pin points at a missing commit.

## Status

Live (inside every CreateOS sandbox job).

## History

- 2026-10-20: imported from the original monorepo.
- Last change on `main`: 2026-11-13 Read planted defects inline and stop any that never finish (2 commits).
- 2026-12-18: card written.
