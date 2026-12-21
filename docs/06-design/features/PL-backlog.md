# Platform backlog

Feature-level tasks for the PL area (numbers 001 to 099). Earlier platform tasks (T-PL-700 to T-PL-702) are in [platform-backlog.md](../platform/platform-backlog.md); data flow tasks (T-PL-200, T-PL-201) are in [dfd-backlog.md](../dfd/dfd-backlog.md); process review tasks are in [processes-backlog.md](../processes/processes-backlog.md). Format and statuses: [backlog index](../backlog-index.md). Feature detail: [PL.md](PL.md).

"Done when" is a check another agent can run. Model calls in every test are mocked. No task here deploys, changes a production database or buys a service.

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-PL-001 | F-PL-01 | Parity gate: a capability moves from TypeScript to Rust only after the same Auditor suites pass | Test: a gate script reads the suite results for one capability; with one failing suite it exits non-zero and the capability flag stays on the reference | SEQ-PL-01 | Unassigned | TODO |
| T-PL-002 | F-PL-01 | Per-capability rollback switch | Test: flip a capability to Rust, run 10 fixture inputs, flip back; outputs of the reference match the first run byte for byte | SEQ-PL-01 | Unassigned | TODO |
| T-PL-003 | F-PL-01 | Real native packages check (no PWA) | Check: the build lists an installable desktop package and an installable phone package and a browser app; a search of the build output finds no web app manifest used as the install path and no service worker registration | SEQ-PL-01 | Unassigned | TODO |
| T-PL-004 | F-PL-01 | Spike pass marks written as numbers | A table in `docs/06-design/platform/` has a number for each ceiling (memory, size, start time) agreed with Hans, none left as AWAITING DATA, and T-PL-700 results are compared against it | SEQ-PL-01 | Unassigned | ON HOLD |
| T-PL-005 | F-PL-02 | Migration runner with up and down | Test on a local Postgres: apply `0001` up then down; a schema dump after down equals the dump before up | SEQ-PL-02 | Unassigned | TODO |
| T-PL-006 | F-PL-02 | Migration check refuses a missing rollback | Test: a `migrations/NNNN-x.sql` without `NNNN-x.down.sql` makes `npm run check` fail with the file name | SEQ-PL-02 | Unassigned | TODO |
| T-PL-007 | F-PL-02 | Old documents still load after a new optional field | Test: load 3 saved document fixtures made before the new field; each loads, the field is empty, nothing throws | SEQ-PL-02 | Unassigned | TODO |
| T-PL-008 | F-PL-02 | Draft SQL and rollback for owner exceptions storage, not applied | Files `0001` up and down exist, run on a local copy, and a decision message is written for Hans with the SQL, the rollback and the risk; the status stays AUDIT until he answers | SEQ-PL-02 | Unassigned | ON HOLD |
| T-PL-009 | F-PL-03 | Outbound network is denied by default | Test with a mock sandbox host: a job that calls an outside address gets a refusal and the job receipt says "blocked" | SEQ-PL-03 | Unassigned | TODO |
| T-PL-010 | F-PL-03 | No real key inside a sandbox | Test: plant a canary key in the broker settings; run a job that prints its whole environment; the canary is absent from the job output | SEQ-PL-03 | Unassigned | TODO |
| T-PL-011 | F-PL-03 | One sandbox per job and it is deleted | Test: run 3 jobs; 3 sandboxes are created, and 0 remain after the jobs end | SEQ-PL-03 | Unassigned | TODO |
| T-PL-012 | F-PL-03 | Address request becomes a decision message | Test: a job needing one address raises exactly one message with 3 options, a recommendation, a default of blocked and an undo; answering allow opens only that address | SEQ-PL-03 | Unassigned | TODO |
| T-PL-013 | F-PL-04 | Two instances never send twice | Test with a fake store: two scheduler instances see the same 5 due items; the connector mock records 5 sends, not 10 (closes BL-004) | SEQ-PL-04 | Unassigned | TODO |
| T-PL-014 | F-PL-04 | Global pause stops the scheduler | Test: with pause set by an owner or a manager role, one tick runs 0 jobs and records one skipped receipt per due item; a staff role pressing pause is refused | SEQ-PL-04 | Unassigned | TODO |
| T-PL-015 | F-PL-04 | Three failures wait for a person with one message | Test: a job that fails 3 times in a row is paused and exactly one decision message is raised with a default of stay stopped | SEQ-PL-04 | Unassigned | TODO |
| T-PL-016 | F-PL-04 | Held items older than 24 hours are declined by the sweep | Test with a fake clock: at 23 hours 59 minutes the item is still held; at 24 hours 1 minute it is declined and a receipt is written | SEQ-PL-04 | Unassigned | TODO |
| T-PL-017 | F-PL-04 | Auto-run needs the clean-run count | Test: a reminder class with 19 clean runs still asks; with 20 it may run on its own after the owner agrees; a money class asks at 49 and may run at 50 | SEQ-PL-04 | Unassigned | TODO |
| T-PL-018 | F-PL-05 | Offline view is labelled out of date | UI test with the network off: cached recipes show a "may be out of date" label and the time of the last sync | SEQ-PL-05 | Unassigned | TODO |
| T-PL-019 | F-PL-05 | A remote action is never shown as done while offline | Test with the network off: Approve and Send show "waiting for connection" and record 0 successes; no success text appears | SEQ-PL-05 | Unassigned | TODO |
| T-PL-020 | F-PL-05 | Conflict card on reconnect | Test: edit one draft on two devices; on reconnect one decision message offers keep both, keep mine and keep newer; no edit is lost without an answer | SEQ-PL-05 | Unassigned | TODO |
| T-PL-021 | F-PL-05 | Money and expired approvals are never replayed | Test: queue a payment and an approval, let the approval expire, reconnect; 0 payments are sent and the approval is asked again | SEQ-PL-05 | Unassigned | TODO |
| T-PL-022 | F-PL-05 | Pause pressed offline is sent first and shown as not confirmed | Test: press pause offline; the screen says "not yet confirmed"; on reconnect pause is the first request sent and the status turns confirmed | SEQ-PL-05 | Unassigned | TODO |
| T-PL-023 | F-PL-05 | Sign-out clears the cache | Test: sign out; the local cache has 0 records and a reopened app asks for the passkey | SEQ-PL-05 | Unassigned | TODO |
| T-PL-024 | F-PL-06 | Vault design with threat rows | A file in `docs/02-architecture/` states how the local-first OS keychain vault (`keyring` crate, master key on owner's device per KEP-20) stores keys, who can read them, how they rotate and which threat-model rows (7 and 16) it answers; two reviewers tick a checklist; server-held token placement stays separate in `RQ-056` | SEQ-PL-06 | Unassigned | TODO |
| T-PL-025 | F-PL-06 | Keys never reach prompts, logs or receipts | Test: plant a canary key; run one full workflow; the canary is absent from every prompt sent to a mock model, every log line and every receipt | SEQ-PL-06 | Unassigned | TODO |
| T-PL-026 | F-PL-06 | Consent screen in plain words with Disconnect | UI test: the screen lists what Reeve may read or do in plain words, with no key or scope names; Disconnect removes the key and the next call through that connector fails safely | SEQ-PL-06 | Unassigned | TODO |
| T-PL-027 | F-PL-06 | Action wider than the consent is refused | Test: consent read only; a send call is refused and a refusal receipt is written | SEQ-PL-06 | Unassigned | TODO |
| T-PL-028 | F-PL-07 | Plain health card | UI test: 3 states (running, slow, needs you) each show one sentence with no technical word; a failing health check shows "unknown", never "running" | SEQ-PL-07 | Unassigned | TODO |
| T-PL-029 | F-PL-07 | One log per run | Test: run 5 workflows; 5 logs exist, each with start, end, result, cost in rupiah and a receipt link | SEQ-PL-07 | Unassigned | TODO |
| T-PL-030 | F-PL-07 | Technical errors go to the technical agent, not the owner screen | Test: raise a stack trace in a job; it appears in the technical agent queue and a string search of the owner screens finds none | SEQ-PL-07 | Unassigned | TODO |
| T-PL-031 | F-PL-07 | Logs hold pseudonyms only | Test: run a workflow with an invented phone number; the number is absent from the log and the pseudonym is present | SEQ-PL-07 | Unassigned | TODO |
| T-PL-032 | F-PL-08 | Backup restores on a copy and the chain verifies | Test on a local Postgres: dump a seeded database, restore into a new one, and the receipt chain check returns intact; the backup plan itself stays AWAITING DATA until Hans picks hosting options | SEQ-PL-08 | Unassigned | ON HOLD |
| T-PL-033 | F-PL-08 | Smoke check script for the written deploy order | Test: the script run against a local server opens the app route, signs in with the test account and checks the decision trace page; it exits non-zero when any step fails | SEQ-PL-08 | Unassigned | TODO |
| T-PL-034 | F-PL-08 | Signed app update with staged rollout and rollback in a test environment | Test: install version N, publish N+1 to 10 percent, an update with a wrong signature is refused, then roll back to N (extends T-PL-702) | SEQ-PL-08 | Unassigned | ON HOLD |
| T-PL-035 | F-PL-08 | Freeze guard in the deploy checklist | Check: the script run with a clock set inside the freeze window refuses and names the window; outside it passes | SEQ-PL-08 | Unassigned | TODO |

## Already exists (no new task)

| What | Where |
|---|---|
| Tables created at boot | `apps/api/src/pg.ts:32` |
| Append-only ledger rows | `apps/api/src/pg.ts:77` |
| File storage fallback | `apps/api/src/persistence.ts:21` |
| Outbound network denied by default | `packages/sandbox/src/index.ts:150` |
| Hosted and local sandboxes | `packages/sandbox/src/index.ts:98`, `packages/sandbox/src/index.ts:36` |
| Scheduler and three-failure pause | `apps/api/src/scheduler.ts:18`, `apps/api/src/app.ts:1247` |
| Secret-only tick | `apps/api/src/server.ts:99` |
| Health route | `apps/api/src/app.ts:134` |
| Usage totals | `apps/api/src/usage.ts:87` |
| Deploy and rollback checklists | `docs/runbooks/deploy.md`, `docs/runbooks/rollback.md` |
| CI on every pull request | `.github/workflows/ci.yml:1` |
