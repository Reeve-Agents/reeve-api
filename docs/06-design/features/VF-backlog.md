# Verification backlog

Feature-level tasks for the VF area (numbers 001 to 099). Engine tasks for the same features are in [engine-backlog.md](../engine/engine-backlog.md) (100 to 199). Format and statuses: [backlog index](../backlog-index.md). Feature detail: [VF.md](VF.md).

"Done when" is a check another agent can run. Model calls in every test are mocked.

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-VF-001 | F-VF-01 | Detection suite with new planted defects over 4 invented workflows | 20 planted defects (wrong rounding, missed condition, wrong recipient, doubled send, and others) over 4 workflows that are not the demo seeds; the Auditor catches all 20 or the report names each miss | SEQ-VF-01 | Unassigned | TODO |
| T-VF-002 | F-VF-01 | Auditor independence: it receives only the workflow and tests | Test: the Auditor input has no Builder prompt or notes; adding such a field makes the test fail | SEQ-VF-01 | Unassigned | TODO |
| T-VF-003 | F-VF-02 | Validator rule table, one test per rule | Test enumerates every rule in `packages/crew/src/validator.ts:30`; each has one passing and one failing draft; a rule with no test fails the run | SEQ-VF-02 | Unassigned | TODO |
| T-VF-004 | F-VF-02 | Failed twice goes to the owner as a held draft | Test: 2 failed drafts raise one decision message with a default of skip; nothing reaches the outbox | SEQ-VF-02, SEQ-CT-07 | Unassigned | TODO |
| T-VF-005 | F-VF-03 | Offline chain verifier command | Command reads a ledger file and exits 0 on a good file; on a file with one changed byte exits 1 and prints the first bad receipt | SEQ-VF-03 | Unassigned | TODO |
| T-VF-006 | F-VF-03 | Chain break decision message | Test: a broken chain raises one message with recommend pause, and the global pause switch is set after the default | SEQ-VF-03, SEQ-CT-04 | Unassigned | TODO |
| T-VF-007 | F-VF-07 | Name leak scan on every mocked model payload | Test: 50 invented payloads with 10 names planted in free text; the scan blocks every call and writes no payload to a log | SEQ-VF-07 | Unassigned | TODO |
| T-VF-008 | F-VF-04 | Anchor outage shows "anchor pending" and retries | Test with a failing mock network: the status is pending, work continues, a retry after recovery writes one anchor receipt | SEQ-VF-04 | Unassigned | TODO |
| T-VF-009 | F-VF-05 | Public report contains no names | Test: scan of the generated page for every alias and name in the fixture finds none; revoked link returns a plain message | SEQ-VF-05 | Unassigned | TODO |
| T-VF-010 | F-VF-05 | Share decision message | Test: creating a link raises one message with a recommendation of 7 days and a default of not shared | SEQ-VF-05 | Unassigned | TODO |
| T-VF-011 | F-VF-06 | Rerun tests on every version change | Test: changing a version reruns its suite; a failing test blocks approval and shows which test | SEQ-VF-06 | Unassigned | TODO |
| T-VF-012 | F-VF-06 | Rerun tests when a tool definition changes | Test: a changed pinned tool definition (BR-028, proposed) marks the version unapproved and keeps the old version running | SEQ-VF-06 | Unassigned | TODO |

## Already exists (no new task)

| What | Where |
|---|---|
| Auditor and mutation floor | `packages/auditor/src/index.ts:14` |
| Receipt chain and Merkle root | `packages/receipts/src/index.ts:28`, `packages/receipts/src/index.ts:52` |
| Anchor encoding | `packages/anchor/src/index.ts:17` |
| Anchor verify route | `apps/api/src/app.ts:501` |
