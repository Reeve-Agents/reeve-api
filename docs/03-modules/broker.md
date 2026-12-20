# packages/broker

Checked against code: 2026-12-18 @ 13b85c9.

## Purpose
The Operator. Runs an approved rulebook over a payment rail in test mode: bills, reminders, messages, tenant replies, exceptions and refunds. It only takes actions that were approved with the rulebook; irreversible ones (refunds, held actions) need an owner passkey. When no automatic channel can deliver a message, it prepares a WhatsApp click-to-send link instead of sending.

## Business rules
- [BR-009: Payments in test mode only; live keys are refused](../01-business/business-rules.md)
- [BR-011: Agents message tenants only through approved channels](../01-business/business-rules.md)

## Code location
- Folder: `packages/broker/src/` (5 files, 1085 lines)
- Files: `generic.ts`, `index.ts`, `messages.ts`, `minimarket.ts`, `payments.ts`

## In and out
```mermaid
flowchart LR
  RB[Approved rulebook] --> O[Operator]
  SB[Sandbox: rules.py over the month] --> O
  O -->|invoices, transfers| R[Payment rail, test mode]
  O -->|messages| C[Telegram, Gmail, or WhatsApp link]
  T[Tenant reply] -->|classifier: 4 intents| O
  O -->|operation entries| L[Ledger]
  O -->|refund, held action| PK[Owner passkey]
```

## Data
Operation records live in the workspace document (`operations` in `apps/api/src/store.ts:91`). Every action is written to the ledger.

## Config
Env names only; values live in the gitignored `.env`.
- None.

## Tests
- `packages/broker/test/generic.test.ts`
- `packages/broker/test/messages.test.ts`
- `packages/broker/test/operator.test.ts`
- `packages/broker/test/payments.test.ts`
- `packages/broker/test/replies.test.ts`
- `packages/broker/test/whatsapp.test.ts`

## Known failures
- No LLM configured: every tenant reply goes to the owner (intent `none`).
- Model call fails: the reply is marked with the error and handed to the owner.
- WhatsApp: Reeve cannot see delivery; `message_sent_by_owner` is the owner's word.

## Status
Live in the deployed API for the demo workspace, test mode only.

## Next slice: apps/broker

The Operator logic runs inside the API process for now. `apps/broker` is where it moves when the broker is deployed on its own (not built yet):

- Runs outside every sandbox. The only component that holds real keys.
- Placeholder to real key swap on egress, per allowed host and action (keyless agents).
- Spending mandates checked before every payment.
- Irreversible actions (refund, payout, new subscription) require an owner passkey assertion.
- Executes the payment rail adapters from `reeve-payments` (Stripe now; Xendit payouts after gateway approval).
- Holds `COMPOSIO_API_KEY`; sandboxes never see it.

Deploying it is a separate decision: `[AWAITING DECISION: host and timing; any paid host needs approval under the Rp0 rule]`.

## History
- First commit: `2bce4c6 2026-10-20 Initial import from the reeve monorepo`
- Last change before this card: `eb05ad0 2026-11-21 feat: cost meter and WhatsApp click-to-send (carried over from the main checkout)`
- Commits touching this folder: 3
- 2026-12-18: card written (docs protocol setup).

## Uncertain sends

A send left in progress is held for the owner. The broker saves the original call before sending and requires an owner passkey for either answer. A confirmed earlier send writes a receipt without another call. An approved retry uses the saved call and original action key. Payment connectors receive the same provider idempotency key, but the provider must enforce it; this is not a universal guarantee against duplicate charges. Non-idempotent channels cannot guarantee exactly-once delivery after an ambiguous result. The current store is single-replica only.

A send-check held for 24 hours is declined on an operation read, an owner decision, or an enabled scheduler tick. An offline or stopped process cannot update its status until it resumes. Legacy questions without the saved call cannot be retried and fail closed. A crash after the approved answer is stored but before or during the call can leave the outcome unknown and requires manual review. The general held-action expiry work in T-DC-004 remains open.
