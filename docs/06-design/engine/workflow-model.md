# Workflow model

Serves F-WF-02 (graph), F-WF-03 (triggers), F-WF-04 (conditions), F-WF-05 (versions), F-WF-06 (durable runs). Plain version first, then the precise one.

## In plain words

A **workflow** is a recipe the owner can read in one sentence: "When a tenant is 3 days late, Reeve sends a reminder, and asks you before charging a late fee." The owner owns it. It has **versions**. A version is frozen once the owner approves it; changing anything makes a new version that must be checked and approved again. A **run** is one execution of one version, and it always names that version.

## Parts

| Part | What it is | Rule |
|---|---|---|
| Workflow | A named recipe owned by one account | Never edited in place; only gets new versions |
| Version | A frozen graph plus its tests, its audit verdict and its approval | Identified by a content hash; the hash is what the owner's passkey signs |
| Trigger | What starts a run: schedule, incoming message, form, webhook, manual, data change | One workflow has one or more triggers; each trigger dedupes by an event key |
| Step | One unit of work: read data, write data, call a connector tool, ask the owner, wait | Declares its tool mode (`read`, `write`, `irreversible`), approval level and idempotency key fields |
| Condition | A branch on business data (amount, date, customer status) | Pure code on typed fields; the model never decides a branch |
| Wait | Pause until a time or an event (payment arrives, reply arrives, owner answers) | Has a deadline and a default (P2) |
| Ask | Stop and raise a decision message to the owner | Always has a default if unanswered, and an undo |
| Run | One execution; has an ID, a version hash, a trigger event key, a state | Every step leaves a receipt |

Tool modes and approval levels reuse the words already in code: `ToolMode` is `read`, `write`, `irreversible` (`reeve-core/src/departments/contract.ts:20`) and `ApprovalLevel` is `none`, `owner_ask`, `passkey` (`:23`).

## The graph (target)

```mermaid
flowchart TD
  TR[Trigger: tenant is 3 days late] --> RD[Read: bill and tenant record]
  RD --> C{Condition: amount over limit?}
  C -- no --> MSG[Write: send reminder message]
  C -- yes --> ASK[Ask owner: send a stricter reminder?]
  ASK -- yes --> MSG
  ASK -- no or no answer --> END[End: logged, nothing sent]
  MSG --> W[Wait: payment or 2 days]
  W --> F{Paid?}
  F -- yes --> DONE[End: mark paid]
  F -- no --> FEE[Irreversible: late fee, passkey ask]
```

Node kinds: trigger, read, write, irreversible, condition, wait, ask, end. A loop ("for each late tenant") is a bounded map: it has a maximum item count declared in the version, and the Auditor checks that bound.

## Version lifecycle

```mermaid
stateDiagram-v2
  [*] --> Draft: Builder writes
  Draft --> Checked: Auditor passes
  Draft --> Draft: Auditor fails, Builder retries
  Checked --> Approved: owner passkey on exact hash
  Approved --> Active: owner turns on
  Active --> Retired: newer version approved or owner turns off
  Approved --> Retired
  Draft --> Retired: owner drops
```

- Only `Active` versions start runs. A new version never changes a run already in flight; those finish on their own version.
- An approval is for one hash. If one byte changes, the approval no longer matches and the version falls back to `Draft`.
- Changing a business rule inside an SOP needs 3 test cases and the owner's approval (BR-018).

## Run lifecycle

```mermaid
stateDiagram-v2
  [*] --> Queued: trigger accepted, event key new
  Queued --> Running
  Running --> Waiting: wait step
  Waiting --> Running: timer or event
  Running --> AskingOwner: ask step
  AskingOwner --> Running: answer or default
  Running --> Succeeded
  Running --> Failed: retries used up
  Running --> Held: action needs approval the owner has not given
  Running --> Paused: global or workflow pause
  Paused --> Running: owner resumes
  Failed --> [*]
  Succeeded --> [*]
```

A run is a list of step records. After a crash, the runtime reloads the run and continues from the first step with no finished receipt. Finished steps are never run again.

## Retries and idempotency

| Case | Rule |
|---|---|
| Read step fails | Retry with growing waits, up to 3 attempts, then the run fails with a plain reason |
| Write step fails before the tool answered | Retry only if the step has an idempotency key; the key is built from the fields the step declares (for example bill id and month), never from time or a random value |
| Outcome uncertain (tool timed out after sending) | `report_and_stop`: the run holds and the owner gets a decision message "Check whether it went out" (contract field `idempotency.uncertain_outcome`, `reeve-core/src/departments/contract.ts:110`) |
| Irreversible step | Never retried automatically; needs passkey approval bound to the exact action |
| Three failures in a row for one workflow | Workflow pauses itself and tells the owner (BR-019) |
| Same event arrives twice | Dropped by the trigger's event key; a receipt records "duplicate ignored" |

The staging area for actions is the outbox: an action waits there for the undo window (10 minutes today, BR-003, `packages/crew/src/ladder.ts:31`, `packages/crew/src/outbox.ts:10`), and the idempotency key stops a second copy.

## Triggers

| Trigger | Target behaviour | Safety rule | Today |
|---|---|---|---|
| Schedule | A cron-like rule in the owner's time zone; due times are computed, not polled by hand | A missed window runs once on recovery, not once per missed tick | Day-based tick in the API (`apps/api/src/scheduler.ts:78`), WIB bill dates (`packages/crew/src/livetick.ts:79`) |
| Incoming message | A reply from a customer or staff member on a chat app | Text is data; a classifier picks one of a few intents, code acts (BR-004) | Tenant reply classifier, 4 intents, via `app.post("/webhooks/telegram")` (`apps/api/src/app.ts:916`) |
| Form | A web form or sheet row | Fields are typed; extra fields are dropped | Not built |
| Webhook | A signed call from another system | Signature checked, event key deduped, rate limited | Payment rail webhooks (`apps/api/src/app.ts:1157`); no general webhook trigger |
| Manual | The owner presses a button | Same gates as any run | `POST /operations/:id/advance` (`apps/api/src/app.ts:832`) |
| Data change | A record becomes a state ("order paid") | Watches Reeve's own records or a connector read; poll interval declared | Not built |

## Conditions

- Written as typed comparisons on declared fields: number, date, text from a closed list, yes or no.
- Evaluated by code in the runtime. No model call inside a condition (P5).
- The Auditor plants a defect in each condition (wrong comparison, off by one day) and the version tests must catch it (F-VF-01).
- Today the pack declares the nouns, statuses and bounds (`@reeve/core/packs`, F-DP-01) and the rule cards carry thresholds; a general expression grammar is a target (task T-WF-100).

## Today versus target

| Point | Today | Gap |
|---|---|---|
| Graph | Rule cards compile to Python (`packages/builder/src/index.ts:35`) | No graph with branches, waits, asks as data |
| Version freeze | Rulebook revisions via `POST /rulebooks/:id/revisions` (`apps/api/src/app.ts:356`), approval via passkey (`:561`, `:582`) | Approval binds a rulebook, not a content hash of a graph; runs name the rulebook id |
| Durable runs | Run result saved after the job ends (`apps/api/src/app.ts:399`); live ticks hold state in the API process | Single API instance assumption (BL-004); a crash mid-run is not resumed step by step |
| Idempotency | Outbox, bill book keyed by month (`packages/crew/src/livetick.ts:100`), approval guard with key and expiry (`reeve-core/src/departments/action-approval.ts:105`) | One shared mechanism for every write step |
| Wait steps | Only through the scheduler day tick | A real wait step with a deadline and a default |
| Pause | Scheduler pause after 3 failures | Owner global pause (F-CT-04) |
