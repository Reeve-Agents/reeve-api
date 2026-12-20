# Evaluation

Checked against code: 2026-12-18 @ 13b85c9.

**In short:** Reeve does not trust a model because it sounds right. Generated rules must catch every planted defect, and every model output passes a fixed check before it is used.

| What is measured | How | Pass bar | Where |
|---|---|---|---|
| Generated rules are correct | Auditor plants defects and runs the spec in the sandbox | Every defect caught (score 1) | `packages/auditor/src/index.ts:14`, `packages/auditor/test/auditor.test.ts` |
| Builder output shape | Flat schema to rulebook | Schema passes | `packages/llm/test/flat.test.ts` |
| Drafts stay factual | Validator on every draft | No invented price, link or name; AI label present | `packages/crew/src/validator.ts:24` |
| Reply labels | Classifier tests | Known replies get the right label | `apps/api/test/operator-llm.test.ts` |
| Ask cap and fallbacks | Unit tests | Cap enforced, truncation handled | `apps/api/test/ask-llm.test.ts` |
| Cost | Cost meter on every call | Known price or "unknown" | `packages/llm/test/usage.test.ts` |
| Public decisions verify | Meko trace check | All public decisions verify | `packages/meko/src/verify.ts:57` |

## Latest numbers

- Meko demo, 2026-11-23: 61 planted defects in the CreateOS microVM; Merkle root of 119 receipts anchored on Monad testnet; 118 public decisions verify. The 119th leaf is the Auditor's audit receipt, not a decision (production ledger count confirmed 2026-12-20: 118 decisions, 1 receipt, 1 anchor). See [receipts](../03-modules/receipts.md).
- Test suite at 13b85c9: 408 passed, 1 skipped (see [tracker](../status/tracker.md)).

## Missing

- BL-008: synthetic offline adversarial replies exercise broker guards with stub classifiers (`packages/broker/test/replies.test.ts`). A live model score was not run under the Rp0 cap. Real consented replies and model evaluation remain outstanding. An injected promise can hold reminders for at most 30 days, never mark a payment.
- Builder accuracy across many real SOPs, not only the three sample businesses (BL-009).
