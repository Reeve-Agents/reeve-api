# AI safety

Checked against code: 2026-12-18 @ 13b85c9.

**In short:** a model can write words and suggest structure. It cannot move money, pick who gets a message, or change a rule on its own. Every one of those goes through code, a check, and often the owner's passkey.

```mermaid
flowchart LR
  M[Model output] --> S{Schema check}
  S -- fails --> X[Rejected, logged]
  S -- passes --> V{Validator}
  V -- fails --> X
  V -- passes --> L{Autonomy level of this action class}
  L -- needs owner --> O[Owner approves with passkey]
  L -- earned --> U[Sent after 10 min undo window]
  O --> R[Receipt in ledger]
  U --> R
```

## Guards

| Guard | What it stops | Rule | Code |
|---|---|---|---|
| Code decides | Model inventing amounts, dates, fees | BR-004 | `packages/crew/src/tagihan.ts:34` |
| Schema-bound output | Free text where structure is needed | BR-004 | `packages/llm/src/schemas.ts:25` |
| Validator | Made-up prices, links, names; missing AI label | BR-012 | `packages/crew/src/validator.ts:24` |
| Autonomy ladder | Acting before trust is earned | BR-001, BR-002 | `packages/crew/src/ladder.ts:8` |
| Undo window | Mistakes going out at once | BR-003 | `packages/crew/src/ladder.ts:31` |
| Whitelisted topics | Prospect bot talking about anything | BR-013 | `packages/crew/src/playbook.ts:65` |
| Pseudonyms | Tenant names leaving Reeve | BR-014 | `packages/meko/src/pseudonym.ts:12` |
| Read-only Ask | Questions turning into actions | BR-015 | `packages/crew/src/ask.ts:30` |
| Auditor | Wrong generated rules | none yet | `packages/auditor/src/index.ts:14` |
| Live keys refused | Real money in a demo | BR-009 | `apps/api/src/server.ts:125` |
| Sandbox | Generated code touching keys or network | none yet | `packages/sandbox/src/index.ts:150` |

## Prompt injection

Tenant messages and uploaded SOPs are data. They are never put into the system prompt, and a reply can only be classified into fixed labels (`apps/api/src/operator-llm.ts:64`). Anything else is held for the owner.

## Known gaps

- BL-008 has a synthetic offline reply set and stub-classifier tests in `packages/broker/test/replies.test.ts`. Unconfirmed payments go to the owner even if the stub says paid; unknown output and classifier failures go to the owner. An injected reply that the model reads as a promise can do what a real promise does: hold reminders for at most 30 days, with the invoice still open and nothing paid; a later date goes to the owner. These tests do not measure live model resistance or prove safety for all inputs. No paid model evaluation was run (Rp0 cap).
