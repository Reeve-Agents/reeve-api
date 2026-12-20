# INC-1b backlog: Run and watch automations (BP-13.1, BP-13.2, BP-13.5)

Build tasks for level 2 processes `BP-13.1`, `BP-13.2`, and `BP-13.5` inside [INC-1](../delivery-method.md#increments) ("first trustworthy recipe": a boarding house owner asks to remind tenants three days before rent is due, sees the recipe in plain words, approves it with a passkey, and it runs on schedule with proof in the hash-chained ledger).

Process definitions live in [L1-13-run-and-watch-automations.md](../processes/L1-13-run-and-watch-automations.md). Table format follows [backlog-index.md](../backlog-index.md). Task numbers stay in `850` to `899` per area. Every build task runs on the Rust core ([ADR-0006](../../02-architecture/decisions/ADR-0006-rust-foundation.md)), uses mock connectors only, and uses schedule triggers only (`F-WF-03`). Model calls in tests are mocked and clocks are fake clocks.

## INC-1 flow across BP-13.1, BP-13.2, and BP-13.5

```mermaid
flowchart LR
  S[WIB schedule tick] --> M[BP-13.1 Match active approved version]
  M --> G[BP-13.1 Dedupe slot and check pause]
  G --> V[Message Validator check]
  V --> Q[BP-13.2 Queue in outbox with key]
  Q --> W[BP-13.2 10-min undo window or owner confirm]
  W --> X[BP-13.2 Send once via mock connector]
  X --> L[BP-13.5 Pseudonymise and chain receipt]
```

## BP-13.1 Start a run

Covers `BP-13.1.1` (pick the version to run) and `BP-13.1.2` (start on a schedule).

**Scope boundary and missing L4 steps (not edited in the BP file):**
- `BP-13.1.3` (`BP-13.1.3.1`, `BP-13.1.3.2`, incoming message or form via `F-CN-12`) is deferred beyond INC-1 because INC-1 is schedule trigger only.
- Missing L4 step under `BP-13.1.1`: verify the exact passkey-approved version hash immediately before running (`F-WF-05`, `F-CT-01`), refusing any draft or mismatched hash.
- Missing L4 step under `BP-13.1.2`: compute `H-3` (three days before due date) in `Asia/Jakarta` (WIB) across 28/29/30/31-day months, enforce `08:00 WIB` quiet hours (`BR-005`), handle missed windows after an outage with at most one catch-up decision (`F-WF-03`), and pause after 3 consecutive tick failures (`BR-019`).
- Missing L4 step under `BP-13.1.1`: write a plain-words run history line (`F-WF-08`) for every started, skipped, or failed scheduled run.
- Open note (`needs RQ`): confirm whether INC-1's boarding-house rent reminder uses a configurable `days_before_due` rule field (`H-3`) alongside `BR-005` (`H+3` and `H+10` overdue reminders), and confirm the minimal pause flag contract while full `F-CT-04` UI waits for a later increment.
- Answered 2026-12-20 (D-15, D-16, Hans): the `days_before_due` field exists, 3 by default and changeable by the owner, for every due-date reminder and not only rent; the owner approves each of the first 20 runs. The pause flag contract is still open.

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-WF-850 | BP-13.1.1.1 | Match schedule tick events to active scheduled workflows in the Rust runtime (`F-WF-03` schedule-only slice) | Acceptance: 5 schedule fixtures (active boarding-house reminder, retired version, draft recipe, non-schedule trigger, unknown ID) run through the matcher; only the active recipe starts, and the other 4 write parked/ignored receipts. Auditor check: planted defects matching a draft or retired version are caught (`100%` catch rate) and fail the suite. | F-WF-03, F-PL-01, SEQ-WF-03, DFD-2.5 | Unassigned | TODO |
| T-WF-851 | BP-13.1.1.2 | Enforce approved version hash verification and fail-closed pause guard before any run starts (`F-WF-05`, `F-CT-01`, `F-DC-01`) | Acceptance: altering 1 byte of a version or setting the pause flag starts `0` runs, writes 1 refused/skipped receipt, and raises 1 P2 `"Resume paused automations?"` message with question under 20 words, 2 to 4 options, 1 recommendation, impact, risk, cost, Explain first, safe default, and undo. Auditor check: Auditor plants a hash-bypass defect and a missing-P2-field defect; both fail the check. | F-WF-05, F-CT-01, F-DC-01, SEQ-WF-05 | Unassigned | TODO |
| T-PL-850 | BP-13.1.2.1 | Register WIB schedules bound to the approved version hash and compute `H-3` due dates cleanly across month-end and leap years at or after `08:00 WIB` (`F-PL-04`) | Acceptance: passkey approval registers a schedule tied to that version hash in `Asia/Jakarta`; fake-clock tests across Jan 31, Feb 28/29, Apr 30, and Dec 1 fire on the exact `H-3` WIB day at or after `08:00 WIB` and `0` times before `08:00 WIB`. Auditor check: Auditor plants off-by-one-day, UTC-instead-of-WIB, and pre-`08:00` defects; all are caught and match TypeScript outputs. | F-PL-04, F-WF-03, F-WF-05, SEQ-PL-04 | Unassigned | TODO |
| T-PL-851 | BP-13.1.2.2 | Dedupe repeat schedule ticks and concurrent scheduler instances with a deterministic `(workflow_id, version_hash, wib_date_slot)` lock key (`F-PL-04`, `F-WF-06`) | Acceptance: two sequential or concurrent ticks on the same WIB slot across two Rust scheduler instances start `1` run, write `1` `"duplicate ignored"` receipt, and stage `0` duplicate actions. Auditor check: Auditor concurrency test fails if mock run count exceeds `1` or the duplicate receipt is missing. | F-PL-04, F-WF-06, SEQ-WF-03, SEQ-PL-04 | Unassigned | TODO |
| T-WF-852 | BP-13.1.2 | Handle missed schedule windows after downtime (max 1 catch-up ask) and pause after 3 consecutive tick failures (`BR-019`, `F-WF-03`, `F-PL-04`) | Acceptance: after a simulated 3-day outage, recovery creates `0` automatic backdated runs and raises 1 P2 decision message recommending skip for stale reminders (default skip); 3 consecutive failed ticks pause the schedule and emit 1 P2 retry/keep-stopped message. Auditor check: Auditor outage and 3-failure planted-defect suite passes on Rust with the same verdict as TypeScript. | F-WF-03, F-PL-04, F-DC-01, SEQ-WF-03, SEQ-PL-04 | Unassigned | TODO |
| T-WF-853 | BP-13.1.1 | Write a plain-words run history line (`F-WF-08`) for every started, skipped, or failed scheduled run (`F-PL-01`) | Acceptance: 10 recorded runs (sent, skipped, paused, failed) each produce one plain-words summary (e.g., `"Monday 08:00: reminded 3 tenants, 1 skipped, 0 problems"`) with a receipt link; a scan finds none of `node`, `webhook`, `JSON`, `token`, `API`, `deploy`, or stack traces. Auditor check: Auditor wording lint and TypeScript parity check pass on all 10 runs. | F-WF-08, F-PL-01, SEQ-WF-08 | Unassigned | TODO |

## BP-13.2 Send through the outbox

Covers `BP-13.2.1` (queue each outgoing action), `BP-13.2.2` (wait out the undo window), and `BP-13.2.3` (send once and confirm).

**Scope boundary and missing L4 steps (not edited in the BP file):**
- `F-CT-02` (full 20/50 clean-run promotion UI), `F-UX-01` (full home screen), `F-DC-04` (24-hour held sweep UI), and live connectors (`F-CN-01` vault/OAuth) are outside INC-1's feature list; INC-1 uses mock connectors, `F-CT-03`, and `F-DC-01` decision payloads.
- Missing L4 step under `BP-13.2.1`: require an `F-VF-02` Message Validator pass before any reminder may enter the outbox (`BR-012`).
- Missing L4 step under `BP-13.2.3`: recover `pending` or `sending` outbox items across process restarts without resending `unknown` outcomes (`F-WF-06`, `SEQ-WF-06`).
- Missing L4 step under `BP-13.2.3`: run the TypeScript Auditor outbox/undo suites against the Rust implementation (`F-PL-01`).
- Open note (`needs RQ`): confirm whether passkey approval of the INC-1 scheduled recipe allows reminders to enter the 10-minute undo outbox directly, or whether the first 20 runs require per-action `"Approve this action"` (`BR-001`).

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-CT-850 | BP-13.2.1.1 | Stage validated reminders in the Rust outbox with a deterministic idempotency key from declared fields `(workflow_id, version_hash, tenant_alias, action_class, due_slot)` (`F-CT-03`, `F-VF-02`) | Acceptance: queueing the same validated reminder twice inserts `1` outbox entry and ignores the duplicate; queueing an unvalidated draft or a key containing timestamps/random bytes is rejected by unit tests and static lint. Auditor check: Auditor plants duplicate-queue, random-key, and unvalidated-draft defects; all are caught and behaviour matches TypeScript `outbox.ts`. | F-CT-03, F-VF-02, F-WF-06, T-WF-104, DFD-2.6 | Unassigned | TODO |
| T-CT-851 | BP-13.2.1.2 | Gate outbox-bound reminders on action policy (`ask` vs `auto` with 10-minute undo) and emit a P2 `"Approve this action?"` decision message (`F-DC-01`) when confirmation is needed | Acceptance: an action at `"ask"` never enters the auto-send countdown and emits 1 P2 card (`F-DC-01`) with 2 to 4 options, 1 recommendation, plain impact/risk/cost (`Rp0` for mock), Explain first, default do-not-send, and undo; release happens only after owner confirmation. Auditor check: Auditor tests `"ask"` bypass and invalid P2 cards (including Explain first marked recommended); all fail the check. | F-CT-03, F-CT-01, F-DC-01, SEQ-CT-03, DFD-2.6 | Unassigned | TODO |
| T-DC-850 | BP-13.2.2.1 | Expose the staged outbox reminder during the 10-minute undo window (`BR-003`) as a P2 decision payload (`F-DC-01`) with recipient alias, plain text, countdown, and Undo option | Acceptance: staging a reminder opens a 10-minute window (fake clock); the payload contains plain business words (no raw IDs or technical terms), remaining minutes, cost `Rp0`, default `"send when window closes"`, `"Undo"`, and `"Explain first"`. Auditor check: Auditor P2 linter and fake-clock check verify countdown visibility at `09:59` and closure at `10:00`. | F-CT-03, F-DC-01, SEQ-CT-03 | Unassigned | TODO |
| T-CT-852 | BP-13.2.2.2 | Cancel a staged reminder within the 10-minute window, write an `"undone"` receipt, drop the class level by 1 (`BR-002`), and refuse undo after expiry (`F-CT-03`, `F-VF-03`) | Acceptance: undo at `09:59` marks the item cancelled, keeps mock connector sends at `0`, appends 1 `"undone"` receipt, and drops the action class one level; undo at `10:01` returns a plain refusal and leaves the item sent. Auditor check: Auditor boundary tests at `T-1s` and `T+1s` pass and match TypeScript `outbox.ts`. | F-CT-03, F-VF-03, SEQ-CT-03 | Unassigned | TODO |
| T-CN-850 | BP-13.2.3.1 | Dispatch due outbox reminders once after the 10-minute window closes through a narrow Rust mock connector trait with the idempotency key (`F-CT-03`, `F-PL-01`) | Acceptance: when the window ends with no undo, the mock connector receives the exact validated message once with its idempotency key; real external network calls stay disabled (`0` outbound sockets). Auditor check: Auditor verifies mock call count equals `1` per due tenant and catches any missing key or unexpected tool call. | F-CT-03, F-PL-01, SEQ-CT-03, DFD-2.6 | Unassigned | TODO |
| T-WF-854 | BP-13.2.3.2 | Record `sent`, `failed`, or `unknown` status, recover across restarts without double-sending, and hold `unknown` outcomes with a P2 check card (`F-CT-03`, `F-WF-06`, `F-DC-01`) | Acceptance: `sent` writes 1 send receipt; `failed` retries safely without duplicating finished sends; a post-send timeout (`unknown`) executes `0` automatic resends and raises 1 P2 `"Not sure the reminder went out. Check before retrying?"` card (default hold); restarting mid-sweep never double-sends. Auditor check: Auditor crash-and-timeout fault injection confirms `mockCalls <= 1` for every `unknown` or restarted item. | F-CT-03, F-WF-06, F-DC-01, SEQ-WF-06, DFD-2.6 | Unassigned | TODO |
| T-PL-852 | BP-13.2.3 | Run the TypeScript Auditor outbox and undo suites against the Rust outbox and mock connector (`ADR-0006` parity gate, `F-PL-01`, `F-VF-01`) | Acceptance: a parity harness runs the shared TypeScript outbox, undo, and crash fixture suite against both TypeScript and Rust; verdicts, receipts, and refusal reasons match on `100%` of cases. Auditor check: Auditor parity gate exits `0` only when every suite passes on Rust. | F-PL-01, F-CT-03, F-VF-01, SEQ-PL-01 | Unassigned | TODO |

## BP-13.5 Record proof

Covers `BP-13.5.1` (write a receipt for every action).

**Scope boundary and missing L4 steps (not edited in the BP file):**
- `BP-13.5.2` (`BP-13.5.2.1`, `BP-13.5.2.2`, testnet anchoring via `F-VF-04`) and `BP-13.5.3` (`BP-13.5.3.1`, `BP-13.5.3.2`, public share links via `F-VF-05`) are outside INC-1's feature list in [delivery-method.md](../delivery-method.md) and deferred beyond INC-1.
- Missing L4 step under `BP-13.5.1`: verify the local receipt chain offline in Rust and cross-verify against the TypeScript `packages/receipts` verifier (`F-VF-03`, `F-PL-01`) so INC-1's ledger proof exit criterion is testable without `F-VF-05`.
- Missing L4 step under `BP-13.5.1`: fail closed (hold/stop outgoing dispatch) if writing the receipt to the ledger fails (`F-VF-03`).
- Open note (`needs RQ`): confirm write-ahead vs best-effort receipt policy (also `[AWAITING DECISION]` in [logic-flow.md](../engine/logic-flow.md); `T-VF-851` defaults to fail-closed until answered).
- Open note (`needs RQ`): confirm whether INC-1 exit criteria need a local daily Merkle root calculation (`BP-13.5.2.1` offline check only) or defer all of `BP-13.5.2` to INC-2.

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-VF-850 | BP-13.5.1.1 | Build canonical pseudonymised receipts in Rust for every INC-1 lifecycle event (audit verdict, passkey approval, schedule start/skip, validator check, outbox stage/undo, mock send/failure) (`F-VF-03`) | Acceptance: running the INC-1 boarding-house scenario writes receipts for every step; scanning all receipt fields finds `0` real tenant names, phone numbers, or emails, while stable aliases and hashes match the TypeScript receipt schema. Auditor check: Auditor privacy-leak suite (10 planted PII strings across receipts) catches `10/10` leaks and blocks any receipt with raw PII. | F-VF-03, SEQ-VF-03, SEQ-VF-07, DFD-2.7 | Unassigned | IN PROGRESS |
| T-VF-851 | BP-13.5.1.2 | Append receipts to the SHA-256 hash-chained ledger in Rust and halt outgoing sends when ledger persistence fails (`F-VF-03`, `F-DC-01`) | Acceptance: 10 sequential receipts link `prev_hash` to the prior receipt hash; forcing a ledger write failure before mock dispatch produces `0` mock sends and raises 1 P2 pause/alert card (`F-DC-01`). Auditor check: Auditor tamper test (1-byte edit in receipt 3) detects the break at receipt 3, and write-failure fault injection confirms `0` unrecorded sends. | F-VF-03, F-DC-01, SEQ-VF-03, DFD-2.7 | Unassigned | IN PROGRESS |
| T-VF-852 | BP-13.5.1 | Cross-verify Rust-generated receipt chains using both the Rust verifier and the TypeScript `packages/receipts` verifier (`F-VF-03`, `F-PL-01`) | Acceptance: a 20-receipt INC-1 chain generated by Rust passes both verifiers (`exit 0`); mutating any field or swapping 2 receipts fails both verifiers naming the first bad sequence number. Auditor check: Auditor parity suite confirms byte-for-byte hash equivalence between Rust and TypeScript on 10 fixture chains. | F-VF-03, F-PL-01, SEQ-PL-01, SEQ-VF-03 | Unassigned | IN PROGRESS |
