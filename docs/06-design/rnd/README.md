# R&D register

Every open marker in `docs/06-design/` and `docs/02-architecture/` is a research question here, so no unknown stays hidden. Method: [delivery method](../delivery-method.md#rd-track). The spikes and decision messages that answer the questions are in [rnd-backlog.md](rnd-backlog.md). Owner: Worker 2.

## How to read this register

- **One row per question** (`RQ-<NNN>`). Markers that ask the same thing share one row.
- **Unblocks** names the increment, feature, process or task that waits for the answer. INC-0 and INC-1 are in the [delivery method](../delivery-method.md).
- **Method** is desk research, spike, prototype, or decision for Hans. Spikes use synthetic data and mock services, and end in a written finding, not production code. Paid tools stay at Rp0.
- **Finding** stays empty until the spike ends. The finding then replaces its marker in the source file, in the same pull request as the finding. The marker lines are not edited by this register.
- **Source** gives the file and heading of every marker the row covers. The `rnd-backlog.md` file lists the exact task for each row.
- Markers that only explain how to write a marker (rules and placeholders) are listed at the end and are not questions.

## Themes

```mermaid
flowchart LR
  RT[Runtime and Rust] --> INC0[INC-0 verdict]
  VF[Verification] --> INC1[INC-1 first recipe]
  INC0 --> INC1
  CN[Connectors] --> LATER[Later increments]
  PY[Payments] --> LATER
  DT[Data] --> LATER
  UX[UX] --> LATER
  LG[Legal] --> LATER
  OP[Operations] --> LATER
```


## Runtime and Rust

| ID | Question | Unblocks | Method | Spike task | Finding | Source |
|---|---|---|---|---|---|---|
| RQ-001 | Which phones and laptops stand for our owners in the device test? | INC-0, T-PL-700, F-PL-01 (blocks) | decision for Hans | T-RD-001 | Answered 2026-12-20: Infinix GT 30 (Android) and a MacBook Pro M5 16 GB as the upper bound; no iPhone, so iPhone results are partial | `02-architecture/decisions/ADR-0006-rust-foundation.md`<br>`06-design/features/PL.md`<br>`06-design/ux/experience.md` |
| RQ-002 | What does today's TypeScript web app measure on those devices (idle and peak memory, size, cold start)? This is the baseline. | INC-0, T-PL-700, T-PL-004 (blocks) | spike | T-RD-002 | Partial (laptop-only): [Baseline](findings/baseline.md) (Chrome 155 on an Apple M5 laptop: 43.0 MiB tab idle / 87.0 MiB peak, 152.0 KiB download, 83.8 ms cold start, 5.0 ms tap delay; with CPU 4x slower 230.2 ms cold start and 8.3 ms tap delay; phone run postponed) | `02-architecture/decisions/ADR-0006-rust-foundation.md` |
| RQ-003 | What do the Dioxus and Tauri 2 packages measure on the same devices, including passkey and accessibility results? | INC-0, T-PL-700, F-PL-01, INC-1 (blocks) | spike | T-RD-003, T-RD-004 | Partial (laptop and phone speed/memory/size done; phone passkey and accessibility pending): [Dioxus spike](findings/dioxus-spike.md) (desktop 68.7 MiB idle / 170.1 MiB peak, 4.88 MiB .app / 1.95 MiB .dmg; web 776.9 KB raw / 271.3 KB gzip, 42 MiB tab / 386 MiB Chrome tree; phone 723 ms cold start, 189.6 MiB PSS idle / 227.1 MiB PSS peak); [Tauri 2 spike](findings/tauri-spike.md) (desktop 173.4 MB idle / 185.1 MB peak, 10.95 MB .app / 2.95 MB .dmg; web 10.0 KB raw / 1159.8 MB Chrome tree; phone 267 ms cold start, 143.3 MiB PSS idle / 176.8 MiB PSS signed-in); manual phone check protocol in [Device evidence](findings/device-evidence.md) (`T-RD-921`), `[AWAITING DATA: phone accessibility checks]` | `02-architecture/decisions/ADR-0006-rust-foundation.md`<br>`06-design/00-product-direction.md`<br>`06-design/features/PL.md`<br>`06-design/platform/platform.md`<br>`06-design/vision-and-mission.md` |
| RQ-004 | Which numeric limits (memory, size, start time) must a candidate stay under to pass? | INC-0, T-PL-004, T-PL-700 (blocks) | decision for Hans | T-RD-006 | [Device evidence](findings/device-evidence.md) (`T-RD-921`): official Tauri 2 docs (minimal binary under `600 KB`, no universal RAM/startup limits) and Android Vitals (`5,000 ms` cold TTID, Play P90 memory tiers, `dumpsys meminfo` PSS, `isLowRamDevice()`) plus candidate Tauri 2 ceilings; final limits stay `[AWAITING DECISION: Hans, numeric ceilings]` (`D-06`, `T-RD-006`) | `06-design/features/PL-backlog.md`<br>`06-design/features/PL.md`<br>`06-design/ux/experience.md` |
| RQ-005 | Do the licences and upkeep of Dioxus and Tauri 2 (and their main libraries) pass a review? | INC-0, F-PL-01 (blocks) | desk research | T-RD-005 | [Licence and maintenance review](findings/licences.md); platform and mobile passkey checks remain open | `02-architecture/decisions/ADR-0006-rust-foundation.md` |
| RQ-006 | After the numbers are in, do we keep Dioxus or switch to Tauri 2? | INC-0 exit, INC-1, F-PL-01 (blocks) | decision for Hans | T-RD-007 | Answered 2026-12-21 (KEP-19, Hans): Option B, Rust core + native web UI (`reeve-web` owner style) + Tauri 2 for desktop and mobile (never a PWA per KEP-12); see [ADR-0008](../../02-architecture/decisions/ADR-0008-screen-framework-tauri-web.md) and [D-07 record](../platform/d07-screen-framework.md) | `02-architecture/decisions/ADR-0006-rust-foundation.md`<br>`02-architecture/decisions/ADR-0008-screen-framework-tauri-web.md` |
| RQ-007 | Can Bevy, wgpu and glTF show a rotatable 3D product model on a low-end phone within the memory limit, and are their licences safe? | F-AS-04 later, platform creative assets | spike | T-RD-017 | Partial (laptop, web and phone Chrome done; native Android build not made): [3D spike](findings/3d-spike.md) (wgpu + gltf: 215.0 MiB desktop / 182.0 MiB WebGPU tab, 4.18 MiB bin / 1182.5 KiB gzipped code, 120 FPS; phone Chrome 155.6 MiB tab, 60 FPS, 0 slow frames; Bevy 0.20: 596.0 MiB desktop / 421.0 MiB WebGL2 tab, 56.70 MiB bin / 10457.5 KiB gzipped code, 119-120 FPS; phone Chrome 400.0 MiB tab, 55.9 FPS with dropped frames; MIT OR Apache-2.0 for Bevy/wgpu/gltf, CC0-1.0 model) | `06-design/platform/platform.md` |
| RQ-043 | Does INC-1 run the recipe as a typed graph in pure Rust, or call a local sandbox runtime? | INC-1, F-PL-01, F-PL-03, BP-11.3.1.1, BP-11.3.2 (blocks) | spike | T-RD-011 | [Rust substrate spike](findings/rust-substrate.md): the typed graph in pure Rust starts in about 5 ms and 2 MB against about 390 ms and 22 MB for the sandbox runtime, but only a small re-written copy of the Auditor suites runs on it (5 planted defects caught, against 61); recommend the sandbox runtime for INC-1 and the graph as the later target, decision still with Hans | `06-design/delivery/INC-1a-backlog.md` |
| RQ-044 | How does the passkey sign-in and approval of an exact version work on the Rust app shells (web, desktop, mobile) and on the Tauri 2 fallback? | INC-1, BP-12.2.2.2, F-VF-01, T-PL-700 (blocks) | spike | T-RD-012 | Partial (laptop and web done; mobile pending): [Native passkey spike](findings/native-passkey.md) (direct webview fails on custom schemes; system browser handoff on `http://localhost` passes sign-in, exact-version approval, and 1-byte/signature/replay refusal on both Dioxus 0.7 and Tauri 2; phone runs postponed) | `06-design/delivery/INC-1a-backlog.md` |

## Connectors

| ID | Question | Unblocks | Method | Spike task | Finding | Source |
|---|---|---|---|---|---|---|
| RQ-008 | What does one message cost per channel in Indonesia (SMS, WhatsApp conversation, bulk email)? | F-CN-02, F-CN-03, F-DC-01, F-DC-02 | desk research | T-RD-018 | [Public price research](findings/prices.md); audit open for source conflicts, eligibility and remaining catalogue coverage | `06-design/connectors/README.md`<br>`06-design/connectors/connectors-backlog.md`<br>`06-design/features/DC.md` |
| RQ-009 | What does one model call cost for drafting text and for one Ask Reeve question? | F-CN-10, F-DC-05, RQ-040 | desk research | T-RD-019 | [Public price research](findings/prices.md); audit open for source conflicts, eligibility and remaining catalogue coverage | `06-design/connectors/README.md`<br>`06-design/features/DC.md` |
| RQ-010 | What do the storage, company lookup and social posting services cost, and are their free tiers enough? | F-CN-13, F-CN-15, F-CN-06 | desk research | T-RD-020 | [Public price research](findings/prices.md); audit open for source conflicts, eligibility and remaining catalogue coverage | `06-design/connectors/README.md` |
| RQ-011 | What do a web address and static hosting cost per year, and what are the free tier limits? | F-CN-08, F-AS-04, RQ-012, RQ-013 | desk research | T-RD-021 | [Public price research](findings/prices.md); audit open for source conflicts, eligibility and remaining catalogue coverage | `06-design/connectors/website-builder.md`<br>`06-design/features/AS.md`<br>`06-design/features/CN.md` |
| RQ-012 | Does the first website release buy web addresses for owners, or only connect names they already own? | F-CN-08, F-AS-04, T-AS-016 | decision for Hans | T-RD-022 |  | `06-design/connectors/website-builder.md`<br>`06-design/features/AS.md` |
| RQ-013 | Which free static host is the default for owners' websites? | F-CN-08, F-AS-04, T-CN-508, T-AS-016 | decision for Hans | T-RD-023 |  | `06-design/connectors/connectors-backlog.md`<br>`06-design/features/AS-backlog.md` |
| RQ-014 | What share of target owners use WhatsApp Business as their main customer channel? | F-CN-02, T-CN-501 | desk research | T-RD-024 | [Connector API research](findings/connector-apis.md); open items under audit | `06-design/connectors/README.md` |
| RQ-015 | Do Tokopedia and Shopee give small sellers an official API, and under what rules? | F-CN-06, F-CN-08, T-CN-517 | desk research | T-RD-025 | [Connector API research](findings/connector-apis.md); open items under audit | `06-design/connectors/README.md`<br>`06-design/connectors/website-builder.md` |
| RQ-016 | Which Indonesian couriers offer an API or signed webhook for small shops? | F-CN-18, T-CN-518 | desk research | T-RD-026 | [Connector API research](findings/connector-apis.md); open items under audit | `06-design/connectors/README.md`<br>`06-design/connectors/connectors-backlog.md` |
| RQ-017 | Which accounting apps do small Indonesian businesses use, and do they have an API? | F-CN-07, T-CN-506 | desk research | T-RD-027 | [Connector API research](findings/connector-apis.md); open items under audit | `06-design/connectors/README.md`<br>`06-design/connectors/connectors-backlog.md` |
| RQ-018 | How many owners ask for each connector (the demand count in the Indonesia overlay)? | F-CN-17, T-CN-517 | prototype | T-RD-028 |  | `06-design/connectors/connectors-backlog.md` |
| RQ-019 | Which local apps can replace the usual global ones in a template, and do their connectors exist? | F-TP-06, T-TP-011 | desk research | T-RD-029 | [Local app swaps](findings/local-app-swaps.md): covers all 8 first template business types and links [connector-apis.md](findings/connector-apis.md) and [payment-rails.md](findings/payment-rails.md); official APIs exist for WhatsApp Cloud API, marketplaces, couriers, accounting, POS (Moka/Majoo/Olsera/Loyverse) and IDR payment rails; MIT npm nodes verified for Midtrans, Biteship and Loyverse (none for Qasir, Kasir Pintar, Zenwel, Klinik Pintar); connector demand and build checks remain under audit | `06-design/features/TP-backlog.md` |
| RQ-020 | Is the 10 minute undo window of BR-003 right for email sends and website rollbacks too? | F-CT-03, F-CN-03, F-CN-08 | decision for Hans | T-RD-030 |  | `06-design/connectors/README.md`<br>`06-design/connectors/website-builder.md` |
| RQ-053 | Can Reeve build a read-first, evidence-backed legacy-app connector (REST, MCP or CLI bridge) for local business software with no API, keeping writes on the app's own path and failing closed on version drift or missing legal clearance? | F-CN-07, F-CN-09, F-CN-10 | spike | T-RD-057 | `bridge-anything` and REA (`rea-agents` 7.2.0) installed globally for Claude Code and Codex only (approved by Hans, 2026-12-21); spike pending (test copies only, legal gate first) | `06-design/connectors/README.md` |
| RQ-054 | Can `lymvista/DeskDive` (Rust, MIT OR Apache-2.0, native desktop control with a local Confirm gate) serve safely as the UI-automation rung of the bridge access ladder without violating KEP-17, BR-031, or PII rules? (Not installed; Hans has not approved an install.) | F-CN-10, F-PL-03 | desk research | T-RD-058 |  | `06-design/connectors/README.md` |
| RQ-055 | What are the WhatsApp terms, number-ban risks, and isolation rules restricting unofficial WhatsApp gateways (such as OpenWA) to R&D only on a dedicated test number, never a customer's main number and never the default? | F-CN-02 | desk research | T-RD-059 |  | `06-design/connectors/README.md` |
| RQ-057 | What are the free-tier limits, consent scopes and review rules of the spreadsheet, document, file-storage and calendar interfaces (Google Workspace) at Rp0? | F-CN-03, F-CN-04, F-CN-13, INC-4 | desk research | T-RD-940 | Desk research only: [Google Workspace limits, scopes and review](findings/google-workspace-limits.md) (all four interfaces free to call at small-shop volume; `drive.file` needs no review; sensitive and restricted scopes need verification; Sheets and Calendar scope classes and daily limits still `[AWAITING DATA]`) | `06-design/delivery/INC-4-backlog.md` |
| RQ-058 | Which no-code table, form and booking providers have a free tier that suits a small shop, and what are their row limits and export rules? | F-CN-14, F-CN-15, INC-4 | desk research | T-RD-941 | Desk research only: [No-code table, form and booking providers](findings/no-code-providers.md) (limits per official page; no provider chosen; `[AWAITING DECISION: Hans, provider shortlist]`) | `06-design/delivery/INC-4-backlog.md` |
| RQ-060 | When may Reeve answer a customer on the official WhatsApp Cloud API without a template, and which reminders need an approved template? | F-CN-02, F-DP-04, INC-4 | desk research | T-RD-943 | Desk research only: [WhatsApp reply window and template rules](findings/whatsapp-reply-window.md) (24-hour window, templates only outside it; IDR price `[AWAITING DATA]`) | `06-design/delivery/INC-4-backlog.md` |

## Verification

| ID | Question | Unblocks | Method | Spike task | Finding | Source |
|---|---|---|---|---|---|---|
| RQ-052 | Which runtime boundary prevents a candidate process from accessing undeclared network, filesystem and environment resources? | T-PL-800, INC-1a | spike | T-RD-056 | [Preliminary no-WASI experiment](findings/wasm-isolation.md); WASI and durable receipts remain open | `06-design/delivery/INC-1a-backlog.md` |
| RQ-021 | Should a send wait until its receipt is written (write-ahead), or may the receipt follow (best effort)? | INC-1, F-VF-03, F-CT-03, gate 11, T-VF-103, T-VF-851 (blocks) | spike, then decision for Hans | T-RD-008, T-RD-009 | [Write-ahead spike](findings/write-ahead.md): receipt first costs under 1 ms locally and about one ledger round trip when hosted; receipt after the send leaves unrecorded sends when the ledger fails; answered 2026-12-20 (D-09, Hans): A, receipt first | `06-design/delivery/INC-1a-backlog.md`<br>`06-design/delivery/INC-1b-backlog.md`<br>`06-design/engine/logic-flow.md`<br>`06-design/engine/threat-model.md` |
| RQ-022 | How often does the Auditor catch planted defects in workflows that are not rent or stock? | F-VF-01, T-VF-102, INC-2 | spike | T-RD-031 | [Detection rate](findings/detection-rate.md): on 2026-12-21 the Auditor caught 304 of 346 planted defects (87.9%) in 20 workflows that are not about rent, with no paid model call; 100% of number, date and rule defects, 0% of wrong destination app (0 of 20) and wrong message words (0 of 14); fixtures in `06-design/rnd/fixtures/detection/` | `06-design/engine/engine-backlog.md`<br>`06-design/engine/threat-model.md` |
| RQ-023 | What request limits should public endpoints (Ask, share links) enforce beyond the daily Ask cap? | F-VF-05, T-VF-104 | spike, then decision for Hans | T-RD-032, T-RD-033 | [Request limits spike](findings/request-limits.md): no per address limit exists today; one address sent 1500 e-mail sign-in requests in 0.18 s and used the shared daily Ask budget in 0.03 s; the proposed limits turned 100 calls in 10 s into 3 to 21 accepted; cap values stay open for D-33 | `02-architecture/security.md`<br>`06-design/engine/engine-backlog.md` |
| RQ-045 | Can fixed templates ask the clarifying questions and fix a reminder once at Rp0 model cost, and still pass the Message Validator? | INC-1, BP-11.1.2, BP-12.3.2.1, BR-012, BR-020, BR-023 (blocks) | spike | T-RD-013 | [Synthetic phrasing replay](findings/phrasing-templates.md); tone rules remain unverified | `06-design/delivery/INC-1a-backlog.md` |
| RQ-046 | How many blocked messages per recipe version raise a review flag? | INC-1, BP-12.3.3.2, F-VF-02 (blocks) | spike | T-RD-014 | [Synthetic blocked-count replay](findings/blocked-threshold.md); threshold is provisional | `06-design/delivery/INC-1a-backlog.md` |
| RQ-049 | Does a daily Merkle root over receipts, checked offline, belong in INC-1 or in INC-2? Scope says later, so this measures the cost. | INC-2, BP-13.5.2, T-VF-851 | spike | T-RD-053 | [Finding](findings/local-proof-check.md) | `06-design/delivery/INC-1b-backlog.md` |

## Payments

| ID | Question | Unblocks | Method | Spike task | Finding | Source |
|---|---|---|---|---|---|---|
| RQ-024 | Which Indonesian providers offer QRIS and bank transfer in test mode, and at what fees for a one-person business? | F-CN-05, reeve-payments | desk research | T-RD-034 | [Payment rails finding](findings/payment-rails.md): Midtrans, DOKU Personal, Duitku, iPaymu, and Mayar Starter all keep Rp0/month and accept individual KTP accounts (Rp0/mo; 0.7% QRIS; Rp 3,000-4,500 VA except DOKU/Duitku BCA VA); Xendit blocks individuals and PT Perorangan | `06-design/connectors/README.md` |
| RQ-025 | Do we add Midtrans as a second Indonesian payment rail, or stay with Xendit? | F-CN-05 | decision for Hans | T-RD-035 |  | `06-design/connectors/README.md` |
| RQ-026 | Is Stripe usable for owners in Indonesia, and what are the fees for Stripe, Gumroad and a payment link? | F-CN-05, F-CN-06, F-CN-08 | desk research | T-RD-036 | [Payment rails finding](findings/payment-rails.md): Stripe is invite-only preview in Indonesia (IDR-only, no cross-border, IDR fees not public); Paddle (5% + $0.50, $0/mo) and Gumroad (10% + $0.50 + processing, $0/mo) are open for global payouts to Indonesia; Midtrans, DOKU, and Mayar offer Rp0/mo IDR payment links; Lemon Squeezy is closed and shuts down 2027-03-31 | `06-design/connectors/README.md`<br>`06-design/connectors/website-builder.md` |
| RQ-027 | What do bank statement providers charge for read-only access? | F-PL-06, BP-6 | desk research | T-RD-037 | [Finding](findings/bank-statements.md) | `06-design/features/PL.md` |

## Data

| ID | Question | Unblocks | Method | Spike task | Finding | Source |
|---|---|---|---|---|---|---|
| RQ-028 | Where are an owner's exceptions and held items (approvals and drafts waiting for the owner) stored? | INC-1, F-PL-02, F-AG-06, BP-12.2.3.2, BP-12.3.2.2, DECISION #3 (blocks) | decision for Hans | T-RD-010 | Answered 2026-12-20 (D-10, Hans): on the owner's account on our servers, for every department | `06-design/delivery/INC-1a-backlog.md`<br>`06-design/features/PL.md` |
| RQ-029 | How long does a device keep cached data offline, and who wins when two devices change the same thing? | F-PL-05, F-UX-05, T-PL-701 | decision for Hans | T-RD-038 |  | `06-design/features/PL.md`<br>`06-design/platform/platform.md` |
| RQ-030 | Which vault product holds connector keys, and where does its master key live? | F-PL-06, T-PL-024 | desk research, then decision for Hans | T-RD-039, T-RD-040 | [Vault options](findings/vault-options.md); answered 2026-12-21 (KEP-20, orchestrator choice left by Hans): local-first Rp0 device OS keychain (macOS Keychain, Windows Credential Manager, Android Keystore) via the Rust `keyring` crate, master key stays on owner's device unlocked by OS auth or passkey; server-held tokens split to RQ-056; prerequisites and the open Android keyring question in [Connector prerequisites](findings/connector-prerequisites.md) (T-RD-920) | `06-design/features/PL-backlog.md`<br>`06-design/features/PL.md` |
| RQ-056 | When an unattended or scheduled connector run requires a token on a server (outside the owner's local OS keychain vault), how should that server-held token be stored, scoped, and rotated at Rp0? | F-PL-06, T-PL-920, T-PL-921 | desk research | T-RD-060 |  | `06-design/features/PL.md`<br>`06-design/delivery/INC-3-backlog.md` |
| RQ-031 | Which backup options exist for hosted data, and what is the cheapest one that restores and verifies the chain? | F-PL-08, T-PL-032 | desk research | T-RD-041 | [Backup options and synthetic restore](findings/backup-options.md); hosted restore untested | `06-design/features/PL-backlog.md`<br>`06-design/features/PL.md` |

## UX

| ID | Question | Unblocks | Method | Spike task | Finding | Source |
|---|---|---|---|---|---|---|
| RQ-032 | What do rupiah and minutes cost for each decision message the owner answers? | F-UX-01 to F-UX-09, F-DC-01 | prototype | T-RD-042 |  | `06-design/features/UX.md` |
| RQ-033 | When an owner does not answer a decision message, when does Reeve fall back to the safe default? | F-UX-01 to F-UX-09, F-DC-01 | decision for Hans | T-RD-043 |  | `06-design/features/UX.md` |
| RQ-034 | Can a first-time owner set up a useful workflow in under 15 minutes, and how long do their tasks take today? | F-UX-09, F-DP-12, BP-9.3 | prototype | T-RD-044 |  | `06-design/processes/L1-09-plan-and-improve-the-business.md`<br>`06-design/vision-and-mission.md` |
| RQ-050 | Which transcription provider can turn a voice note into text, with Indonesian support, at Rp0? | later than INC-1, BP-11.1.1.1 | desk research | T-RD-054 | [Finding](findings/voice-notes.md), [local synthetic test](findings/voice-local-test.md) | `06-design/delivery/INC-1a-backlog.md` |
| RQ-051 | Which owner brand-kit fields change the wording of a message, and where do they attach? | later than INC-1, BP-12.3.1.2, F-AS-05, BR-012 | desk research | T-RD-055 | [Brand-kit wording fields](findings/brand-kit.md): 10 wording fields (`business_name`, `language_choice`, `formality`, `tone`, `greeting`, `sign_off`, `emoji_policy`, `forbidden_words`, `approved_links`, `channel_hashtags_or_footer`) attach at draft and `BP-12.3.1.2` validation without changing `BR-004` facts or `BR-012` guards; version-pinning approval rule open for audit | `06-design/delivery/INC-1a-backlog.md` |

## Legal

| ID | Question | Unblocks | Method | Spike task | Finding | Source |
|---|---|---|---|---|---|---|
| RQ-035 | Which licences and permits does each business type need, by place? | F-DP-10, BP-8.1 | desk research | T-RD-045 | Desk research only, not legal advice: [Business licences in Kota Yogyakarta](findings/business-licences.md) (OSS-RBA under PP 28/2025, Kota Yogyakarta Pondokan Perda 1/2017 & Perwali 36/2020, Permendag 19/2026, PerBPOM 4/2024 SPP-IRT, Halal PP 42/2024 & PP 40/2026); legal reviewer confirmation open in T-RD-048 (Hans) | `06-design/processes/L1-08-stay-compliant-and-protected.md` |
| RQ-036 | Which document types should a lawyer or notary read before signing? | F-DP-10, F-DC-03, BP-8.2 | desk research | T-RD-046 | Desk research only, not legal advice: [Documents for lawyer or notary review](findings/lawyer-documents.md) (company deeds under UU 40/2007 & UU 2/2014 vs PT Perorangan PP 8/2021; land/mortgage PPAT & long leases; fiduciary deeds UU 42/1999 & loans POJK 22/2023; franchise PP 35/2024; supplier/distributor Permendag 24/2021 & Perpres 63/2019; PKWT PP 35/2021; IP licences UU 20/2016 & UU 28/2014; powers of attorney); legal reviewer confirmation open in T-RD-048 (Hans) | `06-design/processes/L1-08-stay-compliant-and-protected.md` |
| RQ-037 | How long must records be kept before a customer's data may be erased? | F-DP-10, BP-8.3 | desk research | T-RD-047 | Desk research only, not legal advice: [Record retention and erasure rules](findings/retention.md) (10 years for KUP tax, UU 8/1997 financial docs, and PP 80/2019 financial PMSE data; 5 years for non-financial PMSE & legacy PSE floor; UU PDP erasure & notice rules); legal reviewer confirmation open in T-RD-048 (Hans). Used by KEP-23 (2026-12-23): the owner is always asked before a customer's data is erased | `06-design/processes/L1-08-stay-compliant-and-protected.md` |
| RQ-038 | Who confirms the legal checklist, and at what cost? | F-DP-10, RQ-035, RQ-036, RQ-037 | decision for Hans | T-RD-048 |  | `06-design/features/DP.md` |
| RQ-059 | What match rule (phone, email, name) is safe for suggesting a customer merge, and what consent record does Indonesian personal-data law expect (with RQ-037 on erasure)? | F-DP-09, F-CN-15, F-DP-10, INC-4 | desk research, then decision for Hans | T-RD-942 | Desk research only, not legal advice: [Duplicate matching, consent and erasure](findings/duplicate-matching-consent.md) (match rule is a suggestion for the owner; `[AWAITING DECISION: Hans, match rule]`; `[AWAITING DATA: legal confirmation]`) | `06-design/delivery/INC-4-backlog.md` |

## Operations

| ID | Question | Unblocks | Method | Spike task | Finding | Source |
|---|---|---|---|---|---|---|
| RQ-039 | Which departments open first after reminders, and in what order? | ADR-0004, INC-2 onward | decision for Hans | T-RD-049 |  | `02-architecture/decisions/ADR-0004-agent-departments.md`<br>`06-design/engine/agent-chain.md` |
| RQ-040 | What is each department's spending limit for model calls, within the Rp0 rule? | ADR-0004, F-AG-08 | decision for Hans | T-RD-050 |  | `02-architecture/decisions/ADR-0004-agent-departments.md` |
| RQ-041 | What do app store accounts, update signing and device testing cost, and is a Rp0 route possible? | F-PL-08, T-PL-702, INC-1 release later | desk research | T-RD-051 | [Finding](findings/distribution-costs.md) | `02-architecture/decisions/ADR-0006-rust-foundation.md`<br>`06-design/features/PL.md`<br>`06-design/platform/platform.md` |
| RQ-042 | How many real runs and days must a template have before it shows a use count? | F-TP-04, T-TP-007 | decision for Hans | T-RD-052 |  | `06-design/features/TP-backlog.md`<br>`06-design/features/TP.md` |
| RQ-047 | Does the rent reminder use a number-of-days field (three days before due) next to BR-005, and what minimal pause switch comes with it? | INC-1, BP-13.1.2, F-WF-03, F-CT-04, BR-005 (blocks) | decision for Hans | T-RD-015 | Answered 2026-12-20 (D-15, Hans): yes, a days-before-due field, 3 by default and changeable by the owner, for every due-date reminder (not only rent); pause switch contract stays in the INC-1b backlog | `06-design/delivery/INC-1b-backlog.md` |
| RQ-048 | Does one passkey approval of the recipe let reminders enter the 10 minute undo list, or must the owner approve each of the first 20 runs (BR-001)? | INC-1, BP-13.2.1, F-CT-01, F-CT-03, BR-001 (blocks) | decision for Hans | T-RD-016 | Answered 2026-12-20 (D-16, Hans): the owner approves each of the first 20 runs of every new reminder or message class | `06-design/delivery/INC-1b-backlog.md` |
| RQ-061 | How many clean runs and which reply classes may leave the owner's approval, and which never (price, refund, complaint)? | F-CT-02, F-DP-04, INC-4 | decision for Hans | T-RD-944 | Answered 2026-12-21 (D-60, Hans, KEP-22): option A. Price, refund and complaint replies always ask; any other reply class may send alone after 20 clean runs of the same class, with a 10-minute undo window | `06-design/delivery/INC-4-backlog.md` |
| RQ-062 | How does an owner set a reorder level and an expiry discount floor, and which marketplace order feeds exist at Rp0? | F-DP-05, F-CN-12, INC-4 | desk research, then decision for Hans | T-RD-945 | Desk research only: [Reorder level, expiry discount floor and order feeds](findings/stock-rules-and-order-feeds.md) (floor never below cost; marketplace feed terms `[AWAITING DATA]`; `[AWAITING DECISION: Hans, default reorder rule]`) | `06-design/delivery/INC-4-backlog.md` |
| RQ-063 | What does one Ask Reeve answer cost in rupiah on a free or cheap model against BR-023? | F-DC-05, F-AG-07, INC-4 | spike | T-RD-946 | Computed from price tables, no real call: [Ask Reeve cost per question](findings/ask-reeve-cost.md) (Rp4.61 to Rp35.93 on Haiku 5.5; token counts assumed) | `06-design/delivery/INC-4-backlog.md` |
| RQ-064 | Which refund, deposit and discount amounts always ask the owner under KEP-21, and what discount ceiling applies to quotes? | F-CT-05, F-DP-09, INC-4 | decision for Hans | T-RD-947 | Answered 2026-12-21 (D-61, Hans, KEP-22): refunds and deposit returns always ask; a discount asks above an owner-set limit and a routine discount below it runs; each approved workflow declares its crucial steps at build time | `06-design/delivery/INC-4-backlog.md` |

## Markers that are not questions

These markers are rules or placeholders. They stay as they are.

| Source | Why it is not a question |
|---|---|
| `06-design/README.md` | Rule text: how to mark an open point |
| `06-design/engine/README.md` | Rule text: how to mark unknowns |
| `06-design/delivery-method.md` | Rule text: how the R&D track works |
| `02-architecture/decisions/ADR-0007-iterative-incremental-delivery.md` | Context sentence that counts the markers |
| `06-design/processes/L1-08-stay-compliant-and-protected.md` | Rule text: unconfirmed legal facts carry a marker |
| `06-design/features/AS.md` | Rule text: a missing fact shows a marker in the preview |
| `06-design/features/AS-backlog.md` | Test text for the same rule |
| `06-design/connectors/website-builder.md` | Rule text: prices stay open until a person checks |
| `06-design/delivery/coverage.md` | Placeholder owned by Worker 1 (coverage script) |
| `06-design/delivery/increments.md` | Placeholder owned by Worker 3 (increment plan) |

## Out of scope

Markers in other docs folders (`01-business`, `03-modules`, `04-data`, `05-ai`, `status`) are not in this register. Business rules change only with Hans.
