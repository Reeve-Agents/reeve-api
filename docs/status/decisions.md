# Decision log

Newest first. Pending decisions live in the queue at the top of the [tracker](tracker.md).

| Date | Decision | Decided by | Where |
|---|---|---|---|
| 2026-12-21 | KEP-19: (1) D-07 screen framework = Option B (Rust core + native web UI using `reeve-web` owner style + Tauri 2 for desktop and mobile; never a PWA per KEP-12); (2) T-PL-901 real candidate isolation enforcer = WASI runtime via `wasmtime` (not an OS-level sandbox; tracked in T-PL-904, untrusted execution stays disabled until built); (3) BR-031 scoped dispatch is mandatory (`dispatch_due_in_scope` becomes the only entry point and unscoped `dispatch_due` is to be removed; tracked in T-CT-903) | Hans | [ADR-0008](../02-architecture/decisions/ADR-0008-screen-framework-tauri-web.md), [D-07 record](../06-design/platform/d07-screen-framework.md), [INC-2 backlog](../06-design/delivery/INC-2-backlog.md), [business rules](../01-business/business-rules.md) |
| 2026-12-21 | KEP-17: dynamic in building, strict in running. Reeve starts empty and the agent builds any workflow; marketing and people are example cases. After approval the automation really publishes and sends, but only as the approved workflow says (BR-031). BR-022 to BR-031 are decided; BR-023 sets a monthly AI cap of Rp100,000 per workspace (warning at 80%, hold at 100%) | Hans | [business rules](../01-business/business-rules.md), [product direction](../06-design/00-product-direction.md) |
| 2026-12-20 | Every send waits until its receipt is written (write-ahead); if the ledger cannot be written, the run pauses and nothing leaves (D-09) | Hans | [write-ahead spike](../06-design/rnd/findings/write-ahead.md), [logic flow](../06-design/engine/logic-flow.md) |
| 2026-12-20 | Held items and exceptions live on the owner's account on our servers (D-10, DECISION #3) | Hans | [R&D register](../06-design/rnd/README.md), [tracker](tracker.md) |
| 2026-12-20 | Every due-date reminder (rent, invoices, bills, subscriptions) has a before-due reminder: 3 days by default, the owner may change the number (D-15) | Hans | [BR-005](../01-business/business-rules.md), [R&D register](../06-design/rnd/README.md) |
| 2026-12-20 | The owner approves each of the first 20 runs of every new reminder or message class (D-16) | Hans | [BR-001](../01-business/business-rules.md), [R&D register](../06-design/rnd/README.md) |
| 2026-12-20 | Device test runs on an Infinix GT 30 Android phone and a MacBook Pro M5 16 GB (upper bound, also run with capped resources); no iPhone, so iPhone results are partial | Hans | [ADR-0006](../02-architecture/decisions/ADR-0006-rust-foundation.md), [R&D register](../06-design/rnd/README.md) |
| 2026-12-20 | Reeve is built in increments with an R&D track: thin end-to-end slices, level 3 and 4 processes detailed per increment, every open marker becomes a research question | Hans | [ADR-0007](../02-architecture/decisions/ADR-0007-iterative-incremental-delivery.md), [delivery method](../06-design/delivery-method.md) |
| 2026-12-20 | Rust app framework is ours to pick from existing frameworks, but no PWA: the web app, desktop app and mobile app must be real native builds | Hans | [ADR-0006](../02-architecture/decisions/ADR-0006-rust-foundation.md) |
| 2026-12-20 | Global pause may be pressed by the owner and a manager | Hans | [ADR-0004](../02-architecture/decisions/ADR-0004-agent-departments.md), [CT features](../06-design/features/CT.md) |
| 2026-12-20 | Held actions wait 24 hours, then are declined and recorded | Hans | [CT features](../06-design/features/CT.md) |
| 2026-12-20 | An action class runs by itself after 20 clean runs for reminders and messages, 50 for money | Hans | [CT features](../06-design/features/CT.md) |
| 2026-12-20 | App screens in English and Indonesian, the owner picks; code, docs, commits and pitch stay English (partly replaces the 2026-12-18 language rule) | Hans | CLAUDE.md, [owner experience](../06-design/ux/experience.md) |
| 2026-12-20 | Hult Prize work starts on 2027-01-10 (switch date confirmed) | Hans | [product direction](../06-design/00-product-direction.md) |
| 2026-12-20 | n8n reference data: czlonkowski/n8n-mcp and czlonkowski/n8n-skills (MIT) with attribution, in place of the Zie619 addresses that returned 404 | Hans | [connector catalogue](../06-design/connectors/README.md) |
| 2026-12-20 | Finish Reeve development first: declare everything in `docs/06-design/`, Rust as the foundation, business-first screens with decision messages; Hult early bird work starts about 2027-01-10 | Hans | [product direction](../06-design/00-product-direction.md) |
| 2026-12-20 | Agents may push, open PRs and squash merge once GitHub Actions pass; new `reeve_` tables allowed with SQL and rollback logged | Hans | CLAUDE.md permissions |
| 2026-12-19 | Indonesian rupiah rails; optional licensed crypto checkout outside Indonesia, roadmap only and legal review first | Hans | [ADR-0005](../02-architecture/decisions/ADR-0005-optional-crypto-checkout-outside-indonesia.md) |
| 2026-12-19 | Focus on Hult Prize 2027; ContextCon is no longer a goal, its finished work is kept only where it helps Hult | Hans | tracker |
| 2026-12-18 | Working protocol adopted: docs hub in reeve-api, business rules with BR IDs, checkers, decision queue | Hans | CLAUDE.md |
| 2026-12-18 | Funding target: Hult Prize 2027 | Hans | tracker |
| 2026-12-18 | New paid services capped at Rp0 per month; any spend is asked first | Hans | BR-020 |
| 2026-12-18 | Freeze 2027-01-15 00:00 to 2027-01-18 15:00 WIB | Hans | CLAUDE.md |
| 2026-12-18 | Project fully in English; private vault in Indonesian (screens amended 2026-12-20: English and Indonesian) | Hans | CLAUDE.md |
| 2026-12-18 | Reeve becomes an active one-person company of agent departments | Hans | [ADR-0004](../02-architecture/decisions/ADR-0004-agent-departments.md) |
| 2026-12-18 | Supabase Postgres for deployed storage | Hans | [ADR-0002](../02-architecture/decisions/ADR-0002-supabase-postgres.md) |
| 2026-12-18 | Crypto only for proof, never for payments (historical; amended by ADR-0005) | Hans | [ADR-0003](../02-architecture/decisions/ADR-0003-crypto-for-proof-only.md) |
| 2026-12-18 | Local commits only; only Hans merges; push, PR and deploy are asked | Hans | CLAUDE.md |
| 2026-12-18 | Doc file names in English kebab case (agent choice, reversible) | Orchestrator | this log |
| 2026-12-18 | Pre-commit hook is opt-in (`npm run hooks:install`) so it never changes a checkout without consent (agent choice, reversible) | Orchestrator | this log |
