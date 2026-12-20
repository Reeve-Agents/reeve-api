# Backlog

One item = one ID = one branch = one goal. Priorities: P1 by 2027-01-31 (evidence and reliability the Hult pitch rests on), P2 before the Hult deadline (2027-02-28), P3 later. ContextCon is no longer a goal (Hans, 2026-12-19).

| ID | Item | Why | Priority | Status |
|---|---|---|---|---|
| BL-001 | Deployable broker app (`apps/broker`): egress proxy and mandates | Keys and outbound calls leave the API process | P3 | NEW |
| BL-002 | `migrations/` folder with up and down SQL, first used for owner exceptions | Schema changes must be reviewable (D7) | P2 | NEW, waits on DECISION #3 |
| BL-003 | Full English UI and English AI label in reeve-web and crew drafts | Project language rule (Hans, 2026-12-18) | P2 | NEW |
| BL-004 | Single-instance tick and in-memory workspaces: add a lock or leader check | Two replicas could send twice or overwrite data | P2 | PARKED 2026-12-20: production runs one replica. A real fix needs three parts, not a lock alone: (1) a table lease, since session advisory locks are unsafe behind the Supabase transaction pooler; (2) every tick path takes it, including the manual tick routes, and reloads state from the store first, because workspace and billing state are process-local; (3) idempotent sends keyed by workspace and period, because a lease can expire during a slow send. Unwired lease draft on local branch `fix/single-instance-tick`. |
| BL-005 | reeve-runtime docstrings point to an old doc path; point them to `reeve-api: docs/03-modules/domain-packs.md` | Broken reference | P3 | Fixed on reeve-runtime branch `docs/protocol-setup`, not merged |
| BL-006 | Fill `.env.example` with every env name the code reads (empty values) | New setup should not guess names | P1 | Done on this branch; `check-env` keeps it true |
| BL-007 | Grow the business rules: departments (content, customer service, finance) | Active-company direction (Hans, 2026-12-18) | P1 | NEW |
| BL-008 | Red-team set for reply classification (pseudonymized tenant replies) | Measure prompt-injection resistance | P2 | NEW |
| BL-009 | Builder accuracy across 20+ real SOPs, not only the 3 samples | Evidence for Hult impact claims | P1 | NEW |
| BL-010 | Landing page tells the one-person-company story | Hult judges and first owners land there | P2 | NEW |
| BL-011 | Connect Telegram to the live demo | Real owners and Hult judges can talk to the crew | P1 | NEW, needs Hans |
| BL-012 | Merge and deploy the cost meter and WhatsApp link branch | Cost per run is the headline number | P1 | IN PROGRESS, web review and deployment need Hans |
| BL-013 | Record why 118 of 119 receipts are public decisions | Auditability claim must be exact | P1 | DONE 2026-12-20: 118 decisions + 1 audit receipt = 119 anchored leaves; confirmed against the production ledger; rule pinned by a test |
| BL-014 | Name tests after the rule they prove (`BR-001: ...`) so `check-business-rules` can map all 20 | Today no test carries a BR ID | P1 | NEW |
