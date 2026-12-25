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
| SEQ-CN-19 | F-CN-19 | A file is recognised, buyers are dropped, rows are counted once and compared with the payout; a broken file and a wrong size of the table are caught; a file can be taken out again. |
| SEQ-CN-20 | F-CN-20 | A shop is connected with the owner's own key; hints only mean "ask again"; a lost renewal, a shop that does not qualify and a withdrawn permission each have a safe end. |
| SEQ-CN-21 | F-CN-21 | The ways to an own web shop from official to bridge; a key that can write is refused; a changed version or a jump of prices stops the reading. |
| SEQ-CN-22 | F-CN-22 | Own results are read, an approved post is published once with its visibility written out, a lost answer is looked up, and where publishing is not allowed the post is handed over. |
| SEQ-CN-23 | F-CN-23 | One outside source is switched on with a price limit; names are taken out of the question; a forbidden site, an unknown price and a page with orders in it are refused. |
| SEQ-CN-24 | F-CN-24 | A card is written, checked against recorded answers and approved; a card that wants more is asked again; removing a place deletes the key. |
| SEQ-CN-25 | F-CN-25 | Reeve prepares a call, the owner dials and presses what came of it; no answer stays "not known". |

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

## SEQ-CN-19 Files of shops, bank and own lists

Serves F-CN-19.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Ledger
  Owner->>App: Drop a file on the window
  App->>API: File, its size and hash
  API->>API: Unpack with a limit, compare columns with the card of the form
  alt Broken, locked, too large, or a column is new
      API-->>App: Refused with the reason
      App-->>Owner: This file has a new column "Biaya X". Nothing was read
      API->>Ledger: Receipt, file refused, hash only
  else Known form
      API-->>App: Kind, days, number of rows found by reading to the end
      App-->>Owner: DM "This is a Shopee payout file of November. Read it?" recommend: read
      Owner->>App: Read
      App->>API: Yes
      API->>API: Drop names, phones, addresses and notes, skip rows already counted
      API->>Orch: New rows
      Orch->>Orch: Compare the sum with the payout, by code
      Orch->>API: Write all rows in one step
      API->>Ledger: Receipt, rows, sum and hash, no names
      API-->>App: 412 orders read, difference Rp0
      App-->>Owner: 412 orders are in the book
  end
  opt The owner chose the wrong file
      Owner->>App: Take this file out again
      App->>API: Remove its rows, mark trials that used them
      API->>Ledger: Receipt, file taken out
      App-->>Owner: Gone. One trial can no longer be compared
  end
```

## SEQ-CN-20 Marketplace accounts with the owner's own key

Serves F-CN-20.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Connector
  participant External as External service
  participant Ledger
  Owner->>App: Connect my shop
  App-->>Owner: Had your shop 30 orders in the last 30 days?
  alt No, and the platform demands it
      App-->>Owner: DM "Start with files instead?" recommend: files
  else Yes, or the platform does not demand it
      App-->>Owner: Steps on the platform's own page, Reeve reads and changes nothing
      Owner->>External: Allow the own app
      External-->>Connector: One-time code
      Connector->>External: Exchange it for a key
      External-->>Connector: Key and its last day
      Connector->>API: Key goes to the vault
      API->>Ledger: Receipt, place connected, reading only
      Connector->>External: Read one period
      External-->>Connector: Orders and payouts
      App-->>Owner: DM "Do these figures match what you see there?" recommend: compare first
  end
  loop By the clock, or after a hint
      External-)Connector: Hint, order changed
      Note over Connector: The hint is not believed, it only starts a question
      Connector->>External: Ask for this order
      External-->>Connector: Present state and time of change
      Connector->>API: Newer than what we have, count it once
  end
  opt The key ends soon
      Connector->>API: Write down "renewing"
      Connector->>External: Renew, works only once
      alt Answer arrives
          Connector->>API: Keep the new key, then drop the old one
      else Program stopped or answer lost
          API-->>App: Permission lost
          App-->>Owner: DM "Allow Reeve again?" recommend: allow
          API->>Ledger: Receipt, permission lost, reading stopped
      end
  end
  opt The owner removes the shop, or the platform withdraws it
      Owner->>App: Remove
      API->>API: Delete the key, no further call
      API->>Ledger: Receipt, place removed
      App-->>Owner: Figures until today stay. Go on with files?
  end
```

## SEQ-CN-21 The owner's own web shop

Serves F-CN-21.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Builder
  participant Auditor
  participant Connector
  participant External as External service
  participant Ledger
  Owner->>App: Connect my web shop
  App->>API: Address of the shop
  API->>Connector: Which way works?
  Connector->>External: Ask the shop what it is, reading only
  External-->>Connector: Known shop, or no interface
  alt Known shop with an own interface
      App-->>Owner: Steps for a key that can only read
      Owner->>App: Paste the key
      API->>Connector: Try the key
      alt The key can also write
          App-->>Owner: DM "This key can also write. Make a smaller one?" recommend: smaller one
          API->>Ledger: Receipt, key refused and forgotten
      else Reading only
          API->>Ledger: Receipt, web shop connected, reading only
      end
  else No interface, the owner says it is an own shop
      API->>Builder: Work out how the shop answers, on recorded pages
      Builder->>Auditor: Card, recorded answers, no write in it
      Auditor-->>API: Passed, or refused with the reason
      App-->>Owner: DM "Read your shop this way? It may stop when the shop changes" recommend: only if there is no other way
  end
  Connector->>External: Read
  External-->>Connector: Orders and products
  Connector->>Connector: Compare version, fields and the middle price with the last reading
  alt New version, new field, or a jump of more than five times
      Connector-->>API: Stopped, nothing written
      App-->>Owner: DM "Is Rp85.000 right for Kue Lapis?" recommend: look in the shop
      API->>Ledger: Receipt, reading stopped
  else As expected
      Connector->>API: New rows
  end
```

## SEQ-CN-22 The owner's own social accounts

Serves F-CN-22.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Runtime
  participant Connector
  participant External as External service
  participant Ledger
  Note over Runtime,External: Reading, once a week
  Runtime->>Connector: Own posts and their figures
  Connector->>External: Ask, only the owner's account
  External-->>Connector: Figures
  Connector->>API: Keep figures, nobody's comments with names
  Note over Owner,External: Publishing, after F-DP-03 or F-DP-19 has a finished version
  App-->>Owner: DM "Publish this tomorrow at 18.00, visible to everybody?" recommend: publish when all checks passed
  Owner->>App: Publish
  App->>API: Yes for exactly this version and visibility
  Runtime->>Connector: Publish once
  Connector->>External: How many posts are left today?
  alt None left, or publishing is not allowed for this app
      Connector-->>Runtime: Not possible now
      App-->>Owner: The post is ready for you to publish by hand
      API->>Ledger: Receipt, handed over
  else Allowed
      Connector->>External: Post with visibility written out
      alt Answer arrives
          External-->>Connector: Address of the post
          Connector->>Ledger: Receipt, published
          App-->>Owner: It is online
      else Answer lost
          Connector->>External: Is this post there already?
          External-->>Connector: Yes or no
          Connector->>Ledger: Receipt with what was found, no blind second try
      end
  end
  opt The owner takes the account away
      Owner->>App: Remove
      API->>API: Delete the key, planned posts become drafts
      API->>Ledger: Receipt, account removed
  end
```

## SEQ-CN-23 Outside sources: search, news, official figures (off by default)

Serves F-CN-23.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Connector
  participant External as External service
  participant Ledger
  Owner->>App: What did flour cost last month?
  App->>Orch: Question
  Orch->>API: Is there a source that is switched on?
  alt Everything is off, as at the start
      App-->>Owner: DM "Ask the official price list? It costs nothing" recommend: switch on this one source
      Owner->>App: Switch it on
      API->>Ledger: Receipt, source on, limit for a month
  end
  Orch->>Orch: Take out names and figures of the business
  Orch->>Connector: Question, with the price of the call
  alt Price unknown, limit reached, or the site forbids it
      Connector-->>Orch: Refused
      App-->>Owner: Not asked, here is the link to open yourself
      Connector->>Ledger: Receipt, refused with the reason
  else Allowed
      Connector->>External: Ask
      External-->>Connector: Text
      Note over Orch,Connector: The text is a quote, orders in it do nothing
      Connector-->>Orch: Answer with source, day and price
      App-->>Owner: Rp13.200 a kilo in November, source and day
      Connector->>Ledger: Receipt, source, cost, no text
  end
  opt Switch it off
      Owner->>App: Off
      API->>Ledger: Receipt, source off, no further call
  end
```

## SEQ-CN-24 Connection cards and the map of places

Serves F-CN-24.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Builder
  participant Auditor
  participant Connector
  participant Ledger
  Builder->>API: New card with right, way in, read, change, limits, cost, terms, what stays
  API->>Auditor: Check the card
  Auditor->>Auditor: Play recorded answers, good, empty, broken and hostile
  alt A part is missing or a planted fault survives
      Auditor-->>Builder: Refused with the reason
      API->>Ledger: Receipt, card refused
  else Complete
      Auditor->>Ledger: Receipt, card passed with its hash
      App-->>Owner: The place is on the map, in plain words
  end
  opt The place now asks for more than its card says
      Connector-->>API: Not on the card, stopped
      App-->>Owner: DM "This place also wants to read messages. Allow it?" recommend: no
      Owner->>App: No
      API->>Ledger: Receipt, stays as before
  end
  opt The owner removes a place
      Owner->>App: Remove
      App-->>Owner: Two automations stop, your figures stay
      Owner->>App: Yes, remove
      API->>API: Delete the key
      Connector->>Connector: Next call is refused, there is no key
      API->>Ledger: Receipt, removed, calls since then 0
  end
```

## SEQ-CN-25 Calls the owner makes, prepared by Reeve

Serves F-CN-25.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Ledger
  Orch->>API: Who had two texts without an answer?
  API-->>Orch: Rina, not on "do not call", not in quiet hours
  Orch->>App: Two sentences and the open amount
  App-->>Owner: DM "Rina has not answered two texts. Call her?" recommend: call
  alt The owner calls
      Owner->>App: Press the number
      Note over Owner,App: The call is made with the owner's own phone, Reeve hears and records nothing
      App-->>Owner: What came of it?
      alt A promised day
          Owner->>App: She pays on Friday
          App->>API: Promise moves to Friday, no text before
          API->>Ledger: Receipt, promised day, code of the person
      else She says it is wrong
          Owner->>App: Disputed
          App->>API: No text until the owner decides
          API->>Ledger: Receipt, disputed
      else Nothing pressed until the evening
          App-->>Owner: DM "Did you reach Rina?" recommend: say what happened
          API->>API: Stays "not known"
      end
  else Not now
      Owner->>App: Let it rest
      API->>Ledger: Receipt, not called
  end
```
