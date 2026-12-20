# Sequences: Workflow (WF)

One diagram per feature in [features/WF.md](../features/WF.md). Conventions and participants: [README.md](README.md). Each diagram names the decision message it raises (P2 format).

| ID | Serves | What it shows | Decision message |
|---|---|---|---|
| SEQ-WF-01 | F-WF-01 | Owner opens a workflow and reads it as a recipe | none |
| SEQ-WF-02 | F-WF-02 | Builder makes a graph, Auditor checks, API stores a version | none |
| SEQ-WF-03 | F-WF-03 | An outside event or a schedule starts a run, once | Run the missed reminders? |
| SEQ-WF-04 | F-WF-04 | A condition on business data picks a branch | Data is missing, what now? |
| SEQ-WF-05 | F-WF-05 | A changed version is frozen after approval | Start this version? |
| SEQ-WF-06 | F-WF-06 | A run crashes and resumes without a duplicate action | none |
| SEQ-WF-07 | F-WF-07 | Owner views the canvas, edits go through the Builder | none |
| SEQ-WF-08 | F-WF-08 | Owner reads and searches run history | none |

## SEQ-WF-01 Recipe view

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Ledger
    Owner->>App: open "Rent reminders"
    App->>API: get current approved version
    API-->>App: graph, version hash
    App->>App: render "When rent is 3 days late, Reeve reminds the tenant and asks before any fee"
    App-->>Owner: recipe in plain words
    Owner->>App: tap a step, "why this?"
    App->>API: explain step
    API->>Ledger: read receipts for that step
    API-->>App: sentence with receipt links
    App-->>Owner: explanation
```

## SEQ-WF-02 Workflow graph model

```mermaid
sequenceDiagram
    participant Orch as Orchestrator
    participant Builder
    participant Auditor
    participant API
    participant Ledger
    Orch->>Builder: build graph from approved recipe
    Builder-->>Orch: typed graph plus tests
    Orch->>Auditor: check graph and tests
    alt passed
        Auditor-->>Orch: verdict pass
        Orch->>API: save version, parent = previous
        API->>Ledger: receipt "version saved"
    else failed, fewer than 3 rounds
        Auditor-->>Builder: list of misses
        Builder-->>Orch: fixed graph
    else failed after 3 rounds
        Orch-->>API: keep old version, ask owner
    end
```

## SEQ-WF-03 Triggers

```mermaid
sequenceDiagram
    participant X as External service
    participant API
    participant Runtime
    participant Ledger
    actor Owner
    X->>API: event with event key
    API->>Runtime: start run for event key
    alt key already seen
        Runtime->>Ledger: receipt "duplicate ignored"
    else new key
        Runtime->>Ledger: receipt "run started, version hash"
    end
    Note over Runtime: after a long outage, the schedule finds missed windows
    Runtime->>Owner: DM "Run the missed reminders?" recommend: send only still-valid ones
    Owner-->>Runtime: answer, or default skip at deadline
    Runtime->>Ledger: receipt of the answer
```

## SEQ-WF-04 Conditions

```mermaid
sequenceDiagram
    participant Runtime
    participant API
    participant Ledger
    actor Owner
    Runtime->>API: read typed field "days late"
    alt value present
        API-->>Runtime: 5
        Runtime->>Runtime: code compares 5 > 3, no model call
        Runtime->>Ledger: receipt "branch: remind"
    else value missing
        API-->>Runtime: nothing
        Runtime->>Owner: DM "Days late is missing for room 4" recommend: skip this tenant today
        Runtime->>Ledger: receipt "branch not taken, item open"
    end
```

## SEQ-WF-05 Versions

```mermaid
sequenceDiagram
    participant Builder
    participant Auditor
    participant API
    actor Owner
    participant Runtime
    participant Ledger
    Builder->>Auditor: new version v3
    Auditor-->>API: verdict pass, version hash
    API->>Owner: DM "Start this version?" with change summary, recommend: yes
    Owner->>API: passkey approval of that hash
    API->>Ledger: receipt "v3 approved, frozen"
    API->>Runtime: activate v3
    Runtime->>Ledger: each run names version v3
    Note over API: v2 stays frozen and readable
```

## SEQ-WF-06 Durable runs

```mermaid
sequenceDiagram
    participant Runtime
    participant Connector
    participant X as External service
    participant Ledger
    Runtime->>Ledger: step 2 intent, idempotency key K
    Runtime->>Connector: send reminder with K
    Connector->>X: send
    X-->>Connector: ok
    Note over Runtime: process crashes before step 2 receipt
    Runtime->>Runtime: restart, find step 2 without receipt
    Runtime->>Connector: send again with same K
    Connector-->>Runtime: already done for K
    Runtime->>Ledger: step 2 receipt
    Runtime->>Runtime: continue with step 3
```

## SEQ-WF-07 Canvas

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Builder
    Owner->>App: open canvas
    App->>API: get graph, read only
    API-->>App: graph
    App-->>Owner: boxes and arrows
    Owner->>App: "make this step wait 2 days"
    App->>Builder: change request in plain words
    Builder-->>API: draft new version, goes through SEQ-WF-05
    App-->>Owner: "new version drafted, checking it now"
```

## SEQ-WF-08 Run history

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Ledger
    Owner->>App: history for tenant Sari, last month
    App->>API: query runs by alias, date
    API->>Ledger: read receipts
    Ledger-->>API: receipts with hashes
    API-->>App: lines "Reminder sent on 3 Dec, tenant paid on 5 Dec"
    App-->>Owner: plain lines with receipt links
    Note over App: no result gives a plain "nothing found for that filter"
```
