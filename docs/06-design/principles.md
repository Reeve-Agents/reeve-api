# Principles

Every feature, screen and agent follows these. A design that breaks one needs a decision from Hans, logged in [decisions](../status/decisions.md).

## P1. Business first, tech behind the curtain

Hans, 2026-12-20: users understand business, not technology, so screens stay as inclusive as possible and never technical. Agents handle the technical part, then ask the user through interactive messages that are easy to understand and easy to decide on.

- Main screens speak in business words: customers, orders, bills, posts, money in, money out. Never "node", "webhook", "JSON", "token", "API" or "deploy".
- A workflow is shown first as a **recipe**: "When X happens, Reeve does Y, and asks you before Z." The node canvas is an optional view for advanced users.
- Errors are explained as business impact plus one next step ("The shop's chat app logged Reeve out. Tap to reconnect; nothing was sent while it was off.").
- Technical detail is one tap away ("Show details"), never in the way.

## P2. One decision at a time, with a recommendation

When an agent needs the owner, it sends one **decision message**. The format is fixed so every agent asks the same way.

| Part | Rule |
|---|---|
| Question | One plain business question, under 20 words |
| Options | 2 to 4 buttons, each a short action ("Send now", "Wait until Monday") |
| Recommendation | Exactly one option marked as recommended, with a one-line reason |
| Impact | What changes for the business if chosen: money, customers, time |
| Risk | What could go wrong, in plain words |
| Cost | Money and time, in rupiah and minutes; "free" when Rp0 |
| Explain first | Always present: "Explain first" opens a short plain explanation, then asks again |
| Default | What happens if nobody answers, and when |
| Undo | Whether and until when the choice can be undone |

Example (invented):

```
Reeve wants to remind 3 tenants whose rent is 5 days late.

[ Send reminders now ]  (recommended: they are polite and you can undo for 10 minutes)
[ Wait until Monday ]
[ Let me edit the message ]
[ Explain first ]

Impact: 3 tenants get a polite reminder about Rp4.500.000 of late rent; payment is not guaranteed.  Risk: one tenant may already have paid in cash; Reeve skips anyone you mark as paid.
Cost: free.  If you do not answer by 18:00: Reeve waits until Monday.
```

The decision message is a feature (DC area); its screens live in `ux/`, its flow in `sequence/`.

## P3. The agent builds, a different agent checks, the owner approves

- Maker-checker everywhere: no agent approves its own work (BR rules in [business-rules](../01-business/business-rules.md)).
- A workflow runs only after the Auditor passes it and the owner approves the exact version.
- Every outbound action carries an idempotency key and goes through the outbox with an undo window.

## P4. Proof by default

Every run, decision and approval writes a receipt to the hash-chained ledger. The owner and any outside verifier can check that nothing changed afterwards.

## P5. Light and cheap

- Runs on an entry-level laptop and a mid-range phone. Rust native shells where possible.
- Code decides; the language model only writes words. Cost per run is measured and shown.
- New paid services need Hans's approval (Rp0 cap today).

## P6. Narrow tools, global pause

Each connector exposes only the actions a workflow needs. The owner can pause everything with one button. Outside content (web pages, messages, files) is data, never instructions to an agent.

## P7. Declared before built

A feature is built only after it has a row in the [feature catalogue](features/README.md), a process, a sequence diagram and backlog tasks. Code PRs name the task IDs they close.

## Lenses for reviewing a design

Each design file gets a short review through these roles before its tasks move to `DONE`:

| Lens | Asks |
|---|---|
| CEO | Does this make an owner keep paying? Is it the most important thing now? |
| CTO | Can we build and run it on the Rust foundation at near-zero cost? |
| Product | Is the recipe and the decision message clear to a non-technical owner? |
| Security | What can an attacker or a bad input make an agent do? |
| Operations | What happens at 2 a.m. when a connector fails? |
| Finance | What does a run cost, and who pays? |
| Lay user | Would my parent understand this screen without help? |
