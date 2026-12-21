# Engine design

The engine is the part of Reeve that turns "what the owner wants" into automations that run safely: the workflow model, the agents that build, check and run it, the order of every gate, and what can go wrong. Written 2026-12-20 for the declaration phase (nothing here is code yet).

## How to read this folder

| File | Question it answers | Serves |
|---|---|---|
| [workflow-model.md](workflow-model.md) | What is a workflow, a version, a step, a run? What happens on retry, wait, crash? | F-WF-02, F-WF-03, F-WF-04, F-WF-05, F-WF-06 |
| [agent-chain.md](agent-chain.md) | Which agents exist, who may call whom, what each may never do? | F-AG-01, F-AG-02, F-AG-04, F-AG-05, F-VF-01 |
| [logic-flow.md](logic-flow.md) | In what order do the gates run between "owner speaks" and "action happens"? Who decides each gate, code or model? | F-CT-01, F-CT-02, F-CT-03, F-CT-04, F-CT-05 |
| [threat-model.md](threat-model.md) | What can go wrong, what stops it, what is still open? | all areas |
| [engine-backlog.md](engine-backlog.md) | Tasks to turn this design into code and tests | all of the above |

## One picture

```mermaid
flowchart LR
  O[Owner] -->|goal in plain words| ORC[Orchestrator]
  ORC -->|brief| B[Builder]
  B -->|draft version| A[Auditor]
  A -->|verdict| ORC
  ORC -->|decision message| O
  O -->|passkey approval| V[Frozen version]
  V --> R[Runtime]
  T[Trigger] --> R
  R -->|narrow tool call| C[Connector]
  R -->|every step| L[Ledger]
  L -->|Merkle root| AN[Anchor on testnet]
```

## Today versus target, in one table

The reference system is TypeScript with a Python runtime (see [system overview](../../02-architecture/system-overview.md)). It stays the reference while the Rust foundation is decided in a separate ADR. This folder describes behaviour, not language.

| Part | Today (checked in code, 2026-12-20) | Target |
|---|---|---|
| Workflow shape | Rule cards inside a Rulebook, compiled to Python by the Builder (`packages/builder/src/index.ts:35`) | A graph of triggers, steps, branches, waits, asks (F-WF-02) with the same freeze and audit rules |
| Check before use | Auditor builds its own spec, planted defects, mutation score must be 1 (`packages/auditor/src/index.ts:14`, `:37`, `:164`) | The same for any graph; the Auditor also checks tool pins and approval wiring |
| Approval | Owner passkey on a rulebook (`apps/api/src/app.ts:561`, `:582`) | Passkey on the exact frozen version; department actions bound to an exact text hash (`reeve-core/src/departments/action-approval.ts:73`) |
| Run | One sandbox job per run, queue of one on the Free plan (`apps/api/src/server.ts:30`); live ticks in the API process (`packages/crew/src/livetick.ts:148`) | Durable runs that resume after a crash, many at once, owned by the runtime |
| Schedule | A tick loop in the API with a pause after 3 failures (`apps/api/src/scheduler.ts:78`) | Per-workflow triggers, job queue, per-workflow pause |
| Agents | Builder, Auditor, Crew (Operator, Worker, Validator, Ask) exist as modules; no separate Orchestrator | Orchestrator, Builder, Auditor, department agents, Runtime as separate identities with a call matrix (agent-chain.md) |
| Departments | Contract, cost gate, pinning, approval guard, marketing loop, people drafts in `reeve-core/src/departments/` (rules BR-022 to BR-030, decided 2026-12-21; the log-only publish and the missing send step are tracked as T-DP-027 and T-DP-028) | Finance, customer service, operations departments; approvals through real passkeys |

## Rules every file here follows

- Code decides, the model writes words (P5, BR-004). Where a model is used, the file says so.
- Anything unknown is `[AWAITING DATA: ...]` or `[AWAITING DECISION: ...]`, never a made-up number.
- Every time the owner is needed, the file names the decision message (P2). The message format itself is declared in the UX and decision-message features, not here.
- Examples are invented: a boarding house, a bakery, a tutoring centre.
