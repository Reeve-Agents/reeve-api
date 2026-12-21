# Sequence diagrams: department packs

One diagram per feature in the DP area. Participants are shared across the pack: Owner, Reeve app, API, Orchestrator, Builder, Auditor, Runtime, Connector, Ledger, Anchor (testnet), Payment rail, External service. Each diagram shows the happy path, the owner's approval and one failure branch. Detail for each feature is in [../features/DP.md](../features/DP.md). The index for this folder is in README.md (owned by Worker 1).

## Index

| ID | Feature | Shows |
|---|---|---|
| SEQ-DP-01 | F-DP-01 Pack format: nouns, statuses, card types, bounds | Owner picks a business type, the Builder loads the pack, the Auditor checks bounds and the owner sees the day view |
| SEQ-DP-02 | F-DP-02 Finance: bills, reminders, late fees, installments | Owner approves a reminder, the Validator checks it, the outbox delays it, the customer pays in test mode |
| SEQ-DP-03 | F-DP-03 Marketing: content loop, draft, approve, then publish | Plan, draft, check (plain code for exact things, AI model for judgment), owner approval of exact text, one publish through the approved channel, measurement |
| SEQ-DP-04 | F-DP-04 Customer service: answer prospects and customers | Message in, Validator, allowed topic answered, off-topic handed to the owner |
| SEQ-DP-05 | F-DP-05 Operations: stock, orders, suppliers | Stock alert, order draft, owner approval above limit, supplier confirmation, receipt |
| SEQ-DP-06 | F-DP-06 Audit department: scheduled self-checks | Schedule, replay and planted defects, ledger chain check, report, pause on failure |
| SEQ-DP-07 | F-DP-07 Daily digest across departments | Collect facts from ledger, build text by code, send or hold, owner answers a decision |
| SEQ-DP-08 | F-DP-08 People: staff schedules, leave, pay drafts | Draft, plain-code check, owner approval, staff notified, pay released through the payment rail in test mode |
| SEQ-DP-09 | F-DP-09 Sales: leads, quotes, follow-ups | Enquiry recorded, quote drafted and checked, owner approval, follow-up schedule, outcome logged |
| SEQ-DP-10 | F-DP-10 Compliance and records: licences, contracts, deadlines | Deadline detected, reminder, draft paperwork, owner review, receipt |
| SEQ-DP-11 | F-DP-11 Web presence: website and listings kept current | Facts change, page draft, Auditor checks, owner approval of exact version, publish, rollback |
| SEQ-DP-12 | F-DP-12 Strategy and reports: goals, weekly review, what to automate next | Weekly facts, report, suggestion, owner decision, build request |
| SEQ-DP-13 | F-DP-13 Pack builder: the owner or an agent defines a new department | Describe, draft pack and contract, audit, approve, start in draft-first mode |

## SEQ-DP-01 Pack chosen and applied

Serves F-DP-01.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Builder
  participant Auditor
  participant Ledger
  Owner->>App: Describe my business
  App->>API: Business type and words
  API->>Orch: Pick a pack
  Orch->>Builder: Load pack (nouns, statuses, cards, bounds)
  Builder->>Auditor: Pack and sample rulebook
  Auditor-->>Builder: Bounds checked, planted defects caught
  alt Pack fits
    Builder-->>Orch: Pack ready
    Orch->>Ledger: Receipt: pack chosen
    Orch-->>App: Day view in the owner's words
    App-->>Owner: Decision message: Which kind of business is this?
  else Unknown card or host
    Auditor-->>Orch: Rejected with reason
    Orch-->>App: Generic view
    App-->>Owner: Plain note and a question
  end
```

## SEQ-DP-02 Bill, remind, collect

Serves F-DP-02.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Runtime
  participant Conn as Connector
  participant Ledger
  participant Rail as Payment rail
  participant Ext as External service
  Runtime->>API: Billing date reached
  API->>Orch: Open bills today
  Orch->>Conn: Read bills and payments
  Conn-->>Orch: Bills and statuses
  Orch->>Orch: Validator checks reminder text
  alt Text passes
    Orch->>App: Decision message: Send this reminder?
    App->>Owner: Show text, Explain first
    Owner->>App: Send as written
    App->>API: Approve exact text
    API->>Runtime: Queue in outbox (undo window)
    Runtime->>Conn: Send message
    Conn->>Ext: Deliver to customer
    Runtime->>Ledger: Receipt: reminder sent
  else Text fails the Validator
    Orch->>Ledger: Receipt: held, check failed
    Orch->>App: Corrected draft for the owner
  end
  Ext->>Rail: Customer pays (test mode)
  Rail-->>Runtime: Payment event
  Runtime->>Ledger: Receipt: payment matched
```

## SEQ-DP-03 Content loop, draft, approve, then publish

Serves F-DP-03.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Builder
  participant Auditor
  participant Runtime
  participant Conn as Connector
  participant Ledger
  participant Ext as External service
  Runtime->>Orch: Weekly plan due
  Orch->>Conn: Read prices and availability
  Conn-->>Orch: Business facts
  Orch->>Builder: Draft posts from facts
  Builder-->>Orch: Drafts
  Orch->>Auditor: Plain-code check of facts, prices, claims
  alt All checks pass
    Auditor-->>Orch: Pass
    Orch->>App: Decision message: Approve this post?
    App->>Owner: Exact text, Explain first
    Owner->>App: Approve (passkey)
    App->>API: Approval bound to this text
    API->>Runtime: Publish once through outbox
    Runtime->>Conn: Post
    Conn->>Ext: Publish to social app
    Runtime->>Ledger: Receipt: published
  else Price or claim wrong
    Auditor-->>Orch: Held with reason
    Orch->>Ledger: Receipt: held, check failed
    Orch->>App: Owner sees held draft and a fix
  end
```

## SEQ-DP-04 Answer a customer message

Serves F-DP-04.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Builder
  participant Runtime
  participant Conn as Connector
  participant Ledger
  participant Ext as External service
  Ext->>Conn: Customer message arrives
  Conn->>API: Message (pseudonymised)
  API->>Orch: Classify topic
  Orch->>Orch: Allowed topic and known facts?
  alt Allowed and facts known
    Orch->>Builder: Draft reply from facts
    Builder-->>Orch: Draft
    Orch->>Orch: Validator checks draft
    Orch->>Runtime: Send via outbox
    Runtime->>Conn: Reply
    Conn->>Ext: Deliver to customer
    Runtime->>Ledger: Receipt: reply sent
  else Off topic, complaint or missing fact
    Orch->>App: Decision message: Reply to this customer?
    App->>Owner: Suggested reply, Explain first
    Owner->>App: Edit and send
    App->>Runtime: Approved text, outbox
    Runtime->>Ledger: Receipt: owner reply
  end
```

## SEQ-DP-05 Low stock to supplier order

Serves F-DP-05.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant Orch as Orchestrator
  participant Builder
  participant Auditor
  participant Runtime
  participant Conn as Connector
  participant Ledger
  participant Ext as External service
  Conn->>Orch: Stock level below minimum
  Orch->>Builder: Draft purchase order
  Builder-->>Orch: Order and amounts
  Orch->>Auditor: Check amounts and limit
  alt Under the owner limit
    Auditor-->>Orch: Pass
    Orch->>Runtime: Queue order in outbox
  else Above the limit
    Auditor-->>Orch: Needs the owner
    Orch->>App: Decision message: Order these items?
    App->>Owner: Items, cost, Explain first
    Owner->>App: Approve (passkey)
    App->>Runtime: Approved order
  end
  Runtime->>Conn: Send order
  Conn->>Ext: Supplier receives order
  alt Supplier confirms
    Ext-->>Conn: Confirmed
    Runtime->>Ledger: Receipt: order placed
  else Supplier silent
    Runtime->>Orch: No confirmation in time
    Orch->>App: Ask owner about second supplier
  end
```

## SEQ-DP-06 Scheduled self-check

Serves F-DP-06.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Auditor
  participant Runtime
  participant Ledger
  participant Anchor as Anchor (testnet)
  Runtime->>Orch: Weekly check due
  Orch->>Auditor: Run the self-check
  Auditor->>Ledger: Verify the receipt chain
  Ledger-->>Auditor: Chain result
  Auditor->>Auditor: Replay old cases and plant defects
  alt Everything caught
    Auditor->>Ledger: Receipt: check passed
    Orch->>Anchor: Anchor the new root
    Anchor-->>Orch: Anchored
    Orch->>App: Plain report
    App->>Owner: This week all checks passed
  else A defect slips through
    Auditor->>Orch: Gap found
    Orch->>App: Decision message: Pause this automation?
    App->>Owner: What was missed, Explain first
    Owner->>App: Pause
    App->>API: Pause automation
    API->>Ledger: Receipt: paused, failed audit
  end
```

## SEQ-DP-07 Daily digest

Serves F-DP-07.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Runtime
  participant Conn as Connector
  participant Ledger
  participant Ext as External service
  Runtime->>Orch: Digest time reached
  Orch->>Ledger: Read facts since last digest
  Ledger-->>Orch: Receipts and held actions
  Orch->>Orch: Build text by code
  alt Live push on
    Orch->>Conn: Send digest
    Conn->>Ext: Deliver to owner chat
    Ext-->>Owner: Digest with decisions
  else Dry run or app down
    Orch->>App: Show digest in the app
    App-->>Owner: Digest and a retry note
  end
  Owner->>App: Answer a decision
  App->>API: Decision recorded
  API->>Ledger: Receipt: owner decision
```

## SEQ-DP-08 Draft schedule and pay

Serves F-DP-08.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant Orch as Orchestrator
  participant Builder
  participant Auditor
  participant Runtime
  participant Conn as Connector
  participant Ledger
  Runtime->>Orch: Schedule week due
  Orch->>Conn: Read availability and leave
  Conn-->>Orch: Staff data (pseudonyms)
  Orch->>Builder: Draft schedule
  Builder-->>Orch: Draft
  Orch->>Auditor: Check hours, rest gaps, pay
  alt Checks pass
    Auditor-->>Orch: Pass
    Orch->>App: Decision message: Approve this week's schedule?
    App->>Owner: Schedule and costs, Explain first
    Owner->>App: Approve (passkey)
    App->>Runtime: Send schedule via outbox
    Runtime->>Conn: Notify staff
    Runtime->>Ledger: Receipt: schedule approved
  else Rule broken
    Auditor-->>Orch: Held check failed
    Orch->>Ledger: Receipt: held, check failed
    Orch->>App: Owner sees the broken rule
  end
```

## SEQ-DP-09 Quote and follow-up

Serves F-DP-09.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Builder
  participant Auditor
  participant Runtime
  participant Conn as Connector
  participant Ledger
  participant Ext as External service
  Ext->>Conn: Enquiry arrives
  Conn->>API: Record lead (pseudonym)
  API->>Orch: New lead
  Orch->>Builder: Draft quote from price list
  Builder-->>Orch: Quote
  Orch->>Auditor: Plain-code check of prices
  alt Price matches list
    Orch->>App: Decision message: Send this quote?
    App->>Owner: Quote, Explain first
    Owner->>App: Send
    App->>Runtime: Outbox with undo window
    Runtime->>Conn: Send quote
    Conn->>Ext: Customer receives quote
    Runtime->>Ledger: Receipt: quote sent
  else No price on list
    Orch->>App: Ask owner for the price
  end
  Runtime->>Orch: No answer after 3 days
  Orch->>App: Decision message: Follow up again?
```

## SEQ-DP-10 Deadline reminder and renewal draft

Serves F-DP-10.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant Orch as Orchestrator
  participant Builder
  participant Auditor
  participant Runtime
  participant Conn as Connector
  participant Ledger
  Runtime->>Orch: Check deadlines daily
  Orch->>Conn: Read dates from documents
  Conn-->>Orch: Dates and items
  alt Date found and near
    Orch->>Builder: Draft renewal paperwork
    Builder-->>Orch: Draft
    Orch->>Auditor: Check names and dates
    Orch->>App: Decision message: Renew this licence?
    App->>Owner: Draft and checklist, Explain first
    Owner->>App: Start paperwork
    App->>Ledger: Receipt: renewal started
  else Date unreadable
    Orch->>App: Ask owner to type the date
    App->>Owner: Plain question
  end
```

## SEQ-DP-11 Publish a site change

Serves F-DP-11.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant Orch as Orchestrator
  participant Builder
  participant Auditor
  participant Runtime
  participant Conn as Connector
  participant Ledger
  participant Ext as External service
  Conn->>Orch: Price list changed
  Orch->>Builder: Draft page change
  Builder-->>Orch: New page version
  Orch->>Auditor: Check links, phone, prices, secrets
  alt Audit passes
    Auditor-->>Orch: Pass
    Orch->>App: Decision message: Publish this version?
    App->>Owner: Preview, Explain first
    Owner->>App: Publish (passkey)
    App->>Runtime: Publish approved version
    Runtime->>Conn: Upload site
    Conn->>Ext: Hosting service
    Runtime->>Ledger: Receipt: site published
  else Defect found
    Auditor-->>Orch: Problems listed
    Orch->>App: Owner sees the problems
  end
```

## SEQ-DP-12 Weekly review and suggestion

Serves F-DP-12.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Builder
  participant Runtime
  participant Ledger
  Runtime->>Orch: Weekly review day
  Orch->>Ledger: Read week's facts
  Ledger-->>Orch: Counts and amounts
  Orch->>Orch: Build report by code
  Orch->>Builder: Find repeated manual work
  Builder-->>Orch: Suggestions with hours saved
  Orch->>App: Report and decision message: Build this next?
  App->>Owner: Plain report, Explain first
  alt Owner says yes
    Owner->>App: Yes
    App->>API: Start a build request
    API->>Ledger: Receipt: build requested
  else Owner says later
    Owner->>App: Later
    App->>API: Keep in plan
  end
```

## SEQ-DP-13 Define a new department

Serves F-DP-13.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Builder
  participant Auditor
  participant Ledger
  Owner->>App: Describe the new kind of work
  App->>API: Description
  API->>Orch: Plan a pack
  Orch->>Builder: Ask 2 to 3 questions, then draft pack and contract
  Builder-->>Orch: Pack and contract
  Orch->>Auditor: Test bounds with planted defects
  alt Contract is valid
    Auditor-->>Orch: Pass
    Orch->>App: Decision message: Start this new department?
    App->>Owner: Plain summary, Explain first
    Owner->>App: Start in draft-first mode
    App->>API: Approve exact version
    API->>Ledger: Receipt: department created
  else Unsafe contract
    Auditor-->>Orch: Rejected with reasons
    Orch->>App: Owner sees what must change
  end
```
