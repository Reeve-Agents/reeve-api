# DFD level 0 and level 1

Index and drawing rules are in [README.md](README.md). Level 2 is in [level-2.md](level-2.md).

## Level 0: context

DFD-0 shows Reeve as one box. Only data that crosses the boundary is drawn.

```mermaid
flowchart LR
  Owner[Owner]
  Staff[Staff]
  Customer[Customer or supplier]
  Ext[External service]
  Rail[Payment rail]
  Model[Model provider]
  Anchor[Anchor chain]
  Verifier[Public verifier]

  Reeve((Reeve))

  Owner -->|goal, SOP, answers, approval, pause, limits| Reeve
  Owner -->|files, costs, ad spend, what came in| Reeve
  Reeve -->|decision messages, recipe view, digest, run explanations| Owner
  Reeve -->|desk, texts ready to send by hand, results of trials| Owner
  Staff -->|requests, task updates| Reeve
  Reeve -->|tasks, held actions to handle| Staff
  Customer -->|incoming messages, forms, replies| Reeve
  Reeve -->|messages, reminders, receipts| Customer
  Ext -->|events, records, tool results| Reeve
  Reeve -->|tool calls, writes| Ext
  Rail -->|payment events| Reeve
  Reeve -->|payment requests| Rail
  Reeve -->|pseudonymised text| Model
  Model -->|drafts, answers| Reeve
  Reeve -->|Merkle root| Anchor
  Anchor -->|anchor proof| Reeve
  Verifier -->|verification request| Reeve
  Reeve -->|public report, proof| Verifier
```

What the flows mean, in plain words:

| Flow | Plain meaning | Rule |
|---|---|---|
| Goal, SOP, answers | The owner says what to automate, in their own words, and answers questions | P1 |
| Approval | The owner confirms one exact version with a passkey | BR-018, BR-026, P3 |
| Pause, limits | One switch stops everything; limits cap spending | BR-020, BR-022 |
| Pseudonymised text | Names and numbers are replaced before text leaves for the model | BR-014 |
| Merkle root | One fingerprint of many receipts goes to a testnet | BR-010 |
| Public report | A report anyone can check, with names hidden | BR-014 |
| Files, costs, ad spend, what came in | The owner drops a file or types what no file knows | BR-014, "before ads" |
| Texts ready to send by hand | Reeve prepares, the owner sends in the own chat app and says so. The message itself never passes through Reeve, so there is no arrow to the customer for it | "by hand means unknown" |

Business rule numbers are in `docs/01-business/business-rules.md`; the table cites them for orientation and does not change them.

## Level 1: ten processes

DFD-1 opens the box. Eleven data stores are named in the [README](README.md#data-stores). Processes 9 and 10 and the stores D8 to D11 were added for [one person, one whole digital business](../one-person-business.md).

```mermaid
flowchart TB
  Owner[Owner]
  Staff[Staff]
  Customer[Customer or supplier]
  Ext[External service]
  Rail[Payment rail]
  Model[Model provider]
  Anchor[Anchor chain]
  Verifier[Public verifier]

  P1(1 Understand the goal)
  P2(2 Build the workflow)
  P3(3 Check the workflow)
  P4(4 Approve and activate)
  P5(5 Run the workflow)
  P6(6 Act through connectors)
  P7(7 Record and prove)
  P8(8 Tell and ask the owner)
  P9(9 Take in the numbers)
  P10(10 Propose and measure)

  D1[(D1 Workflows)]
  D2[(D2 Business data)]
  D3[(D3 Runs)]
  D4[(D4 Ledger)]
  D5[(D5 Actions)]
  D6[(D6 Accounts)]
  D7[(D7 Usage)]
  D8[(D8 Book)]
  D9[(D9 Trials)]
  D10[(D10 Promises)]
  D11[(D11 Places)]

  Owner -->|goal, SOP, answers| P1
  P1 <-->|text, drafts| Model
  P1 -->|clarified spec| P2
  P1 -->|questions| P8
  P1 -->|business facts| D2
  D2 -->|memory, past answers| P1

  P2 -->|draft version| D1
  P2 <-->|text, drafts| Model
  D2 -->|packs, examples| P2
  P2 -->|draft ready| P3

  D1 -->|draft version| P3
  P3 -->|tests, verdict| D1
  P3 -->|findings| P8
  P3 -->|fix request| P2
  P3 -->|model calls| D7
  P3 -->|verdict receipt| P7

  Owner -->|passkey approval| P4
  D1 -->|checked version| P4
  D6 -->|passkey, role| P4
  P4 -->|active version, ladder level| D1
  P4 -->|approval receipt| P7
  P4 -->|approval request| P8

  Customer -->|messages, forms| P5
  Ext -->|events, records| P5
  D1 -->|active version| P5
  D2 -->|records| P5
  D6 -->|pause switch| P5
  P5 -->|run and step records| D3
  P5 -->|proposed actions| P6
  P5 -->|run done| P7
  P5 -->|stuck, failed| P8

  P6 -->|tool calls, writes| Ext
  Ext -->|tool results| P6
  P6 -->|messages| Customer
  P6 <-->|payment requests, events| Rail
  Owner -->|approve, decline, undo, pause, run now, limits| P6
  D6 -->|pause switch, roles| P6
  D5 -->|held, outbox, approvals| P6
  P6 -->|held actions, outbox items| D5
  P6 -->|results| D3
  P6 -->|usage| D7
  P6 -->|action receipt| P7
  P6 -->|held action to decide| P8

  P7 -->|receipts, roots| D4
  P7 -->|Merkle root| Anchor
  Anchor -->|anchor proof| P7
  D4 -->|entries| P7
  Verifier -->|verification request| P7
  P7 -->|public report, proof| Verifier

  P8 -->|decision messages, digest, explanations| Owner
  Owner -->|answers, questions| P8
  P8 <-->|tasks, replies| Staff
  P8 <-->|text, drafts| Model
  D3 -->|run history| P8
  D4 -->|receipts| P8
  D5 -->|held actions| P8
  P8 -->|answers| D5
  P8 -->|answers| P1
  P8 -->|answers| P4
  P8 -->|model calls| D7

  P4 -->|connected or removed place| D11
  D10 -->|budget, reserves| P6
  P6 -->|reserve, state of a promise| D10
  D11 -->|card, limits, key state| P6
  P6 -->|state of the place| D11

  Owner -->|files, costs, ad spend, what came in| P9
  P9 -->|read request| P6
  P6 -->|records read| P9
  D11 -->|card, last good reading| P9
  P9 -->|last good reading| D11
  D8 -->|rows already read| P9
  P9 -->|money lines| D8
  P9 -->|money that came in| D10
  P9 -->|difference, missing cost, refused file| P8
  P8 -->|answers about numbers| P9
  P9 -->|import receipt| P7

  D8 -->|figures with their mark| P10
  D10 -->|open promises, seats, jobs| P10
  D9 -->|running trials, lessons| P10
  P10 -->|trial, limit, result, lesson| D9
  P10 -->|promise, seat, job| D10
  P10 -->|desk, proposal, result, text by hand| P8
  P8 -->|answers about proposals| P10
  P10 -->|approved change, prepared text| P6
  P10 -->|trial receipt| P7
```

Note: process 5 never writes to outside systems or business data itself. It proposes actions, and process 6 is the only door out. The same holds for 9 and 10: when process 9 wants to read a shop it asks process 6, and when process 10 wants to change something it hands process 6 what the owner approved.

## Process table

| Process | In plain words | Reads | Writes | Main features |
|---|---|---|---|---|
| 1 Understand the goal | Turn a goal or SOP into a clear spec, asking the owner only what code cannot know | D2 | D2 | F-AG-02, F-AG-03, F-AG-06 |
| 2 Build the workflow | Turn the spec into a graph of steps and a version | D1, D2 | D1 | F-AG-01, F-WF-02, F-WF-01 |
| 3 Check the workflow | An independent Auditor writes tests and tries to break it | D1 | D1, D7 | F-VF-01, F-VF-06 |
| 4 Approve and activate | The owner approves the exact version with a passkey and picks an autonomy level; connecting or removing a place is approved here too | D1, D6 | D1, D11 | F-CT-01, F-CT-02, F-WF-05 |
| 5 Run the workflow | A trigger fires, steps run, writes are proposed | D1, D2, D6 | D3 | F-WF-03, F-WF-04, F-WF-06 |
| 6 Act through connectors | Gates decide hold, delay or send; the connector does the work | D5, D6, D10, D11 | D5, D3, D7, D10, D11 | F-CT-03, F-CT-04, F-CT-05, F-CT-07 |
| 7 Record and prove | Every decision becomes a receipt; roots are anchored; reports are public | D4 | D4 | F-VF-03, F-VF-04, F-VF-05, F-VF-07 |
| 8 Tell and ask the owner | Every question, warning and report reaches the owner as a decision message | D3, D4, D5 | D5, D7 | F-AG-03, F-AG-08, F-WF-08, F-DC-01 |
| 9 Take in the numbers | Files, readings of places and typed costs become lines of one book, or are refused with a reason | D8, D11 | D8, D10, D11 | F-CN-19, F-CN-24, F-DP-14, F-DP-15 |
| 10 Propose and measure | Open promises, trips, content and faults become a short desk; one proposal at a time is tried against a limit written before | D8, D9, D10 | D9, D10 | F-DP-14, F-DP-16 to F-DP-22, F-UX-10 |

## Today versus target

| Process | Today | Gap |
|---|---|---|
| 1 | SOP text parsed into rule cards (`packages/builder/src/index.ts:22`); no goal-to-workflow, no clarifying messages | AG-02, AG-03 not built |
| 2 | Compile to code (`packages/builder/src/index.ts:35`) | No graph model; rule cards only |
| 3 | Independent Auditor with planted defects (`packages/auditor/src/index.ts:37`, `:164`) | Test suite per version is partial |
| 4 | Passkey approval of one version (`apps/api/src/app.ts:561`, `:582`) | Department approval is a stub |
| 5 | Operate loop (`packages/pipeline/src/pipeline.ts:92`) and scheduler (`apps/api/src/scheduler.ts:78`) | Only a schedule and chat trigger; no form, webhook or data-change trigger |
| 6 | Ladder, outbox and undo (`packages/crew/src/ladder.ts:8`, `:31`, `packages/crew/src/outbox.ts:10`) | Global pause planned |
| 7 | Receipts and Merkle (`packages/receipts/src/index.ts:28`, `:52`) | Receipts are best effort, not write-ahead (open decision in engine logic flow) |
| 8 | Telegram webhook (`apps/api/src/app.ts:916`); no formal decision message format yet | F-DC-01 owns the format |
| 9 | Supplier bills are read from pasted text (`crates/reeve-app/src/bills.rs`); "paid" is marked by the owner (`who_paid.rs`) | No file is read, there is no book and no card of a place |
| 10 | The daily question who has paid | No promises with an own day, no trials, no desk |
