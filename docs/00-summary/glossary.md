# Glossary

Plain meanings of the words used in Reeve docs. Indonesian business words stay as they are because owners use them.

| Word | Meaning |
|---|---|
| ADR | Architecture Decision Record: a short file saying what was decided, why, and by whom |
| Anchor | Writing the ledger's Merkle root into a testnet transaction, so anyone can see it was not changed later. Proof only, never payment |
| Auditor | The checker agent. It writes its own tests from the rulebook and runs planted defects against the Builder's code |
| Autonomy ladder | Four levels an action class climbs with the owner's consent: ask, ask if unusual, do and report in the digest, do. See BR-001 |
| BR | Business rule, numbered BR-001 and up, owned by Hans |
| Builder | The maker agent. Turns SOP text into rule cards and Python code |
| Cicilan | Installment plan for an overdue bill |
| Connector | A narrow tool the agents can call (Telegram, Gmail, Sheets, Log) |
| Crew | The set of agents that act day to day (Operator, Worker, Validator, Ask) |
| Decision queue | Open choices waiting for Hans, at the top of `status/tracker.md` |
| Digest | The daily summary of what the agents did |
| Domain pack | Everything that changes from one kind of business to another (nouns, statuses, card types) |
| Freeze | A period when nothing judges or users can see may change |
| Kos | A boarding house; pack 1's running example |
| Ledger | Append-only, hash-chained list of receipts |
| Maker-checker | One agent makes, a different one checks; neither approves its own work |
| Meko | The context layer used for ContextCon: conversation traces with reasoning |
| Merkle root | One hash that stands for a whole batch of receipts |
| Outbox | Where automatic actions wait 10 minutes before they run, so the owner can undo them |
| Passkey | Fingerprint or face approval on the owner's device (WebAuthn) |
| Pseudonym | A stand-in name ("K03") used before any text leaves Reeve |
| Rail | A payment adapter (Stripe, Xendit, mock). Test mode only |
| Receipt | A record with hashes of code, inputs and results for one run or decision |
| Rule card | One structured rule (trigger, condition, action) the compiler turns into code |
| Sandbox | An isolated microVM where generated code runs with outbound network denied |
| SOP | Standard operating procedure: how the business works, in the owner's words |
| Tagihan | A bill (rent, deposit) |
| Validator | Code that checks every drafted message against fixed rules before it can be sent |
| Worker (crew) | The crew agent that writes message drafts. Not the same as a worker agent that writes code |
