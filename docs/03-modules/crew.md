# packages/crew

Checked against code: 2026-12-18 @ 13b85c9.

## Purpose
The agent crew that works for one small business, built first for the demo boarding house (Kos Melati, 30 rooms). It holds the earned-autonomy ladder, the undo outbox, billing and installments, the Validator, the prospect playbook, the read-only Ask agent, the Rapor audit report, SOP discovery and amendment, share links, the daily digest, room filling, content, journal and the live billing tick.

## Business rules
- [BR-001: Autonomy is earned per action class](../01-business/business-rules.md)
- [BR-002: Any override, complaint or undo drops a class one level at once](../01-business/business-rules.md)
- [BR-003: Automatic actions wait 10 minutes and can be undone for real](../01-business/business-rules.md)
- [BR-004: Code decides, the model only writes words](../01-business/business-rules.md)
- [BR-005: Rent is due on the 1st; reminders on days 3 and 10 late](../01-business/business-rules.md)
- [BR-006: Late fee 5%, once per bill, from H+7](../01-business/business-rules.md)
- [BR-007: Installments: at most 2, paid by the 25th, no fee if on time](../01-business/business-rules.md)
- [BR-008: Formal notice at 14 days late](../01-business/business-rules.md)
- [BR-011: Agents message tenants only through approved channels](../01-business/business-rules.md)
- [BR-012: Every draft passes the Validator](../01-business/business-rules.md)
- [BR-013: Prospect replies only on whitelisted topics](../01-business/business-rules.md)
- [BR-015: The Ask agent is read-only](../01-business/business-rules.md)
- [BR-017: Share links are revocable and stored only as a hash](../01-business/business-rules.md)
- [BR-018: SOP changes need 3 cases and the owner's approval](../01-business/business-rules.md)

## Code location
- Folder: `packages/crew/src/` (26 files, 5452 lines)
- Files: `amend.ts`, `ask.ts`, `audit.ts`, `calendar.ts`, `cicilan.ts`, `crew.ts`, `digest.ts`, `discovery-sample.ts`, `discovery.ts`, `gotong.ts`, `groupbuy.ts`, `index.ts`, `jurnal.ts`, `kamar.ts`, `konten.ts`, `kos.ts`, `ladder.ts`, `livetick.ts`, `outbox.ts`, `owner-state.ts`, `playbook.ts`, `rapor.ts`, `share.ts`, `tagihan.ts`, `validator.ts`, `weak.ts`

## In and out
```mermaid
flowchart LR
  E[Events: bills, chats, schedule] --> CR[Crew agents]
  CR -->|draft| VA[Validator]
  VA -->|ok| LD{Autonomy ladder}
  LD -->|auto| OB[Outbox, 10 min undo]
  LD -->|ask| OW[Owner]
  OB --> SEND[Approved channel]
  CR -->|trace| MK[Meko]
  CR -->|receipt| LG[Ledger]
```

## Data
Owner state and outbox items in the workspace document; decisions in the ledger and as Meko traces (pseudonymised).

## Config
Env names only; values live in the gitignored `.env`.
- `REEVE_DIGEST`
- `REEVE_SELFLEARNING`
- `REEVE_SOP_AMENDMENTS`
- `TELEGRAM_BOT_TOKEN`
- `TELEGRAM_OWNER_CHAT_ID`

## Tests
- `packages/crew/test/amend.test.ts`
- `packages/crew/test/ask-llm.test.ts`
- `packages/crew/test/audit.test.ts`
- `packages/crew/test/calendar.test.ts`
- `packages/crew/test/cloud-compat.test.ts`
- `packages/crew/test/discovery.test.ts`
- `packages/crew/test/gotong.test.ts`
- `packages/crew/test/groupbuy.test.ts`
- `packages/crew/test/helpers.ts`
- `packages/crew/test/jurnal.test.ts`
- `packages/crew/test/kamar-calendar.test.ts`
- `packages/crew/test/kamar.test.ts`
- `packages/crew/test/konten.test.ts`
- `packages/crew/test/livetick.test.ts`
- `packages/crew/test/m5.test.ts`
- `packages/crew/test/outbox.test.ts`
- `packages/crew/test/rapor-anchor.test.ts`
- `packages/crew/test/savings-weak.test.ts`
- `packages/crew/test/share.test.ts`

## Known failures
- The live tick assumes one API instance; two replicas could send twice (BL-004 in [../status/backlog.md](../status/backlog.md)).
- Several file and identifier names are Indonesian (`tagihan`, `cicilan`, `rapor`); renaming is not planned, the glossary explains them.

## Status
Live in the deployed API for the demo workspace (Meko Cloud seed of 2026-11-23).

## History
- First commit: `0ceebc9 2026-11-21 feat(crew): target-driven playbooks and their Auditor`
- Last change before this card: `38121d8 2026-11-24 test(journal): fix optional run id in test`
- Commits touching this folder: 29
- 2026-12-18: card written (docs protocol setup).
