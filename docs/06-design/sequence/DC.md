# Sequences: Decisions (DC)

Planned flows; failures must not release held actions.

| ID | Serves | What it shows | Decision message |
|---|---|---|---|---|
| SEQ-DC-01 | F-DC-01 | Decision message format | Approve this reminder? |
| SEQ-DC-02 | F-DC-02 | Decision messages in chat | Review this held reminder? |
| SEQ-DC-03 | F-DC-03 | Explain first | Review the explanation? |
| SEQ-DC-04 | F-DC-04 | Defaults and deadlines | Review this action before it expires? |
| SEQ-DC-05 | F-DC-05 | Ask Reeve | Review this answer? |
| SEQ-DC-06 | F-DC-06 | Notification and digest preferences | Receive a daily summary? |

## SEQ-DC-01 Decision message format

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Runtime
    participant Orchestrator
    participant Connector
    participant Ledger
    Note over Owner,API: Approve this reminder? Recommend: Approve with passkey
    Runtime->>API: Runtime requests a decision
    API->>App: API checks the action summary and holds it
    alt Valid and authorised
        Owner->>App: Owner approves the exact action with passkey
        API->>Ledger: API records the decision and releases only if still valid
    else Failed or unanswered
        API-->>Owner: Hold safely; the action is declined after 24 hours
    end
```

## SEQ-DC-02 Decision messages in chat

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Runtime
    participant Orchestrator
    participant Connector
    participant Ledger
    Note over Owner,API: Review this held reminder? Recommend: Open secure review
    API->>Connector: API creates a minimal notification
    Connector->>App: Connector delivers a review link
    alt Valid and authorised
        Owner->>App: Owner opens the secure review
        App->>API: API checks identity and expiry before showing the decision
    else Failed or unanswered
        API-->>Owner: Hold safely; the action is declined after 24 hours
    end
```

## SEQ-DC-03 Explain first

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Runtime
    participant Orchestrator
    participant Connector
    participant Ledger
    Note over Owner,API: Review the explanation? Recommend: Show explanation
    Owner->>App: Owner asks to explain the pending action
    App->>API: API retrieves the matching action summary
    alt Valid and authorised
        API->>App: API returns a short explanation
        App->>Owner: Owner returns to the unchanged decision
    else Failed or unanswered
        API-->>Owner: Hold safely; the action is declined after 24 hours
    end
```

## SEQ-DC-04 Defaults and deadlines

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Runtime
    participant Orchestrator
    participant Connector
    participant Ledger
    Note over Owner,API: Review this action before it expires? Recommend: Review now
    Runtime->>API: Runtime holds an action and records its deadline
    API->>App: API shows its deadline to the owner
    alt Valid and authorised
        Runtime->>API: Runtime checks whether the deadline has elapsed
        API->>Ledger: API records decline when the deadline passes
    else Failed or unanswered
        API-->>Owner: Hold safely; the action is declined after 24 hours
    end
```

## SEQ-DC-05 Ask Reeve

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Runtime
    participant Orchestrator
    participant Connector
    participant Ledger
    Note over Owner,API: Review this answer? Recommend: Review sources
    Owner->>App: Owner asks a business question
    App->>API: API supplies authorised context to the Orchestrator
    alt Valid and authorised
        API->>Orchestrator: Orchestrator returns a qualified answer
        API->>App: API presents the answer without executing an action
    else Failed or unanswered
        API-->>Owner: Hold safely; no action is taken if unanswered
    end
```

## SEQ-DC-06 Notification and digest preferences

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Runtime
    participant Orchestrator
    participant Connector
    participant Ledger
    Note over Owner,API: Receive a daily summary? Recommend: Use daily summary
    Owner->>App: Owner opens notification settings
    App->>API: API retrieves current preferences
    alt Valid and authorised
        Owner->>App: Owner chooses a delivery preference
        API->>Ledger: API saves it or reports that the old setting remains
    else Failed or unanswered
        API-->>Owner: Hold safely; current settings remain if unanswered
    end
```
