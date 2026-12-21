# Control backlog

Feature-level tasks for the CT area (numbers 001 to 099). Engine tasks for the same features are in [engine-backlog.md](../engine/engine-backlog.md) (100 to 199). Format and statuses: [backlog index](../backlog-index.md). Feature detail: [CT.md](CT.md).

"Done when" is a check another agent can run. Model calls in every test are mocked.

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-CT-001 | F-CT-01 | Approval screen with exact summary and P2 fields before the passkey | UI test: the screen shows a plain summary, impact, risk, cost, one recommendation, an Explain first button, the default and the undo; the passkey prompt appears only after those | SEQ-CT-01 | Unassigned | TODO |
| T-CT-002 | F-CT-01 | Approval refused when the version changed after the summary | Test: change one byte after the summary and sign; the approval is refused and a new summary is shown | SEQ-CT-01 | Unassigned | TODO |
| T-CT-003 | F-CT-02 | Ladder level changes only through a decision message | Test: no code path moves a class up without an answered message; 3 attempts through the API are refused | SEQ-CT-02 | Unassigned | TODO |
| T-CT-004 | F-CT-02 | Clean-run threshold as a setting, not a constant | Test: the threshold reads from settings; defaults are 20 clean runs for reminders and messages and 50 for money (Hans, 2026-12-20); the test refuses to promote below them | SEQ-CT-02 | Unassigned | TODO |
| T-CT-005 | F-CT-03 | Every write connector has undo or asks first | Test enumerates connectors; each write tool is marked undoable or ask-first; an undoable tool without an undo function fails the run | SEQ-CT-03 | Unassigned | TODO |
| T-CT-006 | F-CT-03 | Undo window visible with a countdown | UI test: a staged action shows minutes left and an Undo button; at 10 minutes the button is gone | SEQ-CT-03 | Unassigned | TODO |
| T-CT-007 | F-CT-04 | Global pause with zero sends and zero calls | Test: with the switch set, 20 scheduled and 5 manual actions produce 0 connector calls and 25 skipped receipts | SEQ-CT-04 | Unassigned | TODO |
| T-CT-008 | F-CT-04 | Resume question | Test: after resume one decision message lists skipped items; answering skip sends nothing | SEQ-CT-04 | Unassigned | TODO |
| T-CT-009 | F-CT-05 | Cost meter and caps in rupiah | Test: a model call that would pass the cap is refused before the call; the meter shows spent and cap in rupiah | SEQ-CT-05 | Unassigned | TODO |
| T-CT-010 | F-CT-05 | Limit warning decision message at 80% | Test: crossing 80% raises exactly one message with a recommendation and a default of keep | SEQ-CT-05 | Unassigned | TODO |
| T-CT-011 | F-CT-06 | Role matrix of 4 roles by 10 actions | Test: 40 cells each allow or refuse as written in the matrix; a refusal names the role that may do it | SEQ-CT-06 | Unassigned | TODO |
| T-CT-012 | F-CT-07 | Held inbox with deadline default | Test with a fake clock: at the deadline a money item is declined and recorded; a read-only item takes its default | SEQ-CT-07 | Unassigned | TODO |
| T-CT-013 | F-CT-07 | Held approval is refused after the item changes | Test: edit a held item and approve the old summary; the approval is refused | SEQ-CT-07 | Unassigned | TODO |
| T-CT-014 | F-CT-01 | Workflow-scope guard: a run refuses any step, channel, recipient or limit outside the approved workflow and raises a decision card; a changed workflow needs a new approval (BR-031, KEP-17) | Test with fakes: an approved workflow runs; the same run with one extra recipient, one other channel, one extra step and a raised limit is refused each time with a receipt and a decision card (P2 shape); an edited workflow is refused until re-approved; `npm run check` passes | BR-031, BR-026, BR-022 | worker-Sonnet | AUDIT |

## Already exists (no new task)

| What | Where |
|---|---|
| Passkey approval | `apps/api/src/app.ts:561`, `apps/api/src/app.ts:582` |
| Ladder levels | `packages/crew/src/ladder.ts:8` |
| Undo window | `packages/crew/src/ladder.ts:31` |
| Outbox | `packages/crew/src/outbox.ts:60` |
| Held approve routes | `apps/api/src/app.ts:1107` |
