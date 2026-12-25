# Sequences: Control (CT)

One diagram per feature in [features/CT.md](../features/CT.md). Conventions and participants: [README.md](README.md). Each diagram names the decision message it raises (P2 format).

| ID | Serves | What it shows | Decision message |
|---|---|---|---|
| SEQ-CT-01 | F-CT-01 | Passkey approval of an exact version | Start this workflow? |
| SEQ-CT-02 | F-CT-02 | A class rises one level after clean runs | Send reminders without asking? |
| SEQ-CT-03 | F-CT-03 | Action waits in the outbox, owner may undo | Reminder goes out in 10 minutes, undo? |
| SEQ-CT-04 | F-CT-04 | Global pause and resume | Send the skipped reminders now? |
| SEQ-CT-05 | F-CT-05 | Cost check before each paid call | You reached 80 percent of the limit |
| SEQ-CT-06 | F-CT-06 | Staff acts inside a role | Give Dewi permission? |
| SEQ-CT-07 | F-CT-07 | Held action waits for the owner, default at deadline | Approve the fee? |
| SEQ-CT-08 | F-CT-08 | The budget is reserved before a promise leaves; two at once, a crash and "not sure" never let it be used twice. | This job needs more than is left. Raise the budget? |
| SEQ-CT-09 | F-CT-09 | Six questions before a change in a place; a price below cost, a value that moved, a lost answer and a pause each end safely. | This price is below your cost. Really? |

## SEQ-CT-01 Passkey approval

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Runtime
    participant Ledger
    API->>App: version v3 passed the checker, hash H
    App->>Owner: DM "Start this workflow?" plain summary, impact, risk, cost, recommend: approve
    Owner->>App: approve with passkey
    App->>API: signed approval for hash H
    alt hash still H
        API->>Ledger: receipt "approved H"
        API->>Runtime: activate H, run only as approved once
    else version changed
        API-->>App: refuse, new summary needed
    end
```

## SEQ-CT-02 Autonomy ladder

```mermaid
sequenceDiagram
    participant Runtime
    participant Orch as Orchestrator
    actor Owner
    participant Ledger
    Runtime->>Orch: class "send reminder" clean 20 times
    Orch->>Owner: DM "Send reminders without asking?" recommend: yes with a daily digest
    alt owner agrees
        Owner-->>Orch: yes with digest
        Orch->>Ledger: receipt "class raised one level"
    else no answer
        Orch->>Ledger: receipt "kept at ask, no answer"
    end
    Owner->>Runtime: later, overrides a reminder
    Runtime->>Ledger: receipt "class dropped one level"
```

## SEQ-CT-03 Outbox and undo

```mermaid
sequenceDiagram
    participant Runtime
    actor Owner
    participant Connector
    participant X as External service
    participant Ledger
    Runtime->>Runtime: stage action with undo window of 10 minutes
    Runtime->>Owner: DM "Goes out in 10 minutes, undo?" recommend: let it go
    alt owner undoes in time
        Owner->>Runtime: undo
        Runtime->>Ledger: receipt "undone, class dropped one level"
    else window passes
        Runtime->>Connector: send with idempotency key
        Connector->>X: send
        Runtime->>Ledger: receipt "sent"
    end
    Owner->>Runtime: undo after window
    Runtime-->>Owner: refused with a plain reason
```

## SEQ-CT-04 Global pause

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Runtime
    participant Connector
    participant Ledger
    Owner->>App: press Pause all
    App->>API: set pause switch
    API->>Runtime: stop at the next step boundary
    loop while paused
        Runtime->>Ledger: receipt "skipped, paused"
        Note over Runtime,Connector: zero connector calls
    end
    Owner->>App: Resume
    Runtime->>Owner: DM "3 reminders were skipped, send them now?" recommend: send only still-valid ones
    Owner-->>Runtime: answer, default skip
```

## SEQ-CT-05 Spend limits

```mermaid
sequenceDiagram
    participant Orch as Orchestrator
    participant API
    actor Owner
    participant Model as External service (model)
    participant Ledger
    Orch->>API: price of this call plus spent so far
    alt within limit
        API-->>Orch: allowed
        Orch->>Model: call
        Orch->>API: record rupiah used
    else over limit
        API-->>Orch: refused before the call
        Orch->>Ledger: receipt "refused, limit"
    end
    API->>Owner: at 80 percent, DM "Raise the limit?" recommend: keep
```

## SEQ-CT-06 Staff roles

```mermaid
sequenceDiagram
    actor Owner
    actor Staff
    participant App as Reeve app
    participant API
    participant Ledger
    Owner->>App: add Dewi as staff
    App->>Owner: DM "Give Dewi permission to approve reminders?" recommend: reminders only
    Owner-->>API: yes
    API->>Ledger: receipt "role granted"
    Staff->>App: approve a reminder
    App->>API: action by role staff
    alt allowed by role
        API->>Ledger: receipt "approved by Dewi"
    else not allowed
        API-->>Staff: refused, "ask the owner or a manager"
    end
```

## SEQ-CT-07 Held actions inbox

```mermaid
sequenceDiagram
    participant Runtime
    actor Owner
    participant App as Reeve app
    participant API
    participant Ledger
    Runtime->>API: hold action, summary, deadline 24 hours
    API->>Owner: DM "Approve the fee for tenant 3?" recommend: decline until confirmed
    alt owner answers
        Owner->>App: approve with passkey
        App->>API: signed approval for that summary
        API->>Runtime: release once
        Runtime->>Ledger: receipt "released"
    else deadline passes
        API->>Runtime: apply default decline
        Runtime->>Ledger: receipt "declined by default"
    end
```

## SEQ-CT-08 Promises to outsiders: reserve first

Serves F-CT-08.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Ledger
  Owner->>App: Rp300.000 a month for help
  App->>API: Budget with the owner code
  API->>Ledger: Receipt, budget
  par First job
      App->>API: Reserve Rp75.000, key of job A
  and Second job at the same moment
      App->>API: Reserve Rp250.000, key of job B
  end
  API->>API: One after the other
  API-->>App: A reserved, B refused, Rp225.000 left
  App-->>Owner: DM "This job needs Rp250.000 and Rp225.000 are left. Raise the budget?" recommend: do not ask for it
  API->>Ledger: Receipt, reserve A, before any text
  App-->>Owner: Text for job A is ready
  alt The owner says agreed and later paid
      API->>Ledger: Receipt, spent
  else The answer was no, or the day passed without a text sent
      API->>Ledger: Receipt, free again
  else Program stopped, or nobody knows
      API->>API: Counts as spent
      App-->>Owner: DM "Did Dewi agree?" recommend: ask her
  end
  opt The same job is pressed twice
      App->>API: Reserve, key of job A
      API-->>App: The reserve that is there already
  end
  opt The owner takes the budget back
      Owner->>App: No more help this month
      API->>Ledger: Receipt, budget closed, open promises stay visible
  end
```

## SEQ-CT-09 Brake on changes in outside places

Serves F-CT-09.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant Orch as Orchestrator
  participant Runtime
  participant Connector
  participant External as External service
  participant Ledger
  Orch->>Runtime: Approved change, Rp80.000 to Rp85.000
  Note over Orch,Runtime: The limits are in a file only the owner screen writes
  Runtime->>Runtime: May this place be changed? Is exactly this approved? Paused?
  Runtime->>Runtime: Lowest price, largest step, number a day
  alt One no
      Runtime->>Ledger: Receipt, refused by the brake
      App-->>Owner: DM "This price is below your cost. Really?" recommend: no
  else All yes
      Runtime->>Connector: What does the place show now?
      Connector->>External: Read
      External-->>Connector: Present value
      alt Not what was shown at the yes
          App-->>Owner: DM "The shop now says Rp82.000. Still change it?" recommend: look first
          Runtime->>Ledger: Receipt, held
      else The same
          Runtime->>Ledger: Receipt, old value and intention, before the call
          Connector->>External: Change once
          alt Confirmed
              External-->>Connector: Done
              Runtime->>Ledger: Receipt, changed
              App-->>Owner: Changed. Go back is one press
          else Answer lost or program stopped
              Connector->>External: Read before anything else
              External-->>Connector: Old or new value
              Runtime->>Ledger: Receipt, what was found
              opt Still not clear
                  App-->>Owner: DM "Not sure it changed. Look?" recommend: look
              end
          end
      end
  end
  opt The owner takes away the right to change
      Owner->>App: Only read from now on
      App->>Runtime: Limits with the owner code
      Runtime->>Ledger: Receipt, changes off, what waits is refused
  end
```
