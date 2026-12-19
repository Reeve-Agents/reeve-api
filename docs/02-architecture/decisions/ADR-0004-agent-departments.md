# ADR-0004: An active one-person company run by agent departments

- **Status:** Proposed (direction accepted by Hans on 2026-12-18; design not yet approved)
- **Date:** 2026-12-18
- **Decided by:** Hans (direction); design `[AWAITING DECISION]`

## Context
Today the crew handles rent, prospects and daily content for one demo business. Hans wants Reeve to act like a whole small company: departments of agents that do the work through many connectors, at a cost close to zero, while every action stays provable. Public one-person-company agent projects show five useful patterns: a contract per department, state and evidence per task, maker-checker with approval bound to an exact version, narrow connectors with a global pause, and a cost gateway. Their common failures: duplicate actions, tool and prompt injection, hidden costs.

## Options
| Option | Gain | Cost | Reversible? |
|---|---|---|---|
| A. Departments as contracts on top of the existing crew (one ladder, one outbox, one ledger) | Reuses BR-001 to BR-020; every action keeps a receipt | Needs a department contract format and a cost gateway | Yes |
| B. A general multi-agent framework | Fast start | New trust model; receipts bolted on; new costs | Partly |
| C. Stay with the current crew | No work | Does not meet the goal | Yes |

## Recommendation
Option A. It keeps the maker-checker, ladder and receipts that are Reeve's edge, and costs only build time.

## Open points
- `[AWAITING DECISION: first departments and their order]`
- `[AWAITING DECISION: global pause switch and who may press it]`
- `[AWAITING DECISION: cost gateway limits per department, within the Rp0 rule]`

## Consequences (if accepted)
- One module card per department; one BR block per department's bounds.
- An idempotency key on every outbound action to stop duplicates.
