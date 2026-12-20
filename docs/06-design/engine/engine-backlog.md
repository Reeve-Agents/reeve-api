# Engine backlog

Tasks that turn the engine design into code and tests, plus the review of the design files themselves. Numbers 100 to 199 are for the engine, in the area of the feature each task serves. Format and statuses: [backlog index](../backlog-index.md).

"Done when" is a check another agent can run. Build tasks stay `TODO` until a PR closes them and an auditor agrees.

## Workflow model

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-WF-100 | F-WF-02 | Write the typed graph schema: node kinds trigger, read, write, irreversible, condition, wait, ask, end; edges; loop bound | Schema file exists; 10 sample graphs (boarding house, bakery, tutoring centre, 3 or 4 each) validate; 10 malformed graphs are rejected; test run is green | workflow-model.md | Unassigned | TODO |
| T-WF-101 | F-WF-04 | Write the condition evaluator on typed fields, no model call | 30 table tests pass (number, date, list, yes or no); `grep` for any model client import in the evaluator folder returns nothing | F-WF-02 | Unassigned | TODO |
| T-WF-102 | F-WF-05 | Content hash of a version (canonical JSON of graph plus tests); approval stores the hash | Test: change one byte of a version, the stored approval no longer matches and the version returns to draft | F-CT-01, workflow-model.md | Unassigned | TODO |
| T-WF-103 | F-WF-06 | Run record with one entry per step; resume from the first step without a finished receipt | Test kills the runtime between steps 2 and 3 of a 5-step run, restarts it, run ends with 5 receipts and no step run twice | SEQ-WF-06, workflow-model.md | Unassigned | TODO |
| T-WF-104 | F-WF-06 | One shared idempotency key builder from declared fields | Test: same inputs give the same key on two machines; adding time or random input is refused by a lint rule | F-CT-03 | Unassigned | TODO |
| T-WF-105 | F-WF-03 | Event key and dedupe for every trigger | Test sends the same webhook twice: one run, one "duplicate ignored" receipt | SEQ-WF-03 | Unassigned | TODO |
| T-WF-106 | F-WF-03 | Schedule trigger with owner time zone and missed-window rule | Test with a clock set to a 3 day outage: exactly one catch-up run, not three | SEQ-WF-03 | Unassigned | TODO |
| T-WF-107 | F-WF-06 | Retry policy by tool mode | Tests: read retries up to 3; write retries only with a key; irreversible never retries; 3 failures pause the workflow | BR-019 | Unassigned | TODO |
| T-WF-108 | F-WF-02 | Adapter from rule cards to graph (strangler step) | Every rulebook fixture converts; audit verdicts and run outputs are identical before and after on all fixtures | F-AG-01 | Unassigned | TODO |
| T-WF-109 | F-WF-02 | Write `engine/workflow-model.md` | File exists; `npm run check` passes; every table row claiming today's behaviour carries a `path:line` that exists | workflow-model.md | Worker 1 | AUDIT |
| T-WF-110 | F-WF-03 | Webhook signature and time window check | Tests: bad signature, old timestamp and replay are each refused with a receipt | threat-model.md | Unassigned | TODO |

## Agent chain

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-AG-100 | F-AG-04 | Encode the call matrix as data and enforce it | Test table has every cell of the matrix in agent-chain.md; a call from a blocked pair throws and writes a refusal receipt | agent-chain.md | Unassigned | TODO |
| T-AG-101 | F-AG-02 | Orchestrator position with a handoff log | A run of the goal-to-workflow path shows each handoff (owner, Builder, Auditor, owner) as a receipt with the position name | SEQ-AG-02 | Unassigned | TODO |
| T-AG-102 | F-AG-01 | Cap Builder fix rounds at 3, then raise a decision message | Test with a mocked Auditor that always fails: exactly 3 rounds, then one decision message with 3 options and a default | SEQ-AG-01 | Unassigned | TODO |
| T-AG-103 | F-AG-04 | Agent position on every receipt | Schema test: a receipt without a position field is rejected | F-VF-03 | Unassigned | TODO |
| T-AG-104 | F-AG-05 | Wrap finance in a department contract | Contract passes `validateDepartmentContract`; planted-defect suite for it (at least 15 defects) catches every defect | F-DP-02, ADR-0004 | Unassigned | TODO |
| T-AG-105 | F-AG-05 | Wrap customer service in a department contract | Same check as T-AG-104 for customer service | F-DP-04, ADR-0004 | Unassigned | TODO |
| T-AG-106 | F-AG-04 | Write `engine/agent-chain.md` | File exists; `npm run check` passes; matrix has no blank row or column; every position has a "never" line | agent-chain.md | Worker 1 | AUDIT |

## Verification

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-VF-100 | F-VF-01 | Auditor builds its spec and planted defects for graph versions (conditions, waits, asks) | Planted-defect suite for 3 workflows of 3 different businesses; Auditor catches all planted defects; score published per business | F-WF-02, agent-chain.md | Unassigned | TODO |
| T-VF-101 | F-VF-01 | Auditor checks tool pins and approval wiring in a version | Test: a version whose write step has no approval level is failed with a plain reason | F-CT-01 | Unassigned | TODO |
| T-VF-102 | F-VF-01 | Measure detection rate outside the rent and stock demo seeds | Number published in the AI docs with seed, date and sample size; `[AWAITING DATA: measured rate]` replaced | threat-model.md | Unassigned | TODO |
| T-VF-103 | F-VF-03 | Decide and build write-ahead receipts | Hans decided (D-09, receipt first); hosted TypeScript path built in BL-018 with a mocked database; a test shows no send when the ledger write fails; BL-019 adds the replay rule (idempotency key for payment invoices, "Was this already sent?" for senders without one) | logic-flow.md | Unassigned | IN PROGRESS |
| T-VF-104 | F-VF-05 | Rate limits on public endpoints | Test: 100 calls in 10 seconds to an Ask or share route end in refusals after the cap; cap values recorded `[AWAITING DECISION: cap values]` | threat-model.md | Unassigned | TODO |

## Control

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-CT-100 | F-CT-04 | Global pause: stops triggers, queued runs and the outbox | Test: with pause on, no trigger starts a run, queued actions stay held, resume releases them in order | SEQ-CT-04, logic-flow.md | Unassigned | TODO |
| T-CT-101 | F-CT-01 | Passkey approval binds the exact version hash and the exact action hash | Tests: altered hash fails; expired approval fails; reused approval fails | F-WF-05 | Unassigned | TODO |
| T-CT-102 | F-CT-02 | Department tools use the same ladder as crew classes | Test: a department write tool at level `ask` always lands in held actions; after earned level it goes to the outbox | F-AG-05 | Unassigned | TODO |
| T-CT-103 | F-CT-05 | Cost gate on every model call, not only departments | Test with a mocked model: call over the limit is refused and a receipt written; Rp0 cap holds | BR-020 | Unassigned | TODO |
| T-CT-104 | F-CT-03 | Outbox for every write step | Test: write step output appears in the outbox for the window; undo within the window removes it and drops the ladder one level | SEQ-CT-03 | Unassigned | TODO |
| T-CT-107 | F-CT-02 | Write `engine/logic-flow.md` | File exists; `npm run check` passes; every gate row names who decides and what is raised | logic-flow.md | Worker 1 | AUDIT |
| T-CT-108 | F-CT-06 | Write `engine/threat-model.md` | File exists; `npm run check` passes; every threat row has a control and a status word | threat-model.md | Worker 1 | AUDIT |
| T-CT-109 | F-CT-06 | Review the threat model at each release | A dated line per release in threat-model.md lists rows changed; no row without a status | threat-model.md | Unassigned | TODO |

## Already exists (no new task)

| What | Where |
|---|---|
| Auditor with planted defects and mutation score | `packages/auditor/src/index.ts:14`, `:37`, `:164` |
| Hash-chained receipts and Merkle root | `packages/receipts/src/index.ts:28`, `:52` |
| Ladder, outbox, undo window | `packages/crew/src/ladder.ts:8`, `packages/crew/src/outbox.ts:10` |
| Department contract, cost gate, approval guard, pinning | `reeve-core/src/departments/` |
| Passkey approval of a rulebook | `apps/api/src/app.ts:561`, `:582` |
