# Tracker

Last update: 2026-12-21. Statuses: NEW, IN PROGRESS, DEPLOYED, VERIFIED. Checkboxes: `[x]` done with evidence, `[~]` partly done, `[ ]` not started.

## Decision queue (read this first)

> **Resolved 2026-12-21 (KEP-19, Hans):** `D-07` screen framework = Option B (Rust core + native web UI + Tauri 2, never a PWA; [ADR-0008](../02-architecture/decisions/ADR-0008-screen-framework-tauri-web.md)), `T-PL-901` real enforcer = WASI runtime via `wasmtime` (follow-up `T-PL-904`), and `BR-031` scoped dispatch `dispatch_due_in_scope` is mandatory: the unscoped `dispatch_due` and the plain `tick` are removed and the Scheduler runs inside the scope check (`T-CT-903` DONE; the real app start that restores saved approvals is not written yet). See [decision log](decisions.md).

> **Resolved 2026-12-21 (KEP-20, Hans; orchestrator choice for vault):** INC-3 real channels = both official WhatsApp Cloud API (default; prices `[AWAITING DATA]`, sign-ups and keys wait for Hans) and email via the owner's own SMTP account or a free-tier provider (limits `[AWAITING DATA]`); unofficial WhatsApp gateways (for example OpenWA) are R&D only on a dedicated test number, never default (`RQ-055`). Vault and master key = local-first Rp0 device OS keychain (macOS Keychain, Windows Credential Manager, Android Keystore) through the Rust `keyring` crate, with the master key kept on the owner's device and unlocked by OS auth or passkey (`T-PL-921`); server-held tokens remain open research (`RQ-056`). Agents have `duozokker/bridge-anything` (MIT) and REA (`rea-agents`, MIT) installed to bridge platforms outside prepared connectors (access ladder: vendor API, interface files, read-only DB user, UI automation; writes only through the software's own path; legal gate first); `lymvista/DeskDive` (Rust, MIT OR Apache-2.0, local Confirm gate) is an uninstalled candidate for the UI-automation rung (`RQ-054`). See [decision log](decisions.md).

```
DECISION #1: Push the protocol branches and open PRs
Context: 8 repos have a local branch docs/protocol-setup with the docs hub, rules and checkers. Nothing is pushed. Each PR is docs and scripts only, no product code.
| Option | Gain | Cost | Money/time | Reversible? |
| A. Push all 8 and open 8 PRs | Hans reviews on GitHub; CI runs npm run check | 8 reviews | Rp0, about 30 min of review | Yes, close the PRs |
| B. Push reeve-api only first | One review, the others follow its shape | Other repos wait | Rp0 | Yes |
| C. Keep local | No review load now | Rules exist only on this machine | Rp0 | Yes |
Recommendation: B, because reeve-api holds all the content and the other 7 only add two identical files and a pointer.
If unanswered by 2026-12-22: C (stay local).
ANSWERED 2026-12-20 by Hans: A, push everything, open PRs and let GitHub Actions run npm run check before merge. docs/protocol-setup was already on main; this covers the chore/protocol-check branches and the reeve-core feature branches (dairy pack stays on hold).
```

```
DECISION #2: Which Postgres is production
Context: ADR-0002 records Supabase. The API README deploy notes name a CreateOS Postgres. Agents cannot check without reading production env, which is not allowed.
| Option | Gain | Cost | Money/time | Reversible? |
| A. Hans checks the DATABASE_URL host name and tells the agent (host only, no secret) | Docs become exact | 1 minute | Rp0 | Yes |
| B. Leave as AWAITING DATA | No work | Docs stay unsure | Rp0 | Yes |
Recommendation: A.
If unanswered by 2026-12-22: B.
ANSWERED 2026-12-20: Supabase. Hans approved a read-only check of the deploy database: it is a Supabase pooler host, and reeve_docs and reeve_ledger exist with data. The README deploy note is fixed.
```

```
DECISION #3: Owner exceptions storage
Context: held actions that the owner resolves later need their own storage. Today they live inside the workspace JSON. A separate table needs a schema change.
| Option | Gain | Cost | Money/time | Reversible? |
| A. Keep inside the workspace JSON | No migration | Harder to query | Rp0 | Yes |
| B. New table with SQL + rollback | Queryable, auditable | Schema change, needs approval | Rp0, about 1 day | Yes, with the down script |
Recommendation: A until the Hult video and deck are done, then B.
If unanswered by 2027-01-05: A.
ANSWERED 2026-12-20 (D-10): held items and exceptions live on the owner's account on our servers, not on the device. The storage form (workspace JSON or a new `reeve_` table under the 2026-12-20 table grant) is settled in the INC-1a build task and logged in `docs/04-data/migrations.md` if a table is added.
```

```
DECISION #4: Keep the 2027-01-15 to 2027-01-18 freeze?
Context: Hans set the freeze for ContextCon judging. On 2026-12-19 Hans said the focus is Hult Prize 2027 and ContextCon is no longer a goal. The freeze now blocks merges and deploys for 4 days with no judging to protect.
| Option | Gain | Cost | Money/time | Reversible? |
| A. Drop the freeze | 4 more working days before Hult | None if ContextCon is not submitted | Rp0 | Yes, add it back |
| B. Keep it | Safe if Hans still submits to ContextCon | 4 days without merges or deploys | Rp0 | Yes |
| C. Move it to the Hult deadline (2027-02-25 to 2027-02-28) | Protects the Hult demo while judges look | 4 days without merges near the end | Rp0 | Yes |
Recommendation: C, because the Hult demo is what judges will open now.
If unanswered by 2027-01-10: B (keep the freeze as written).
```

## Baseline

| Date | Commit | typecheck | vitest | test:py | check |
|---|---|---|---|---|---|
| 2026-12-18 | 13b85c9 | pass | 408 passed, 1 skipped (52 files + 1 skipped) | not run that day | not yet built |
| 2026-12-19 | docs/protocol-setup (no product code changed) | pass | 408 passed, 1 skipped | 7 passed | pass (1 warning: no test named after a BR yet) |

Every change compares against the last row. A drop in passed tests blocks the commit.

## Hult Prize 2027 (deadline 2027-02-28 23:59 GMT), main goal

- [ ] Team of 2 to 4 students aged 18+ (needs Hans). NEW.
- [ ] Registration (needs Hans). NEW.
- [ ] 1-minute video, 2-minute pitch and deck: verifiable ledger as trust layer; optional foreign crypto checkout only on the global roadmap slide, never the headline (ADR-0005). NEW.
- [ ] Impact evidence: real owner interviews and SOP accuracy on real cases. NEW.
- [ ] Reliability with real users: Telegram bot on the live demo (needs Hans: bot token and webhook) and live billing tick (needs Hans: tick secret). NEW.
- [~] Cost meter and WhatsApp link, to show near-zero cost per run. Evidence: API usage endpoint is on local origin/main; web updates are on `feat/cost-meter-v2`, not merged. IN PROGRESS.

- [ ] Optional crypto or stablecoin checkout outside Indonesia only, where legal and through a licensed processor. Roadmap only, not built; legal review before any build. Indonesian users see only rupiah rails (ADR-0005, BR-021). NEW.

## ContextCon 2027 (no longer a goal, Hans 2026-12-19)

Finished work kept as evidence for the Hult pitch. No new work is planned for this event.

- [x] Meko-backed demo seeded on Meko Cloud. Evidence: README live section, seeded 2026-11-23, 118 public decisions verify; the 119th anchored leaf is the audit receipt (production ledger count 2026-12-20: 118 decision, 1 receipt, 1 anchor). See `docs/03-modules/receipts.md`. VERIFIED.
- [x] Decision trace page and public report live. Evidence: `?view=jejak` on reeve-web, public report on the API. DEPLOYED.

## Working protocol

- [x] Docs hub, business rules BR-001 to BR-021, module cards, ADR-0001 to ADR-0005. Evidence: branch `docs/protocol-setup` in reeve-api. IN PROGRESS until pushed.
- [x] Checkers (`npm run check`, all pass) and opt-in git hooks. Evidence: `scripts/checks/`, `.githooks/`, CI step. IN PROGRESS until merged.
- [x] Same CLAUDE.md and AGENTS.md in the other 7 repos, plus a docs pointer. Evidence: local commits on branch `docs/protocol-setup` in each repo, not pushed. IN PROGRESS until merged.
- [x] `npm run check` now exists in all 8 repos (secrets and blocked-name scan, docs links, docs freshness; pre-commit and commit-msg hooks; CI step where the repo has CI). Evidence: `scripts/check.mjs` here; local branch `chore/protocol-check` in the other 7 repos, not pushed, not merged. reeve-api also runs the business-rules, env and tracker checks; the other repos have no business rules, tracker or `.env.example`, so those three are skipped there. IN PROGRESS until merged.
- [x] OpenBot routines: daily digest 08:00, test health 20:00, docs and vault audit Friday 16:00, backlog review Monday 09:00, Hult progress Wednesday 19:00 (WIB). Evidence: created in OpenBot on 2026-12-19; the ContextCon routine was dropped the same day. VERIFIED.
- [x] Business rules now traceable to tests (BL-014) and department rules BR-022 to BR-030 proposed (BL-007). Evidence: local branches `docs/br-coverage` in reeve-api and reeve-core; `npm run check` reads test names. IN PROGRESS until pushed and reviewed; BR-022 to BR-030 wait for Hans.

See also: [backlog](backlog.md), [decisions](decisions.md), [assumptions](assumptions.md), [E2E log](e2e-log.md), [reports](reports/).
