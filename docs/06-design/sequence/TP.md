# Template sequence diagrams

One diagram per template feature. The index below declares the diagram IDs. Participants are the shared set: Owner, Reeve app, API, Orchestrator, Builder, Auditor, Runtime, Connector, Ledger, Anchor (testnet), Payment rail, External service. Only the ones that matter in a diagram are drawn. Detail for each feature is in [../features/TP.md](../features/TP.md).

| ID | Feature | Shows |
|---|---|---|
| SEQ-TP-01 | F-TP-01 Template gallery | Owner picks a recipe and Reeve fits it to the business |
| SEQ-TP-02 | F-TP-02 Import workflow files | Untrusted file translated, unsupported parts listed, nothing runs before approval |
| SEQ-TP-03 | F-TP-03 Share a recipe | Private details removed, owner previews and approves, share link made |
| SEQ-TP-04 | F-TP-04 Rank templates by real use | Nightly counts of finished runs, no owner data, review of sudden jumps |
| SEQ-TP-05 | F-TP-05 Template safety review | Independent Auditor with planted defects before a template is listed |
| SEQ-TP-06 | F-TP-06 Localise a template | Language, currency and local apps adapted, Validator guards meaning |
| SEQ-TP-07 | F-TP-07 Update notice | New version offered, fresh audit and approval, keep-old branch |

## SEQ-TP-01 Template gallery

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Builder
    participant Auditor
    participant Ledger
    Owner->>App: Open "Start from a ready-made recipe"
    App->>API: Get recipes for my business type
    API-->>App: Recipe cards with needs and cost
    Owner->>App: Tap "Use this recipe"
    App->>API: Fit recipe to my business
    API->>Builder: Adapt recipe using profile
    Builder-->>API: Draft recipe in plain words
    API->>Auditor: Check the draft with planted defects
    alt Audit passes
        Auditor-->>API: Pass
        API-->>App: Decision message "Pick a starting recipe"
        Owner->>App: Approve exact version (passkey)
        App->>API: Approval
        API->>Ledger: Receipt: template chosen and version approved
    else Audit fails
        Auditor-->>API: Fail with the missed defect
        API->>Builder: Fix and resubmit
        API-->>App: "Reeve is fixing this recipe, nothing ran"
    end
```

## SEQ-TP-02 Import workflow files

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Orchestrator
    participant Builder
    participant Auditor
    participant Ledger
    Owner->>App: Drop a workflow file
    App->>API: Upload file as untrusted text
    API->>Orchestrator: Read file, never run it
    Orchestrator->>Orchestrator: Strip keys and hidden instructions
    alt File unreadable or hostile
        Orchestrator-->>API: Quarantine and log finding
        API-->>App: "This file could not be used. Nothing changed."
        API->>Ledger: Receipt: file rejected
    else File readable
        Orchestrator->>Builder: Translate supported steps
        Builder-->>API: Recipe plus lists: can, other way, cannot yet
        API-->>App: Decision message "Import what Reeve can"
        Owner->>App: Choose "Import 3 of 11 steps"
        App->>API: Confirm import
        API->>Auditor: Check translated recipe
        Auditor-->>API: Pass or fail
        API->>Ledger: Receipt: import report and audit result
        API-->>App: Draft ready for owner approval
    end
```

## SEQ-TP-03 Share a recipe

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Orchestrator
    participant Ledger
    Owner->>App: Tap "Share this recipe"
    App->>API: Share approved version
    API->>Orchestrator: Remove names, numbers, keys, notes
    Orchestrator-->>API: Clean copy plus list of removed details
    API-->>App: Preview "This is exactly what others will see"
    alt Owner approves
        Owner->>App: Approve share (passkey)
        App->>API: Approval
        API->>Ledger: Receipt: template made from approved version
        API-->>App: Share link ready
    else Owner declines or recipe not approved
        Owner->>App: Keep private
        App->>API: Cancel
        API-->>App: Nothing shared
    end
    Owner->>App: Later: "Stop sharing"
    App->>API: Remove listing and link
    API->>Ledger: Receipt: sharing stopped
```

## SEQ-TP-04 Rank templates by real use

```mermaid
sequenceDiagram
    participant Runtime
    participant API
    participant Orchestrator
    participant Ledger
    participant Owner
    Runtime->>API: Counts of finished approved runs per template (no owner data)
    API->>Orchestrator: Build ranking
    Orchestrator->>Orchestrator: Drop counts under 5 businesses, apply 14 day rule
    alt Sudden jump or unusual accounts
        Orchestrator-->>API: Hold for Reeve team review
        API->>Ledger: Receipt: ranking held
    else Normal
        Orchestrator-->>API: New order
        API->>Ledger: Receipt: ranking published
    end
    Owner->>API: Open gallery
    API-->>Owner: Templates in real-use order, "New" where too few
```

## SEQ-TP-05 Template safety review

```mermaid
sequenceDiagram
    participant Owner as Owner (author)
    participant App as Reeve app
    participant API
    participant Builder
    participant Auditor
    participant Ledger
    Owner->>App: Submit template for the gallery
    App->>API: Template package
    API->>Auditor: Test with planted defects
    alt Auditor catches all defects and none found in template
        Auditor-->>API: Pass with report
        API->>Ledger: Receipt: audit passed
        API-->>App: Reeve team decision "List this template" then listed with badge
    else Defect missed or found
        Auditor-->>API: Fail with the missed defect
        API->>Builder: Return to author for a fix
        API-->>App: "Needs changes" with plain reasons
        API->>Ledger: Receipt: audit failed
    end
```

## SEQ-TP-06 Localise a template

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Builder
    participant Auditor
    participant Connector
    Owner->>App: Start a template
    App->>API: Template plus business profile
    API->>Builder: Adapt language, currency, dates
    Builder->>Connector: Is the local app available?
    alt Local app has a connector
        Connector-->>Builder: Available
    else No connector yet
        Connector-->>Builder: Not available
        Builder-->>API: Use a spreadsheet for now or request the app
    end
    Builder-->>API: Localised draft
    API->>Auditor: Check meaning of prices and dates is unchanged
    Auditor-->>API: Pass or block with original beside new text
    API-->>App: Decision message "Which language for customers?"
    Owner->>App: Choose and approve exact version
```

## SEQ-TP-07 Update notice

```mermaid
sequenceDiagram
    participant Owner
    participant App as Reeve app
    participant API
    participant Builder
    participant Auditor
    participant Ledger
    API-->>App: Notice: new version, what changed and why
    Owner->>App: Tap "Show me what changed"
    App-->>Owner: Side-by-side recipe
    alt Owner updates
        Owner->>App: Choose "Update"
        App->>API: Request update
        API->>Builder: Merge owner edits into new version
        Builder-->>API: Draft version
        API->>Auditor: Fresh audit
        Auditor-->>API: Pass
        Owner->>App: Approve exact version (passkey)
        API->>Ledger: Receipt: updated version approved
    else Owner keeps old version
        Owner->>App: Choose "Keep mine"
        App->>API: Keep
        API->>Ledger: Receipt: update declined
    end
    Note over API,Owner: Safety pull pauses the recipe until the owner decides
```
