# Logic flow

The order of gates between "the owner says something" and "something happens in the world", and who decides each gate. Serves F-CT-01 to F-CT-05 and F-VF-01 to F-VF-03. Rule: code decides, the model writes words (P5, BR-004).

## Stage 1: from goal to an active version

```mermaid
flowchart TD
  A[Owner states a goal or uploads an SOP] --> B{Enough to build?}
  B -- no --> Q[Decision message: one clarifying question]
  Q --> B
  B -- yes --> C[Builder drafts a version]
  C --> D[Schema check: is it a valid graph?]
  D -- no --> C
  D -- yes --> E[Auditor: own spec, planted defects, tests]
  E -- fail --> F{Rounds used under 3?}
  F -- yes --> C
  F -- no --> G[Decision message: simplify, split or stop]
  E -- pass --> H[Recipe sentence shown in plain words]
  H --> I[Decision message: approve this version?]
  I -- passkey on exact hash --> J[Version frozen and active]
  I -- not now --> K[Stays draft, default: nothing runs]
```

## Stage 2: from trigger to a receipt

```mermaid
flowchart TD
  T[Trigger event] --> D1{Event key new?}
  D1 -- no --> X1[Receipt: duplicate ignored]
  D1 -- yes --> P{Global pause or workflow pause on?}
  P -- yes --> X2[Run held, owner told once]
  P -- no --> S[Next step]
  S --> K{Step kind}
  K -- read or condition --> S2[Code runs it, receipt] --> S
  K -- write --> G1[Gate: tool pin matches?]
  G1 -- no --> X3[Refuse: tool changed, receipt, decision message]
  G1 -- yes --> G2[Gate: Validator passes message?]
  G2 -- no --> X4[Block, receipt]
  G2 -- yes --> G3[Gate: cost gate within limit?]
  G3 -- no --> X5[Hold, decision message: raise limit or skip]
  G3 -- yes --> G4{Autonomy level for this action class}
  G4 -- ask --> HO[Held action, owner inbox]
  G4 -- ask if unusual and usual --> OB
  G4 -- ask if unusual and unusual --> HO
  G4 -- auto digest or auto --> OB[Outbox: undo window]
  HO -- owner approves --> OB
  HO -- owner declines or expires --> X6[Receipt: not sent]
  OB -- window passes --> EX[Operator executes with idempotency key]
  OB -- owner undoes --> X7[Receipt: undone, ladder drops one level]
  EX --> RC[Receipt in ledger]
  RC --> S
  K -- irreversible --> PK[Passkey approval of the exact action] --> G1
```

## Gate order, who decides, what happens on stop

| # | Gate | Decided by | Stops when | Raises decision message | Today |
|---|---|---|---|---|---|
| 1 | Event key | Code | Same event seen before | No (receipt only) | Bill book keyed by month (`packages/crew/src/livetick.ts:100`) |
| 2 | Pause | Code | Owner pause or 3 failures in a row | "Reeve paused itself. Resume?" | Scheduler pause (`apps/api/src/scheduler.ts:75`); owner switch is planned |
| 3 | Version active and approved | Code | Version not approved or retired | "A newer version is waiting for you" | Rulebook approval via passkey (`apps/api/src/app.ts:582`) |
| 4 | Tool pin | Code | Tool description or schema changed since review | "A connected app changed. Review before Reeve uses it?" | Department pinning (`reeve-core/src/departments/pinning.ts:76`) |
| 5 | Validator | Code (rules, no model) | Message breaks tone, promise or privacy rule | Only if the owner asks to override | `packages/crew/src/validator.ts:23` |
| 6 | Cost gate | Code | Estimated rupiah over the contract limit | "This costs more than your limit. Allow once?" | `reeve-core/src/departments/cost-gate.ts:33` |
| 7 | Autonomy level | Code | Level is `ask`, or unusual case at `ask_if_unusual` | The held action card | `packages/crew/src/ladder.ts:8`, `:19` |
| 8 | Approval match | Code | Text hash, contract hash, key or expiry do not match | "This changed after you approved. Approve again?" | `reeve-core/src/departments/action-approval.ts:73`, `:105` |
| 9 | Undo window | Owner, in time | Owner undoes within 10 minutes | Undo button in digest and inbox | `packages/crew/src/outbox.ts:10`, `ladder.ts:31` |
| 10 | Execute once | Code | Key already used | No (receipt "already done") | Approval guard with key (`action-approval.ts:105`) |
| 11 | Receipt | Code | Cannot write ledger: run stops, nothing else is sent | "Reeve could not record this. Paused." | `packages/receipts/src/index.ts:28` |

The model appears in only two places: writing the words of a draft or a plain-language explanation (after gate 4 or in a digest), and reading an inbound message to propose one intent from a closed list. Both outputs go back through code gates before anything happens.

## Earned trust (autonomy ladder)

Levels, lowest to highest: `ask`, `ask_if_unusual`, `auto_digest`, `auto` (`packages/crew/src/ladder.ts:8`). Each action class has a ceiling and a threshold (BR-001, `ladder.ts:19`). One override, complaint or undo drops the class one level (BR-002, `ladder.ts:124`). Moving up is proposed by Reeve as a decision message ("Reminders went out 20 times with no changes. Let Reeve send them without asking?"), never taken silently.

## Improving a workflow

1. Owner or Reeve notices a rule is wrong (a complaint, an override, a failed run).
2. Orchestrator asks the Builder for a new version with 3 test cases that show the change (BR-018, `packages/crew/src/amend.ts:21`).
3. Stage 1 runs again in full. The old version stays active until the new one is approved.

## Today versus target

| Point | Today | Target |
|---|---|---|
| Gates 4 and 8 | Only for departments, in `reeve-core` | For every write step in every workflow |
| Gate 2 owner pause | Missing | One button that stops every run and every trigger (F-CT-04) |
| Ladder on departments | Crew action classes only | Department tools carry a class and use the same ladder |
| Gate 11 stop on ledger failure | Built for the hosted ledger (BL-018): a send waits until its receipt is stored. If the store fails, the run pauses with "Reeve could not record this. Paused.", the action stays held, and nothing is sent. Held actions go out in order once the store works again (`packages/broker/src/write-ahead.ts:65`, `apps/api/src/pg.ts:86`). BL-019 closes the crash window after the send: a send that cannot be repeated stores a `sending` mark first, and a replay of a mark that never reached `done` asks the owner "Was this already sent?" instead of sending again; payment invoices carry an idempotency key instead (`packages/broker/src/write-ahead.ts:81`, `packages/broker/src/generic.ts:171`). Checked with a mocked database only | Same, proved against the real hosted database and with the real network delay |
