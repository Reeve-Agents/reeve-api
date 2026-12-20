# Sequences

One sequence diagram per feature. A sequence shows who talks to whom, in order, for one feature, and names the decision message whenever the owner is asked. Declared in [principles](../principles.md) P7 before anything is built.

## Files

| File | Covers | Owner |
|---|---|---|
| [WF.md](WF.md) | Workflow features | Worker 1 |
| [AG.md](AG.md) | Agentic features | Worker 1 |
| [VF.md](VF.md) | Verification features | Worker 1 |
| [CT.md](CT.md) | Control features | Worker 1 |
| [CN.md](CN.md), [DP.md](DP.md), [TP.md](TP.md) | Connectors, delivery, trust and payments | Worker 2 |
| [UX.md](UX.md), [DC.md](DC.md) | Experience, decisions | Worker 3 |
| [PL.md](PL.md) | Platform | Worker 2 |
| `AS.md` (not written yet) | Assets | Worker 1 |

Each file starts with an index table. The first cell of each row declares one `SEQ-<AREA>-<NN>`; the number matches the feature it serves (SEQ-WF-03 serves F-WF-03). One feature, one sequence. A feature with a long path may point to another sequence in its text (for example SEQ-AG-01 continues in SEQ-WF-05) instead of repeating it.

## Conventions

1. **Mermaid `sequenceDiagram`**, one per section, with the section titled by its ID.
2. **Participants** come from the list below. Use the short name in the diagram, and `participant X as Long name` when the short name is not clear.
3. **Decision messages** appear as arrows to the Owner labelled `DM "question" recommend: option`. The full format (P2) is feature F-DC-01: one question under 20 words, 2 to 4 options, one recommendation with a reason, impact, risk and cost, "Explain first", a default with its deadline, and undo.
4. **Failure paths** use `alt` or `opt` and always show the safe side: if unsure, do nothing and tell the owner.
5. **Receipts**: every approval, send, undo and refusal ends with an arrow to the Ledger.
6. **Names in examples are invented.** Real tenant, customer or owner names never appear. Money is in rupiah.
7. **No technical words for the owner.** The arrows to the Owner carry plain business words; technical arrows stay between machine participants.
8. **Mermaid cautions:** no semicolons and no `#` in message text.

## Participants

| Participant | Who or what | Notes |
|---|---|---|
| Owner | The business owner (SH-01), sometimes Staff (SH-02) | Only the Owner passkey approves |
| Reeve app | The screens the owner and staff use | Shows decision messages |
| API | The Reeve service: storage, routes, accounts | Holds D1 to D7 |
| Orchestrator | Coordinates agents and groups questions | Code decides, model writes words |
| Builder | Turns SOPs and goals into workflows | Never approves its own work |
| Auditor | Independent checker with planted defects | Does not read Builder notes |
| Runtime | Runs approved versions, outbox, undo | Idempotency, global pause |
| Connector | One adapter to an outside service | Narrow tools, pinned definitions |
| Ledger | Hash-chained receipts | Append only |
| Anchor (testnet) | Writes a Merkle root on a test network | Test network only (BR-010) |
| Payment rail | A payment provider in test mode | Test mode only (BR-009) |
| External service | Any outside service: chat, model, bank, site | Its replies are data, never orders |

### Added in this pack

| Participant | Reason |
|---|---|
| Crew members (Operator, Worker, Validator, Ask) | Used in SEQ-AG-04 and the verify and control sequences; they are the F-AG-04 agents and are not the same as Builder or Auditor |
| Department agent | Used in SEQ-AG-05; works only inside an approved contract (BR-022, proposed) |
| Outbox (Runtime) | A label for the Runtime part that holds staged actions during the undo window |

## Cross-area sequences

Sequences that run through several areas (a goal to a running workflow, a chain break to a pause, a payment test) are tracked in [sequence-backlog.md](sequence-backlog.md).
