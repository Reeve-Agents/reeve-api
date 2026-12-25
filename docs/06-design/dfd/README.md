# Data flow diagrams

How data moves through Reeve: who gives it, which process uses it, where it rests, who gets it. Three levels: DFD-0 (the whole system as one box), DFD-1 (ten main processes), level-2 diagram (DFD-2.1 to DFD-2.10, each main process opened up). Mermaid flowcharts. Written 2026-12-20, processes 9 and 10 added 2026-12-25; nothing here changes code.

## Index

Every diagram ID is declared once, in the first column below.

| ID | Diagram | Parent | Where | Serves |
|---|---|---|---|---|
| DFD-0 | Context: Reeve and the people and systems around it | none | [level-0-1.md](level-0-1.md) | all features |
| DFD-1 | Ten main processes and eleven data stores | DFD-0 | [level-0-1.md](level-0-1.md) | all features |
| DFD-2.1 | Understand the goal | DFD-1, process 1 | [level-2.md](level-2.md) | F-AG-02, F-AG-03, F-AG-06 |
| DFD-2.2 | Build the workflow | DFD-1, process 2 | [level-2.md](level-2.md) | F-AG-01, F-WF-02 |
| DFD-2.3 | Check the workflow | DFD-1, process 3 | [level-2.md](level-2.md) | F-VF-01, F-VF-06 |
| DFD-2.4 | Approve and activate | DFD-1, process 4 | [level-2.md](level-2.md) | F-CT-01, F-WF-05 |
| DFD-2.5 | Run the workflow | DFD-1, process 5 | [level-2.md](level-2.md) | F-WF-03, F-WF-04, F-WF-06 |
| DFD-2.6 | Act through connectors | DFD-1, process 6 | [level-2.md](level-2.md) | F-CT-02, F-CT-03, F-CT-04, F-CT-05 |
| DFD-2.7 | Record and prove | DFD-1, process 7 | [level-2.md](level-2.md) | F-VF-03, F-VF-04, F-VF-05 |
| DFD-2.8 | Tell and ask the owner | DFD-1, process 8 | [level-2.md](level-2.md) | F-AG-03, F-AG-08, F-WF-08 |
| DFD-2.9 | Take in the numbers | DFD-1, process 9 | [level-2.md](level-2.md) | F-CN-19, F-CN-24, F-DP-15 |
| DFD-2.10 | Propose and measure | DFD-1, process 10 | [level-2.md](level-2.md) | F-DP-14, F-DP-16 to F-DP-22, F-UX-10 |

Each DFD-1 process has exactly one level-2 diagram, with the same number. Tasks are in [dfd-backlog.md](dfd-backlog.md).

## Drawing rules

- Rectangles are outside parties (owner, customer, other systems). Rounded boxes are processes. Cylinders are data stores.
- Data only flows between a process and something else; never store to store, never party to store.
- Every arrow is named with the data, not the action ("bill reminder text", not "send").
- Step numbers inside a level-2 diagram start with the parent number (process 3 has 3.1, 3.2, and so on). These are labels, not IDs.
- Every flow that crosses the Reeve boundary appears in DFD-0, DFD-1 and the level-2 diagram that owns it, with the same name. The balance table below is how that is checked.
- A model provider is drawn as an outside party. Only pseudonymised text goes there (BR-014).

## Outside parties

| Party | Who | Stakeholder |
|---|---|---|
| Owner | The business owner who sets goals and approves | SH-01 |
| Staff | People the owner lets help, with limited rights | SH-02 |
| Customer | Tenant, buyer, student, anyone the business serves; also suppliers and a helper hired for one job | SH-03, SH-04, SH-14 |
| External service | Chat apps, email, sheets, social media, shops, any connected app, reached through a connector | SH-08, SH-15 |
| Payment rail | Stripe, Xendit or mock, test mode only (BR-009) | SH-09 |
| Model provider | Language model service that writes words and reads messages | none (supplier) |
| Anchor chain | Testnet that stores a Merkle root (BR-010) | none (supplier) |
| Public verifier | Anyone checking a report | SH-10 |

## Data stores

| Store | Holds | Today |
|---|---|---|
| D1 Workflows | Workflows, versions, tests, verdicts, approvals | Rulebooks in the API store (`apps/api/src/store.ts:88`) |
| D2 Business data | Records (tenants, bills, orders), business memory, packs | Datasets (`apps/api/src/app.ts:198`) |
| D3 Runs | Run and step records, trigger event keys | Runs and operations (`apps/api/src/store.ts:89`, `:91`) |
| D4 Ledger | Hash-chained receipts, Merkle roots, anchor entries | `packages/receipts/src/index.ts:97` |
| D5 Actions | Outbox, held actions, approvals, undo state | `packages/crew/src/outbox.ts:10`, held routes `apps/api/src/app.ts:1107` |
| D6 Accounts | Owner and staff accounts, passkeys, roles, share links, pause switch | `apps/api/src/accounts.ts:15`, passkeys `apps/api/src/store.ts:96` |
| D7 Usage | Model calls, rupiah cost, caps | `apps/api/src/usage.ts`, `apps/api/src/store.ts:98` |
| D8 Book | Money lines with their origin, things sold, costs, ad spend | Not built; supplier bills in `crates/reeve-app/src/bills.rs` are the nearest |
| D9 Trials | Proposals, limits, results, lessons | Not built |
| D10 Promises | Who owes what, seats and deposits, jobs, budgets and reserves | A day of the month and an amount for each person in `crates/reeve-app` |
| D11 Places | Cards of places, state, last good reading (keys stay in the vault, F-PL-06) | Not built; consent and pins in `crates/reeve-connectors` |

## Balance check

Every flow that crosses the boundary in DFD-0 must be one of the ten processes' external flows in DFD-1, and each of those must appear in its level-2 diagram.

| DFD-0 flow | Direction | DFD-1 process | Level-2 diagram |
|---|---|---|---|
| Goal, SOP, answers | Owner to Reeve | 1 | DFD-2.1 |
| Passkey approval | Owner to Reeve | 4 | DFD-2.4 |
| Approve or decline held actions, undo, pause, resume, run now, limits | Owner to Reeve | 6 | DFD-2.6 |
| Questions to Ask | Owner to Reeve | 8 | DFD-2.8 |
| Decision messages, recipe view, digest, answers | Reeve to Owner | 8 | DFD-2.8 |
| Staff requests and tasks | Staff both ways | 8 | DFD-2.8 |
| Incoming messages, forms, events | Customer or External service to Reeve | 5 | DFD-2.5 |
| Messages and requests to customers | Reeve to Customer | 6 | DFD-2.6 |
| Tool calls and results | Reeve to External service and back | 6 | DFD-2.6 |
| Payment requests, payment events | Reeve to rail and back | 6 | DFD-2.6 |
| Text for the model, model replies | Reeve to Model provider and back | 1, 2, 3, 8 | DFD-2.1, DFD-2.2, DFD-2.3, DFD-2.8 |
| Merkle root transaction, anchor proof | Reeve to Anchor chain and back | 7 | DFD-2.7 |
| Public report, verification request | Reeve to Public verifier and back | 7 | DFD-2.7 |
| Files, costs, ad spend, what came in | Owner to Reeve | 9 | DFD-2.9 |
| Desk, texts ready to send by hand, results of trials | Reeve to Owner | 10 writes them, 8 is the only door to the owner | DFD-2.10, DFD-2.8 |

If a flow is added to one level, the other two levels and this table change in the same PR.

## Source model

The diagrams are the source of truth for data flow; the tables above them restate the same flows in words. When a level-2 diagram changes, the DFD-1 and DFD-0 flows it touches change in the same commit.
