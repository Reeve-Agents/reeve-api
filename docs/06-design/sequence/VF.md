# Sequences: Verification (VF)

One diagram per feature in [features/VF.md](../features/VF.md). Conventions and participants: [README.md](README.md). Each diagram names the decision message it raises (P2 format).

| ID | Serves | What it shows | Decision message |
|---|---|---|---|
| SEQ-VF-01 | F-VF-01 | Auditor plants defects and checks a version | The checker could not be satisfied, what now? |
| SEQ-VF-02 | F-VF-02 | Validator checks a draft before the outbox | Draft failed twice, skip it? |
| SEQ-VF-03 | F-VF-03 | Receipts chain, and a chain check on read | Chain break found, pause everything? |
| SEQ-VF-04 | F-VF-04 | Day root anchored on a test network | none, shown as a status |
| SEQ-VF-05 | F-VF-05 | Owner shares a proof page, a verifier checks it | Share a proof page? |
| SEQ-VF-06 | F-VF-06 | Tests rerun when a version or a tool changes | A tool changed, keep the old version? |
| SEQ-VF-07 | F-VF-07 | Names replaced before text leaves and restored on return | none, a block becomes a held draft |

## SEQ-VF-01 Independent Auditor

```mermaid
sequenceDiagram
    participant Orch as Orchestrator
    participant Builder
    participant Auditor
    participant Ledger
    actor Owner
    Orch->>Auditor: workflow and tests only, no Builder notes
    Auditor->>Auditor: plant defects, run workflow, count catches
    alt every defect caught
        Auditor-->>Orch: verdict pass, 24 of 24
        Auditor->>Ledger: verdict receipt
    else a defect slipped through
        Auditor-->>Builder: which defect, which rule
        Builder-->>Orch: fix, round 2 of 3
        Orch->>Auditor: check again
    end
    Orch->>Owner: after round 3, DM "Keep the old version?" recommend: yes
```

## SEQ-VF-02 Message Validator

```mermaid
sequenceDiagram
    participant Worker
    participant Validator
    participant Runtime
    participant Ledger
    actor Owner
    Worker->>Validator: draft with facts
    Validator->>Validator: fixed rules, amount, AI label, forbidden claims
    alt all rules pass
        Validator->>Runtime: stage draft
        Validator->>Ledger: receipt "draft passed"
    else rules broken
        Validator-->>Worker: which rules
        Worker->>Validator: second draft
        Validator->>Owner: DM "Draft failed twice, skip it?" recommend: skip
        Validator->>Ledger: receipt "held, not sent"
    end
```

## SEQ-VF-03 Receipt ledger

```mermaid
sequenceDiagram
    participant Runtime
    participant Ledger
    participant API
    actor Owner
    Runtime->>Ledger: new receipt with hash of the previous one
    Ledger->>Ledger: append only
    API->>Ledger: chain check on read
    alt chain intact
        Ledger-->>API: ok
    else break at receipt 88
        Ledger-->>API: first bad receipt
        API->>Owner: DM "Chain break found, pause everything?" recommend: pause
        Owner-->>API: answer, default pause at deadline
        API->>Runtime: global pause, see SEQ-CT-04
    end
```

## SEQ-VF-04 Anchor on a test network

```mermaid
sequenceDiagram
    participant API
    participant Ledger
    participant Anchor as Anchor (testnet)
    participant X as External service
    API->>Ledger: read the day's receipts
    API->>API: Merkle root of the leaves
    API->>Anchor: write root, test network only
    Anchor->>X: transaction
    alt confirmed
        X-->>Anchor: transaction id
        API->>Ledger: anchor receipt with link
    else network down
        API->>Ledger: receipt "anchor pending"
        Note over API: work continues, retry later
    end
```

## SEQ-VF-05 Public report

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant API
    actor Verifier as Public verifier
    participant Ledger
    Owner->>App: share last month
    App->>Owner: DM "Share a proof page for 7 days?" recommend: 7 days
    Owner-->>API: yes
    API->>API: link token, store only its hash
    API-->>Owner: link
    Verifier->>API: open link
    API->>Ledger: read receipts, no names
    API-->>Verifier: numbers, receipts, anchor link
    Verifier->>Verifier: recompute chain and anchor
```

## SEQ-VF-06 Test suite per version

```mermaid
sequenceDiagram
    participant API
    participant Auditor
    participant Runtime
    actor Owner
    participant Ledger
    API->>Auditor: version changed or tool definition changed
    Auditor->>Auditor: rerun the version's tests
    alt all pass
        Auditor->>Ledger: receipt "tests passed, version hash"
    else a test fails
        Auditor->>Ledger: receipt "tests failed"
        API->>Owner: DM "A tool changed, keep the old version?" recommend: yes
        API->>Runtime: new version stays unapproved
    end
```

## SEQ-VF-07 Pseudonyms

```mermaid
sequenceDiagram
    participant Worker
    participant Orch as Orchestrator
    participant API
    participant Model as External service (model)
    participant Runtime
    participant Connector
    Worker->>Orch: facts about "Sari"
    Orch->>API: replace names with aliases
    API-->>Orch: "Penghuni A", alias map stays inside Reeve
    Orch->>Orch: scan text for any known name
    alt clean
        Orch->>Model: prompt with alias
        Model-->>Orch: draft for "Penghuni A"
        Orch->>API: restore real name for the right person only
        Orch->>Runtime: stage draft
        Runtime->>Connector: send to that person
    else a name found
        Orch-->>Worker: call blocked, held draft
    end
```
