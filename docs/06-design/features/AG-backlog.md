# Agent backlog

Feature-level tasks for the AG area (numbers 001 to 099). Engine tasks for the same features are in engine-backlog.md (`../engine/engine-backlog.md`) (100 to 199). Format and statuses: [backlog index](../backlog-index.md). Feature detail: [AG.md](AG.md).

"Done when" is a check another agent can run. Model calls in every test are mocked.

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-AG-001 | F-AG-01 | Ambiguous SOP fixtures: each gap becomes a question, never a guess | 8 invented SOPs with a missing number, a contradiction or an injected order; test: every gap raises one question, no rule is invented, the injected order is stored as plain text and ignored | SEQ-AG-01, T-AG-102 | Unassigned | TODO |
| T-AG-002 | F-AG-02 | Goal to recipe proposal ending in a decision message | With a mocked model, 5 invented goals give 1 to 3 variants each; each has impact, risk, cost and exactly one recommendation; a goal that needs a missing connector names it | SEQ-AG-02, T-AG-101 | Unassigned | TODO |
| T-AG-003 | F-AG-03 | Question budget: at most 3 per round | Test: an SOP with 7 gaps sends 3 questions, keeps 4 queued, sends the next 3 only after answers | SEQ-AG-03 | Unassigned | TODO |
| T-AG-004 | F-AG-03 | Unanswered question default at its deadline | Test with a fake clock: at the deadline a money or message step does nothing and records "no answer"; a read-only step uses the stated default | SEQ-AG-03 | Unassigned | TODO |
| T-AG-005 | F-AG-04 | Ask agent has zero write tools (BR-015) | Test lists the Ask tool set and finds no write tool; a prompt asking to send a message is refused with a plain reason | SEQ-AG-04 | Unassigned | TODO |
| T-AG-006 | F-AG-05 | Department approval by a real passkey instead of the stub | Test: an approval signed with a test passkey is accepted once; a replay, a changed argument and an expired approval are refused | SEQ-AG-05 | Unassigned | TODO |
| T-AG-007 | F-AG-05 | Department turn-on decision message | Test: turning on a department raises one message with limits, a recommendation and a default of off; answering "not now" changes nothing | SEQ-AG-05 | Unassigned | TODO |
| T-AG-008 | F-AG-06 | Memory API: list, edit, delete, with source | Test: add, list, edit and delete a fact; each fact shows its source; deleted facts are never in a later prompt | SEQ-AG-06 | Unassigned | TODO |
| T-AG-009 | F-AG-06 | Unconfirmed facts never drive money | Test: a fact learned from outside text is flagged unconfirmed; a bill amount cannot be computed from it | SEQ-AG-06, T-VF-007 | Unassigned | TODO |
| T-AG-010 | F-AG-07 | Per-phase rupiah cost report | Test: a mocked run with 2 model calls and 6 code steps reports 2 priced lines and 6 lines of Rp0; the sum equals the usage store total | SEQ-AG-07 | Unassigned | TODO |
| T-AG-011 | F-AG-07 | Limit reached decision message | Test: spend at 100% of the limit blocks the next model call and raises one message with a recommendation; code steps still run | SEQ-AG-07 | Unassigned | TODO |
| T-AG-012 | F-AG-08 | Run explanation where each sentence maps to a record | Test on 5 recorded runs: every sentence carries a step or receipt reference; a question with no record answers "I have no record of that" | SEQ-AG-08 | Unassigned | TODO |

## Already exists (no new task)

| What | Where |
|---|---|
| SOP parser and compile | `packages/builder/src/index.ts:22`, `packages/builder/src/index.ts:35` |
| Validator rules | `packages/crew/src/validator.ts:71` |
| Ask agent | `packages/crew/src/ask.ts:7` |
| Usage phases | `packages/llm/src/usage.ts:10` |
