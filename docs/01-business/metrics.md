# Metrics

What we measure, how, and the latest measured value. A number without a source is `[AWAITING DATA]`.

| Metric | Definition | How measured | Latest value | Source |
|---|---|---|---|---|
| Public decisions that verify | Decisions on the public traces page whose receipt, chain and Merkle proof check out | Public API check | 118 of 118 (2026-11-23) | Repo `README.md`, "Reeve on Meko" |
| Planted defects caught | Auditor mutants killed per audit run | `npm run meko:seed` output | 61 planted (2026-11-23); kill rate `[AWAITING DATA]` | Repo `README.md` |
| Test suite | Passing tests on `main` | `npx vitest run` | 408 passed, 1 skipped (2026-12-18 @ 13b85c9) | [tracker](../status/tracker.md) |
| Model cost per run | USD and IDR from provider usage blocks, priced from the table | `GET /api/usage` | `[AWAITING DATA: measure after cost-meter branch merges]` | `apps/api/src/usage.ts` |
| Owner minutes saved per month | Owner time on billing before vs after | Owner diary, 1 month | `[AWAITING DATA: needs a real owner]` | none yet |
| Real active owners | Owners with at least one live tick in the last 7 days | Ledger entries | 0 (demo only) | ledger |
| Monthly new spend | New paid services | Bills | Rp0 (cap Rp0) | Hans |

Rule: claims in pitches, reports and the Hult deck use only rows with a value and a source.
