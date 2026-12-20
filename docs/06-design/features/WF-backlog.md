# Workflow backlog

Feature-level tasks for the WF area (numbers 001 to 099). Engine tasks for the same features are in engine-backlog.md (`../engine/engine-backlog.md`) (100 to 199). Format and statuses: [backlog index](../backlog-index.md). Feature detail: [WF.md](WF.md).

"Done when" is a check another agent can run.

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-WF-001 | F-WF-01 | Recipe renderer: graph to "When X, Reeve does Y, and asks before Z" with a template per step kind | Golden-file test on the 10 sample graphs from T-WF-100; a scan of every output finds none of: node, webhook, JSON, token, API, deploy | SEQ-WF-01, T-WF-100 | Unassigned | TODO |
| T-WF-002 | F-WF-02 | Graph store: save, load and list versions with parent link | Round-trip test on the 10 sample graphs; loading a version returns a byte-identical graph; listing returns versions newest first | SEQ-WF-02, T-WF-100 | Unassigned | TODO |
| T-WF-003 | F-WF-03 | "Test this trigger" with a sample event: a dry run that sends nothing | Test: dry run on a sample event creates a run marked test, zero outbox items, mock connector call count is 0 | SEQ-WF-03, T-WF-105 | Unassigned | TODO |
| T-WF-004 | F-WF-04 | Conditions written in business words map to typed fields | 20 phrases (for example "more than 5 days late") become typed conditions; 5 unknown phrases raise a decision message and never guess | SEQ-WF-04, T-WF-101 | Unassigned | TODO |
| T-WF-005 | F-WF-05 | Version change summary in plain words | On 5 pairs of versions, the summary names every changed trigger, condition and step; a pair with no change says "no change" | SEQ-WF-05, T-WF-102 | Unassigned | TODO |
| T-WF-006 | F-WF-06 | Crash test at every step boundary of a 5-step run | For each of the 5 kill points, after restart the run ends with 5 receipts and the mock connector saw each write once | SEQ-WF-06, T-WF-103 | Unassigned | TODO |
| T-WF-007 | F-WF-07 | Read-only map view of a graph | UI test opens 3 sample graphs; the box count equals the step count; no edit control is present | SEQ-WF-07, T-WF-001 | Unassigned | TODO |
| T-WF-008 | F-WF-08 | Run history lines in plain words | On 10 recorded runs, every line holds a business outcome and a receipt link, and no raw ID or stack text | SEQ-WF-08 | Unassigned | TODO |
| T-WF-009 | F-WF-08 | Search run history by customer, date and outcome | Test: 3 filters on a 50-run fixture return the expected counts; an unknown customer returns an empty list with a plain message | SEQ-WF-08, T-WF-008 | Unassigned | TODO |
| T-WF-010 | F-WF-03 | Owner message after a long outage ("run the missed reminders?") | Test with a 3 day clock gap: one decision message with a recommendation and a default; answering skip creates no run | SEQ-WF-03, T-WF-106 | Unassigned | TODO |
| T-WF-011 | F-WF-04 | Missing-data decision message | Test: a condition on a missing field sends one decision message, takes no branch, and the item stays open | SEQ-WF-04 | Unassigned | TODO |

## Already exists (no new task)

| What | Where |
|---|---|
| Version history with parent links | `apps/api/src/store.ts:147` |
| Schedule trigger | `apps/api/src/scheduler.ts:78` |
| Pause after 3 failed ticks (BR-019) | `apps/api/src/scheduler.ts:18` |
| Operate loop | `packages/pipeline/src/pipeline.ts:92` |
