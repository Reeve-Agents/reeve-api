# Sequences: Experience (UX)

Proposed flows. A decision never grants approval by itself.

| ID | Serves | What it shows | Decision message |
|---|---|---|---|
| SEQ-UX-01 | F-UX-01 | Home overview | Review today’s decisions? |
| SEQ-UX-02 | F-UX-02 | Plain-words recipe editor | Save this recipe as a draft? |
| SEQ-UX-03 | F-UX-03 | Decision inbox | Review this held action? |
| SEQ-UX-04 | F-UX-04 | Desktop application | Install the available update? |
| SEQ-UX-05 | F-UX-05 | Mobile application | Continue when connected? |
| SEQ-UX-06 | F-UX-06 | Web application | Sign in again? |
| SEQ-UX-07 | F-UX-07 | English and Indonesian | Use Indonesian for your screens? |
| SEQ-UX-08 | F-UX-08 | Accessible and low-end experience | Use larger text? |
| SEQ-UX-09 | F-UX-09 | Guided first setup | Save your setup and continue later? |
| SEQ-UX-10 | F-UX-10 | The desk puts three things in order, says when it looked last, and shows what came in; nothing to decide is one line. | none of its own, each thing on the desk brings its message |
| SEQ-UX-11 | F-UX-11 | The map of places in the owner's words, a place that cannot be connected, an old reading, and leaving with everything. | Remove this shop? |

## SEQ-UX-01 Home overview

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Builder
    participant Auditor
    participant Runtime
    participant Ledger
    Owner->>App: Open Home
    App->>API: Request authorised summary
    API->>App: Return activity and freshness, or unavailable
    App->>Owner: Show decisions and the review choice
    alt Unavailable, changed or unanswered
        App-->>Owner: Safe default: nothing is approved or sent
    else Owner chooses an option
        App->>API: Submit choice within current permissions
        API-->>App: Return outcome or a refusal
    end
```

## SEQ-UX-02 Plain-words recipe editor

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Builder
    participant Auditor
    participant Runtime
    participant Ledger
    Owner->>App: Enter a recipe in plain words
    App->>API: Save an unapproved draft
    API->>Builder: Prepare a version for checking
    Builder->>Auditor: Submit the draft for independent checks
    Auditor-->>API: Report pass or failure
    API->>App: Return draft status, not active
    Note over Owner,API: Activation requires a passing check and approval of the exact version
    alt Unavailable, changed or unanswered
        App-->>Owner: Safe default: leave the draft unsaved, no automation starts
    else Owner chooses an option
        App->>API: Submit choice within current permissions
        API-->>App: Return outcome or a refusal
    end
```

## SEQ-UX-03 Decision inbox

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Builder
    participant Auditor
    participant Runtime
    participant Ledger
    API->>App: Provide held action and expiry
    App->>Owner: Show review or decline with impact
    Owner->>App: Choose review
    App->>API: Request current exact action before approval
    API-->>App: Show current summary or refuse a changed action
    Note over Owner,API: Owner approves the exact action with a passkey, and at 24 hours it is declined
    alt Unavailable, changed or unanswered
        App-->>Owner: Safe default: decline at 24 hours and record the outcome
    else Owner chooses an option
        App->>API: Submit choice within current permissions
        API-->>App: Return outcome or a refusal
    end
```

## SEQ-UX-04 Desktop application

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Builder
    participant Auditor
    participant Runtime
    participant Ledger
    Owner->>App: Launch installed desktop application
    App->>API: Request current workspace when online
    API->>App: Return authorised state or an error
    App->>Owner: Show status and update choice
    alt Unavailable, changed or unanswered
        App-->>Owner: Safe default: keep the current version
    else Owner chooses an option
        App->>API: Submit choice within current permissions
        API-->>App: Return outcome or a refusal
    end
```

## SEQ-UX-05 Mobile application

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Builder
    participant Auditor
    participant Runtime
    participant Ledger
    Owner->>App: Open installed mobile app
    App->>API: Request authorised current state
    API->>App: Return current state or connection failure
    App->>Owner: Show current or explicitly stale information
    alt Unavailable, changed or unanswered
        App-->>Owner: Safe default: no remote action is taken
    else Owner chooses an option
        App->>API: Submit choice within current permissions
        API-->>App: Return outcome or a refusal
    end
```

## SEQ-UX-06 Web application

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Builder
    participant Auditor
    participant Runtime
    participant Ledger
    Owner->>App: Open the web application
    App->>API: Request the current workspace
    API->>App: Return data or session expiry
    App->>Owner: Show the workspace or sign-in choice
    alt Unavailable, changed or unanswered
        App-->>Owner: Safe default: leave the action unchanged
    else Owner chooses an option
        App->>API: Submit choice within current permissions
        API-->>App: Return outcome or a refusal
    end
```

## SEQ-UX-07 English and Indonesian

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Builder
    participant Auditor
    participant Runtime
    participant Ledger
    Owner->>App: Choose a screen language
    App->>API: Save owner language preference
    API->>App: Return the saved preference or error
    App->>Owner: Render selected language or marked fallback
    alt Unavailable, changed or unanswered
        App-->>Owner: Safe default: keep the current language
    else Owner chooses an option
        App->>API: Submit choice within current permissions
        API-->>App: Return outcome or a refusal
    end
```

## SEQ-UX-08 Accessible and low-end experience

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Builder
    participant Auditor
    participant Runtime
    participant Ledger
    Owner->>App: Choose larger text
    App->>App: Reflow the decision without clipping controls
    App->>Owner: Present labelled choices and focus order
    Owner->>App: Review without approving
    alt Unavailable, changed or unanswered
        App-->>Owner: Safe default: retain current display settings
    else Owner chooses an option
        App->>API: Submit choice within current permissions
        API-->>App: Return outcome or a refusal
    end
```

## SEQ-UX-09 Guided first setup

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    participant Builder
    participant Auditor
    participant Runtime
    participant Ledger
    Owner->>App: Enter setup details
    App->>API: Save incomplete setup as draft
    API->>App: Return saved draft or failure
    App->>Owner: Offer continue later without starting work
    alt Unavailable, changed or unanswered
        App-->>Owner: Safe default: do not activate any workflow
    else Owner chooses an option
        App->>API: Submit choice within current permissions
        API-->>App: Return outcome or a refusal
    end
```

## SEQ-UX-10 The desk: one order of decisions

Serves F-UX-10.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Orch as Orchestrator
  participant Ledger
  Owner->>App: Open Reeve
  App->>API: What is open?
  API->>Orch: Promises, days that end today, faults, trials, one proposal
  Orch->>Orch: Money first, then what ends today, then one proposal
  alt A part could not be read
      App-->>Owner: The shop could not be read since 08.10, the rest is here
  end
  alt Nothing to decide
      App-->>Owner: Nothing needs you. Looked at 09.40
  else Something is open
      App-->>Owner: Three things, and "4 more"
      Owner->>App: Take the first
      App-->>Owner: Its own decision message, with Explain first
      Owner->>App: Answer
      API->>Ledger: Receipt of that decision
      App-->>Owner: The next one
  end
  opt Once a week
      Orch->>Ledger: Add up what came in after texts, trials that ended
      App-->>Owner: Rp1.350.000 came in after your texts. One change kept, one taken back
  end
  opt The owner pauses everything
      Owner->>App: Pause
      API->>Ledger: Receipt, paused
      App-->>Owner: Nothing leaves, trials wait, places are not read
  end
```

## SEQ-UX-11 Places: what Reeve may read and change

Serves F-UX-11.

```mermaid
sequenceDiagram
  participant Owner
  participant App as Reeve app
  participant API
  participant Connector
  participant Ledger
  Owner->>App: Open Places
  App->>API: Cards and states
  API-->>App: Reads, may change, key until, last look, cost
  App-->>Owner: Shop by files, web shop connected, chat by hand
  alt A place without a way in
      Owner->>App: Why can I not connect this one?
      App-->>Owner: It needs 30 orders in 30 days. This is the way by file
  else A key ended
      App-->>Owner: Figures are from Tuesday. Allow again?
  end
  Owner->>App: Remove a place
  App-->>Owner: DM "Remove this shop? Two automations stop, your figures stay" recommend: keep, one trial runs until Friday
  alt Remove
      Owner->>App: Remove
      API->>Connector: Delete the key
      API->>Ledger: Receipt, removed
      App-->>Owner: Gone. You can also take back the permission on the platform's page
  else Keep
      API->>Ledger: Receipt, kept
  end
  opt Leave Reeve
      Owner->>App: Take everything along
      API->>API: Book, promises, lessons and cards as plain files, no keys
      API->>Ledger: Receipt, export
      App-->>Owner: A folder you can open without Reeve
  end
```
