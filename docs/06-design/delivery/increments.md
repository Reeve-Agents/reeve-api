# Increment plan

INC-0 and INC-1 remain exactly as declared in the [delivery method](../delivery-method.md). INC-0 is the research spike; INC-1 is the first trustworthy recipe. The entries below extend, rather than redefine, their scope.

All examples are invented. Every slice uses English and Indonesian owner screens, with owner choice, and P2 messages. Rust migration retains the TypeScript reference until the same Auditor suites pass. No automatic money action is implied by a clean-run count: applicable owner approval and payment restrictions still apply. Dates after INC-1 are [AWAITING DATA: review and Hult completion]; all following increments are after the development pause starting 2027-01-10.

| ID | Name | Business goal |
|---|---|---|
| INC-2 | Safe daily view | See held work and stop unsafe activity |
| INC-3 | Safe connected reminders | Connect a chat channel and manage reminders with measured trust |
| INC-4 | Customer requests and orders | Keep customer questions and orders organised |
| INC-5 | Money and people drafts | Review a bill or staff pay draft with clear controls |
| INC-6 | Creative drafts and presence | Prepare a checked business post or product view |
| INC-7 | Installed apps and offline drafts | Use Reeve on phone and desktop with clear offline status |
| INC-8 | Reusable recipes and broader tools | Reuse safe recipes and connect more business tools |
| INC-9 | Public proof | Let an owner share independently checkable proof |
| INC-10 | Money that has not come in | Know who owes, write with one press, and see what came in |
| INC-11 | Honest numbers from files | See what each thing really earns, and how sure that is |
| INC-12 | Propose and measure | Try one change, check it, keep it or go back; trips, brands and calls by hand |
| INC-13 | Own places, reading | Shops, web shop and social accounts are read without downloading files |
| INC-14 | Do what was approved in a place | An approved change happens once in the place, behind a brake |
| INC-15 | Help from people within a budget | Give a job to a person without going over the budget |
| INC-16 | Outside sources | Ask search, news and official figures, one source at a time |

INC-10 to INC-16 build [one person, one whole digital business](../one-person-business.md) (KEP-37 to KEP-39, steps OPC-0 to OPC-5 and the outside sources). Their order is by gate, not by number: INC-10 needs nothing of INC-6 to INC-9 and may come before them.

## INC-2: Safe daily view

[Plan](INC-2-plan.md) and [backlog](INC-2-backlog.md).

- **Owner example:** A boarding house owner sees a held reminder and pauses further work.
- **Scope:** F-WF-06, F-AG-07, F-VF-06, F-VF-07, F-CT-04, F-CT-05, F-CT-07, F-UX-01, F-UX-03, F-UX-06, F-UX-07, F-UX-08, F-PL-02, F-PL-03, F-PL-07, F-PL-08, F-DC-03, F-DC-04; BP-1, BP-1.3, BP-1.5, BP-8, BP-8.3, BP-8.5, BP-13, BP-13.3, BP-13.4, BP-16, BP-16.2.
- **Exit criteria:** A held action expires after 24 hours; owner or manager pause stops further calls; restore and failure states are visible.
- **Auditor suites:** pause, expiry, privacy, spend cap, recovery and planted-defect suites. Each suite uses independent checks and planted defects; none may survive.
- **Depends on:** INC-1.
- **Size:** L, a planning estimate, not measured effort.
- **Target window:** after Hult; [AWAITING DATA: dates set at INC-1 review].

## INC-3: Safe connected reminders

[Plan](INC-3-plan.md) and [backlog](INC-3-backlog.md).

- **Owner example:** A boarding house owner reviews a reminder before a mock chat or email delivery.
- **Scope:** F-WF-02, F-WF-04, F-AG-02, F-AG-03, F-AG-04, F-AG-08, F-CT-02, F-CN-01, F-CN-02, F-CN-03, F-CN-11, F-CN-12, F-DP-01, F-DP-02, F-DP-06, F-DP-07, F-UX-02, F-UX-09, F-PL-06, F-DC-02, F-DC-06; BP-10, BP-10.1, BP-10.4, BP-11, BP-11.1, BP-11.2, BP-14, BP-14.2.
- **Exit criteria:** Consent and revoke work in mocks; count clean reminder runs; never promote below 20; changes require checking and approval.
- **Auditor suites:** connector consent, message validation, autonomy thresholds, retry and planted-defect suites. Each suite uses independent checks and planted defects; none may survive.
- **Depends on:** INC-2.
- **Size:** L, a planning estimate, not measured effort.
- **Target window:** after Hult; [AWAITING DATA: dates set at INC-1 review].

## INC-4: Customer requests and orders

[Plan](INC-4-plan.md) and [backlog](INC-4-backlog.md).

- **Owner example:** A bakery owner reviews a question and sees a new order in a shared list.
- **Scope:** F-CN-03, F-CN-04, F-CN-13, F-CN-14, F-CN-15, F-DP-04, F-DP-05, F-DP-09, F-AG-06, F-DC-05; BP-2, BP-2.1, BP-2.2, BP-3, BP-3.1, BP-3.2, BP-4, BP-4.1, BP-4.3.
- **Exit criteria:** Synthetic inbound events produce one recorded draft; unknown requests go to owner; no reply sends without appropriate approval.
- **Auditor suites:** injection, duplicate event, permission, message validation and planted-defect suites. Each suite uses independent checks and planted defects; none may survive.
- **Depends on:** INC-3.
- **Size:** L, a planning estimate, not measured effort.
- **Target window:** after Hult; [AWAITING DATA: dates set at INC-1 review].

## INC-5: Money and people drafts

[Plan](INC-5-plan.md) and [backlog](INC-5-backlog.md).

- **Owner example:** A bakery owner checks a helper pay draft and a supplier bill.
- **Scope:** F-CN-05, F-CN-07, F-DP-08, F-CT-06; BP-5, BP-5.1, BP-5.2, BP-6, BP-6.2, BP-6.3, BP-15, BP-15.2.
- **Exit criteria:** No payment rail at all: the owner pays and tells Reeve; owner approval before any pay action; no autonomy for money here, which needs 50 clean money runs first and then at most "ask if unusual", and stronger approvals stay.
- **Auditor suites:** pay arithmetic, legal parameter, approval, duplicate action, cap and planted-defect suites. Each suite uses independent checks and planted defects; none may survive.
- **Depends on:** INC-3, INC-4.
- **Size:** L, a planning estimate, not measured effort.
- **Target window:** after Hult; [AWAITING DATA: dates set at INC-1 review].

## INC-6: Creative drafts and presence

- **Owner example:** A bakery owner reviews an image and a short caption before publication.
- **Scope:** F-CN-06, F-CN-08, F-DP-03, F-DP-11, F-AS-01, F-AS-02, F-AS-03, F-AS-04, F-AS-05; BP-7, BP-7.1, BP-7.2, BP-7.3, BP-7.4, BP-2.3.
- **Exit criteria:** Synthetic images, video and 3D assets are reviewed for rights and claims; publishing is held for owner approval; 3D resource costs measured.
- **Auditor suites:** claim checking, unsafe upload, rights, owner approval and planted-defect suites. Each suite uses independent checks and planted defects; none may survive.
- **Depends on:** INC-3.
- **Size:** L, a planning estimate, not measured effort.
- **Target window:** after Hult; [AWAITING DATA: dates set at INC-1 review].

## INC-7: Installed apps and offline drafts

- **Owner example:** A tutoring centre owner edits a draft offline and reviews it after reconnecting.
- **Scope:** F-UX-04, F-UX-05, F-PL-05; BP-10.1, BP-10.5, BP-13.3.
- **Exit criteria:** Installable phone and desktop packages plus a real web app, no PWA; sync conflicts never silently overwrite or execute; measured device budgets pass.
- **Auditor suites:** offline conflicts, stale approval, accessibility, device resource and planted-defect suites. Each suite uses independent checks and planted defects; none may survive.
- **Depends on:** INC-2, INC-3.
- **Size:** L, a planning estimate, not measured effort.
- **Target window:** after Hult; [AWAITING DATA: dates set at INC-1 review].

## INC-8: Reusable recipes and broader tools

- **Owner example:** A bakery owner imports a recipe and sees unsupported steps before saving a draft.
- **Scope:** F-AG-05, F-CN-09, F-CN-10, F-CN-16, F-CN-17, F-CN-18, F-DP-10, F-DP-12, F-DP-13, F-TP-01, F-TP-02, F-TP-03, F-TP-04, F-TP-05, F-TP-06, F-TP-07, F-WF-07; BP-3.4, BP-8.1, BP-9, BP-9.1, BP-11.4, BP-14.1, BP-14.4, BP-15, BP-15.3, BP-15.4, BP-16.4.
- **Exit criteria:** Imported and shared templates omit private data and pass review; generated connectors use narrow scopes and require checking and consent.
- **Auditor suites:** import abuse, sandbox escape, credential revocation, consent and planted-defect suites. Each suite uses independent checks and planted defects; none may survive.
- **Depends on:** INC-3, INC-4.
- **Size:** L, a planning estimate, not measured effort.
- **Target window:** after Hult; [AWAITING DATA: dates set at INC-1 review].

## INC-9: Public proof

- **Owner example:** A tutoring centre owner shares a proof report that hides private details.
- **Scope:** F-VF-04, F-VF-05; BP-8.4, BP-13.5, BP-16.5.
- **Exit criteria:** A synthetic report verifies independently and exposes no private content; testnet anchoring is labelled as such and does not promise permanence.
- **Auditor suites:** receipt integrity, tamper detection, privacy, anchoring failure and planted-defect suites. Each suite uses independent checks and planted defects; none may survive.
- **Depends on:** INC-2.
- **Size:** M, a planning estimate, not measured effort.
- **Target window:** after Hult; [AWAITING DATA: dates set at INC-1 review].

## INC-10: Money that has not come in

[Backlog](INC-10-backlog.md).

- **Owner example:** A wedding photographer has three clients who owe Rp4.500.000, sends two texts with an own press, and writes down on Friday that Rp1.500.000 came in.
- **Scope:** F-DP-14, F-UX-10 (first slice), F-CN-02, F-CN-03; BP-5.7, BP-1.6.1, BP-1.6.3; DFD-2.9, DFD-2.8.
- **Exit criteria:** Five kinds of business (service, trip, brand work, pre-order, rent) enter one list; Reeve never says "sent" or "paid" by itself; nobody who paid or promised a later day gets a text; the sum of 14 days equals a second computation from the receipts; two real owners use it for two weeks.
- **Auditor suites:** promises and parts, by-hand states, repeated and late answers, crash between every two writes, no name in receipts, and planted-defect suites. Each suite uses independent checks and planted defects; none may survive.
- **Gate:** the design was read and accepted on 2026-12-25. Left: the channel by hand (T-CN-980). It is the first thing offered (KEP-39).
- **Depends on:** INC-4, and the channel by hand.
- **Size:** M, a planning estimate, not measured effort.
- **Target window:** [AWAITING DATA: set when its gate opens].

## INC-11: Honest numbers from files

[Backlog](INC-11-backlog.md).

- **Owner example:** A baker drops two payout files on the window, types what ten cakes cost and sees that two of them lose money "before ads".
- **Scope:** F-CN-19, F-CN-24, F-DP-15, F-UX-11 (first slice); BP-5.8, BP-14.9, BP-16.6; DFD-2.9.
- **Exit criteria:** All rows equal the payout to the rupiah; no buyer data kept; 10 of 10 broken files refused with a reason; 10,000 rows under 5 seconds; a shop with ads outside the payout is "before ads"; at least two real sets of files read right.
- **Auditor suites:** payout arithmetic with a second computation, ads outside the file, overlapping periods, hostile files, buyer data, jump of a figure, and planted-defect suites. Each suite uses independent checks and planted defects; none may survive.
- **Gate:** real files from at least two owners, buyers removed. Without them it stays a trial with invented files.
- **Depends on:** INC-10.
- **Size:** L, a planning estimate, not measured effort.
- **Target window:** [AWAITING DATA: set when its gate opens].

## INC-12: Propose and measure

[Backlog](INC-12-backlog.md).

- **Owner example:** A trip organiser tries a deposit of 30% for the next two trips, and three weeks later sees that seats filled five days earlier: keep.
- **Scope:** F-DP-16, F-DP-18, F-DP-19, F-CN-25, F-AG-06, F-UX-10 (second slice); BP-9.5, BP-9.6, BP-3.6, BP-2.6, BP-7.7, BP-4.6; DFD-2.10.
- **Exit criteria:** The limit is older than the change in the receipts; at most 5% false proposals on data without a pattern; looking early changes nothing; "before ads" leads to no advice; no seat twice; a deposit is no profit before the trip; 3 of 5 owners approve one proposal and look at its result.
- **Auditor suites:** false patterns, early looking, too little data, two changes at once, seats at the same moment, deleted lessons, and planted-defect suites. Each suite uses independent checks and planted defects; none may survive.
- **Gate:** INC-11 is done and fewer than 3 of 5 owners call their present tool enough.
- **Depends on:** INC-11.
- **Size:** L, a planning estimate, not measured effort.
- **Target window:** [AWAITING DATA: set when its gate opens].

## INC-13: Own places, reading

[Backlog](INC-13-backlog.md).

- **Owner example:** An owner connects an own web shop with a key that can only read, and Reeve says next morning that the order form is broken.
- **Scope:** F-CN-20, F-CN-21, F-CN-22, F-DP-20, F-DP-21, F-UX-11; BP-14.6, BP-1.6.2, BP-7.8; DFD-2.6, DFD-2.9.
- **Exit criteria:** Orders neither doubled nor lost with 20% repeated hints; killed at 200 points while a key is renewed: never lost without a card; after "remove" no further call; no write leaves; planted faults in a test shop and a test page all found.
- **Auditor suites:** signing against the printed examples, key renewal with crashes, hints, limits of the platforms, jump of a figure, revoke, and planted-defect suites. Each suite uses independent checks and planted defects; none may survive.
- **Gate:** Hans allows real accounts, and the platforms have answered the letters or the place needs no answer (own web shop).
- **Depends on:** INC-11.
- **Size:** L, a planning estimate, not measured effort.
- **Target window:** [AWAITING DATA: set when its gate opens].

## INC-14: Do what was approved in a place

[Backlog](INC-14-backlog.md).

- **Owner example:** An owner changes a price once, approves two of three places, and the third gets the steps for doing it by hand.
- **Scope:** F-CT-09, F-DP-22; BP-14.8, BP-7.9; DFD-2.6.
- **Exit criteria:** A change happens once or not at all, or a card says "not sure"; a price of Rp1 is refused whoever asks; the limits cannot be changed by the part that proposes; the old value returns with one press; posts first, stock second, prices last.
- **Auditor suites:** lost answers, changed values since the yes, brake with a hostile proposer, wrong visibility, and planted-defect suites. Each suite uses independent checks and planted defects; none may survive.
- **Gate:** 30 days of reading without a wrong figure.
- **Depends on:** INC-13.
- **Size:** L, a planning estimate, not measured effort.
- **Target window:** [AWAITING DATA: set when its gate opens].

## INC-15: Help from people within a budget

[Backlog](INC-15-backlog.md).

- **Owner example:** An owner sets Rp300.000 for a month and asks a neighbour to photograph ten items for Rp75.000 by Friday.
- **Scope:** F-DP-17, F-CT-08; BP-6.6; DFD-2.6.
- **Exit criteria:** 10,000 tries with 8 at once and crashes: never over the budget and never the same job twice; a new person, kind or price always asks; every subject on the list of refusals is refused; no path moves money.
- **Auditor suites:** reserve with crashes, ladder for people, refusals, no payment, privacy of helpers, and planted-defect suites. Each suite uses independent checks and planted defects; none may survive.
- **Gate:** a tax adviser has read the wording, and Hans allows jobs for real people.
- **Depends on:** INC-12.
- **Size:** M, a planning estimate, not measured effort.
- **Target window:** [AWAITING DATA: set when its gate opens].

## INC-16: Outside sources

[Backlog](INC-16-backlog.md).

- **Owner example:** A baker asks what flour cost in the official price list last month and gets the figure with its source and day.
- **Scope:** F-CN-23; BP-14.7; DFD-2.6, DFD-2.9.
- **Exit criteria:** With the switch off no call leaves; no call without a known price; each answer has source, day and cost; text of a page never becomes an order; no source for data of Shopee or TikTok.
- **Auditor suites:** instructions hidden in pages, price limits, forbidden sites, sources that disagree, and planted-defect suites. Each suite uses independent checks and planted defects; none may survive.
- **Gate:** the terms of that one source are read and on its card.
- **Depends on:** INC-13.
- **Size:** M, a planning estimate, not measured effort.
- **Target window:** [AWAITING DATA: set when its gate opens].

## Dependency graph

```mermaid
flowchart LR
  I0[INC-0] --> I1[INC-1] --> I2[INC-2] --> I3[INC-3]
  I3 --> I4[INC-4] --> I5[INC-5]
  I3 --> I5
  I3 --> I6[INC-6]
  I2 --> I7[INC-7]
  I3 --> I7
  I3 --> I8[INC-8]
  I4 --> I8
  I2 --> I9[INC-9]
  I4 --> I10[INC-10] --> I11[INC-11] --> I12[INC-12]
  I11 --> I13[INC-13] --> I14[INC-14]
  I12 --> I15[INC-15]
  I13 --> I16[INC-16]
```

## Feature mapping

A feature may have a limited first slice in its mapped increment; full support still needs its backlog, processes, sequences and tests. The first slice for F-WF-03 in INC-1 is schedule only.

| Feature | First increment |
|---|---|
| Recipe view: every workflow shown as "When X, Reeve does Y, and asks before Z" (F-WF-01) | INC-1 |
| Workflow graph model: triggers, steps, branches, loops, waits (F-WF-02) | INC-3 |
| Triggers: schedule, incoming message, form, webhook, manual, data change (F-WF-03) | INC-1 |
| Conditions on business data (amount, date, customer status) (F-WF-04) | INC-3 |
| Versions: an approved version is frozen; each run names its version (F-WF-05) | INC-1 |
| Durable runs: resume after a crash, retries, no duplicate actions (F-WF-06) | INC-2 |
| Optional node canvas for advanced users (F-WF-07) | INC-8 |
| Run history in plain words (F-WF-08) | INC-1 |
| SOP to rule cards and code (Builder) (F-AG-01) | INC-1 |
| Goal to workflow: the owner describes an outcome, an agent proposes a recipe (F-AG-02) | INC-3 |
| Clarifying questions through decision messages (F-AG-03) | INC-3 |
| Crew: Operator, Worker, Validator, Ask (F-AG-04) | INC-3 |
| Department agents with contracts (ADR-0004) (F-AG-05) | INC-8 |
| Business memory the owner can see and correct (F-AG-06) | INC-4 |
| Model routing and cost control: code decides, the model writes words (F-AG-07) | INC-2 |
| Explain any run or decision in plain words (F-AG-08) | INC-3 |
| Independent Auditor with planted defects (F-VF-01) | INC-1 |
| Message Validator before anything is sent (F-VF-02) | INC-1 |
| Hash-chained receipt ledger (F-VF-03) | INC-1 |
| Merkle root anchored on a testnet (F-VF-04) | INC-9 |
| Public report anyone can verify (F-VF-05) | INC-9 |
| Test suite per workflow version, rerun on every change (F-VF-06) | INC-2 |
| Pseudonyms before text leaves Reeve (F-VF-07) | INC-2 |
| Passkey approval of an exact version (F-CT-01) | INC-1 |
| Autonomy ladder per action class (F-CT-02) | INC-3 |
| Outbox with an undo window (F-CT-03) | INC-1 |
| Global pause button (F-CT-04) | INC-2 |
| Spend limits and cost meter (F-CT-05) | INC-2 |
| Staff roles and permissions (F-CT-06) | INC-5 |
| Held actions inbox for the owner (F-CT-07) | INC-2 |
| Connector framework: narrow actions, consent, credentials vault, rate limits (F-CN-01) | INC-3 |
| Chat apps (Telegram, WhatsApp) (F-CN-02) | INC-3 |
| Email and calendar (F-CN-03) | INC-3 (email via SMTP/free-tier per KEP-20; calendar in INC-4) |
| Spreadsheets and documents (F-CN-04) | INC-4 |
| Payment rails in test mode (Stripe, Xendit, mock) (F-CN-05) | INC-5 |
| Social media and marketplaces (F-CN-06) | INC-6 |
| Accounting and inventory (F-CN-07) | INC-5 |
| Website building and hosting (F-CN-08) | INC-6 |
| MCP bridge: any MCP server as a connector (F-CN-09) | INC-8 |
| Agent-built HTTP connector, audited before use (F-CN-10) | INC-8 |
| Connector health: expiry warnings, reconnect in plain words (F-CN-11) | INC-3 |
| Inbound events gateway: forms, webhooks and incoming messages start runs (F-CN-12) | INC-3 |
| Files and storage (drive, cloud folders) (F-CN-13) | INC-4 |
| Databases and no-code tables (F-CN-14) | INC-4 |
| CRM, forms and bookings (F-CN-15) | INC-4 |
| Team chat and task tools (F-CN-16) | INC-8 |
| Connector request and demand tracker (F-CN-17) | INC-8 |
| Shipping and delivery (F-CN-18) | INC-8 |
| Pack format: nouns, statuses, card types, bounds (F-DP-01) | INC-3 |
| Finance: bills, reminders, late fees, installments (F-DP-02) | INC-3 |
| Marketing: content loop, draft, approve, then publish (F-DP-03) | INC-6 |
| Customer service: answer prospects and customers (F-DP-04) | INC-4 |
| Operations: stock, orders, suppliers (F-DP-05) | INC-4 |
| Audit department: scheduled self-checks (F-DP-06) | INC-3 |
| Daily digest across departments (F-DP-07) | INC-3 |
| People: staff schedules, leave, pay drafts (F-DP-08) | INC-5 |
| Sales: leads, quotes, follow-ups (F-DP-09) | INC-4 |
| Compliance and records: licences, contracts, deadlines (F-DP-10) | INC-8 |
| Web presence: website and listings kept current (F-DP-11) | INC-6 |
| Strategy and reports: goals, weekly review, what to automate next (F-DP-12) | INC-8 |
| Pack builder: the owner or an agent defines a new department (F-DP-13) | INC-8 |
| Template gallery by business type (F-TP-01) | INC-8 |
| Import workflow files from other automation tools (F-TP-02) | INC-8 |
| Share a recipe as a template, without data (F-TP-03) | INC-8 |
| Rank templates by real use (F-TP-04) | INC-8 |
| Template safety review before a template is listed (F-TP-05) | INC-8 |
| Template localisation: language, currency, local apps (F-TP-06) | INC-8 |
| Template update notices for owners who use it (F-TP-07) | INC-8 |
| Home: today's decisions, money in and out, what agents did (F-UX-01) | INC-2 |
| Recipe editor in plain words (F-UX-02) | INC-3 |
| Decision inbox (F-UX-03) | INC-2 |
| Desktop app, Rust native (F-UX-04) | INC-7 |
| Mobile app, Rust native where possible (F-UX-05) | INC-7 |
| Web app (F-UX-06) | INC-2 |
| Indonesian and English on every owner screen (F-UX-07) | INC-2 |
| Accessibility: large text, simple words, low-end devices (F-UX-08) | INC-2 |
| Guided first setup (F-UX-09) | INC-3 |
| Rust server foundation (ADR-0006) (F-PL-01) | INC-1 |
| Storage: Postgres, `reeve_` tables, migrations with rollback (F-PL-02) | INC-2 |
| Sandbox for generated code (F-PL-03) | INC-2 |
| Job runner and scheduler (F-PL-04) | INC-1 |
| Sync between desktop, mobile and server, works offline (F-PL-05) | INC-7 |
| Credentials vault for connectors (F-PL-06) | INC-3 |
| Observability: run logs, cost, health (F-PL-07) | INC-2 |
| Deploy, backup and restore (F-PL-08) | INC-2 |
| Images for posts and listings (F-AS-01) | INC-6 |
| Short videos for social posts (F-AS-02) | INC-6 |
| 3D product models (Rust, glTF): view, turn, export (F-AS-03) | INC-6 |
| Website generation and publishing (F-AS-04) | INC-6 |
| Brand kit (logo, colours, tone) used by every asset feature (F-AS-05) | INC-6 |
| Decision message format (see principle P2) (F-DC-01) | INC-1 |
| Decision messages on the owner's chat app, with buttons (F-DC-02) | INC-3 |
| "Explain first" on every decision (F-DC-03) | INC-2 |
| Defaults and deadlines for unanswered decisions (F-DC-04) | INC-2 |
| Ask Reeve: conversation about the business (F-DC-05) | INC-4 |
| Notification and digest preferences (F-DC-06) | INC-3 |
| Money that has not come in yet (F-DP-14) | INC-10 |
| The desk: one order of decisions (F-UX-10) | INC-10 (first slice: money that has not come in and what came in; what ends today, trials and one proposal in INC-12; the daily round in INC-13) |
| Files of shops, bank and own lists (F-CN-19) | INC-11 |
| Connection cards and the map of places (F-CN-24) | INC-11 |
| One book and what each thing really earns (F-DP-15) | INC-11 |
| Propose, measure, keep or go back (F-DP-16) | INC-12 |
| Trips and seats (F-DP-18) | INC-12 |
| Creator desk: content, brands, own results (F-DP-19) | INC-12 |
| Calls the owner makes, prepared by Reeve (F-CN-25) | INC-12 |
| Marketplace accounts with the owner's own key (F-CN-20) | INC-13 |
| The owner's own web shop (F-CN-21) | INC-13 |
| The owner's own social accounts (F-CN-22) | INC-13 |
| Look after the whole business (F-DP-20) | INC-13 |
| Being found: search words and page health (F-DP-21) | INC-13 |
| Places: what Reeve may read and change (F-UX-11) | INC-11 (first slice: the list and the cards, by file and by hand; connecting, comparing and removing in INC-13) |
| Brake on changes in outside places (F-CT-09) | INC-14 |
| Change a fact once, everywhere (F-DP-22) | INC-14 |
| Help from people within a budget (F-DP-17) | INC-15 |
| Promises to outsiders: reserve first (F-CT-08) | INC-15 |
| Outside sources: search, news, official figures (off by default) (F-CN-23) | INC-16 |

## Level 1 process mapping

Mapping gives each process its first thin slice, not completion of every child process. Later increments expand it.

| Process | First increment |
|---|---|
| Run the business day (BP-1) | INC-2 |
| Win customers (BP-2) | INC-4 |
| Fulfil and deliver (BP-3) | INC-4 |
| Serve customers (BP-4) | INC-4 |
| Manage money (BP-5) | INC-5 |
| Manage people (BP-6) | INC-5 |
| Create content and web presence (BP-7) | INC-6 |
| Stay compliant and protected (BP-8) | INC-2 |
| Plan and improve the business (BP-9) | INC-8 |
| Onboard and set up Reeve (BP-10) | INC-3 |
| Build an automation (BP-11) | INC-1 |
| Check and approve (BP-12) | INC-1 |
| Run and watch automations (BP-13) | INC-1 |
| Connect apps (BP-14) | INC-3 |
| Bill and support the owner (BP-15) | INC-5 |
| Operate the Reeve platform (BP-16) | INC-2 |

## Open points

- [AWAITING DATA: measurable device, size, cost and completion dates from the research spikes.]
- [AWAITING DECISION: scope and release dates for each increment after the INC-1 review.]
- Each increment requires a coverage report for in-scope lower-level processes and separate implementation tasks before build.
- Existing payment rails remain test mode; no deployment, live payment or paid service is approved by this plan.
