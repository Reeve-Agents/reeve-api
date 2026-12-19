# End-to-end log

One row per real run through the whole product. Only facts that were seen; anything not seen is `[AWAITING DATA]`.

| Date | What ran | Where | Result | Evidence |
|---|---|---|---|---|
| 2026-10-18 | CreateOS sandbox: create, upload 40 files, run, destroy; egress blocked | CreateOS | Pass | reeve-api README status table |
| 2026-10-18 | Claude compile, CreateOS run (3.9 s), timeline, owner passkey with a real authenticator | Local API + web | Pass | reeve-api README status table |
| 2026-10-19 | Operator billed 30 rooms with Stripe test invoices; overpayment refunded | Stripe test mode | Pass | reeve-api README status table |
| 2026-10-19 | Xendit Payment Session paid on hosted test checkout; half refund accepted | Xendit test mode | Pass (refund pending, async) | reeve-api README status table |
| 2026-10-19 | Composio test email sent through the broker path | Composio | Pass | reeve-api README status table |
| 2026-11-13 | Auditor planted defects: Kos Melati 61/61, Minimarket 67/67, Bimbel Cerdas 70/70 | CreateOS | Pass | reeve-api README Auditor section |
| 2026-11-23 | Meko seed: 61 defects in microVM, 5 Haiku calls, 119 receipts anchored on Monad testnet, 118 public decisions verify | Meko Cloud + CreateOS | Pass | reeve-api README live section |
