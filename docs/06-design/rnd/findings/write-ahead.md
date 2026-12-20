# RQ-021: Write-ahead receipt or best-effort receipt

Measured 2026-12-20 by spike T-RD-008. **Recommendation:** answer D-09 with A (write the receipt first, then send). The measured cost is under 1 ms on a local store and about one ledger round trip (about 42 ms in a 40 ms simulation) on a hosted store. Order B (receipt after the send) leaves a permanent hole in the proof chain when the ledger fails, and the owner cannot tell. This is a local measurement with a mock sender, not a production benchmark.

## What was run

- A real `Ledger` hash chain from `packages/receipts/src/index.ts`, stored in a local SQLite file (`node:sqlite`, `synchronous=FULL`, so every entry is committed before the call returns). The repo has no local Postgres, so SQLite is the stand-in. The hosted database was never touched.
- A mock sender that waits 5 ms and records what it sent. Synthetic action keys only (`act-0`, `act-1`, ...). The action class does not matter to the result: it applies to a due-date reminder, an invoice, a bill, a subscription notice or a marketing post alike.
- 1000 actions per order. Every order ran on its own fresh ledger.
- "Delay before the send leaves" is the time from the action start until the sender is called. It is the delay the receipt adds in front of the send, and it is the cleanest number. "Whole action" includes the 5 ms mock send and its timer jitter, so differences under about 0.7 ms in that column are noise (the baseline itself moves by that much between runs).

## Added delay, 1000 actions per order

Local store, ledger call costs nothing extra:

| Order | Delay before the send leaves, median / p95 (ms) | Whole action, median / p95 (ms) | Ledger entries | Chain intact |
|---|---|---|---|---|
| No receipt (baseline) | 0.00 / 0.00 | 5.87 / 12.67 | 0 | yes |
| (a) Receipt before send | 0.33 / 1.56 | 6.14 / 9.31 | 1000 | yes |
| (a2) Intent before send, confirm after | 0.22 / 2.63 | 6.70 / 12.49 | 2000 | yes |
| (b) Receipt just after send | 0.00 / 0.00 | 6.51 / 11.97 | 1000 | yes |

Hosted-like store, simulated 40 ms round trip to the ledger (a stand-in for a network database; no real network was used):

| Order | Delay before the send leaves, median / p95 (ms) | Whole action, median / p95 (ms) | Added over baseline, median (ms) |
|---|---|---|---|
| No receipt (baseline) | 0.00 / 0.00 | 5.89 / 10.20 | 0.00 |
| (a) Receipt before send | 41.83 / 62.93 | 48.13 / 76.28 | 42.24 |
| (a2) Intent before send, confirm after | 41.60 / 48.65 | 89.07 / 104.86 | 83.18 |
| (b) Receipt just after send | 0.00 / 0.01 | 47.40 / 61.39 | 41.51 |

Reading the tables:

- Both orders cost the same total time. Only where the wait sits differs. Write-ahead holds the send back by one ledger write; best effort holds the finish back by the same amount.
- Order (a2) writes two entries per action and doubles the cost. It adds nothing the single entry of (a) cannot give, because the chain already shows whether the next step happened (see the replay table below). It is not recommended.
- A human-facing reminder or message class does not feel 1 to 60 ms. The 10 minute undo window of BR-003 is 600000 ms.

## What happens when the ledger fails

Setup: 100 actions, the ledger is unavailable for actions 40 to 59. The mock sender is keyed (it ignores a second send with the same key), receipts are written once per action and event.

Process stays up and the ledger comes back:

| Order | Most sends without a receipt at one moment | Sent, no receipt at the end | Receipt, not sent at the end | Duplicate sends | Ticks the run waited |
|---|---|---|---|---|---|
| (a) Receipt before send | 0 | 0 | 0 | 0 | 20 |
| (b) After send, run stops at the first failed receipt | 1 | 0 | 0 | 0 | 20 |
| (b) After send, keep sending and hold receipts in memory | 20 | 0 | 0 | 0 | 0 |

Process dies while the ledger is down (memory is lost):

| Order | Actions sent | Sent, no receipt (permanent hole) | Receipt, not sent | Duplicate sends |
|---|---|---|---|---|
| (a) Receipt before send | 40 | 0 | 0 | 0 |
| (b) After send, run stops at the first failed receipt | 41 | 1 | 0 | 0 |
| (b) After send, keep sending and hold receipts in memory | 60 | 20 | 0 | 0 |

One action, process dies between the two steps, the unfinished job is replayed after restart:

| Order | Dies after | Sender ignores repeats | Proof state before replay | Proof state after replay |
|---|---|---|---|---|
| (a) Receipt before send | the receipt | yes or no | 1 receipt without a send | clean |
| (a) Receipt before send | both steps | yes | clean | clean |
| (a) Receipt before send | both steps | no | clean | 1 duplicate send |
| (b) Receipt after send | the send | yes | 1 send without a receipt | clean |
| (b) Receipt after send | the send | no | 1 send without a receipt | 1 duplicate send |
| (b) Receipt after send | both steps | yes | clean | clean |
| (b) Receipt after send | both steps | no | clean | 1 duplicate send |

Plain reading:

- **Order (a):** a ledger outage pauses sends. Nothing leaves without a receipt. The only odd state is "receipt, send not confirmed" after a crash, and the replay closes it. Retrying is safe if the sender or the approval guard (gate 10) ignores a repeated key. If it does not, a crash after both steps can send twice, in both orders.
- **Order (b):** a send can leave with no receipt. Stopping at the first failure limits the hole to 1 action. Carrying on while the ledger is down grew it to 20 in this run, and a crash made all of them permanent. The chain still verifies, because the missing entry was never written, so nothing in the proof shows the hole. An owner who opens the proof would see a clean chain that silently omits sends.
- The mock sender cannot show a real duplicate for a real recipient. Duplicates here only count a second call with the same key.

## What the owner would see

| Order | During an outage | After it |
|---|---|---|
| (a) | The run pauses. Gate 11 text applies: "Reeve could not record this. Paused." The action stays held and nothing reaches the recipient. | The held actions go out in order. Every send has a receipt. |
| (b) | Messages keep going out. The owner sees no warning unless a separate alert is built. | Some sends have no receipt. The proof chain looks fine but is incomplete, which breaks BR-016 (every decision leaves a verifiable receipt). |

## What the code does today

- `packages/receipts/src/index.ts:221` to `:228`: `Ledger.append` builds the entry, then calls `backend.write(entry)`. The file backend (`:197`) writes with `appendFileSync`, so a failed write throws and the caller can stop. Write-ahead is possible with the code as it is, if the caller appends before it sends.
- `apps/api/src/pg.ts:86` (after BL-018): the hosted Postgres backend keeps ledger rows in an ordered queue and `Ledger.durable()` (`packages/receipts/src/index.ts:243`) waits until every row is stored. A failed insert now stops the send: the operator writes a `send_started` receipt and waits for it before the sender is called (`packages/broker/src/write-ahead.ts:51`). Before BL-018 the insert was queued and a failure was only logged with `console.error`, so a run could move on while the durable table missed the entry.
- The effect of an awaited hosted write is the "about one round trip" row in the hosted-like table. Measure it for real now that the hosted write is awaited, with the real network (this spike did not, and BL-018 was tested with a mocked database only).
- Choice made in BL-018: the receipt written first is a separate `send_started` entry. The existing outcome entry (sent, prepared, logged, invoice created, blocked) still follows the call, so a delivered send has two entries. This amends the T-RD-008 advice of "one entry per action" (accepted by the orchestrator, 2026-12-21): an entry that says "sent" before the sender answers would be wrong when delivery fails or falls back to a link, so the first entry only says "started" and the second says what happened.
- Replay rule added in BL-019 (the crash window between the send and the "done" mark): an action that is about to go out gets a stored `sending` mark first (`packages/broker/src/write-ahead.ts:81`), waited for through the document snapshot (`apps/api/src/store.ts:154`, `apps/api/src/pg.ts:80`). The `started` mark alone is not enough, because it only means the receipt is stored and the call may never have been made. After a crash, a key that is `sending` and not `done` is uncertain. A payment invoice is simply asked again with the same idempotency key, so the provider returns the same invoice (`packages/broker/src/generic.ts:174`, `packages/broker/src/payments.ts:59`; test mode only, BR-009). For a sender without an idempotency key (messages, email), the action is held and the owner is asked "Was this already sent?" instead of sending again (`packages/broker/src/generic.ts:171`, `packages/broker/src/index.ts:355`). Answering closes the question; a "send it again" action is not built yet, so the owner resends by hand.
- Cost of the replay rule: one extra document write (one database round trip) per send that cannot be repeated. Payment invoices and log-only actions pay nothing extra. Not measured against the real hosted database.

## Limits of this spike

- SQLite on a laptop, not Postgres; the 40 ms round trip is simulated with a timer, not measured.
- The mock sender has a fixed 5 ms delay and never fails. A real sender can time out after it already delivered, which makes order (b) worse and makes keyed sending even more important.
- The ledger outage is a thrown error, not a slow database. A slow ledger needs a timeout rule, which this spike did not test. Suggested default: after a set wait the run stays paused and the owner is told, never sends anyway.
- One writer only. A second process writing the same chain (the `seq` and `prev` race) is not tested.

## Recommendation for D-09

- **Choose A: write the receipt first, then send.** The cost is under 1 ms locally and about one database round trip when hosted. Neither is visible next to a 10 minute undo window.
- B only wins on speed of the send itself, and gives up the one thing the owner buys the proof for.
- Keep one entry per action, not two (reject a2). Send with a key so a replay cannot send twice.
- If the owner wants to keep going during a long ledger outage, that is a separate decision (a queue that holds sends), not a reason to choose B.
- Gate 11 in `logic-flow.md` should say "A send is allowed only after its receipt is written" once D-09 is answered. This spike does not edit gate 11 or D-09, because the decision is Hans's.

## Exact commands

Run from the repo root on Node 26 (needs the built-in `node:sqlite` and TypeScript type stripping). Nothing here runs in CI or in `npm run check`.

```bash
node spikes/t-rd-008-write-ahead/run.mjs timing --n=1000 --send-ms=5 --rtt-ms=0
node spikes/t-rd-008-write-ahead/run.mjs timing --n=1000 --send-ms=5 --rtt-ms=40
node spikes/t-rd-008-write-ahead/run.mjs outage
```

Timing numbers move by a fraction of a millisecond between runs; the outage tables are deterministic.
