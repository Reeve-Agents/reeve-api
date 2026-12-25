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
| SEQ-DP-14 | F-DP-14 | The first thing offered: who owes, "has it come in?", a text sent by hand, the answer of the owner, a part, a dispute, and the sum after 14 days. |
| SEQ-DP-15 | F-DP-15 | From rows to a true profit with its mark; a missing cost, a difference in the payout and unknown ads each keep the figure honest. |
| SEQ-DP-16 | F-DP-16 | One proposal with its limit first, the wait without looking, the answer on the day, going back, and a lesson the owner can delete. |
| SEQ-DP-17 | F-DP-17 | A job for a known person: refusal, reserve, text by hand, proof, direct pay, and the ladder that never goes below "ask if unusual". |
| SEQ-DP-18 | F-DP-18 | Seats and deposits of a trip: two people for one seat, the day of decision, a traveller who leaves. |
| SEQ-DP-19 | F-DP-19 | A creator edits in versions, holds an ad without its word, answers a third correction, and a late brand lands in the money list. |
| SEQ-DP-20 | F-DP-20 | The daily round over everything: fine, broken, cannot check, told once, repaired only after a yes, and honest after the computer was off. |
| SEQ-DP-21 | F-DP-21 | A page is read like a visitor, the worst fault comes first, one title is tried for four weeks, and a rank is never promised. |
| SEQ-DP-22 | F-DP-22 | One price is changed once; places are chosen by name; one refuses, one is changed by hand, one has its own price on purpose. |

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

## SEQ-DP-14 Money that has not come in yet

Serves F-DP-14.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Validator
  participant Ledger
  Owner->>App: Paste five lines, name, what for, amount, day
  App->>API: Add promises
  API-->>App: One looks like an entry of last week
  App-->>Owner: DM "Is this the same invoice?" recommend: same, when amount and day are equal
  Note over Orch: The day after something was due, in allowed hours
  Orch->>API: What is open and not promised for later?
  App-->>Owner: DM "Has one of these come in?" recommend: press who paid
  alt The owner does not answer
      Orch->>Orch: Prepare nothing, ask again tomorrow
  else Some came in
      Owner->>App: Budi paid a part, Rp500.000
      App->>API: Write it down, ten minutes to take it back
      API->>Ledger: Receipt, came in, amount and code
  end
  App-->>Owner: DM "Two people owe Rp1.850.000. Write to them?" recommend: show the texts
  Owner->>App: Show the texts
  Orch->>Validator: One text for each person
  Validator->>API: Compare amount, day and name with the list
  alt A figure differs, no permission, or the person said STOP
      Validator-->>Orch: Held
      App-->>Owner: This text was held, and why
  else Right
      App-->>Owner: The text, ready
      Owner->>App: Approve and press the link
      App->>API: Make the link once, state "opened"
      Note over Owner,App: The chat app opens, the owner sends, Reeve cannot see it
      App-->>Owner: Did you send it?
      alt Sent
          Owner->>App: Sent
          API->>Ledger: Receipt, sent by the owner's word
      else Not sent, or later
          Owner->>App: Not sent
          API->>Ledger: Receipt, not sent
      else No answer
          API->>API: Stays "not known", nothing is sent again by itself
          App-->>Owner: A second press says it may be out already
      end
  end
  opt The person says it is wrong
      Owner->>App: Disputed
      API->>Ledger: Receipt, disputed, no text any more
  end
  Note over Orch,Ledger: 14 days after a text
  Orch->>Ledger: Add up what came in after texts, twice
  App-->>Owner: Rp1.350.000 came in within 14 days after your texts
```

## SEQ-DP-15 One book and what each thing really earns

Serves F-DP-15.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Ledger
  API->>Orch: New lines in the book
  Orch->>Orch: Sum of the rows against the payout
  alt They differ
      Orch->>API: The difference is a line of its own
      App-->>Owner: DM "Rp12.500 do not match. Show the rows?" recommend: show
      Orch->>Orch: No proposal from this period
  else Equal to the rupiah
      Orch->>API: Which things have no cost?
      App-->>Owner: DM "What did one box cost you?" recommend: type it from the last receipt
      alt A cost is typed
          Owner->>App: Rp52.000 since 1 November
          App->>API: Cost with its first day, older sales keep the old one
          API->>Ledger: Receipt, cost written, hash
      else Not known
          Owner->>App: I do not know
          API->>API: The figure stays "unknown", never Rp0
      end
      App-->>Owner: DM "Did you buy ads in November?" recommend: type the amount from the ad page
      alt Not known
          Owner->>App: I do not know
          App-->>Owner: Left for each box Rp9.400, before ads
          Orch->>Orch: No advice to keep, raise or stop
      else An amount or "no ads"
          Owner->>App: Rp640.000
          Orch->>Orch: Spread it over the period, marked "spread"
          App-->>Owner: Left for each box Rp6.200, sure
      end
  end
  opt The owner presses a figure
      Owner->>App: Where does this come from?
      App->>API: Lines and rules behind it
      API-->>App: File, row, and the rule by name
      App-->>Owner: These 103 rows and your cost of 1 November
  end
```

## SEQ-DP-16 Propose, measure, keep or go back

Serves F-DP-16.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant Orch as Orchestrator
  participant API
  participant Runtime
  participant Ledger
  Note over Orch: Once a week, by code
  Orch->>API: Figures with their marks, trials that run
  alt Fewer than five cases, not three of four in one direction, or "before ads"
      Orch->>App: No proposal, what is missing
      App-->>Owner: Nothing to try this week. Two more trips are needed
  else A reason that holds
      App-->>Owner: DM "Ask 30% deposit until 14 January? It worked if seats fill three days earlier" recommend: try it
      alt No, or never this kind
          Owner->>App: Never this kind
          API->>Ledger: Receipt, refused for good
      else Yes
          Owner->>App: Try it
          API->>Ledger: Receipt, limit, day and old state
          API->>Runtime: Start the change, after the receipt
          Runtime->>Ledger: Receipt, started
      end
  end
  opt Somebody looks before the day
      Owner->>App: How is it going?
      App-->>Owner: It runs until 14 January. An early look would mislead
  end
  opt The floor written at the start is passed
      Orch->>App: Harm
      App-->>Owner: DM "Sales fell by half. Go back now?" recommend: go back
  end
  Note over Orch: On 14 January
  Orch->>Orch: Compare with the limit, two separate computations
  alt Limit reached
      App-->>Owner: DM "Seats filled five days earlier. Keep it?" recommend: keep
  else Not reached
      App-->>Owner: DM "It did not reach the limit. Go back?" recommend: go back
      Owner->>App: Go back
      API->>Runtime: Old state again
  else Too few, or something else changed too
      App-->>Owner: Not enough data. Nothing is claimed
  end
  Orch->>API: One sentence as a lesson, with its source
  API->>Ledger: Receipt, result
  opt The owner disagrees with a lesson
      Owner->>App: Forget this
      API->>API: Delete it, no later proposal may use it
      API->>Ledger: Receipt, lesson deleted
  end
```

## SEQ-DP-17 Help from people within a budget

Serves F-DP-17.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Ledger
  Owner->>App: I need photos of ten cakes, Dewi can do it
  App->>Orch: Write the job
  alt On the list of what is never passed on
      Orch-->>App: Refused with the reason
      App-->>Owner: Reeve does not pass on jobs with bank data
      API->>Ledger: Receipt, job refused
  else Allowed
      App-->>Owner: DM "Ask Dewi for ten photos for Rp75.000 by Friday?" recommend: read the text first
      Owner->>App: Yes, with the owner code
      App->>API: Reserve, see SEQ-CT-08
      API-->>App: Reserved, text ready to send by hand
      Owner->>App: Sent, and she said yes
      API->>Ledger: Receipt, agreed, code and amount
  end
  opt She does not answer until the day
      API->>API: The text left, so it counts as spent until the owner says no
      App-->>Owner: DM "Did Dewi agree?" recommend: ask her before anybody else
  end
  Owner->>App: Her ten photos are here
  App->>API: Keep the files on this computer
  App-->>Owner: DM "Ten photos, one for each cake. Done?" recommend: look at them first
  Owner->>App: Done
  App-->>Owner: Pay Dewi Rp75.000 yourself, Reeve pays nothing. A note about tax
  Owner->>App: Paid
  API->>Ledger: Receipt, job clean
  opt Enough clean jobs with Dewi and with photos
      App-->>Owner: DM "Ask only if something is unusual?" recommend: keep asking
      Owner->>App: Only if unusual
      API->>Ledger: Receipt, level for this person and this kind
      Note over Orch,API: A new person, kind, higher price or little budget left still asks
  end
```

## SEQ-DP-18 Trips and seats

Serves F-DP-18.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Ledger
  Owner->>App: Trip, ten seats, lowest seven, decide on 12 January
  App-->>Owner: DM "What happens with a deposit when somebody cancels?" recommend: write it before the first deposit
  Owner->>App: The rule in one sentence
  API->>Ledger: Receipt, trip and rule
  Owner->>App: Rina paid a deposit for the last seat
  App->>API: Give the seat
  alt The seat is free
      API->>Ledger: Receipt, seat held, deposit is not a sale
  else Budi has it already
      API-->>App: Refused, taken at 10.02
      App-->>Owner: DM "Budi was first. Tell Rina?" recommend: offer the waiting list
  end
  opt A traveller hands in a paper
      Owner->>App: Seen
      API->>API: A tick and the day, no number and no picture
  end
  Note over Orch: The morning of 12 January
  Orch->>Orch: Go, move or cancel, with the money of each
  App-->>Owner: DM "Seven of ten seats are taken. Go?" recommend: go, Rp1.900.000 left
  alt Go
      Owner->>App: Go
      Orch->>App: Texts ready to send by hand, rest payments become promises
      API->>Ledger: Receipt, trip goes
  else Cancel
      Owner->>App: Cancel
      Orch->>App: Who gets back what, by the rule written before
      API->>Ledger: Receipt, trip cancelled
  else No answer
      App-->>Owner: Nothing is told to anybody. The free day of the boat ends tonight
  end
  Note over API: After the trip ran
  API->>API: Deposits become sales in the book
```

## SEQ-DP-19 Creator desk: content, brands, own results

Serves F-DP-19.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant Orch as Orchestrator
  participant Validator
  participant API
  participant Ledger
  Owner->>App: Paste the message of a brand
  App->>Orch: What do they want?
  Note over Orch: The message is a quote, orders in it do nothing
  Orch-->>App: Two videos, no day, no word about use
  App-->>Owner: DM "They did not say how long they may use it. Ask?" recommend: ask
  Owner->>App: Offer Rp2.000.000, two corrections, 30 days
  API->>Ledger: Receipt, promise to the brand
  Owner->>App: Edit the text of the video
  Orch-->>App: Second version, 40 words shorter, the first stays
  Owner->>App: Take the second
  Orch->>Validator: Check this version
  alt The word that it is an ad is missing
      Validator-->>App: Held
      App-->>Owner: DM "Add the word that this is an ad?" recommend: add
  else Passed
      App-->>Owner: Ready, see SEQ-CN-22 for publishing
  end
  opt The brand wants a third correction
      App-->>Owner: DM "Two were agreed. Offer it for Rp300.000?" recommend: offer
  end
  Owner->>App: Delivered
  App->>API: One promise of money with its day
  API->>Ledger: Receipt, delivered
  Note over API,App: From here SEQ-DP-14
  opt A week after the post
      Owner->>App: 40 people wrote because of it
      Orch->>Orch: Fewer than five posts of this kind
      App-->>Owner: Not enough posts to learn from yet
  end
```

## SEQ-DP-20 Look after the whole business

Serves F-DP-20.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant Runtime
  participant Connector
  participant External as External service
  participant API
  participant Ledger
  Runtime->>API: When was the last round?
  alt Longer than a day ago
      App-->>Owner: Not looked since Tuesday, looking now
  end
  loop Each place, each check on its card
      Runtime->>Connector: Check, reading only
      Connector->>External: Ask
      alt Answer
          External-->>Connector: State
          Connector-->>Runtime: Fine or broken
      else No answer three times
          Connector-->>Runtime: Cannot check
      end
  end
  Runtime->>API: Faults that are new
  alt Nothing new
      App-->>Owner: Everything else is fine, looked at 09.40
  else The order form is broken
      App-->>Owner: DM "Your order form gives an error since this morning. Go back to the version of Monday?" recommend: go back
      alt Yes, and Reeve may change this place
          Owner->>App: Go back
          API->>Runtime: Through the brake, see SEQ-CT-09
          Runtime->>Ledger: Receipt, approved version again
          Runtime->>Connector: Check again
          App-->>Owner: The form works again
      else Reeve may only read
          App-->>Owner: The steps for doing it yourself
      end
  end
  API->>API: The same fault is not told again before the weekly review
```

## SEQ-DP-21 Being found: search words and page health

Serves F-DP-21.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant Orch as Orchestrator
  participant Connector
  participant External as External service
  participant API
  participant Ledger
  Orch->>Connector: Read my own pages
  Connector->>External: Only addresses the owner owns
  External-->>Connector: Pages
  alt An address that is not the owner's
      Connector-->>Orch: Refused
      Connector->>Ledger: Receipt, refused
  else Own pages
      Connector-->>Orch: Pages
      Orch->>Orch: Title, description, pictures, links, price, address, by code
      App-->>Owner: DM "The link to order leads nowhere. Repair it first?" recommend: repair
  end
  opt The owner has a search report
      Owner->>App: Drop the report on the window
      Orch->>Orch: Words that bring people and are not on the page
      App-->>Owner: DM "Say 'nasi kotak rapat' in the title until 22 January?" recommend: try
      Owner->>App: Try it
      Note over Orch,API: From here SEQ-DP-16, with a limit written first
  end
  opt The owner asks for the first place
      Owner->>App: Put me on top
      App-->>Owner: Nobody can promise that. This is what helps a reader
  end
```

## SEQ-DP-22 Change a fact once, everywhere

Serves F-DP-22.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Runtime
  participant Connector
  participant Ledger
  Owner->>App: Kue Lapis is now Rp85.000
  App->>API: New version of the fact
  API->>Ledger: Receipt, fact changed
  Orch->>Connector: What does each place show?
  Connector-->>Orch: Three say Rp80.000, one says Rp82.000
  App-->>Owner: DM "Which price is right in your web shop, Rp82.000?" recommend: the new one
  App-->>Owner: DM "Change three places?" recommend: all three, the rise is small
  Owner->>App: Two of them, the third has its own price
  API->>API: Remember, own price on purpose
  loop Each chosen place
      Orch->>Runtime: One change, through SEQ-CT-09
      alt Done
          Runtime->>Ledger: Receipt, changed once
      else The place refuses
          App-->>Owner: The other place is changed. This one said no, and why
      else Reeve may not write there
          App-->>Owner: The text and three steps for doing it by hand
          Owner->>App: Done by hand
          API->>Ledger: Receipt, by the owner's word
      end
  end
  opt Go back
      Owner->>App: Undo
      Orch->>Runtime: Old price, through the same brake
  end
```
