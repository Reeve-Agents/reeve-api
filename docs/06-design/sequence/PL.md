# Sequences: Platform (PL)

One diagram per feature in [features/PL.md](../features/PL.md). Conventions and participants: [README.md](README.md). Each diagram names the decision message it raises (P2 format).

| ID | Serves | What it shows | Decision message |
|---|---|---|---|
| SEQ-PL-01 | F-PL-01 | A capability moves to Rust only after the Auditor suites pass | Build the Reeve apps on Dioxus after a device test? |
| SEQ-PL-02 | F-PL-02 | A schema change is tested on a copy, then approved | Change how Reeve stores your existing data? |
| SEQ-PL-03 | F-PL-03 | A job runs in a closed sandbox and asks for an address | Let this workflow reach the bank website? |
| SEQ-PL-04 | F-PL-04 | A tick runs due jobs once, pauses on failures, declines held items at 24 hours | Reminders stopped after 3 failures. Try again? |
| SEQ-PL-05 | F-PL-05 | Offline edits, reconnect and a conflict | Your edit and a newer version both changed this reminder |
| SEQ-PL-06 | F-PL-06 | Connect a service with consent, keys stay in the vault | Let Reeve read your bank statements, not move money? |
| SEQ-PL-07 | F-PL-07 | A run leaves a log and the owner sees one plain health card | Reminders ran late twice. Ask the technical agent? |
| SEQ-PL-08 | F-PL-08 | A signed update goes to 10 percent, then everyone or back | Install version 1.4 of the app tonight? |

## SEQ-PL-01 Rust foundation

```mermaid
sequenceDiagram
    actor Owner
    participant Orch as Orchestrator
    participant Auditor
    participant Runtime
    participant Ledger
    Orch->>Owner: DM "Build the Reeve apps on Dioxus after a device test?" recommend: test Dioxus first
    Owner-->>Orch: yes, test first
    Orch->>Runtime: build one capability in Rust, keep the TypeScript one
    Runtime->>Auditor: run the same suites on both
    alt every suite passes and device numbers are inside the agreed ceilings
        Auditor-->>Orch: parity proven for this capability
        Orch->>Ledger: receipt "capability switched, rollback kept"
    else a suite fails or a number is missing
        Auditor-->>Orch: not proven
        Orch->>Ledger: receipt "stayed on the reference"
        Note over Orch,Runtime: nothing changes for owners
    end
    opt owner does not answer
        Note over Orch: default: current system keeps running
    end
```

## SEQ-PL-02 Storage and migrations

```mermaid
sequenceDiagram
    participant Orch as Orchestrator
    participant API
    participant Ledger
    actor Owner
    Orch->>API: draft migration up and down scripts
    API->>API: run up then down on a local database and a copy
    alt both pass and the change is only a new reeve table
        API->>Ledger: receipt "migration logged"
        Note over API: no approval needed, logged in the migrations file
    else the change touches existing tables or access rules
        Orch->>Owner: DM "Change how Reeve stores your existing data?" with the SQL, the rollback and the risk, recommend: apply after a test on a copy
        alt owner approves
            Owner-->>Orch: apply
            Orch->>API: apply the up script
            API->>Ledger: receipt "migration applied"
        else no answer or not now
            Orch->>Ledger: receipt "not applied, no answer"
        end
    end
    opt the check fails
        API-->>Orch: down script does not restore the old shape, blocked
    end
```

## SEQ-PL-03 Sandbox for generated code

```mermaid
sequenceDiagram
    participant Runtime
    participant SB as Sandbox host
    participant Connector
    participant X as External service
    actor Owner
    participant Ledger
    Runtime->>SB: create one sandbox, network closed, no keys
    SB-->>Runtime: running
    Runtime->>SB: run the job
    alt job needs data from outside
        SB->>Connector: narrow tool call
        Connector->>X: call with the key held by the connector
        X-->>Connector: reply as data
        Connector-->>SB: reply without the key
    else job asks for a new network address
        SB-->>Runtime: blocked
        Runtime->>Owner: DM "Let this workflow reach the bank website?" recommend: allow only that address
        Owner-->>Runtime: keep blocked
    end
    Runtime->>SB: delete the sandbox
    Runtime->>Ledger: receipt "job result" with the cost
    opt sandbox host is down
        Runtime-->>Runtime: job waits or fails, never runs without a sandbox
    end
```

## SEQ-PL-04 Job runner and scheduler

```mermaid
sequenceDiagram
    participant Sched as Runtime
    participant API
    participant Connector
    actor Owner
    participant Ledger
    Sched->>API: tick, business date in WIB
    API-->>Sched: due jobs and pause state
    alt global pause is on
        Sched->>Ledger: receipt "skipped, paused" for each due job
    else running
        loop each due job
            Sched->>Connector: run once with an idempotency key
            Connector-->>Sched: result
            Sched->>Ledger: receipt "run result"
        end
    end
    opt a job failed 3 times in a row
        Sched->>Owner: DM "Reminders stopped after 3 failures. Try again?" recommend: try again after the cause is fixed
        Owner-->>Sched: no answer
        Note over Sched: default: stays stopped
    end
    opt a held item is older than 24 hours
        Sched->>Ledger: receipt "declined after 24 hours"
    end
    Note over Owner,Sched: owner or manager may press pause at any time
```

## SEQ-PL-05 Sync and offline

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Ledger
    App->>Owner: cached recipes, label "may be out of date"
    Owner->>App: edit a draft while offline
    App->>App: keep the draft locally
    Owner->>App: press Approve while offline
    App->>Owner: "waiting for connection", not approved yet
    Note over App: a pause pressed offline is stored and sent first
    App->>API: reconnect, sign in with the passkey
    API-->>App: current versions
    alt draft changed on the server too
        App->>Owner: DM "Your edit and a newer version both changed this reminder" recommend: keep both as two drafts
        Owner-->>App: keep both
        App->>API: save both drafts
        API->>Ledger: receipt "conflict resolved"
    else no conflict
        App->>API: save the draft
    end
    opt the approval expired or a payment was queued
        API-->>App: not replayed, ask again
    end
    Owner->>App: sign out
    App->>App: clear the cache
```

## SEQ-PL-06 Credentials vault

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Vault as Connector vault
    participant X as External service
    participant Ledger
    Owner->>App: connect a service
    App->>Owner: DM "Let Reeve read your bank statements, not move money?" recommend: connect read only
    Owner->>X: sign in and consent on the provider page
    X-->>Vault: key stored, never shown
    Vault-->>API: connected, scope read only
    API->>Ledger: receipt "connected, read only"
    opt action wider than the consent
        API-->>App: refused, say what was allowed
        API->>Ledger: receipt "refused"
    end
    Owner->>App: Disconnect
    App->>Vault: remove the key
    API->>Ledger: receipt "disconnected"
    Note over Vault: the next call fails safely and nothing is sent
```

## SEQ-PL-07 Observability

```mermaid
sequenceDiagram
    participant Runtime
    participant API
    participant Tech as Technical agent
    participant App as Reeve app
    actor Owner
    participant Ledger
    Runtime->>API: run finished, result, cost in rupiah
    API->>Ledger: receipt with the log link
    API->>Tech: health and error checks
    alt all checks pass
        API->>App: state "running"
        App->>Owner: "Everything is running"
    else slow or failing
        Tech->>App: state "slow", one plain sentence
        App->>Owner: DM "Reminders ran late twice. Ask the technical agent?" recommend: ask the technical agent
        Owner-->>Tech: ask
        Tech->>API: read logs, change nothing
    else health check cannot run
        API->>App: state "unknown"
    end
    Note over Tech: stack traces stay here, never on the owner screen
```

## SEQ-PL-08 Deploy, backup and restore

```mermaid
sequenceDiagram
    actor Owner
    participant Orch as Orchestrator
    participant API
    participant App as Reeve app
    participant Ledger
    Orch->>Owner: DM "Install version 1.4 of the app tonight?" recommend: install tonight to 10 percent first
    Owner-->>Orch: yes
    Orch->>API: publish signed update to 10 percent
    App->>API: ask for updates
    API-->>App: update with signature
    alt signature valid
        App->>App: install, run smoke check
        App->>Ledger: receipt "installed 1.4"
    else signature wrong
        App-->>API: refuse
        App->>Ledger: receipt "update refused"
    end
    opt smoke check fails
        Orch->>API: roll back to the previous version
        Orch->>Ledger: receipt "rolled back"
    end
    API->>API: nightly backup, restore test on a copy, check the receipt chain
    Note over Orch,Owner: no answer means not installed
```
