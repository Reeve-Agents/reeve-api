# Sequence diagrams: connectors (CN)

One diagram per connector feature. Shared participants: Owner, Reeve app, API, Orchestrator, Builder, Auditor, Runtime, Connector, Ledger, Anchor (testnet), Payment rail, External service. The index README is owned by Worker 1. Detail is in [features/CN.md](../features/CN.md).

| ID | Feature | Shows |
|---|---|---|
| SEQ-CN-01 | F-CN-01 | Owner links an app, sees the consent in plain words, the credential goes to the vault, the first action is checked against the approved list and the pin, then executed and receipted. |
| SEQ-CN-02 | F-CN-02 | A scheduled reminder is drafted, validated, approved, sent through the outbox and the customer reply comes back. |
| SEQ-CN-03 | F-CN-03 | Reeve reads a new email, drafts a reply, asks the owner, sends it and adds a calendar entry. |
| SEQ-CN-04 | F-CN-04 | Owner links a sheet, Reeve reads and maps the columns, the owner confirms, and a later run writes one value back. |
| SEQ-CN-05 | F-CN-05 | Reeve creates a payment link, the customer pays, the rail sends a verified event, the ledger records it, and a later payout waits for approval. |
| SEQ-CN-06 | F-CN-06 | A draft post passes plain-code checks, the owner approves the exact text, the Connector publishes, the receipt is recorded, and a rejected case falls back to manual. |
| SEQ-CN-07 | F-CN-07 | Reeve reads sales and stock, matches entries, drafts journal lines, asks the owner and posts them with a receipt. |
| SEQ-CN-08 | F-CN-08 | Owner asks, the Builder generates, the Auditor tests with planted defects, the owner approves one version, Reeve publishes and records a receipt. |
| SEQ-CN-09 | F-CN-09 | An MCP server is added, its tools are read and pinned, the Auditor checks them, the owner approves narrow actions, and a changed tool is blocked. |
| SEQ-CN-10 | F-CN-10 | A request starts the Builder, code is made and tested in the sandbox, the Auditor plants defects, the owner approves one version, and the first call is made. |
| SEQ-CN-11 | F-CN-11 | A daily check finds an expiring link, warns the owner, the owner reconnects, and paused automations resume. |
| SEQ-CN-12 | F-CN-12 | An outside event arrives, is verified, deduplicated and recorded, and the waiting automation starts a run. |
| SEQ-CN-13 | F-CN-13 | Owner picks a folder, Reeve reads a file, saves a new version, and records a receipt. |
| SEQ-CN-14 | F-CN-14 | An automation requests a named query, Reeve checks it is allowed, reads rows, and a bulk write waits for approval. |
| SEQ-CN-15 | F-CN-15 | A customer submits a form, Reeve creates a record, replies, asks the owner about a duplicate, and sets a follow-up. |
| SEQ-CN-16 | F-CN-16 | Reeve posts the task list, a staff member marks one done, Reeve updates the board and the owner sees the summary. |
| SEQ-CN-17 | F-CN-17 | The owner asks for an app, Reeve records the request and counts it, the team reviews demand, and the owner is told when it is ready. |
| SEQ-CN-18 | F-CN-18 | An order is ready, rates are fetched, the owner approves a courier, a pickup is booked and tracking updates reach the customer. |

## SEQ-CN-01 Connector framework

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Connector
    participant External as External service
    participant Ledger
    Owner->>App: Link an app
    App->>API: Ask for consent text and action list
    API-->>App: Plain words, what Reeve may and may not do
    Owner->>App: Allow read only
    App->>API: Store consent, credential goes to the vault
    API->>Ledger: Receipt, consent given
    Note over API,Connector: Later, an approved automation calls an action
    API->>Connector: Call action X
    Connector->>Connector: Check approved list, pin and rate limit
    alt Not on the list, changed, or rate limit reached
        Connector-->>API: Refused or wait
        API-->>App: Held, owner asked
        App-->>Owner: This app changed, approve the new version?
    else Allowed
        Connector->>External: Make the call
        External-->>Connector: Result
        Connector->>Ledger: Receipt with connector name
        Connector-->>API: Done
    end
```

## SEQ-CN-02 Chat apps (Telegram, WhatsApp)

```mermaid
sequenceDiagram
    participant Orchestrator
    participant API
    participant Auditor
    participant Owner
    participant App as Reeve app
    participant Connector
    participant External as External service
    participant Ledger
    Orchestrator->>API: Reminder drafts for 3 customers
    API->>Auditor: Check amounts, dates, names (Validator)
    alt Wrong amount found
        Auditor-->>API: Hold
        API-->>App: Fix this message first?
        App-->>Owner: Decision message
    else All correct
        Auditor-->>API: Pass
        API-->>App: Send these 3 reminders now?
        Owner->>App: Send now
        App->>API: Approve this exact text
        API->>Connector: Queue in outbox, undo window open
        Connector->>External: Send to approved channel
        External-->>Connector: Delivered
        Connector->>Ledger: Receipt
    end
    External-->>Connector: Customer reply
    Connector->>API: Reply as data
    API-->>App: Show in inbox
```

## SEQ-CN-03 Email and calendar

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Orchestrator
    participant Connector
    participant External as External service
    participant Ledger
    External-->>Connector: New email arrives
    Connector->>API: Subject and text as data
    API->>Orchestrator: Pseudonymise and classify
    alt Text tries to give Reeve orders
        Orchestrator-->>API: Flag as untrusted
        API-->>App: Shown to owner, nothing triggered
    else Normal supplier mail
        Orchestrator-->>API: Draft reply and calendar entry
        API-->>App: Reply to this supplier with the draft?
        Owner->>App: Send
        App->>API: Approve
        API->>Connector: Send email and add calendar entry
        Connector->>External: Make the calls
        Connector->>Ledger: Receipt
    end
```

## SEQ-CN-04 Spreadsheets and documents

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Connector
    participant External as External service
    participant Ledger
    Owner->>App: Link my customer sheet
    App->>API: Read the sheet
    API->>Connector: Read rows
    Connector->>External: Request
    External-->>Connector: Rows
    Connector-->>API: Columns and rows
    alt A column was renamed
        API-->>App: Which column is the phone number now?
        Owner->>App: This one
    end
    API-->>App: Is this what your columns mean?
    Owner->>App: Yes
    Note over API,Connector: Later, a run marks a row as paid
    API->>Connector: Write value, keep the old value
    Connector->>External: Update cell
    Connector->>Ledger: Receipt with old and new value
    opt Owner undoes
        Owner->>App: Restore
        API->>Connector: Write old value back
    end
```

## SEQ-CN-05 Payment rails in test mode (Stripe, Xendit, mock)

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Payment as Payment rail
    participant External as External service
    participant Ledger
    API->>Payment: Create payment link (test mode)
    Payment-->>API: Link
    API->>External: Send link to customer through approved channel
    External->>Payment: Customer pays
    Payment->>API: Paid event with signature
    alt Signature does not verify
        API-->>App: A payment notice was not counted
    else Verified and new
        API->>Ledger: Receipt, paid once
    end
    Note over API,Owner: Later, a payout is proposed
    API-->>App: Pay Supplier A Rp1.200.000?
    Owner->>App: Approve this exact payment
    API->>Payment: Payout (test mode)
    Payment-->>API: Accepted
    API->>Ledger: Receipt
```

## SEQ-CN-06 Social media and marketplaces

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Auditor
    participant Connector
    participant External as External service
    participant Ledger
    API->>Auditor: Check draft post against the price list
    alt Price or text does not match
        Auditor-->>API: Fail
        API-->>App: Draft held, edit it?
    else Pass
        Auditor-->>API: Pass
        API-->>App: Post this to Instagram tomorrow at 09:00?
        Owner->>App: Approve this exact text
        App->>API: Approval bound to the text
        API->>Connector: Publish once
        Connector->>External: Post
        alt Platform rejects
            External-->>Connector: Rejected with reason
            Connector-->>API: Fall back
            API-->>App: Copy the text and post yourself
        else Accepted
            External-->>Connector: Post id
            Connector->>Ledger: Receipt
        end
    end
```

## SEQ-CN-07 Accounting and inventory

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Orchestrator
    participant Connector
    participant External as External service
    participant Ledger
    API->>Connector: Read sales and stock
    Connector->>External: Request
    External-->>Connector: Entries
    Connector-->>Orchestrator: Entries
    Orchestrator->>Orchestrator: Match duplicates, map accounts
    alt Unmatched or unmapped entries
        Orchestrator-->>API: List of items
        API-->>App: Review the 2 unmatched first?
    end
    Orchestrator-->>API: Draft journal lines
    API-->>App: Post these 12 sales to your books?
    Owner->>App: Post
    App->>API: Approve
    API->>Connector: Post lines
    Connector->>External: Create entries
    Connector->>Ledger: Receipt, reversible by a new entry
```

## SEQ-CN-08 Website building and hosting

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant Orchestrator
    participant Builder
    participant Auditor
    participant Connector
    participant External as External service
    participant Ledger
    Owner->>App: I need a website
    App->>Orchestrator: Business profile and brand kit
    Orchestrator->>Builder: Generate site version
    Builder-->>Orchestrator: Site files
    loop Until the audit passes
        Orchestrator->>Auditor: Test with planted defects
        alt Defect missed or found in the site
            Auditor-->>Orchestrator: Fail, reasons
            Orchestrator->>Builder: Fix
        else Pass
            Auditor-->>Orchestrator: Pass
        end
    end
    Orchestrator-->>App: Publish this version?
    Owner->>App: Publish (passkey)
    App->>Connector: Upload and set live
    Connector->>External: Hosting and address
    External-->>Connector: Live
    Connector->>Ledger: Receipt with version
    opt Owner changes mind
        Owner->>App: Roll back
        App->>Connector: Previous version live
    end
```

## SEQ-CN-09 MCP bridge

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Auditor
    participant Connector
    participant External as External service
    participant Ledger
    Owner->>App: Add this MCP app
    App->>API: Address of the app
    API->>Connector: List tools
    Connector->>External: Ask for tools
    External-->>Connector: Tool list
    Connector-->>API: Tools with their definitions
    API->>Auditor: Classify read, draft or act, and test
    Auditor-->>API: Result
    API-->>App: Allow these 4 actions?
    Owner->>App: Allow read only
    API->>Ledger: Receipt, pinned definitions
    Note over API,External: Later, a call
    API->>Connector: Call tool
    alt Definition changed
        Connector-->>API: Blocked, pin mismatch
        API-->>App: This app changed, approve again?
    else Same
        Connector->>External: Call
        Connector->>Ledger: Receipt
    end
```

## SEQ-CN-10 Agent-built HTTP connector, audited before use

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant Orchestrator
    participant Builder
    participant Auditor
    participant Runtime
    participant Connector
    participant External as External service
    participant Ledger
    Owner->>App: Please add this app
    App->>Orchestrator: Request
    Orchestrator->>Builder: Write a narrow connector from public docs
    Builder->>Runtime: Test in the sandbox
    Runtime-->>Builder: Test results
    Builder-->>Orchestrator: Connector and tests
    Orchestrator->>Auditor: Planted defects
    alt Fail
        Auditor-->>Orchestrator: Reasons
        Orchestrator-->>App: Not used, here is why
    else Pass
        Auditor-->>Orchestrator: Pass
        Orchestrator-->>App: Use this connector?
        Owner->>App: Use it (passkey)
        App->>Connector: Register approved version
        Connector->>External: First call, credential from the vault
        Connector->>Ledger: Receipt
    end
```

## SEQ-CN-11 Connector health

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Connector
    participant External as External service
    participant Ledger
    API->>Connector: Daily health check
    Connector->>External: Small harmless read
    External-->>Connector: Works, expires Friday
    Connector-->>API: Yellow
    API-->>App: Chat app needs a sign-in by Friday, reconnect?
    alt Owner reconnects
        Owner->>App: Reconnect now
        App->>External: Sign in
        External-->>App: Done
        API->>Ledger: Receipt, healthy
    else Ignored until expiry
        API->>API: Pause automations that need the app
        API-->>App: Paused until you reconnect
    end
```

## SEQ-CN-12 Inbound events gateway

```mermaid
sequenceDiagram
    participant External as External service
    participant Connector
    participant API
    participant Orchestrator
    participant Runtime
    participant App as Reeve app
    participant Owner
    External->>Connector: Event arrives with sender proof
    Connector->>API: Event
    API->>API: Verify sender, check event id
    alt Duplicate
        API-->>Connector: Already counted
    else Unknown sender
        API-->>App: Held in Needs a look
    else Verified and new
        API->>Orchestrator: Find the waiting automation
        alt None waits
            Orchestrator-->>App: Create an automation for it?
            Owner->>App: Yes, draft one
        else Found
            Orchestrator->>Runtime: Start run with text as data
        end
    end
```

## SEQ-CN-13 Files and storage (drive, cloud folders)

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Connector
    participant External as External service
    participant Ledger
    Owner->>App: Let Reeve use only this folder
    App->>API: Folder grant
    API->>Ledger: Receipt, grant
    API->>Connector: Read price list
    Connector->>External: Open file
    alt Folder moved
        External-->>Connector: Not found
        API-->>App: Is this the price list folder?
    else Found
        External-->>Connector: File
        Connector-->>API: Text, pseudonymised
    end
    API->>Connector: Save new version
    Connector->>External: Create file with a new name
    Connector->>Ledger: Receipt
```

## SEQ-CN-14 Databases and no-code tables

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Connector
    participant External as External service
    participant Ledger
    API->>Connector: Named query, update 42 rows
    Connector->>Connector: Check query is allowed, count rows
    alt Query not allowed
        Connector-->>API: Refused
        API->>Ledger: Receipt, refused
    else Bulk change
        Connector-->>API: 42 rows, sample of 5
        API-->>App: Update 42 rows in your customer table?
        Owner->>App: Update
        API->>Connector: Apply, keep old values
        Connector->>External: Write
        Connector->>Ledger: Receipt
    end
```

## SEQ-CN-15 CRM, forms and bookings

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Orchestrator
    participant Connector
    participant External as External service
    participant Ledger
    External->>Connector: Customer fills a form
    Connector->>API: Form answers
    API->>Orchestrator: Create record, check consent and duplicates
    alt Looks like an existing person
        Orchestrator-->>App: Merge these two records?
        Owner->>App: Merge
    else New person
        Orchestrator-->>API: New record
    end
    Orchestrator-->>API: Draft reply and follow-up
    API->>Connector: Send reply through approved channel
    Connector->>External: Send
    Connector->>Ledger: Receipt
```

## SEQ-CN-16 Team chat and task tools

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Connector
    participant External as External service
    participant Ledger
    API->>App: Post today's task list to the team channel?
    Owner->>App: Post
    API->>Connector: Post message, names as pseudonyms in wide channels
    Connector->>External: Post
    External-->>Connector: Staff marks a task done
    Connector->>API: Update as data
    alt Staff asks outside their role
        API-->>Connector: Refuse in plain words
        API-->>App: Tell owner if important
    else Allowed
        API->>Connector: Update the board
        Connector->>External: Write
        Connector->>Ledger: Receipt
    end
```

## SEQ-CN-17 Connector request and demand tracker

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Ledger
    Owner->>App: I do not see my app
    App->>API: Request for the app name
    API->>API: Group with similar requests, count
    API-->>App: 3 others asked too, tell me when ready?
    Owner->>App: Yes
    API->>Ledger: Receipt, request recorded
    Note over API,Owner: The team reviews demand later
    alt Added
        API-->>App: Your app is ready, link it now?
    else Not planned
        API-->>App: Not planned, use CSV for now
    end
```

## SEQ-CN-18 Shipping and delivery

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Connector
    participant External as External service
    participant Ledger
    API->>Connector: Get rates for order K03-12
    Connector->>External: Ask couriers
    External-->>Connector: Rates
    alt Rate higher than quoted
        Connector-->>API: Mismatch
        API-->>App: Held, ship anyway at the new price?
    else Rate matches
        API-->>App: Ship with Courier A for Rp18.000?
        Owner->>App: Ship
        API->>Connector: Book pickup
        Connector->>External: Create pickup
        External-->>Connector: Tracking number
        Connector->>Ledger: Receipt
        External-->>Connector: Status updates
        Connector->>API: Tell the customer through the approved channel
    end
```
