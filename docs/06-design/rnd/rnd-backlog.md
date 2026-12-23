# R&D backlog

Spike and research tasks that answer the questions in the [R&D register](README.md). Each row is one task with one finding. Owner: Worker 2.

"Done when" is a check another agent can run. Spikes use synthetic data and mock services and end in a finding file under `docs/06-design/rnd/findings/`, not production code. Model calls are mocked or replayed. No task here deploys, changes a production database or buys a service. Rows owned by Hans are decision messages: the draft message is in the last section, and nothing is guessed. The device test is [T-PL-700](../platform/platform-backlog.md), which uses the devices from T-RD-001 and the numbers from T-RD-002 to T-RD-006.

Order: rows that block INC-0 and INC-1 come first (T-RD-001 to T-RD-016), then the rest grouped by theme.

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-RD-001 | Devices | Ask Hans which three devices stand for owners (a low-cost Android phone, an iPhone, an entry-level laptop) and record the model names. | Decision message D-01 answered and the device list written into ADR-0006 gate 1 | RQ-001, T-PL-700 | Hans | DONE |
| T-RD-002 | Baseline | Measure the current TypeScript web app on the chosen devices: idle and peak memory, download size, cold start, tap delay. Synthetic data only. | `docs/06-design/rnd/findings/baseline.md` holds one table with all five numbers per device and the command used to get each | RQ-002, T-PL-700 | Worker 2 | AUDIT |
| T-RD-003 | Dioxus spike | Build a hello-world owner screen in Dioxus (passkey sign-in against a mock, one list, one decision message) and measure the same five numbers plus the installable package size. Closed 2026-12-23: `D-07` chose Tauri 2; phone figures match the raw runs (one frame time corrected). Phone passkey is `T-RD-012`, keyboard and screen reader `T-RD-921`. | Finding file lists the five numbers per device, the passkey result and a screen reader result, with the build command | RQ-003, T-PL-700 | Worker 3 | DONE |
| T-RD-004 | Tauri spike | Build the same hello-world screen in Tauri 2 and measure the same numbers. Closed 2026-12-23: phone figures match the raw runs; laptop memory was measured another way than in `T-RD-003` and must not be compared line by line. Phone passkey is `T-RD-012`, keyboard and screen reader `T-RD-921`. | Finding file lists the same table as T-RD-003 so the two rows compare line by line | RQ-003, T-PL-700 | Worker 3 | DONE |
| T-RD-005 | Licence review | List licence and last release date for Dioxus, Tauri 2 and their main libraries, and flag any that block closed-source or paid use. | Finding file has one row per library with licence, last release, open maintenance risk and a pass or flag | RQ-005 | Worker 3 | DONE |
| T-RD-006 | Pass marks | Turn the baseline and the two spike tables into proposed numeric limits, then ask Hans to confirm them. | Decision message D-06 answered and the limits written into `T-PL-004` and ADR-0006 | RQ-004, T-PL-004 | Hans | ON HOLD |
| T-RD-007 | ADR-0006 verdict | Compare T-RD-003 and T-RD-004 results with the pass marks and ask Hans to confirm Dioxus or switch to Tauri 2. | Decision message D-07 answered and ADR-0008 records Option B (KEP-19) | RQ-006, T-PL-700 | Hans | DONE |
| T-RD-008 | Write-ahead spike | On a local test database, send 1000 mock actions with the receipt written before the send, then after it. Measure added delay and what happens when the ledger is unavailable. | Finding file shows the delay in milliseconds for both orders and the outcome of a ledger outage for each | RQ-021 | Worker 2 | DONE |
| T-RD-009 | Receipt order | Ask Hans whether a send must wait for its receipt (write-ahead) or may be recorded just after (best effort). | Decision message D-09 answered and gate 11 in `logic-flow.md` states the chosen order | RQ-021 | Hans | DONE |
| T-RD-010 | Exception storage | Ask Hans where an owner's exceptions and held items (approvals and drafts waiting) are stored: the owner's device, the hosted account (a dedicated table), or both. This is DECISION #3. | Decision message D-10 answered and `PL.md` F-PL-02 and the INC-1a backlog state the place | RQ-028, DECISION #3 | Hans | DONE |
| T-RD-011 | Rust substrate | Run the boarding-house rent reminder as a typed graph in pure Rust with a mock clock and mock sender, and compare it with calling the local sandbox runtime. Record start time, memory and which Auditor suites run on each. | Finding file has one table for both ways, and a plain recommendation for INC-1 | RQ-043, T-PL-700 | Worker 2 | DONE |
| T-RD-012 | Native passkey | Sign in and approve an exact version with a passkey in the Dioxus and Tauri 2 test apps, using a virtual authenticator on the localhost test account only. Check that a changed version is refused. | Finding file lists pass or fail per shell (web, desktop, mobile) and the refusal test for a changed version | RQ-044, T-PL-700 | Worker 3 | IN PROGRESS |
| T-RD-013 | Phrasing templates | Write fixed templates for clarifying questions and a one-time reminder fix, then run 20 synthetic cases through the Message Validator and the tone rules with no model calls. | Finding file gives pass and fail counts over the 20 cases and the template list | RQ-045 | Worker 3 | AUDIT |
| T-RD-014 | Blocked threshold | Replay 50 synthetic reminder runs with planted bad messages and count false alarms and misses at three candidate thresholds. | Finding file proposes one count or rate with the false alarm and miss counts for all three | RQ-046 | Worker 3 | AUDIT |
| T-RD-015 | Reminder timing | Ask Hans whether the rent reminder has a days-before-due field next to the BR-005 reminders, and what minimal pause switch comes with it. | Decision message D-15 answered and `BR-005` or the INC-1 backlog states the rule | RQ-047, BR-005 | Hans | DONE |
| T-RD-016 | First-run approval | Ask Hans whether one passkey approval of the recipe is enough for reminders to enter the 10 minute undo list, or whether each of the first 20 runs needs its own approval. | Decision message D-16 answered and `BR-001` or the INC-1 backlog states the rule | RQ-048, BR-001 | Hans | DONE |
| T-RD-017 | 3D spike | Show one glTF product model with wgpu on the low-end phone and on the laptop and record memory, frame rate and package size. Check Bevy, wgpu and glTF licences. | Finding file has the numbers and a licence line per library | RQ-007, T-PL-700 | Worker 3 | AUDIT |
| T-RD-018 | Message prices | Collect current per-message prices for SMS, WhatsApp, bulk email and the other channels listed in the connector catalogue, for Indonesian numbers, with source and date. | Finding file has one row per channel with price, free tier, source link and date retrieved | RQ-008, T-CN-501 | Worker 3 | AUDIT |
| T-RD-019 | Model prices | Collect current prices for the models Reeve may call and estimate cost for one drafted text and one Ask Reeve question. | Finding file has a price per million tokens and a worked cost in rupiah for both uses | RQ-009 | Worker 3 | AUDIT |
| T-RD-020 | Service prices | Collect prices and free tiers for storage, company lookup and social posting. | Finding file has one row per service with price, free tier limit, source and date | RQ-010 | Worker 3 | AUDIT |
| T-RD-021 | Website costs | Collect yearly prices for the common web address endings and free tier limits for the shortlisted static hosts. | Finding file has price per ending and, per host, storage and bandwidth limits with source and date | RQ-011, T-CN-508 | Worker 3 | AUDIT |
| T-RD-022 | Buy or connect | Ask Hans whether the first website release buys web addresses for owners or only connects names they already own. | Decision message D-22 answered and `website-builder.md` states the choice | RQ-012, T-AS-016 | Hans | ON HOLD |
| T-RD-023 | Default host | Ask Hans which free static host is the default for owners' websites, using the T-RD-021 table. | Decision message D-23 answered and `T-AS-016` and `T-CN-508` point to it | RQ-013, T-AS-016, T-CN-508 | Hans | ON HOLD |
| T-RD-024 | WhatsApp share | Find public surveys or statistics for WhatsApp Business use by small Indonesian businesses and state the number with its source. | Finding file gives a share with source, date and a confidence note | RQ-014, T-CN-501 | Worker 3 | AUDIT |
| T-RD-025 | Marketplace APIs | Read the seller API terms of Tokopedia and Shopee and record what a small seller can connect, and what stays manual. | Finding file has one row per marketplace with access type, approval needed and links | RQ-015 | Worker 3 | AUDIT |
| T-RD-026 | Courier APIs | List which Indonesian couriers offer an API or signed webhook to small shops, with access rules. | Finding file has one row per courier with access type, cost and links | RQ-016, T-CN-518 | Worker 3 | AUDIT |
| T-RD-027 | Accounting apps | List the accounting apps small Indonesian businesses use most and whether each has a public API. | Finding file has one row per app with API status, cost and source | RQ-017, T-CN-506 | Worker 3 | AUDIT |
| T-RD-028 | Demand count | Draft the owner question and the counting table for connector demand, and run it with three pilot owners that Hans arranges. | Counting table filled for at least three owners and the method written in the finding file | RQ-018, T-CN-517 | Worker 2 | ON HOLD |
| T-RD-029 | Local app swaps | For the first templates, list the local app that can replace each global one and whether a connector exists for it. | Finding file has one row per template with the local app, connector status and source | RQ-019, T-TP-011 | Worker 6 | DONE |
| T-RD-030 | Undo window | Ask Hans whether the 10 minute undo window of BR-003 also covers email sends and website rollbacks. | Decision message D-30 answered and the connector README states the window | RQ-020 | Hans | TODO |
| T-RD-031 | Detection rate | Plant defects in 20 synthetic workflows that are not about rent, replay recorded Auditor answers, and count how many defects are caught. | Finding file gives caught over planted per workflow type, with the fixtures path and no paid model calls | RQ-022, T-VF-102 | Worker 2 | AUDIT |
| T-RD-032 | Request limits spike | Run a local load test on the public endpoints and propose per-address limits with the evidence. | Finding file gives a proposed limit per endpoint and the test output that supports it | RQ-023, T-VF-104 | Worker 2 | AUDIT |
| T-RD-033 | Limits decision | Ask Hans to confirm the request limits from T-RD-032 because they touch security. | Decision message D-33 answered and `security.md` lists the limits | RQ-023, T-VF-104 | Hans | ON HOLD |
| T-RD-034 | Payment rails | List Indonesian providers for QRIS and bank transfer with test mode access, fees and settlement time. | Finding file has one row per provider with fee, test mode status and source | RQ-024 | Worker 5 | DONE |
| T-RD-035 | Second rail | Ask Hans whether to build a second Indonesian rail (Midtrans) or stay with Xendit, using the T-RD-034 table. | Decision message D-35 answered and the connector README states the choice | RQ-025 | Hans | ON HOLD |
| T-RD-036 | Global payments | Record whether Stripe is open to owners in Indonesia and the fees for Stripe, Gumroad and a payment link. Do not work around any country limit. | Finding file has one row per provider with availability, fee and source | RQ-026 | Worker 5 | DONE |
| T-RD-037 | Bank statements | List providers that give read-only bank statements in Indonesia with fees. | Finding file has one row per provider with fee, coverage and source | RQ-027 | Worker 3 | AUDIT |
| T-RD-038 | Offline policy | Ask Hans how long a device keeps cached data and who wins when two devices change the same thing. | Decision message D-38 answered and `T-PL-701` has the rule | RQ-029, T-PL-701 | Hans | TODO |
| T-RD-039 | Vault options | Compare vault products for connector keys: cost, where the master key lives, and recovery if a device is lost. | Finding file has one row per product with cost, key location and recovery steps | RQ-030, T-PL-024 | Worker 3 | AUDIT |
| T-RD-040 | Vault choice | Ask Hans which vault product to use and where the master key lives, using the T-RD-039 table. | Decision message D-40 answered (KEP-20: local-first OS keychain via Rust `keyring` crate, master key on owner's device) and `T-PL-024` / `T-PL-921` updated | RQ-030, T-PL-024 | Hans | DONE |
| T-RD-041 | Backup options | List backup options for hosted data with cost, and find a route that costs Rp0 and still restores and verifies the chain. | Finding file shows each option with cost and a restore test result on synthetic data | RQ-031, T-PL-032 | Worker 3 | AUDIT |
| T-RD-042 | Decision cost | For each decision message in the UX area, measure the owner's time in a click-through of the prototype and add the rupiah cost of the action. | Finding file has minutes and rupiah per message F-UX-01 to F-UX-09 measured in at least 3 sessions | RQ-032 | Worker 2 | ON HOLD |
| T-RD-043 | Answer deadline | Ask Hans how long Reeve waits for an answer before the safe default applies. Held actions already expire after 24 hours, so the draft proposes 24 hours for all. | Decision message D-43 answered and the UX feature file states the deadline | RQ-033 | Hans | TODO |
| T-RD-044 | Pilot sessions | Run setup sessions with real owners that Hans arranges and time the first workflow and today's tasks. | Finding file has times per owner, with the pilot script, and no personal data | RQ-034 | Worker 2 | ON HOLD |
| T-RD-045 | Licences | List licences and permits by business type for three starter business types and a named place, with the official source. | Finding file has one row per business type with permits, issuing body and source | RQ-035 | Worker 6 | DONE |
| T-RD-046 | Lawyer documents | List which document types should be read by a lawyer or notary before signing, with the official source. | Finding file has one row per document type with the reason and source | RQ-036 | Worker 6 | DONE |
| T-RD-047 | Retention | Find how long records must be kept before customer data may be erased. | Finding file has the period per record type with the official source | RQ-037 | Worker 6 | DONE |
| T-RD-048 | Legal reviewer | Ask Hans who confirms the legal checklist and at what cost. | Decision message D-48 answered and `DP.md` F-DP-10 names the reviewer | RQ-038 | Hans | ON HOLD |
| T-RD-049 | First departments | Ask Hans which departments open after reminders and in what order. | Decision message D-49 answered and ADR-0004 lists the order | RQ-039 | Hans | TODO |
| T-RD-050 | Department limits | Ask Hans for each department's spending limit for model calls, using the T-RD-019 prices. | Decision message D-50 answered and ADR-0004 lists the limits | RQ-040 | Hans | ON HOLD |
| T-RD-051 | Distribution costs | List costs of app store accounts, update signing and device testing, and find a Rp0 route for the first release. | Finding file has one row per cost item with price, source and the Rp0 option | RQ-041, T-PL-702 | Worker 3 | AUDIT |
| T-RD-052 | Template minimum | Ask Hans how many real runs and days a template needs before the use count shows. | Decision message D-52 answered and `T-TP-007` has the numbers | RQ-042, T-TP-007 | Hans | TODO |
| T-RD-053 | Local proof check | Compute a daily Merkle root over 1000 synthetic receipts in Rust and time it, then check it against the TypeScript check. | Finding file gives the time and whether both roots match | RQ-049 | Worker 3 | AUDIT |
| T-RD-054 | Voice notes | List transcription providers and compare local Indonesian synthetic voice transcription. | Provider findings list free tier, price, language and source; local test reports per-clip WER, speed and memory; real voice awaits data | RQ-050 | Worker 3 | AUDIT |
| T-RD-055 | Brand kit | List brand-kit fields that change message wording, and say where each attaches to the recipe. | Finding file has one row per field with an example and the recipe step it changes | RQ-051 | Worker 6 | DONE |
| T-RD-056 | Candidate runtime isolation | Spike a capability-restricted runtime for candidate units on supported hosts, with no ambient network, filesystem or environment access. | Automated adversarial tests demonstrate denied network, filesystem and parent environment access, declared handle access, and a durable block receipt; document platform limits and fail closed where unavailable. | RQ-052, T-PL-800 | Worker 3 | TODO |
| T-RD-057 | F-CN-10 | Spike the legacy-app connector pattern (`duozokker/bridge-anything` and `morluto/rea`, MIT; installed globally for Claude Code and Codex only as `rea-agents` 7.2.0, spike pending on test copies only with the legal gate first): map evidence files (`BRIDGE.md`, `UNKNOWNS.md`, `DATA-PROTECTION.md`), the access-path ladder, read-first defaults, app-native write paths, KEP-17/BR-031 scope fit and Indonesia legal/PII bounds onto a synthetic local app fixture. | Finding file maps the seven-step evidence method, access-path ladder and fail-closed guards onto KEP-17 and BR-031, records MIT attribution (noting nothing is bundled into this repo and that any spike uses test copies only with the legal gate first), and verifies a read-first synthetic fixture with writes blocked unless proven. | RQ-053, F-CN-09, F-CN-10 | Worker 2 | TODO |
| T-RD-058 | DeskDive UI-automation candidate | Evaluate `lymvista/DeskDive` (Rust, MIT OR Apache-2.0, native desktop control with local Confirm gate) for the UI-automation rung (4th rung of the bridge access ladder) without installing it: check licence, confirmation boundary, KEP-17/BR-031 scope fit and PII handling. | Finding file records DeskDive licence, Confirm-gate semantics, safety limits and a pass/flag recommendation; nothing installed without Hans approval | RQ-054, F-CN-10 | Worker 3 | TODO |
| T-RD-059 | Unofficial WhatsApp gateways R&D | Document why unofficial WhatsApp gateways (such as OpenWA) violate WhatsApp terms and carry number-ban risk, and specify R&D-only guardrails (dedicated test number only, never a customer's main number, never the default). | Finding file lists ToS and ban risks, test-number isolation rules and the hard block keeping official WhatsApp Cloud API as default | RQ-055, F-CN-02 | Worker 3 | TODO |
| T-RD-060 | Server-held connector tokens | Research Rp0 options for any connector token that must sit on a server for unattended scheduled runs when the owner's local OS keychain (`keyring`) is offline, covering threat model, scope pinning and rotation. | Finding file compares Rp0 server-token patterns, lists risks and proposes a decision card for Hans | RQ-056, F-PL-06 | Worker 3 | TODO |

## Draft decision messages

One question, two to four options, one recommendation. "Explain first" is never the recommendation. Rows marked `[AWAITING DECISION]` wait for their research task before the message is sent. A message is sent only through the normal decision queue.

### D-01 (T-RD-001): Which three devices should we test the app on?

- A: a low-cost Android phone, an iPhone and an entry-level laptop
- B: the Android phone and the laptop only
- Explain first
- **Recommended:** A, because it covers the weakest phone, the strictest phone and a laptop.
- **Impact:** These devices decide whether Reeve ships on Dioxus or Tauri 2.
- **Risk and cost:** Risk: skipping the iPhone hides iPhone problems. Cost: Rp0 if you already own them, [AWAITING DATA: price of any device bought].
- **If unanswered:** After 24 hours we start with the Android phone and the laptop and mark results as partial.
- **Undo:** You can add or swap a device later and the test is rerun.

### D-06 (T-RD-006): Which limits must the app stay under to pass the device test?

- A: the limits proposed in T-RD-006 from the measured baseline
- B: stricter limits than the proposal
- C: looser limits than the proposal
- Explain first
- **Recommended:** A, because the limits come from what today's app already does on the same devices.
- **Impact:** A tight limit protects owners with low-cost phones. A loose limit makes more candidates pass.
- **Risk and cost:** Risk: too tight and no candidate passes. Cost: Rp0.
- **If unanswered:** After 24 hours we use A.
- **Undo:** You can change the limits before ADR-0006 is confirmed.

### D-07 (T-RD-007): Do we keep Dioxus or switch to Tauri 2?

- A: keep Dioxus if it passes every limit
- B: switch to Tauri 2 (Option B: Rust core + native web UI + Tauri 2; never a PWA)
- Explain first
- **Recommended:** Option B in the [D-07 decision record](../platform/d07-screen-framework.md) (`T-UX-905`): lower Android PSS (`143.3` to `176.8 MiB` vs `189.6` to `227.1 MiB`), faster Android cold start (`267 ms` vs `723 ms`), `152.0 KiB` web wire size, and direct `reeve-web` owner style reuse.
- **Answered 2026-12-21 by Hans (KEP-19):** Option B (Rust core + native web UI + Tauri 2 for desktop and mobile; never a PWA per KEP-12). Recorded in [ADR-0008](../../02-architecture/decisions/ADR-0008-screen-framework-tauri-web.md).
- **Impact:** Unblocks screen rendering (`T-UX-906` and the 10 INC-1a UI tasks).
- **Risk and cost:** Risk: UI remains TypeScript/HTML/CSS behind Rust contracts and OS WebViews vary by device. Cost: Rp0.
- **If unanswered:** Closed; answered 2026-12-21.
- **Undo:** Revisitable before INC-1/INC-2 release freeze if device checks (`T-RD-012`, `D-06`) fail.

### D-09 (T-RD-009): Must a send wait until its receipt is written?

- A: yes, write the receipt first, then send
- B: no, send, then write the receipt right after
- Explain first
- **Recommended:** A, because the [write-ahead spike](findings/write-ahead.md) shows receipt first adds under 1 ms locally and about one ledger round trip when hosted, while B can leave up to 20 sends without proof that the owner never sees.
- **Impact:** A sets whether a ledger outage pauses sends or leaves a gap in the proof.
- **Risk and cost:** Risk: B can leave a send without proof if the ledger fails. Cost: Rp0.
- **If unanswered:** After 24 hours we use A, the safer order.
- **Undo:** You can switch the order for one action class later.
- **ANSWERED 2026-12-20 (Hans): A.** Every send, in every department, waits until its receipt is written. If the ledger cannot be written, the run pauses and nothing leaves.

### D-10 (T-RD-010): Where do an owner's exceptions and held items live?

- A: on the owner's account on our servers
- B: on the owner's device only
- C: both, with the device as the main copy
- Explain first
- **Recommended:** A, because exceptions must follow the owner to a new device and still be in the proof chain.
- **Impact:** This sets what an owner loses when a phone is lost.
- **Risk and cost:** Risk: B loses exceptions with the device. Cost: Rp0.
- **If unanswered:** After 24 hours we use A.
- **Undo:** You can move exceptions to another place later with an export.
- **ANSWERED 2026-12-20 (Hans): A.** Held items and exceptions for every department live on the owner's account on our servers.

### D-15 (T-RD-015): How many days before rent is due does the first reminder go out, and may the owner change it?

- A: three days before, and the owner can change the number
- B: three days before for every owner, no change
- Explain first
- **Recommended:** A, because owners with other due dates need another number and the overdue reminders stay as they are.
- **Impact:** This sets how the first recipe talks to tenants and adds a pause switch that stops all reminders at once.
- **Risk and cost:** Risk: A changes BR-005, which only you can do. Cost: Rp0.
- **If unanswered:** After 24 hours we use B, which changes no rule.
- **Undo:** You can add the changeable number later.
- **ANSWERED 2026-12-20 (Hans): A.** Three days before by default, and the owner can change the number. Hans noted the cases are not only rent: the same before-due setting applies to every due-date reminder Reeve sends for an owner (rent, invoices, bills, subscriptions).

### D-16 (T-RD-016): Is one approval of the recipe enough for reminders to go out, or do you approve each of the first 20?

- A: one approval of the recipe, then each reminder waits 10 minutes with an undo button
- B: you also approve each of the first 20 reminders
- Explain first
- **Recommended:** B, because it follows the 20 clean runs rule you decided on 2026-12-20.
- **Impact:** This sets how much the owner is asked in the first weeks.
- **Risk and cost:** Risk: B asks the owner 20 more times, A lets a wrong reminder wait in the undo list. Cost: Rp0.
- **If unanswered:** After 24 hours we use B.
- **Undo:** After 20 clean runs the reminder class runs by itself, and you can change that at any time.
- **ANSWERED 2026-12-20 (Hans): B.** The owner approves each of the first 20 reminders. This holds for every new reminder or message class, not only rent.

### D-22 (T-RD-022): Do we buy web addresses for owners?

- A: no, only connect names the owner already owns
- B: yes, buy it for the owner after they approve the price
- Explain first
- **Recommended:** A, because buying costs money and the company cap is Rp0 per month.
- **Impact:** A keeps the first website release at Rp0 for Reeve.
- **Risk and cost:** Risk: owners without a name wait for a later release. Cost: Rp0 for A, yearly price for B.
- **If unanswered:** After 24 hours we use A.
- **Undo:** You can add buying later without changing sites already made.

### D-23 (T-RD-023): Which free host should owners' websites use by default?

- A: the host with the largest free limits in T-RD-021
- B: the host with the simplest setup
- C: the owner chooses at publish time
- Explain first
- **Recommended:** [AWAITING DECISION: recommendation depends on the T-RD-021 table].
- **Impact:** This sets where the owner's pages live and what happens past the free limit.
- **Risk and cost:** Risk: moving a site later takes work. Cost: Rp0 within free limits.
- **If unanswered:** After 24 hours we use A.
- **Undo:** You can move a site to another host, the old copy stays for 30 days.

### D-30 (T-RD-030): Does the 10 minute undo window also cover email sends and website rollbacks?

- A: yes, 10 minutes for both
- B: emails 10 minutes, website rollbacks as long as the old version is kept
- Explain first
- **Recommended:** A, because one window is easier to explain and BR-003 already says 10 minutes.
- **Impact:** Owners see one rule for every outgoing action.
- **Risk and cost:** Risk: a 10 minute wait slows urgent mail. Cost: Rp0.
- **If unanswered:** After 24 hours we use A.
- **Undo:** You can lengthen or shorten the window for one action class.

### D-33 (T-RD-033): What request limits do we set on public pages?

- A: the limits proposed in T-RD-032
- B: lower limits
- C: higher limits
- Explain first
- **Recommended:** A, because they come from the local load test.
- **Impact:** Limits stop one visitor from using up the daily budget.
- **Risk and cost:** Risk: too low blocks real visitors. Cost: Rp0.
- **If unanswered:** After 24 hours we use A.
- **Undo:** You can change limits at any time.

### D-35 (T-RD-035): Do we add a second Indonesian payment rail?

- A: stay with Xendit for now
- B: build Midtrans as well
- Explain first
- **Recommended:** A, because one rail is enough for the first owners and a second adds upkeep.
- **Impact:** B gives owners a second choice and a fallback if one rail fails.
- **Risk and cost:** Risk: A leaves owners with no fallback. Cost: Rp0 now, B costs build time.
- **If unanswered:** After 24 hours we use A.
- **Undo:** You can add the second rail later.

### D-38 (T-RD-038): How long may a device keep cached data offline, and who wins on a clash?

- A: 30 days offline, and the newest change wins
- B: 7 days offline, and the owner chooses on a clash
- Explain first
- **Recommended:** B, because a clash on money or customers is better decided by the owner than by a clock.
- **Impact:** This sets what owners see after a trip without signal.
- **Risk and cost:** Risk: A can silently overwrite a change. Cost: Rp0.
- **If unanswered:** After 24 hours we use B.
- **Undo:** You can change both numbers later.

### D-40 (T-RD-040): Which vault holds connector keys, and where does the master key live?

- A: the product ranked first in T-RD-039, master key on the owner's device
- B: the cheapest product, master key in a hosted key store
- Explain first
- **Recommended:** Local-first OS keychain (macOS Keychain, Windows Credential Manager, Android Keystore) via the Rust `keyring` crate at Rp0, with the master key kept on the owner's device.
- **Answered 2026-12-21 (KEP-20, orchestrator choice left by Hans):** Local-first, Rp0. Secrets live in the device OS keychain through the Rust `keyring` crate, and the master key never leaves the owner's device (unlocked by OS auth or passkey). Any token that must sit on a server is split into a separate open research question (`RQ-056`).
- **Impact:** Protects connector credentials on the owner's device at Rp0 (`T-PL-921`, unblocks `T-PL-024`).
- **Risk and cost:** Risk: a lost device requires reconnecting accounts; server-held tokens for unattended runs remain open in `RQ-056`. Cost: Rp0.
- **If unanswered:** Closed; answered 2026-12-21.
- **Undo:** The vault adapter can be swapped; keys are re-entered once.

### D-43 (T-RD-043): How long does Reeve wait for an answer before the safe default applies?

- A: 24 hours for every question
- B: 24 hours for money, 72 hours for the rest
- Explain first
- **Recommended:** A, because held actions already expire after 24 hours and one number is easy to remember.
- **Impact:** A silent owner never blocks a recipe for long and nothing risky runs by itself.
- **Risk and cost:** Risk: a missed question gets declined. Cost: Rp0.
- **If unanswered:** After 24 hours we use A.
- **Undo:** You can change the time for one question type.

### D-48 (T-RD-048): Who confirms the legal checklist, and what do we pay?

- A: a qualified adviser confirms once before launch
- B: the checklist ships as general information with a clear notice
- Explain first
- **Recommended:** A, because the checklist covers licences and erasure rules where mistakes cost owners money.
- **Impact:** A lets Reeve call the checklist confirmed.
- **Risk and cost:** Risk: B can mislead owners. Cost: [AWAITING DATA: adviser fee].
- **If unanswered:** After 24 hours we use B and mark it unconfirmed.
- **Undo:** You can switch to A at any time.

### D-49 (T-RD-049): Which department opens first after reminders?

- A: money (invoices and payment reminders)
- B: customer messages
- C: content and website
- Explain first
- **Recommended:** A, because late payments hurt a small business most, though B is cheapest to build since marketing already exists as code.
- **Impact:** This sets the next increment after INC-1.
- **Risk and cost:** Risk: a department with no demand wastes build time. Cost: Rp0.
- **If unanswered:** After 24 hours we use A.
- **Undo:** You can reorder before its increment starts.

### D-50 (T-RD-050): How much may each department spend on model calls per month?

- A: Rp0 for every department, free tiers only
- B: a small fixed cap per department
- Explain first
- **Recommended:** A, because the company cap is Rp0 per month.
- **Impact:** This sets how much each department can do without payment.
- **Risk and cost:** Risk: A limits long drafts. Cost: Rp0 for A.
- **If unanswered:** After 24 hours we use A.
- **Undo:** You can raise a cap with a new decision.

### D-52 (T-RD-052): How many real runs and days must a template have before its use count shows?

- A: 20 runs and 14 days
- B: 50 runs and 30 days
- Explain first
- **Recommended:** A, because 20 runs is already the bar for a reminder class to run by itself.
- **Impact:** This stops a new template from looking popular after one run.
- **Risk and cost:** Risk: too low shows a thin number. Cost: Rp0.
- **If unanswered:** After 24 hours we use A.
- **Undo:** You can change the numbers later.

### D-60 (T-RD-944): When may a reply to a customer go out without your approval?

- A: never for price, refund or complaint; other replies after 20 clean runs of the same class
- B: every reply always needs your approval
- Explain first
- **Recommended:** A, because it follows the same 20 clean run bar as reminders and keeps money talk with you.
- **Impact:** This sets how much customer service runs by itself.
- **Risk and cost:** Risk: A can send a wrong answer on a rare topic, and the undo window is 10 minutes. Cost: Rp0.
- **If unanswered:** After 24 hours we use B.
- **Undo:** You can change the rule for one reply class at any time.
- **Confirmed: Hans, 2026-12-21 (KEP-22): A.** A reply about price, refund or complaint always asks the owner. Any other reply class may send alone after 20 clean runs of the same class, with a 10-minute undo window. Built as one policy point in `crates/reeve-control/src/reply_routing.rs` (`ReplyPolicy::DEFAULT`, `ALWAYS_ASK_TOPICS`, `REPLY_UNDO_MINUTES`).

### D-61 (T-RD-947): Which refunds and discounts must always ask you?

- A: every refund and deposit return, and any discount above a limit you set
- B: every refund and every discount
- Explain first
- **Recommended:** A, because refunds already never rise above "ask" (KEP-21) and a small discount limit saves you taps.
- **Impact:** This sets which quotes and bookings can go out after one approval.
- **Risk and cost:** Risk: a limit set too high lets a large discount through. Cost: Rp0.
- **If unanswered:** After 24 hours we use B.
- **Undo:** You can change the limit at any time.
- **Confirmed: Hans, 2026-12-21 (KEP-22): A, stated as a general rule.** "If it is crucial it must ask first; if the answer is settled or it is just routine operations, no need to ask." Applied: refunds and deposit returns always ask (consistent with KEP-21); a discount asks above a limit the owner sets, and a routine discount below the limit runs. Each approved workflow declares at build time which of its steps are crucial (KEP-17). A step is crucial when it is money leaving, cannot be undone, is a promise to a customer or a legal matter, or differs from past clean runs. Reeve does not guess this at run time. The discount limit is a setting the owner makes; Hans set no number, so none is built in `[AWAITING DATA: owner-set discount limit, no default value]`.
