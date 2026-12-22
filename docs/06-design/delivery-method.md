# Delivery method: increments and R&D

How Reeve goes from this design pack to working software. The decision is [ADR-0007](../02-architecture/decisions/ADR-0007-iterative-incremental-delivery.md). In plain words: build a small piece that works for the owner, check it, learn from it, then build the next piece. Questions nobody can answer yet go to a research track first.

## The loop

```mermaid
flowchart LR
  P[Plan the increment] --> D[Detail its processes into tasks]
  D --> B[Build]
  B --> A[Auditor suites]
  A -->|fail| B
  A -->|pass| R[Review with the owner's eyes]
  R --> P
  Q[R&D: research questions and spikes] --> P
  R -->|new unknowns| Q
```

| Step | What happens | Done when |
|---|---|---|
| Plan | Pick the next increment from the [increment plan](delivery/increments.md). Check its research questions are answered | Scope lists its features, processes, sequences and data flows |
| Detail | Write tasks for every level 3 and 4 process in scope that has none yet | The coverage report shows no process in scope without a task |
| Build | Workers build in their own worktrees, one PR per task group, under about 500 lines | CI passes |
| Audit | The Auditor runs the increment's suites, including planted defects | All suites pass; a failure sends the task back to `IN PROGRESS` |
| Review | Walk the slice as the owner would, through the ECC role lenses (CEO, CTO, product, security, operations, finance, lay user) | Findings are new tasks or research questions; the plan for later increments is updated |

## Increments

IDs are `INC-<n>`, declared once in a table row. INC-0 and INC-1 are declared here; INC-2 onward are declared in the [increment plan](delivery/increments.md).

| ID | Name | Goal for the owner | Scope | Exit criteria |
|---|---|---|---|---|
| INC-0 | Research spikes | None yet: this increment answers the questions that block INC-1 | ADR-0006 device test (T-PL-700); the research questions INC-1 depends on, from the [R&D register](rnd/README.md) | Each spike has a written finding; ADR-0006 is confirmed or switched to its fallback |
| INC-1 | First trustworthy recipe | A boarding house owner writes "remind tenants three days before rent is due", sees the recipe in plain words, approves it with a passkey, and it runs on schedule with proof | Processes BP-11.1, BP-11.2, BP-11.3, BP-12.1, BP-12.2, BP-12.3, BP-13.1.1, BP-13.1.2, BP-13.2, BP-13.5.1. Features F-AG-01, F-WF-01, F-WF-03 (schedule only), F-WF-05, F-VF-01, F-VF-02, F-VF-03, F-CT-01, F-CT-03, F-DC-01, F-WF-08, F-PL-01, F-PL-04 | The slice runs on the Rust foundation with mock connectors, passes the same Auditor suites as the TypeScript reference, and every step is in the ledger |

INC-1 starts on a schedule only and keeps proof inside the ledger. Starting from an incoming message or form (BP-13.1.3) and public proof on a testnet with share links (BP-13.5.2 and BP-13.5.3) wait for later increments in the [increment plan](delivery/increments.md).

Target dates: INC-0 from 2026-12-21 to 2026-12-27, INC-1 from 2026-12-28 to 2027-01-09. Hult Prize work starts on 2027-01-10; later dates are set at the INC-1 review.

## R&D track

Every `[AWAITING DATA]` or `[AWAITING DECISION]` marker becomes a research question in the [R&D register](rnd/README.md), with ID `RQ-<NNN>`.

| Field | Meaning |
|---|---|
| Question | One plain question |
| Unblocks | The increment, features or tasks waiting on the answer |
| Method | Spike, desk research, measurement, or a decision message to Hans |
| Spike task | A `T-RD-<NNN>` task in the R&D backlog |
| Finding | The answer, with sources, and where it was written back |

Rules:

- A spike uses synthetic data and mock services, and ends in a written finding, not production code.
- A finding replaces its marker in the source doc in the same PR.
- A question only Hans can answer goes out as a decision message (principle P2), never as a guess.
- Paid tools stay at Rp0 unless Hans approves.

## Coverage

The [coverage report](delivery/coverage.md) is generated from the pack. It counts, per element and per increment, how many have a task and how many tasks are `DONE`. Plan and Detail use it; Review checks it.

## Owners

| Part | Owner |
|---|---|
| This method and INC-0, INC-1 | Orchestrator |
| [Increment plan](delivery/increments.md) (INC-2 onward) | Worker 3 |
| [R&D register](rnd/README.md) and R&D backlog | Worker 2 |
| Coverage report script | Worker 1 |
| Detailing INC-1 processes into tasks | Worker 4 and Worker 5 (finished) |

Worker 4 is Worker-Hydrogen and Worker 5 is Worker-Hydrogen2 (OpenBot worker agents). Both are paused (Hans, 2026-12-23), and every open row they owned moved to another worker. For rows in `AUDIT` that Worker 4 or 5 built, the new owner runs the audit and fixes what it finds: nobody audits a row they built.

Worker 6 is Worker-Sonnet3-Super. Worker 7 is SeniorWorker-Opus-Super, the independent auditor.
