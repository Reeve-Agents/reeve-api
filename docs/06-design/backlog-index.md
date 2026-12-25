# Backlog index

Every element in this pack (feature, process, diagram) has at least one task. Tasks live next to what they describe, in files that end in `-backlog.md`. The project-wide list stays in [status/backlog.md](../status/backlog.md) (BL items); a BL item may point to a set of tasks here.

## Where the backlogs are

| File | Covers | Owner |
|---|---|---|
| [features/WF-backlog.md](features/WF-backlog.md), [AG-backlog.md](features/AG-backlog.md), [VF-backlog.md](features/VF-backlog.md), [CT-backlog.md](features/CT-backlog.md) | Features in those areas | Worker 1 |
| [engine/engine-backlog.md](engine/engine-backlog.md) | Workflow model, agent chain, threat model | Worker 1 |
| [dfd/dfd-backlog.md](dfd/dfd-backlog.md) | Data flow diagrams | Worker 1 |
| [sequence/sequence-backlog.md](sequence/sequence-backlog.md) | Sequence conventions and cross-area sequences | Worker 1 |
| [features/CN-backlog.md](features/CN-backlog.md), [DP-backlog.md](features/DP-backlog.md), [TP-backlog.md](features/TP-backlog.md) | Features in those areas | Worker 2 |
| [processes/processes-backlog.md](processes/processes-backlog.md) | Business processes | Worker 2 |
| [connectors/connectors-backlog.md](connectors/connectors-backlog.md) | Connector catalogue | Worker 2 |
| [features/UX-backlog.md](features/UX-backlog.md), [DC-backlog.md](features/DC-backlog.md) | Features in those areas | Worker 3 |
| [features/PL-backlog.md](features/PL-backlog.md) | Platform features | Worker 2 |
| [features/AS-backlog.md](features/AS-backlog.md) | Asset features | Worker 1 |
| [ux/ux-backlog.md](ux/ux-backlog.md) | Screens and decision messages | Worker 3 |
| [platform/platform-backlog.md](platform/platform-backlog.md) | Rust foundation and apps | Worker 3 |
| [delivery/INC-1a-backlog.md](delivery/INC-1a-backlog.md) | INC-1 level 3 and 4 tasks: request, build and approve, run and check | Worker 2 |
| [delivery/INC-1b-backlog.md](delivery/INC-1b-backlog.md) | INC-1 level 3 and 4 tasks: scheduled start, send and receipt | Worker 2 |
| [delivery/INC-4R-backlog.md](delivery/INC-4R-backlog.md) | INC-4R, Runnable Reeve: one program an owner can use | Worker 7 |
| [INC-10](delivery/INC-10-backlog.md), [INC-11](delivery/INC-11-backlog.md), [INC-12](delivery/INC-12-backlog.md), [INC-13](delivery/INC-13-backlog.md), [INC-14](delivery/INC-14-backlog.md), [INC-15](delivery/INC-15-backlog.md), [INC-16](delivery/INC-16-backlog.md) | One person, one whole digital business (KEP-37 to KEP-39); proof of coverage in [one-person-coverage.md](delivery/one-person-coverage.md) | Worker 7 |
| [rnd/rnd-backlog.md](rnd/rnd-backlog.md) | Spikes, prototypes, desk research and decisions for the [R&D register](rnd/README.md) | Worker 2 |

A file appears here when it exists; owners add a link when they create it.

## Task format

Every backlog file uses this table. The task ID area is the area of the element it serves; numbers are unique across the whole pack, so each owner uses only its own areas.

```
| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-WF-001 | F-WF-01 | Write the recipe sentence rules | 10 sample workflows read as one plain sentence each; a lay-user review passes | F-WF-01, SEQ-WF-01 | Worker 1 | TODO |
```

Task numbers come from fixed ranges so owners never collide:

| Range | Backlog | Owner |
|---|---|---|
| 001-099 | `features/<AREA>-backlog.md`, own areas only | Area owner |
| 100-199 | `engine/engine-backlog.md` | Worker 1 |
| 200-299 | `dfd/dfd-backlog.md` | Worker 1 |
| 300-399 | `sequence/sequence-backlog.md` | Worker 1 |
| 400-499 | `processes/processes-backlog.md` | Worker 2 |
| 500-599 | `connectors/connectors-backlog.md` | Worker 2 |
| 600-699 | `ux/ux-backlog.md` | Worker 3 |
| 700-749 | `platform/platform-backlog.md` | Worker 3 |
| 750-799 | `delivery/INC-10-backlog.md` to `INC-16-backlog.md` | Worker 7 |
| 800-899 | `delivery/INC-n-backlog.md`, one block per increment | Increment owner |
| T-RD-001 onward | `rnd/rnd-backlog.md` | Worker 2 |

- **Element:** the one ID this task serves.
- **Done when:** a check another agent can run, not a feeling.
- **Ref:** other IDs it touches (processes, diagrams, business rules).
- **Status:** `TODO`, `IN PROGRESS`, `AUDIT`, `DONE`, `FAILED AUDIT`, `ON HOLD`. See the [pack README](README.md#backlog-statuses).

## Order of work

1. Declaration (this pack): features, processes, DFD, sequences, engine, connectors, screens, platform decision.
2. From here, work runs in increments with an R&D track, per the [delivery method](delivery-method.md) (ADR-0007). INC-0 holds the research spikes, including the Rust foundation spike (T-PL-700) measured against the memory budget.
3. Each increment details its own level 3 and 4 processes into tasks before building, then builds, audits and reviews. Each PR closes named task IDs.
4. Hult Prize work starts on 2027-01-10 (confirmed by Hans on 2026-12-20).
