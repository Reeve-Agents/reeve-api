# Vision and problem

Checked against code: 2026-12-20 @ e64de99.

## In one paragraph

A small-business owner in Indonesia (a boarding house, a minimarket, a tutoring centre) runs the business from their head and a chat app. Reeve lets them write how the business works in plain words, then runs it for them with AI agents, and proves every step: what was decided, why, and that the record was not changed afterwards. The goal from 2026-12-18 is a **mature one-person company of AI departments**: departments (operations, finance, content and video, customer service, audit) that act on the owner's behalf through many connectors, while the owner keeps the big decisions. Reeve is the platform; a boarding house, a minimarket or a dairy cooperative are showcase examples, not the focus. Finance is the first demo department and Marketing (draft, owner approves, then publish through the approved workflow) the second. Departments are example cases: Reeve starts empty and the agent builds any workflow the user wants. Once the user approves a workflow, it really acts, but only as that approved workflow says (KEP-17, 2026-12-21).

## The problem

- Owners repeat the same work every month: bills, reminders, late fees, answering prospects, posting listings.
- Hiring staff costs more than a small business earns. Generic chatbots answer, but nobody can check why they did what they did.
- Automation that moves money or talks to customers needs trust: a mistake costs money or a customer.

## How Reeve answers it

| Need | Reeve's answer | Where |
|---|---|---|
| Owner writes rules once | SOP text becomes rule cards, then code | `packages/builder/`, [builder card](../03-modules/builder.md) |
| Rules are checked by someone else | An independent Auditor with planted defects (maker-checker) | `packages/auditor/`, [auditor card](../03-modules/auditor.md) |
| The owner stays in charge | Passkey approval; autonomy is earned per action class and drops on any complaint | BR-001, BR-002 in [business-rules.md](../01-business/business-rules.md) |
| Proof, not promises | Hash-chained receipt ledger, Merkle root anchored on a testnet | `packages/receipts/`, `packages/anchor/` |
| Low cost | Code decides; the model only writes words. Measured cost per run | [models-and-costs.md](../05-ai/models-and-costs.md) |

## Status (honest)

- **Live:** the ContextCon demo (decision traces page and Rapor Usaha) on one seeded workspace. Data comes from one seed run, not from months of use.
- **Merged:** cost meter and WhatsApp click-to-send link (reeve-api #13, reeve-web #10); owner screens in English with tenant messages kept in Indonesian (BL-003); hard US$2.50 spend guard on the token benchmark (BR-020).
- **Draft:** agent departments (ADR-0004, Proposed), Hult Prize 2027 entry.

## Targets

| Target | Deadline | Status |
|---|---|---|
| Hult Prize 2027 (main goal), early bird | Window closes 2027-01-15 23:59 GMT; Hans submits by 2027-01-13 | Team of 2 verified on the application portal; application is a draft that only Hans fills in and submits. 2027-02-28 23:59 GMT is the fallback |
| ContextCon 2027, HackerEarth Challenge 07 | 2027-01-18 14:59 WIB | No longer a goal (Hans, 2026-12-19); the finished demo is reused as Hult evidence |
