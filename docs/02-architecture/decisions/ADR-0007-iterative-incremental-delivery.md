# ADR-0007: Iterative incremental delivery with an R&D track

- **Status:** Accepted
- **Date:** 2026-12-20
- **Decided by:** Hans (method), Orchestrator (shape). On 2026-12-20 Hans asked whether the backlog covers all of Reeve, and said that if it does not, Reeve applies an iterative incremental SDLC plus R&D.

## Context

The design pack (BL-015) declares 96 features, 96 sequences, 10 data flow diagrams and 894 business processes, with 326 backlog tasks. A coverage audit on 2026-12-20 found:

| Element | Total | With its own backlog task |
|---|---|---|
| Features | 96 | 96 |
| Sequences | 96 | 96 |
| Data flow diagrams | 10 | 10 |
| Processes, level 1 | 16 | 16 |
| Processes, level 2 | 79 | 9 |
| Processes, level 3 | 235 | 0 |
| Processes, level 4 | 564 | 0 |

Level 3 and 4 processes are covered only through the feature they name. The design pack and architecture docs hold over 100 open `[AWAITING DATA]` and `[AWAITING DECISION]` markers: device numbers for the Rust apps, the offline cache rule, the credentials vault, hosting, prices for sending and models, 3D and video tools. Reeve's scope is open by design ("any business task"), so the backlog can never be complete up front.

## Decision

1. **Increments.** Reeve is built in small increments. Each increment is a thin slice that works end to end for the owner, is checked by the Auditor, and is reviewed before the next one starts. Increments are declared in the [delivery method](../../06-design/delivery-method.md).
2. **Iterations.** Each increment runs plan, detail, build, audit, review. The review may change the plan for later increments.
3. **Just-in-time detail.** Level 3 and 4 processes get their own tasks only when their increment is next, not all at once. An increment cannot start until every process in its scope has a task.
4. **R&D track.** Every open marker becomes a research question with an owner, a spike task, the data needed and the decision it unblocks. Spikes run before the increment that needs their answer. A spike ends in a finding, not in production code.
5. **Coverage is measured.** A coverage report shows, per increment, which features, sequences, data flows and processes have tasks and which are done.

## Options considered

| Option | Gain | Cost |
|---|---|---|
| A. Iterative incremental plus R&D track (chosen) | Working slices early, unknowns answered before they block, plan adapts | Needs a review every increment and steady detailing |
| B. Detail all 799 level 3 and 4 processes now | Complete-looking backlog | Weeks of writing before any code; much of it changes after the first build |
| C. Build by area, one area at a time | Simple ownership | Nothing works end to end until late; unknowns surface late |

## Consequences

- The backlog grows every increment. That is expected, not a gap.
- The TypeScript system stays the reference until the Rust version passes the same Auditor suites (ADR-0006).
- Hult Prize work starts on 2027-01-10. Increments after that date are planned at the review of the last increment before it.
- Owner-facing rules do not change: decision messages, passkey approval and the ledger apply in every increment.
