# Design pack

The full declaration of what Reeve is and does: vision, people, features, business processes, data flows, sequences, agents, connectors and the backlog for each. Hans asked for it on 2026-12-20 (see [product direction](00-product-direction.md)). Code follows this pack; when code and pack disagree, fix one of them in the same PR.

## Read in this order

1. [Product direction](00-product-direction.md): what changed on 2026-12-20 and why.
2. [Vision and mission](vision-and-mission.md).
3. [Stakeholders](stakeholders.md): who uses, pays, approves, checks and is affected.
4. [Principles](principles.md): business-first screens and the decision message every agent uses to ask the owner.
5. [Feature catalogue](features/README.md): every feature, by area.
6. Processes, data flows, sequences, engine, connectors, screens and platform: the folders below.
7. [Backlog index](backlog-index.md): where every backlog lives and how a task moves.
8. [One person, one whole digital business](one-person-business.md): scope, requirements and reasons of KEP-37 to KEP-39.
9. [Delivery method](delivery-method.md): how the pack is built in increments, with an R&D track for open questions (ADR-0007).

## Folders and owners

| Folder | Holds | Owner |
|---|---|---|
| [features/](features/README.md) | Feature catalogue and one detail file per area | Orchestrator (catalogue), area owners (detail) |
| [processes/](processes/README.md) | Business processes from level 1 (largest) to level 4 (smallest) | Worker 2 |
| [dfd/](dfd/README.md) | Data flow diagrams, level 0 to level 2 | Worker 1 |
| [sequence/](sequence/README.md) | One sequence diagram per feature | Worker 1 |
| [engine/](engine/README.md) | Workflow model, agent positions and chain, logic flow, threat model | Worker 1 |
| [connectors/](connectors/README.md) | Connector catalogue and the website builder case | Worker 2 |
| [ux/](ux/experience.md) | Screens, navigation, decision messages, accessibility | Worker 3 |
| `platform/` | Rust foundation, apps for web, desktop and mobile, 3D and creative assets | Worker 3 |
| [delivery/](delivery/increments.md) | Increment plan and coverage report | Worker 3 (plan), Worker 1 (coverage script) |
| [rnd/](rnd/README.md) | Research questions and the R&D backlog | Worker 2 |

The Rust foundation decision is [ADR-0006](../02-architecture/decisions/ADR-0006-rust-foundation.md). Worker 1 is worker-Sonnet, Worker 2 is Worker-Sonnet2, Worker 3 is Worker-6.1Terra (OpenBot worker agents); Worker 4 is Worker-Hydrogen and Worker 5 is Worker-Hydrogen2, both paused since 2026-12-23 (see [owners](delivery-method.md#owners)). Sequence diagrams are split by area: each area owner writes `sequence/<AREA>.md`; Worker 1 owns `sequence/README.md` (conventions and participants).

## ID scheme

Every element has one ID. An ID is **declared once**, as the first cell of a table row. Everywhere else it is only mentioned. `npm run check` (check-design) fails on malformed IDs, duplicate declarations and unknown backlog statuses, and warns on backlog refs that are not declared yet.

| Element | Format | Example | Declared in |
|---|---|---|---|
| Feature | `F-<AREA>-<NN>` | `F-WF-01` | `features/README.md` |
| Business process | `BP-<n>` to `BP-<n>.<n>.<n>.<n>` (level 1 to 4) | `BP-2.1.3` | `processes/` |
| Data flow diagram | `DFD-0`, `DFD-1`, `DFD-2.<n>` | `DFD-2.4` | `dfd/README.md` |
| Sequence diagram | `SEQ-<AREA>-<NN>` | `SEQ-VF-02` | `sequence/README.md` |
| Backlog task | `T-<AREA>-<NNN>` | `T-CN-014` | the area's `*-backlog.md` |
| Connector | `CX-<slug>` (lower case, letters and hyphens) | `CX-google-sheets` | `connectors/README.md`, ranked catalogue (the Rank column stays for ordering only) |
| Decision message | `DM-<NN>` | `DM-07` | the decision message catalogue in `ux/` (feature F-DC-01) |
| Increment | `INC-<n>` | `INC-1` | [delivery method](delivery-method.md) (INC-0, INC-1), then [increment plan](delivery/increments.md) |
| Research question | `RQ-<NNN>` | `RQ-004` | [R&D register](rnd/README.md) |
| Decision message | `D-<NN>` | `D-09` | [R&D backlog](rnd/rnd-backlog.md), draft decision headings (`### D-NN`) |

`CX-` and `DM-` IDs follow the same rule (declared once, mentioned elsewhere), though `check-design` does not validate them yet. `check-design` validates `F-`, `BP-`, `DFD-`, `SEQ-`, `T-`, `INC-`, `RQ-`, and `D-` IDs (including `T-RD` references to `RQ-` IDs).

Areas:

| Code | Area | Plain meaning |
|---|---|---|
| WF | Workflow | Recipes and graphs that describe what runs, when and in what order |
| AG | Agentic | Agents that turn the owner's words into workflows, run them and explain them |
| VF | Verify | The independent Auditor, planted defects, receipts and the ledger |
| CT | Control | Approvals, the autonomy ladder, undo, pause, limits and cost |
| CN | Connectors | Every outside app or service Reeve can read from or act on |
| DP | Department packs | Ready-made departments (finance, marketing, operations, customer service and more) |
| TP | Templates | Starter recipes, and import from other automation tools |
| UX | Experience | Screens on web, desktop and mobile |
| PL | Platform | Runtime, storage, sync, sandbox, deploy, the Rust foundation |
| AS | Assets | Creative output: images, video, 3D, websites |
| DC | Decisions | Decision messages, conversation with the owner, notifications |
| RD | Research | Spikes and research that answer open questions before an increment needs them |

## Backlog statuses

`TODO` → `IN PROGRESS` → `AUDIT` → `DONE`, or `FAILED AUDIT` (back to `IN PROGRESS`). `ON HOLD` only by Hans's decision, with the date in the Notes. A task is `DONE` only when another agent (not its maker) checked it against its "Done when" column.

## How to add something

1. Pick the next free number in the area. Never reuse a retired number; mark it retired instead.
2. Declare it in the right table, then link to it from where it is used.
3. Add at least one backlog task that refers to it.
4. Run `npm run check`.

## Rules for this pack

- English, plain words, no em dashes; diagrams in Mermaid.
- Patterns from outside projects are described in our own words. Code from n8n-io/n8n is not copied (Sustainable Use License); MIT data sources are named with their license where used.
- No secrets, emails, user IDs or real customer data. Use invented examples (a boarding house, a bakery, a tutoring centre).
- Mark open points with `[AWAITING DECISION: ...]` or `[AWAITING DATA: ...]`.
