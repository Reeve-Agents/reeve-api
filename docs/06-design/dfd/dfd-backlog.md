# DFD backlog

Tasks that keep the data flow diagrams true: check them by script, tie each step to code, and write the data dictionary. Numbers 200 to 299 are for the DFD, in the area of the element served. Format and statuses: [backlog index](../backlog-index.md).

"Done when" is a check another agent can run. Scripts named here do not exist yet; the first tasks create them.

## Checks

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-DC-200 | DFD-0 | Write `scripts/checks/check-dfd-balance.mjs`: read the mermaid blocks, list the flow labels that cross the boundary, compare level 0, level 1 and level 2 | Script exits 0 on the current files; exits 1 on a fixture where one flow label is removed from the process 5 diagram; wired into `npm run check` | README.md | Unassigned | TODO |
| T-DC-201 | DFD-1 | Syntax check of every mermaid block in `docs/06-design` | Script exits 0 on the current files; exits 1 on a fixture with an unclosed bracket; wired into `npm run check` | T-DC-200 | Unassigned | TODO |
| T-DC-202 | DFD-0 | Check that every DFD ID declared in `dfd/README.md` has a heading in `level-0-1.md` or `level-2.md`, and no heading has an undeclared ID | Test with one deleted heading fails; with the files as they are, `npm run check` passes | README.md | Unassigned | TODO |
| T-DC-203 | DFD-1 | Write the two review lines for DFD-0 and DFD-1 at each release: which flows were added or removed | `level-0-1.md` has a dated line per release; no release without one (grep for the release tag in the file) | level-0-1.md | Unassigned | TODO |

## Step-to-code tables

Each step table gets a "Today" column: `path:line` of the code that does the step, or the word planned. Done when for each task: the column exists on every row, every `path:line` exists in the repo (`node scripts/checks/check-dfd-steps.mjs --diagram 2.n` exits 0 once T-DC-204 is done), and the diagram text still matches the table.

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-DC-204 | DFD-1 | Write `scripts/checks/check-dfd-steps.mjs`: for a diagram, check every `path:line` in the step table exists and is non-empty | Exits 0 on a good table; exits 1 on a fixture pointing at a missing line | T-DC-200 | Unassigned | TODO |
| T-AG-200 | DFD-2.1 | Add the Today column to steps 1.1 to 1.7 | Script from T-DC-204 exits 0 for 2.1; rows that are not built say planned | F-AG-02, F-AG-03 | Unassigned | TODO |
| T-AG-201 | DFD-2.2 | Add the Today column to steps 2.1 to 2.6 | Script exits 0 for 2.2 | F-AG-01, F-WF-02 | Unassigned | TODO |
| T-VF-200 | DFD-2.3 | Add the Today column to steps 3.1 to 3.6 | Script exits 0 for 2.3 | F-VF-01, F-VF-06 | Unassigned | TODO |
| T-CT-200 | DFD-2.4 | Add the Today column to steps 4.1 to 4.6 | Script exits 0 for 2.4 | F-CT-01, F-WF-05 | Unassigned | TODO |
| T-WF-200 | DFD-2.5 | Add the Today column to steps 5.1 to 5.9 | Script exits 0 for 2.5 | F-WF-03, F-WF-04, F-WF-06 | Unassigned | TODO |
| T-CT-201 | DFD-2.6 | Add the Today column to steps 6.1 to 6.8 | Script exits 0 for 2.6 | F-CT-02, F-CT-03, F-CT-05 | Unassigned | TODO |
| T-VF-201 | DFD-2.7 | Add the Today column to steps 7.1 to 7.8 | Script exits 0 for 2.7 | F-VF-03, F-VF-04, F-VF-05 | Unassigned | TODO |
| T-AG-202 | DFD-2.8 | Add the Today column to steps 8.1 to 8.8 | Script exits 0 for 2.8 | F-AG-08, F-WF-08 | Unassigned | TODO |

## Data dictionary and gaps

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-PL-200 | DFD-1 | Write `dfd/data-dictionary.md`: one section per store D1 to D7 with fields, who writes, who reads, how long kept, whether it holds personal data | File has seven sections (`grep -c '^## D[1-7] '` prints 7); each section lists writers from the DFD-1 arrows; `npm run check` passes | README.md | Unassigned | TODO |
| T-PL-201 | DFD-2.6 | Decide where the pause switch lives (D6); who may press it is answered: owner and manager (Hans, 2026-12-20) | Decision message answered by Hans and recorded in [threat-model.md](../engine/threat-model.md); DFD-2.6 and DFD-2.5 step tables match the answer | F-CT-04 | Unassigned | TODO |
| T-VF-202 | DFD-2.7 | Decide write-ahead or best-effort receipts and draw the choice | Decision recorded in [logic-flow.md](../engine/logic-flow.md); step 7.4 text matches it | F-VF-03 | Unassigned | TODO |
| T-CT-202 | DFD-2.8 | List every place a process raises a decision message and name its P2 message | A table in `level-2.md` or a linked file: every arrow into step 8.1 has a message name; none is missing (count of arrows equals count of rows) | F-DC-01 | Unassigned | TODO |

## Already exists (no new task)

| What | Where |
|---|---|
| SOP parsing and compile | `packages/builder/src/index.ts:22`, `:35` |
| Auditor and planted defects | `packages/auditor/src/index.ts:37`, `:164` |
| Receipts, Merkle root | `packages/receipts/src/index.ts:28`, `:52` |
| Ladder, outbox, undo | `packages/crew/src/ladder.ts:8`, `packages/crew/src/outbox.ts:10` |
| Passkey approval | `apps/api/src/app.ts:561`, `:582` |
| Scheduler trigger | `apps/api/src/scheduler.ts:78` |
