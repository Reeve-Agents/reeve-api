# Sequences: Agentic (AG)

One diagram per feature in [features/AG.md](../features/AG.md). Conventions and participants: [README.md](README.md). Each diagram names the decision message it raises (P2 format).

| ID | Serves | What it shows | Decision message |
|---|---|---|---|
| SEQ-AG-01 | F-AG-01 | SOP in, rule cards and tests out, gaps become questions | Which late fee is right? |
| SEQ-AG-02 | F-AG-02 | Goal in, recipe variants out | Which recipe for unpaid bills? |
| SEQ-AG-03 | F-AG-03 | Questions grouped, three per round, default at deadline | any question, P2 format |
| SEQ-AG-04 | F-AG-04 | Operator, Worker, Validator and Ask on one tick | Draft failed twice, skip it? |
| SEQ-AG-05 | F-AG-05 | A department works inside its contract | Turn on this department? |
| SEQ-AG-06 | F-AG-06 | Memory learned, shown and corrected | Remember this? |
| SEQ-AG-07 | F-AG-07 | Model routing and a limit check before each call | Raise the AI limit? |
| SEQ-AG-08 | F-AG-08 | Ask explains a run from records | Change this rule? |

## SEQ-AG-01 SOP to rule cards and code

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant Orch as Orchestrator
    participant Builder
    participant Auditor
    Owner->>App: paste SOP
    App->>Orch: SOP text as data
    Orch->>Builder: parse into rule cards
    Builder-->>Orch: cards plus gaps
    alt gaps found
        Orch->>Owner: DM "Late fee 5% or 10%?" recommend: the figure used on past bills
        Owner-->>Orch: 5%
    end
    Orch->>Builder: compile cards to code and tests
    Builder-->>Orch: draft workflow
    Orch->>Auditor: check
    Auditor-->>Orch: verdict
    Orch-->>Owner: recipe in plain words, next step SEQ-WF-05
```

## SEQ-AG-02 Goal to workflow

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant Orch as Orchestrator
    participant Builder
    participant Auditor
    Owner->>App: "I want fewer unpaid bills"
    App->>Orch: goal
    Orch->>Orch: choose recipe shapes by code from known packs
    Orch->>Builder: draft up to 3 variants
    Builder-->>Orch: variants with impact, risk, cost
    Orch->>Auditor: check each variant
    Auditor-->>Orch: verdicts
    Orch->>Owner: DM "Which recipe?" recommend: remind only
    Owner-->>Orch: picks one, or the default is nothing starts
    Orch-->>App: draft goes on to SEQ-WF-05
```

## SEQ-AG-03 Clarifying questions

```mermaid
sequenceDiagram
    participant Agent as Builder or Worker
    participant Orch as Orchestrator
    actor Owner
    participant API
    participant Ledger
    Agent->>Orch: gaps, 7 found
    Orch->>Orch: group, rank, keep 3 for this round
    Orch->>Owner: 3 DMs, one at a time, each with recommendation and deadline
    Owner-->>Orch: answers
    Orch->>API: save answers as business memory
    API->>Ledger: receipt per answer
    alt no answer at deadline
        Orch->>Ledger: receipt "no answer, default applied"
    end
    Orch->>Owner: next 3 questions
```

## SEQ-AG-04 Crew

```mermaid
sequenceDiagram
    participant Operator
    participant Worker
    participant Validator
    participant Outbox as Outbox (Runtime)
    actor Owner
    participant Ask
    Operator->>Worker: draft reminder for room 4
    Worker-->>Validator: draft
    alt passes
        Validator-->>Outbox: stage with undo window
    else fails
        Validator-->>Worker: broken rules
        Worker-->>Validator: second draft
        Validator-->>Owner: DM "Draft failed twice, skip it?" recommend: skip
    end
    Owner->>Ask: "why did room 4 get a reminder?"
    Ask-->>Owner: answer from records, read only
```

## SEQ-AG-05 Department agents

```mermaid
sequenceDiagram
    actor Owner
    participant Orch as Orchestrator
    participant Dept as Department agent
    participant Runtime
    participant Connector
    participant Ledger
    Owner->>Orch: turn on Marketing
    Orch->>Owner: DM "Turn on with these limits?" recommend: drafts only
    Owner-->>Orch: approve contract with passkey
    Orch->>Ledger: receipt "contract hash approved"
    Dept->>Runtime: propose post, tool, arguments
    Runtime->>Runtime: check tool pin, budget, approval matches action
    alt all checks pass
        Runtime->>Connector: act once with idempotency key
        Runtime->>Ledger: receipt in department chain
    else any check fails
        Runtime->>Ledger: receipt "refused, reason"
    end
```

## SEQ-AG-06 Business memory

```mermaid
sequenceDiagram
    participant Worker
    participant Orch as Orchestrator
    participant API
    actor Owner
    participant App as Reeve app
    Worker->>Orch: pattern seen 3 times, room 4 pays in cash
    Orch->>Owner: DM "Remember that room 4 pays in cash?" recommend: yes
    Owner-->>Orch: yes
    Orch->>API: save fact with source and date
    Owner->>App: open "What Reeve knows"
    App->>API: list facts
    API-->>App: facts with Correct and Forget
    Owner->>App: Forget
    App->>API: delete fact
```

## SEQ-AG-07 Model routing and cost control

```mermaid
sequenceDiagram
    participant Orch as Orchestrator
    participant API
    participant Model as External service (model)
    actor Owner
    Orch->>Orch: does this step need words, decided by code?
    alt code only
        Orch->>Orch: run in code, cost Rp0
    else needs words
        Orch->>API: spent plus price within limit?
        alt within limit
            Orch->>Model: pseudonymised prompt
            Model-->>Orch: text
            Orch->>API: record usage in rupiah
        else over limit
            Orch->>Owner: DM "Raise the AI limit?" recommend: keep, use templates
            Orch->>Orch: use template, no call
        end
    end
```

## SEQ-AG-08 Explain a run

```mermaid
sequenceDiagram
    actor Owner
    participant App as Reeve app
    participant Ask
    participant API
    participant Ledger
    Owner->>App: "why did Reeve skip tenant 3?"
    App->>Ask: question
    Ask->>API: read run and step records
    Ask->>Ledger: read receipts
    Ask-->>App: sentences, each with a record link
    App-->>Owner: answer
    alt no record found
        Ask-->>Owner: "I have no record of that"
    end
    opt owner wants a change
        App->>Owner: DM "Change this rule?" opens SEQ-AG-01
    end
```
