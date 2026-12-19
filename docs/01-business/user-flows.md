# User flows

Checked against code: 2026-12-18 @ 13b85c9. Status per flow: live / ready, not deployed / draft.

## 1. Owner sets up the business (live in the demo)

```mermaid
sequenceDiagram
  actor O as Owner
  participant B as Builder
  participant A as Auditor
  participant S as Sandbox
  participant L as Ledger
  O->>B: SOP text in plain words
  B->>B: rule cards + Python code + own tests
  B->>A: rulebook (not the Builder's tests)
  A->>S: own tests + planted defects
  S-->>A: results
  A-->>O: verdict and open questions
  O->>L: passkey approval (receipt)
```

- Rules touched: BR-004, BR-016. Code: `packages/pipeline/`, `apps/api/src/app.ts`.

## 2. Daily billing tick (live in the demo, real sending off)

```mermaid
flowchart TD
  T[08:00 WIB tick] --> C{Bill unpaid?}
  C -- no --> N[Nothing]
  C -- yes --> D{Days late}
  D -- 3 or 10 --> R[Reminder: ladder level decides ask or stage]
  D -- 7 or more --> F[Late fee: always ask the owner]
  D -- 14 --> NO[Formal notice]
  R --> OB[Outbox: 10-minute undo]
  OB --> CH[Telegram / Log connector]
```

- Rules touched: BR-001 to BR-008, BR-011, BR-019. Code: `packages/crew/src/livetick.ts`, `apps/api/src/meko-ticker.ts`.

## 3. Prospect asks about a room (live in the demo)

1. A message arrives (Telegram bot or simulated).
2. The Operator searches context first (past replies, availability).
3. Topic on the whitelist: the Worker drafts, the Validator checks, the reply goes out at the class's ladder level. Otherwise the owner gets the question.
- Rules touched: BR-012, BR-013, BR-014. Code: `packages/crew/src/playbook.ts`, `packages/crew/src/validator.ts`.

## 4. Owner asks a question (live)

- "Tanya usaha": the read-only Ask agent answers from receipts with citations, names masked. Rules: BR-014, BR-015.

## 5. Anyone verifies a decision (live)

- Public traces page: pick a decision, press "Cek"; the browser recomputes the receipt hash, the chain and the Merkle proof against the anchored root. Rule: BR-016.

## 6. Agent departments act for the owner (draft)

- `[AWAITING DECISION: department list, connectors and approval bounds; see ADR-0004]`.
