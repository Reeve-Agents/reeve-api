# Feature catalogue

Every Reeve feature, declared once here. Detail (what the owner sees, rules, processes, sequences, data) lives in one file per area, `features/<AREA>.md`, written by the area owner. Tasks live in `features/<AREA>-backlog.md`.

"Today" is a first pass from the module cards on 2026-12-20; area owners confirm it against code. **Built** means it works in the TypeScript reference system, **Partial** means part of it exists, **Planned** means nothing is built yet.

| Area | Owner of detail and backlog |
|---|---|
| WF, AG, VF, CT | Worker 1 |
| CN, DP, TP | Worker 2 |
| UX, DC | Worker 3 (DC tightening by Worker 1) |
| PL | Worker 2 |
| AS | Worker 1 |

## WF: Workflow

| ID | Feature | Today |
|---|---|---|
| F-WF-01 | Recipe view: every workflow shown as "When X, Reeve does Y, and asks before Z" | Planned |
| F-WF-02 | Workflow graph model: triggers, steps, branches, loops, waits | Planned (rule cards today) |
| F-WF-03 | Triggers: schedule, incoming message, form, webhook, manual, data change | Partial |
| F-WF-04 | Conditions on business data (amount, date, customer status) | Partial |
| F-WF-05 | Versions: an approved version is frozen; each run names its version | Partial |
| F-WF-06 | Durable runs: resume after a crash, retries, no duplicate actions | Partial |
| F-WF-07 | Optional node canvas for advanced users | Planned |
| F-WF-08 | Run history in plain words | Partial |

## AG: Agentic

| ID | Feature | Today |
|---|---|---|
| F-AG-01 | SOP to rule cards and code (Builder) | Built |
| F-AG-02 | Goal to workflow: the owner describes an outcome, an agent proposes a recipe | Planned |
| F-AG-03 | Clarifying questions through decision messages | Planned |
| F-AG-04 | Crew: Operator, Worker, Validator, Ask | Built |
| F-AG-05 | Department agents with contracts (ADR-0004) | Planned |
| F-AG-06 | Business memory the owner can see and correct | Planned |
| F-AG-07 | Model routing and cost control: code decides, the model writes words | Built |
| F-AG-08 | Explain any run or decision in plain words | Partial |

## VF: Verify

| ID | Feature | Today |
|---|---|---|
| F-VF-01 | Independent Auditor with planted defects | Built |
| F-VF-02 | Message Validator before anything is sent | Built |
| F-VF-03 | Hash-chained receipt ledger | Built |
| F-VF-04 | Merkle root anchored on a testnet | Built |
| F-VF-05 | Public report anyone can verify | Built |
| F-VF-06 | Test suite per workflow version, rerun on every change | Partial |
| F-VF-07 | Pseudonyms before text leaves Reeve | Built |

## CT: Control

| ID | Feature | Today |
|---|---|---|
| F-CT-01 | Passkey approval of an exact version | Built |
| F-CT-02 | Autonomy ladder per action class | Built |
| F-CT-03 | Outbox with an undo window | Built |
| F-CT-04 | Global pause button | Planned |
| F-CT-05 | Spend limits and cost meter | Partial |
| F-CT-06 | Staff roles and permissions | Planned |
| F-CT-07 | Held actions inbox for the owner | Partial (DECISION #3) |

## CN: Connectors

| ID | Feature | Today |
|---|---|---|
| F-CN-01 | Connector framework: narrow actions, consent, credentials vault, rate limits | Partial |
| F-CN-02 | Chat apps (Telegram, WhatsApp) | Partial |
| F-CN-03 | Email and calendar | Partial |
| F-CN-04 | Spreadsheets and documents | Partial |
| F-CN-05 | Payment rails in test mode (Stripe, Xendit, mock) | Partial |
| F-CN-06 | Social media and marketplaces | Planned |
| F-CN-07 | Accounting and inventory | Planned |
| F-CN-08 | Website building and hosting | Planned |
| F-CN-09 | MCP bridge: any MCP server as a connector | Partial (`McpConnector` exists in reeve-connectors; pinning and review not built) |
| F-CN-10 | Agent-built HTTP connector, audited before use | Planned |
| F-CN-11 | Connector health: expiry warnings, reconnect in plain words | Partial |
| F-CN-12 | Inbound events gateway: forms, webhooks and incoming messages start runs | Partial |
| F-CN-13 | Files and storage (drive, cloud folders) | Partial |
| F-CN-14 | Databases and no-code tables | Planned |
| F-CN-15 | CRM, forms and bookings | Planned |
| F-CN-16 | Team chat and task tools | Planned |
| F-CN-17 | Connector request and demand tracker | Planned |
| F-CN-18 | Shipping and delivery | Planned |

## DP: Department packs

| ID | Feature | Today |
|---|---|---|
| F-DP-01 | Pack format: nouns, statuses, card types, bounds | Built |
| F-DP-02 | Finance: bills, reminders, late fees, installments | Built |
| F-DP-03 | Marketing: content loop, draft, approve, then publish | Partial (loop and checks exist in reeve-core; real publishing is not built, T-DP-027) |
| F-DP-04 | Customer service: answer prospects and customers | Partial |
| F-DP-05 | Operations: stock, orders, suppliers | Partial (minimarket pack: stock and expiry) |
| F-DP-06 | Audit department: scheduled self-checks | Partial (planted-defect audit and ledger report exist; no schedule) |
| F-DP-07 | Daily digest across departments | Built |
| F-DP-08 | People: staff schedules, leave, pay drafts | Partial (BR-030; drafts exist, real sending is not built, T-DP-028) |
| F-DP-09 | Sales: leads, quotes, follow-ups | Planned |
| F-DP-10 | Compliance and records: licences, contracts, deadlines | Planned |
| F-DP-11 | Web presence: website and listings kept current | Planned |
| F-DP-12 | Strategy and reports: goals, weekly review, what to automate next | Partial |
| F-DP-13 | Pack builder: the owner or an agent defines a new department | Planned |

## TP: Templates

| ID | Feature | Today |
|---|---|---|
| F-TP-01 | Template gallery by business type | Planned |
| F-TP-02 | Import workflow files from other automation tools | Planned |
| F-TP-03 | Share a recipe as a template, without data | Planned |
| F-TP-04 | Rank templates by real use | Planned |
| F-TP-05 | Template safety review before a template is listed | Planned |
| F-TP-06 | Template localisation: language, currency, local apps | Planned |
| F-TP-07 | Template update notices for owners who use it | Planned |

## UX: Experience

| ID | Feature | Today |
|---|---|---|
| F-UX-01 | Home: today's decisions, money in and out, what agents did | Partial |
| F-UX-02 | Recipe editor in plain words | Planned |
| F-UX-03 | Decision inbox | Planned |
| F-UX-04 | Desktop app, Rust native | Planned |
| F-UX-05 | Mobile app, Rust native where possible | Planned |
| F-UX-06 | Web app | Built (TypeScript) |
| F-UX-07 | Indonesian and English on every owner screen | Partial |
| F-UX-08 | Accessibility: large text, simple words, low-end devices | Planned |
| F-UX-09 | Guided first setup | Partial |

## PL: Platform

| ID | Feature | Today |
|---|---|---|
| F-PL-01 | Rust server foundation (ADR-0006) | Planned |
| F-PL-02 | Storage: Postgres, `reeve_` tables, migrations with rollback | Partial |
| F-PL-03 | Sandbox for generated code | Built |
| F-PL-04 | Job runner and scheduler | Partial |
| F-PL-05 | Sync between desktop, mobile and server, works offline | Planned |
| F-PL-06 | Credentials vault for connectors | Partial |
| F-PL-07 | Observability: run logs, cost, health | Partial |
| F-PL-08 | Deploy, backup and restore | Partial |

## AS: Assets

| ID | Feature | Today |
|---|---|---|
| F-AS-01 | Images for posts and listings | Planned |
| F-AS-02 | Short videos for social posts | Planned |
| F-AS-03 | 3D product models (Rust, glTF): view, turn, export | Planned |
| F-AS-04 | Website generation and publishing | Planned |
| F-AS-05 | Brand kit (logo, colours, tone) used by every asset feature | Planned |

## DC: Decisions

| ID | Feature | Today |
|---|---|---|
| F-DC-01 | Decision message format (see principle P2) | Planned |
| F-DC-02 | Decision messages on the owner's chat app, with buttons | Planned |
| F-DC-03 | "Explain first" on every decision | Planned |
| F-DC-04 | Defaults and deadlines for unanswered decisions | Planned |
| F-DC-05 | Ask Reeve: conversation about the business | Built |
| F-DC-06 | Notification and digest preferences | Planned |
