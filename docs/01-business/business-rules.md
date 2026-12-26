# Business rules

Owner: Hans. Agents may propose changes; only Hans changes a rule (see Permissions in `CLAUDE.md`). Each rule is Rule / Example / Exception / Decided, plus where it lives in code and which tests cover it. New tests that check a rule start their name with its ID, for example `it("BR-003: late fee is charged once per bill", ...)`. A test that proves several rules lists them first: `BR-001, BR-003: ...`. `npm run check` reads these names and fails when a rule has no test, a test names a rule that does not exist, or a `**Tests:**` line and the real test titles disagree. A rule may carry one marker instead of a test: `[UNCOVERED: reason]` (no test yet), `[NOT BUILT: reason]` (no code yet) or `[OTHER REPO: name]` (proved in another repository, kept in sync by hand). An optional `**Gaps:**` line lists what a test does not yet prove.

Checked against code: 2026-12-20 @ 26691d7 (department rules checked against reeve-core @ 7265d17).

Rules BR-001 to BR-021 were recorded on 2026-12-18 from code that already ran in the ContextCon demo. They were decided earlier, in the SOPs Hans wrote for the demo workspace; the exact dates are `[AWAITING DATA: decision dates from Hans]`. Running examples use the demo boarding house (30 rooms, rent Rp1,500,000).

Rules BR-022 to BR-030 started on 2026-12-20 as a description of the departments that already exist as code in reeve-core (marketing and people). On 2026-12-21 Hans decided the product principle behind them (KEP-17): **dynamic in building, strict in running**. Reeve starts empty. The agent builds any workflow the user wants; marketing and people are only example cases, not the limit. After the user approves the workflow (and the exact draft where a draft exists), the automation really acts: it really publishes and really sends. It acts only as the approved workflow says (BR-031). Where a rule below says what the reeve-core code does today and that differs from the rule, the line says so and marks the missing part `[NOT BUILT: ...]`. See "Gaps" at the end for what is still missing.

## Autonomy and control

### BR-001: Autonomy is earned per action class
- **Rule:** Every action class starts at "ask". It moves up one level (ask → ask if unusual → do and report in the digest → do) only when the owner agrees, on receipt evidence (enough clean runs, no override or complaint). Each class has a ceiling.
- **Example:** Payment reminders may rise after 20 clean runs, up to "do". Money may rise only after 50 clean runs and only to "ask if unusual": a routine amount that matches the approved workflow and past clean runs goes through by itself, anything different asks. Late fees, refunds and accepting a tenant (or any similar acceptance decision) never rise above "ask". Decided: Hans, 2026-12-21 (KEP-22), customer replies: a reply about price, refund or complaint always asks; any other reply class may send alone after 20 clean runs of the same class, with a 10-minute undo window. In general, a step that is crucial asks first and a settled or routine step does not; each approved workflow declares its crucial steps at build time (money leaving, cannot be undone, a promise to a customer or a legal matter, or different from past clean runs).
- **Exception:** none. A class cannot skip a level.
- **Code:** `packages/crew/src/ladder.ts:8` (levels), `packages/crew/src/ladder.ts:19` (ceilings and thresholds). Rust, mock only: `crates/reeve-control/src/autonomy.rs` (T-CT-920) counts clean runs from receipts (20 for messages, 50 for money, a fresh count after an edit), holds routine money at "ask if unusual" at most, and keeps refunds, late fees and acceptance decisions (`ActionClass::AlwaysAsk`, `crates/reeve-control/src/limits.rs`) at "ask" (tests: `crates/reeve-control/tests/autonomy.rs`, `outbox_gate.rs`, `inc3_auditor_suites.rs`).
- **Tests:** `packages/crew/test/livetick.test.ts`, `packages/crew/test/m5.test.ts`, `packages/crew/test/outbox.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18). Confirmed 2026-12-20 (D-16): the owner approves each of the first 20 runs of every new reminder or message class, in any department, before it may rise. Decided: Hans, 2026-12-21 (KEP-21), money ceiling = ask if unusual: after 50 clean runs a routine money class may rise at most to "ask if unusual"; refunds, late fees and approving a tenant (or any similar acceptance decision) never rise above "ask".

### BR-002: Any override, complaint or undo drops a class one level at once
- **Rule:** When the owner overrides an action, a tenant complains, or an action is undone, that class drops one level immediately, without asking.
- **Example:** Reminders run at "do"; the owner undoes one; reminders go back to "do and report in the digest".
- **Exception:** none.
- **Code:** `packages/crew/src/ladder.ts:124`.
- **Tests:** `packages/crew/test/m5.test.ts`, `packages/crew/test/outbox.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-003: Automatic actions wait 10 minutes and can be undone for real
- **Rule:** An action that runs without asking is staged first and waits 10 minutes. Undo inside that window cancels it (it never runs). After the window it has run and cannot be undone.
- **Example:** A reminder staged at 08:00 runs at 08:10. Undo at 08:05 means no message is sent.
- **Exception:** none.
- **Code:** `packages/crew/src/ladder.ts:31`, `packages/crew/src/outbox.ts:1`.
- **Tests:** `packages/crew/test/livetick.test.ts`, `packages/crew/test/m5.test.ts`, `packages/crew/test/outbox.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-004: Code decides, the model only writes words
- **Rule:** Amounts, dates, who is billed and whether an action is allowed come from rule cards and code. A model may only draft the wording, and every draft passes the Validator (BR-012).
- **Example:** The late fee of Rp75,000 is computed by code; the model writes the sentence around it.
- **Exception:** the read-only Ask agent (BR-015) may word answers, from cited receipts only.
- **Code:** `packages/crew/src/tagihan.ts:34`, `packages/crew/src/validator.ts:66`.
- **Tests:** `apps/api/test/operator-llm.test.ts`, `packages/crew/test/konten.test.ts`, `packages/crew/test/livetick.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

## Bills and money

### BR-005: Rent is due on the 1st; reminders on days 3 and 10 late
- **Rule:** Rent is due on day 1 of each month. An unpaid bill gets a reminder when it is 3 days late and again at 10 days late. Reminders never go out before 08:00 WIB.
- **Example:** The December bill is due 2026-12-01; unpaid, it gets reminders on 2026-12-04 and 2026-12-11, during the tick at about 08:00 WIB.
- **Exception:** a late-payment permission the owner gave earlier (found in the context search) holds the fee until that date.
- **Before due:** one reminder goes out before the due date, 3 days earlier by default; the owner may change the number. The same before-due setting applies to every due-date reminder Reeve sends for an owner (rent, invoices, bills, subscriptions), not only rent (Hans, 2026-12-20, D-15).
- **Gaps:** the before-due reminder has no code yet; it is built in INC-1 (`RQ-047`).
- **Code:** `packages/crew/src/tagihan.ts:15`, `packages/crew/src/tagihan.ts:23`, `packages/crew/src/tagihan.ts:102`, `apps/api/src/meko-ticker.ts:11`.
- **Tests:** `apps/api/test/meko-ticker.test.ts`, `apps/cli/test/token-bench.test.ts`, `packages/crew/test/livetick.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-006: Late fee 5%, once per bill, from H+7
- **Rule:** A bill unpaid 7 or more days after the due date gets a late fee of 5% of the rent, once per bill. Tenants who have stayed at least 12 months get 3 extra days.
- **Example:** Rent Rp1,500,000, unpaid on the 8th: fee Rp75,000. A tenant of 14 months is charged from the 11th (7 + 3 days).
- **Exception:** a late fee always needs the owner's approval (BR-001 ceiling "ask"). A late-payment permission from the owner holds it; an agreed installment plan waives it when kept (BR-007).
- **Code:** `packages/crew/src/tagihan.ts:15`, `packages/crew/src/tagihan.ts:34`.
- **Tests:** `apps/cli/test/token-bench.test.ts`, `packages/crew/test/livetick.test.ts`, `packages/crew/test/m5.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-007: Installments: at most 2, paid by the 25th, no fee if on time
- **Rule:** A tenant who asks to pay later may split the bill into at most 2 payments, finished by day 25 (day 25 is still on time). If kept, no late fee. Any offer outside this bound goes to the owner.
- **Example:** Two payments of Rp750,000 on the 10th and the 20th: no fee.
- **Exception:** three payments, or paying after the 25th: owner decides.
- **Code:** `packages/crew/src/cicilan.ts:18`.
- **Tests:** `packages/crew/test/m5.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).
- **Confirmed:** Hans, 2026-12-21 (day 25 inclusive).

### BR-008: Formal notice at 14 days late
- **Rule:** A bill still unpaid 14 days after the due date gets a formal notice.
- **Example:** The December bill unpaid on 2026-12-15: notice day.
- **Exception:** `[AWAITING DECISION: what the notice says and whether it needs the owner's approval each time]`.
- **Code:** `packages/crew/src/tagihan.ts:17`, `packages/crew/src/tagihan.ts:101`.
- **Tests:** `packages/crew/test/livetick.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-009: Payments in test mode only; live keys are refused
- **Rule:** Payment rails run in test mode only (Stripe, Xendit, plus an offline mock). A live key is refused. Stripe's country restriction is never bypassed with a VPN.
- **Example:** A deposit bill in the demo uses the mock rail.
- **Exception:** none until Hans approves real payments in writing.
- **Code:** `apps/api/src/server.ts:125`, `packages/broker/src/payments.ts:13`.
- **Tests:** `packages/broker/test/payments.test.ts`
- **Gaps:** the test proves that a live Stripe key makes the rail unavailable. The "no VPN" part is a working rule for people and has no test. `[OTHER REPO: reeve-payments]` also tests live-key refusal there; it is not checked from here.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-010: Testnet crypto anchoring for proof
- **Rule:** Indonesian users never pay or get paid in crypto. The proof anchor records the ledger's Merkle root on a testnet in a zero-value transaction; optional foreign crypto checkout is a separate roadmap item under BR-021.
- **Example:** Root of 119 receipts anchored on Monad testnet.
- **Exception:** optional foreign checkout may appear only on the global roadmap slide under BR-021.
- **Code:** `packages/anchor/src/index.ts:8`, `packages/anchor/src/index.ts:12`.
- **Tests:** `packages/anchor/test/anchor.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18). See ADR-0003, amended by ADR-0005.

## Messages and content

### BR-011: Agents message tenants only through approved channels
- **Rule:** Rent messages go only through Telegram, Gmail or the Log connector (recorded, not sent). WhatsApp is a wa.me link the owner opens and sends.
- **Example:** In the demo every message goes to the Log connector.
- **Exception:** none. Sending a real message to a real person needs Hans's approval with a preview.
- **Code:** `packages/broker/src/messages.ts:23`, `packages/crew/src/livetick.ts:21`. Rust, mock only: `crates/reeve-control/src/inbound_gate.rs` (T-CN-925) admits signed inbound events once, at a bounded rate, as quoted data.
- **Tests:** `apps/api/test/whatsapp.test.ts`, `packages/broker/test/messages.test.ts`, `packages/crew/test/livetick.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-012: Every draft passes the Validator
- **Rule:** Each drafted message or post is checked against fixed rules: no health claims, no absolute safety claims, no superlatives without evidence, no competitor bashing, no halal claim without a certificate, no discount without the original price, no price that differs from the record, no testimonial without evidence, the AI label present, length limit, no foreign links, no personal data (ID numbers, phone numbers, cards). A failing draft goes back to the Worker once, then to the owner.
- **Example:** "Kamar paling murah se-Jogja!" fails the superlative rule.
- **Exception:** none for words of a model: they are refused as above, always. For words the owner wrote herself (KEP-24, orchestrator on Hans's mandate, 2026-12-26): a figure or a link that Reeve cannot check (an amount in any spelling or in words, a percent, another currency, an account or phone number, a web address) is not refused for good but asked about once, naming each one: "Rp50.000 and www.pay.example are yours. Reeve cannot check them. Is that right?". After a yes the approval card says "You wrote this, Reeve did not check it: ...", and a changed text asks again. Still refused, also from the owner: a discount without the price, health, safety and halal claims, a superlative without evidence, a percent in a public post, and the name of somebody on the lists. `{amount}` and `{due_date}` stay the way for a figure that differs for each person. Words from a customer or a pasted file never count as the owner's.
- **Code:** `packages/crew/src/validator.ts:23`, `packages/crew/src/validator.ts:25`. Rust: `crates/reeve-verify/src/figures.rs` (the one reader), `crates/reeve-app/src/plan.rs` (`Plan::check`, `claims_in`), `crates/reeve-app/src/owner.rs` (`figure_question`).
- **Tests:** `packages/crew/test/audit.test.ts`, `packages/crew/test/konten.test.ts`, `packages/crew/test/livetick.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-013: Prospect replies only on whitelisted topics
- **Rule:** The agent answers prospects alone only on price, facilities, location, availability, viewing schedule and bill status. Other topics go to the owner. A payment step runs alone only inside the approved bound, and passkey approval applies.
- **Example:** "Ada parkir motor?" is answered. "Boleh bawa kucing?" goes to the owner.
- **Exception:** none.
- **Code:** `packages/crew/src/playbook.ts:65`.
- **Tests:** `packages/broker/test/payments.test.ts`, `packages/crew/test/audit.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

## Privacy and proof

### BR-014: Names are replaced before text leaves Reeve
- **Rule:** People's names are replaced by pseudonyms before any text goes to a model or to Meko.
- **Example:** A tenant appears as "K03" in a trace.
- **Exception:** none.
- **Code:** `packages/meko/src/pseudonym.ts:12`.
- **Tests:** `apps/api/test/operator-llm.test.ts`, `packages/crew/test/ask-llm.test.ts`, `packages/crew/test/discovery.test.ts`, `packages/meko/test/trace.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-015: The Ask agent is read-only
- **Rule:** The owner's question agent ("Tanya usaha") reads receipts and answers with citations. It has no connector and no payment rail. Daily caps: 200 model calls in the owner chat, 50 on the public page.
- **Example:** "Siapa yang belum bayar?" is answered from receipts, names masked.
- **Exception:** none.
- **Code:** `packages/crew/src/ask.ts`, `apps/api/src/ask-llm.ts:9`.
- **Tests:** `apps/api/test/ask-llm.test.ts`, `packages/crew/test/ask-llm.test.ts`, `packages/crew/test/m5.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-016: Every decision leaves a verifiable receipt
- **Rule:** Each decision is a receipt in a hash-chained ledger. Anyone can recompute the hash, check the chain and check the Merkle proof against the anchored root.
- **Example:** The public traces page has a "Cek" button that recomputes the hashes.
- **Exception:** none.
- **Code:** `packages/receipts/src/index.ts`, `packages/meko/src/verify.ts:57`.
- **Tests:** `packages/crew/test/rapor-anchor.test.ts`, `packages/meko/test/trace.test.ts`, `packages/receipts/test/receipts.test.ts`, `packages/meko/test/public-decision-count.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-017: Share links are revocable and stored only as a hash
- **Rule:** A share link is a random token. Only its hash is stored; the owner can revoke it; creating and revoking are ledger entries.
- **Example:** The owner shares a report with an auditor and revokes it a week later.
- **Exception:** none.
- **Code:** `packages/crew/src/share.ts:3`.
- **Tests:** `packages/crew/test/share.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

## Learning and limits

### BR-018: SOP changes need 3 cases and the owner's approval
- **Rule:** The agents propose an SOP amendment only after the same exception happens for at least 3 distinct tenant-months. Nothing changes until the owner approves. Discovery of a new rule needs 3 confirmed cases.
- **Example:** Three tenants each got a manual extension in different months: the agents propose a rule.
- **Exception:** the feature is off unless `REEVE_SOP_AMENDMENTS` is set.
- **Code:** `packages/crew/src/amend.ts:21`, `packages/crew/src/discovery.ts:504`.
- **Tests:** `packages/crew/test/amend.test.ts`, `packages/crew/test/discovery.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-019: A failing scheduled operation pauses after 3 failures
- **Rule:** An operation that fails 3 times in a row pauses and waits for the owner.
- **Example:** The Telegram token expires; after the third failed tick the billing loop pauses.
- **Exception:** none.
- **Code:** `apps/api/src/scheduler.ts:18`.
- **Tests:** `apps/api/test/scheduler.test.ts`
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-020: Spending caps and the Rp0 rule
- **Rule:** Model calls have hard caps per run (12 per Operator advance, US$2.50 per token benchmark, 30 per community demo run). No new paid service or spend without Hans's approval; the monthly cap for new spend is Rp0, except AI model calls, which have their own budget of Rp100,000 per month (BR-023, decided 2026-12-21).
- **Example:** A free tier is fine; upgrading it is a question for Hans.
- **Exception:** none.
- **Code:** `apps/api/src/operator-llm.ts`, `apps/cli/src/bench-caps.ts`, `apps/cli/src/token-bench.ts`, `apps/cli/src/gotong-demo.ts`.
- **Tests:** `apps/api/test/operator-llm.test.ts`, `apps/cli/test/bench-caps.test.ts`.
- **Gaps:** The US$2.50 benchmark cap is checked before every paid call (compile attempts included), so no call starts once actual spend reaches the cap; one call already in flight can still finish and pass the cap by that call's cost. The community demo refuses a plan above 30 calls before any call. The US$0.30 first-baseline and US$0.05 per-run stops are checked after a run. The Rp0 monthly rule is a spending rule for people and agents, not code.
- **Decided:** Hans, 2026-12-18 (Rp0 cap); caps in code before 2026-12-18.


### BR-021: Payment rails by jurisdiction (roadmap)
- **Rule:** Indonesian users pay only through rupiah rails such as QRIS, bank transfer and local payment gateways and never see crypto checkout. Outside Indonesia, regular global payments may be complemented by optional crypto or stablecoin checkout only where legal and through a licensed processor. Legal review comes before any build.
- **Example:** A foreign user in an approved jurisdiction may be offered an optional crypto checkout alongside regular global payments after legal review.
- **Exception:** none for Indonesian users. This checkout is not built; BR-009 test-mode restrictions remain.
- **Code:** not implemented.
- **Tests:** `[NOT BUILT: roadmap, no code yet; BR-009 covers the current test-mode limit]`
- **Decided:** Hans, 2026-12-19; ADR-0005.

## Workflows and departments (KEP-17, from reeve-core code)

A department is one example of a workflow the user builds. These rules cover any workflow; the marketing and people departments that exist in reeve-core today are the first two cases. Test names in reeve-core start with the same IDs; keep them in sync by hand, because this check cannot open another repository. Every draft stays a draft until the owner approves the exact text. After that approval the approved workflow carries it out for real.

### BR-022: A workflow runs only inside a valid written contract, with a pause-all switch
- **Rule:** A workflow (a department is one kind) needs a valid contract that names what it may do, what it is denied, its model limits, its cost gate and its approval gate. A missing or invalid contract means it does not run. A pause-all switch stops it at once.
- **Example:** The marketing example contract names the channel the owner approved and denies every other channel. After pause-all, the next run does nothing. (Today the reeve-core marketing contract allows `draft_only` and denies sending; the approved-channel part is the KEP-17 target, see BR-024.)
- **Exception:** none.
- **Code:** `src/departments/contract.ts`, `src/departments/marketing/contract.ts`, `src/departments/people/contract.ts` (reeve-core)
- **Tests:** `[OTHER REPO: reeve-core, test/department-contract.test.ts, test/marketing-loop.test.ts (pause-all switch)]`
- **Decided:** 2026-12-21, Hans.
### BR-023: Model spending is checked before the call, in rupiah, for any provider
- **Rule:** Before a paid model call the cost gate decides. A call with an unknown price is refused. A call that would pass the cap is refused. A call over the call limit is refused. A paused workflow is refused. Every allowed call is recorded with owner, workflow, task, provider and model. With a cap of Rp0 a model call is always refused. The gate works the same for every model provider and routes each call to the cheapest model that passes the checks for that task; cheaper providers, including cheap Chinese models, are allowed. The monthly AI model budget cap is Rp100,000 per month for the whole workspace for now. At 80% of the cap the owner gets a warning. At 100% paid calls are held and the owner gets a decision card.
- **Example:** A workspace has spent Rp80,000 of Rp100,000 this month: the owner sees a warning and calls still run. At Rp100,000 the next paid call is held and the owner decides on a card. (Today both reeve-core departments ship with Rp0 caps, matching BR-020, so no model call runs. BR-020 stays the rule for new paid services; this cap is for model calls inside a running workspace.)
- **Exception:** none.
- **Code:** `src/departments/cost-gate.ts` (reeve-core, still only refuses over a Rp0 cap); `crates/reeve-control/src/spend_limit.rs` (T-CT-901: Rp100,000 `DEFAULT_MONTHLY_CAP`, `reserve` before paid call, `WARN_PERCENT` 80% warning once via `crossed_warning` and `warning_line`, 100% hold + bilingual `hold_card`, `UnknownPrice` refused, owner-only `set_cap` with passkey record) and `crates/reeve-builder/src/spend_gate.rs` (`route_and_reserve`, pairing `cost_router::choose` with `spend_limit::reserve`; library code with caller-supplied routes, fakes, and fixed clocks)
- **Tests:** `[OTHER REPO: reeve-core, test/marketing-loop.test.ts (cost gate), test/people-actions.test.ts (refuses pay and cost before grant)]` `[UNCOVERED: Rust tests in crates/reeve-control/tests/spend_limit.rs and crates/reeve-builder/tests/spend_gate.rs prove the T-CT-901 library with fakes and fixed clocks without a BR-023 prefix; this check reads only TypeScript and Python tests]` `[NOT BUILT: wiring into real model calls, live provider pricing for cheapest-model routing, and the 80% warning, 100% hold decision card, and cheapest-model routing in TypeScript reeve-core]`
- **Decided:** 2026-12-21, Hans (monthly cap Rp100,000, workspace-wide for now; warning at 80%; hard stop at 100%).
### BR-024: Marketing content is drafted, approved as exact text, then really published through the approved workflow
- **Rule:** The marketing workflow plans content from sales data. Each number in the plan carries its source. Missing data stays `[AWAITING DATA: ...]`, never a guess. The owner approves the exact draft. After that the automation really publishes it through the channel named in the approved workflow, once. It publishes nothing that is not the approved draft, and nowhere that is not the approved channel (BR-031).
- **Example:** A plan without a stated sales figure shows `[AWAITING DATA: ...]` in that place. The owner approves the exact post, and the workflow publishes that post to the approved channel. Current state of code: the publish step is a log-only stub (`logged_not_published`), so nothing leaves the building yet. That stub is the current code, not the rule.
- **Exception:** none.
- **Code:** `src/departments/marketing/plan.ts`, `src/departments/marketing/loop.ts` (reeve-core)
- **Tests:** `[OTHER REPO: reeve-core, test/marketing-plan.test.ts, test/marketing-loop.test.ts (loop end to end, log-only publish stub)]` `[NOT BUILT: real publishing through a connector; tracked as T-DP-027]`
- **Decided:** 2026-12-21, Hans (KEP-17). The earlier rule "never published by the department" is withdrawn.
### BR-025: Draft checks are chosen per context: plain code for exact things, an AI model for judgment
- **Rule:** Every draft is checked before the owner sees it. Plain code (a deterministic checker) checks the exact things: numbers, banned words, format and length. An AI model checks judgment things: tone, claims and fit. The workflow the user approved declares which check type is used for each point. Where an exact check is possible, plain code stays in charge. A model check never replaces a code check for an exact thing. A draft that fails is retried once, then held and never sent for approval. In the reeve-core test set 18 planted defects exist for the code checker and none may survive.
- **Example:** A draft with an invented discount is held by the code check, not approved. A draft with an off-brand tone is held by the model check the workflow declared for tone.
- **Exception:** none. A model check in a test is always mocked.
- **Code:** `src/departments/marketing/check.ts`, `src/departments/marketing/planted.ts`, `src/departments/marketing/loop.ts` (reeve-core)
- **Tests:** `[OTHER REPO: reeve-core, test/marketing-check.test.ts, test/marketing-loop.test.ts (check, retry and hold)]` `[NOT BUILT: the model check and the per-workflow declaration of check types; today only the plain-code checker exists]`
- **Decided:** 2026-12-21, Hans (KEP-17).
### BR-026: Owner approval is tied to one exact text and one contract
- **Rule:** An approval is bound to the hash of one exact draft and the hash of one contract. Editing the text voids the approval. A draft that failed its check cannot be approved.
- **Example:** The owner approves a post, then one word changes: the approval no longer applies and a new one is needed.
- **Exception:** none.
- **Code:** `src/departments/marketing/loop.ts` (`requestApproval`, `verifyApproval`) (reeve-core)
- **Tests:** `[OTHER REPO: reeve-core, test/marketing-loop.test.ts (approval is bound)]`
- **Decided:** 2026-12-21, Hans.
### BR-027: An approved action runs only as approved, and only once
- **Rule:** An approval is bound to the contract, the tool, the arguments, an idempotency key and an expiry (default 15 minutes, at most 24 hours). Replay, a second click, an expired approval and an uncertain earlier outcome are refused. An irreversible tool is refused until a real passkey approval exists; today the approval method is the stub `demo-stub-no-passkey`. 22 planted approval defects must all be caught.
- **Example:** The same pay action approved once cannot be run twice, and a pay action is refused because no passkey exists yet.
- **Exception:** none. Real passkey approval is not built.
- **Code:** `src/departments/action-approval.ts`, `src/departments/guard-audit.ts` (reeve-core)
- **Tests:** `[OTHER REPO: reeve-core, test/action-approval.test.ts, test/guard-audit.test.ts (planted approval defects), test/marketing-loop.test.ts (idempotency, action guards in the loop), test/people-actions.test.ts]`
- **Decided:** 2026-12-21, Hans.
### BR-028: Tools are pinned: any change to a tool is refused
- **Rule:** Each tool is pinned by description, input schema, mode and scope. A change to any of them, a missing tool or a duplicate tool is refused with a `refused_tool_drift` receipt. 20 planted pin defects must all be caught.
- **Example:** A tool whose description is edited after pinning is refused, and a receipt records the refusal.
- **Exception:** none.
- **Code:** `src/departments/pinning.ts`, `src/departments/guard-audit.ts` (reeve-core)
- **Tests:** `[OTHER REPO: reeve-core, test/tool-pinning.test.ts, test/guard-audit.test.ts (planted pin defects), test/marketing-loop.test.ts (action guards in the loop)]`
- **Decided:** 2026-12-21, Hans (KEP-17).
### BR-029: Every workflow outcome leaves a hash-chained receipt that can be checked offline
- **Rule:** Each outcome (done, held, refused) is written as a receipt in a hash chain. The receipt export holds hashes only, no private text. An offline verifier checks the chain and reports one of 29 reason codes; 56 planted defects must all be caught. The verifier proves internal consistency only. It does not prove business facts, that a real person approved, or that the chain is the latest one.
- **Example:** A receipt file with one changed line fails verification with a named reason code.
- **Exception:** none.
- **Code:** `src/departments/receipt-verifier.ts`, `src/departments/marketing/receipts.ts`, `src/departments/receipt-export.ts` (reeve-core)
- **Tests:** `[OTHER REPO: reeve-core, test/receipt-verifier.test.ts, test/receipt-verifier-cli.test.ts, test/receipt-verifier-page.test.ts, test/marketing-loop.test.ts (receipt chain), test/people-receipt-export.test.ts]`
- **Decided:** 2026-12-21, Hans.
### BR-030: After the owner approves, the agent itself sends: schedules, pay slips, or whatever the approved workflow does
- **Rule:** A workflow that sends something (shift schedules, pay slips, reminders, invoices or any other message) drafts it, checks it, and asks the owner to approve the exact draft. After that approval the agent itself sends it, once, to the recipients and through the channel the approved workflow names (BR-031). The people workflow is one case of any workflow the user builds. In that case a checker tests daily hours, rest gaps, rolling hours and pay (regular, overtime, total, minimum met) before any approval. A failing draft is held with one receipt (`held_check_failed`) and is never granted. Real money movement stays refused until a real passkey approval exists (BR-027). The write-ahead rule holds: the proof is written before any send (D-09). Legal review of the pay rules is pending. Only a synthetic cafe fixture is used; no real staff data.
- **Example:** A schedule with an 11-hour shift is held, not shown to the owner as approvable. A schedule that passes is approved by the owner, then the workflow sends it to the staff list it names. Current state of code: the people department only drafts; the send step does not exist, and the pay action is refused (no passkey). That is the current code, not the rule.
- **Exception:** none.
- **Code:** `src/departments/people/` (reeve-core)
- **Tests:** `[OTHER REPO: reeve-core, test/people-actions.test.ts, test/people-audit.test.ts, test/people-draft.test.ts, test/people-receipt-export.test.ts]` `[NOT BUILT: real sending after approval; tracked as T-DP-028]`
- **Decided:** 2026-12-21, Hans (KEP-17).
### BR-031: Automation executes only the approved workflow
- **Rule:** A running automation does exactly what the approved workflow says and nothing more. Any step, channel, recipient or limit outside the approved workflow is refused and becomes a decision card for the owner. Changing a workflow needs a new approval; the old approval does not carry over. Flexibility lives in building the workflow. Execution is bound to the approved workflow, so the automation is never free-running.
- **Example:** An approved reminder workflow sends a text to the tenants in its list through one channel. A step that would email a new recipient, or send through another channel, is refused, and the owner sees a card asking whether to change the workflow.
- **Exception:** none.
- **Code:** `crates/reeve-control/src/workflow_scope.rs` (the approved scope, its approval receipt, the checks and the decision card) and the scoped gate in `crates/reeve-control/src/dispatch.rs` (`dispatch_due_in_scope`). Built on the contract (BR-022), the approval binding (BR-026, BR-027), tool pinning (BR-028) and the global pause (T-CT-900). Status: library code with fakes. Decided 2026-12-21 (KEP-19, Hans, task T-CT-903): scoped dispatch is the only sweep: the plain `dispatch_due` is removed, and a workflow with no approved scope in the book (or whose approval is not in the ledger) sends nothing (fail closed). The message limit counts per run over every sweep (from the send receipts already in the ledger, read and written under one ledger borrow), and fails closed when the run is unknown. Saved scopes load through `ScopeBook::saved_text` and `book_at_start` (which uses `ScopeBook::restore`): unreadable or duplicate data gives an empty book and a plain owner message, so nothing is sent until the owner approves again, and each scope still needs its approval in the ledger. A whole run is checked at start by `RunStarter::tick_in_scope` in `crates/reeve-control/src/run_start.rs`, after the audit check from T-VF-900: a run outside its approved scope does not start and writes one `outside_workflow` skip receipt. That is the only tick (the plain `tick` is removed), and the Scheduler in `crates/reeve-control/src/schedule.rs` calls it for every slot through `ScopeGate`, so a scheduled run outside its approved scope sends nothing. The app-start caller (`crates/reeve-control/src/app_start.rs`, invoked by `reeve-owner-app` and the Tauri 2 owner shell) reads saved scopes from disk, calls `book_at_start`, and fails closed (empty book plus plain EN/ID owner notice) when unreadable or corrupt. A hold that was declined or ran out of its 24 hours (BR-027) also keeps every call and every run start shut (`Violation::Revoked`, T-CT-921) until the owner approves again.
- **Tests:** `[UNCOVERED: proved by the Rust tests in crates/reeve-control/tests/workflow_scope.rs, crates/reeve-control/tests/run_start.rs and crates/reeve-control/tests/schedule.rs, whose test names start with br_031_; the crash points of the sweep are in crates/reeve-control/tests/dispatch_crash_points.rs and the self-check hold in crates/reeve-control/tests/self_check_hold.rs; this check reads only TypeScript and Python tests]`
- **Decided:** 2026-12-21, Hans (KEP-17).

### BR-032: By hand means unknown
- **Rule:** A text the owner sends by hand is "ready", and "sent" or "not sent" only by the owner's word. Until the owner answers it is "not known", and not known counts as sent when Reeve decides whether the person may be written to again. Reeve never says that it sent such a text or that it arrived. It never goes by itself, it earns no clean runs (BR-001), and while everything is paused its link does not open.
- **Example:** The owner opens the text to Kopi Tiga on Thursday and closes the chat app. Reeve says "opened on Thursday, not known if sent", and offers no other text to Kopi Tiga before Sunday.
- **Exception:** none.
- **Code:** `crates/reeve-app/src/hand.rs`, `crates/reeve-app/src/promise_text.rs`.
- **Tests:** `[UNCOVERED: proved by the Rust tests in crates/reeve-app/tests/hand.rs and crates/reeve-app/tests/promise_text.rs, whose test names start with br_032_ where they prove this rule; this check reads only TypeScript and Python tests]`
- **Decided:** 2026-12-25, Hans (KEP-39).

### BR-033: Ask before asking again
- **Rule:** Nobody gets a text about money they still owe before the owner was asked on that day whether it has come in, and has answered. Without an answer no text is prepared, on that day and on the next. What is disputed, let go, not due yet or promised for a later day is in no text. Other things of the same person may still be in one, and before the button the owner reads what was left out because it is disputed. A text that was right when it was written is looked at again when the owner opens it. After a text the person rests for three days, and so does everybody on the list with the same number or email, as with a STOP.
- **Example:** Rina paid on Friday evening. On Saturday Reeve first asks "has any of this come in?". The owner presses Rina's name, and no text to Rina exists.
- **Exception:** An approved automation about a monthly due date asks on the morning of its run and then goes as approved (`crates/reeve-app/src/who_paid.rs`).
- **Code:** `crates/reeve-app/src/came_in.rs`, `crates/reeve-app/src/promise_text.rs`.
- **Tests:** `[UNCOVERED: proved by the Rust tests in crates/reeve-app/tests/came_in.rs and crates/reeve-app/tests/promise_text.rs, whose test names start with br_033_ where they prove this rule; this check reads only TypeScript and Python tests]`
- **Decided:** 2026-12-25, Hans (KEP-39).

### BR-034: The same money counts once
- **Rule:** Money that several sources tell about is in a sum once. A bank statement confirms and does not add: each of its lines is joined with one thing that Reeve knows, of the same amount and direction and from 0 to 3 days before it. What matches nothing, or could be more than one thing, is a question to the owner and stands outside the sums until it is answered. Of an order that is in a payout file and in an order file, the payout file gives the money, and the order file counts only for what is not paid out yet. A typed line and a file for the same shop and month never add up by themselves: the owner is asked once whether it is the same money.
- **Rule, a sum of orders:** A row that is a sum of many orders (a statement of TikTok Shop) is never an order. Where the same place has an order file with an order in the 60 days up to the day of the sum, the orders give sales, vouchers and refunds, and those of the sum stand beside; its fees count for the place, on its own day. Without such orders its revenue counts as sales of no thing, "without the details of the orders". Money that the sum took away under a name of its own counts, and the owner is asked once whether it is a refund that the order file has already; money that it gave counts. Days of a month, up to its last sum, that no order file has: up to 7 days in a row are a note, more are one question and make the month "not known yet". Days before the month make it provisional. Fees with no sale in their month are never shown as a loss.
- **Rule, no order numbers:** A source without order numbers beside another source of the same place, or a statement beside another payout file of it, with days within 60 days of each other, is never added by itself. The owner is asked once whether it is the same money; until then the source that was read later is in no sum. Under-counted and said so is right, twice is never right.
- **Example, a sum of orders:** An order of Rp500.000 on 1 December is in the order file. The statement of 3 December has revenue 500.000, fees 25.000, settled 475.000. The book shows Rp475.000 before costs and ads, not Rp975.000, and the bank line of Rp475.000 confirms the whole statement.
- **Example:** A payout of Rp262.000 on 5 December is in the payout file, and Rp262.000 comes into the bank on 6 December. The month shows Rp262.000, "seen in the bank". Rp250.000 that nobody knows is asked about: "Rp250.000 came in on 3 December. What is it?"
- **Exception:** none. Three days, sixty days and seven days are starting values until the first real files are known.
- **Code:** `crates/reeve-control/src/book/once.rs`, `crates/reeve-control/src/book/count.rs`. The questions themselves, and the one about a typed line, come with the row that joins the book and the month page.
- **Tests:** `[UNCOVERED: proved by the Rust tests in crates/reeve-control/tests/book_once.rs and crates/reeve-control/tests/book_sums.rs, whose test names start with br_034_; this check reads only TypeScript and Python tests]` `[NOT BUILT: the question about a typed line and a file of the same month; joins the month page after T-CN-758]` `[NOT BUILT: the route on which the owner answers the questions about sums and about two sources; the rule takes the answers already]`
- **Decided:** 2026-12-26 (the rule of T-DP-755; the sum of orders and the source without order numbers on the same day, after the audit found a sale twice).

## Gaps

- **Finance department:** no department code exists. Finance-like behavior lives only in BR-005 to BR-008 (billing, fees, deposits) inside the property product. A finance department rule waits for code. `[AWAITING DECISION: Hans decides whether finance becomes a department]`
- **Customer service department:** no department code exists. The only related code is the prospect reply drafting covered by BR-013 (tests are listed under BR-013). No separate rule is added.
- **Test names in reeve-core** are not read by this check. They are verified by hand when these rules change.
- **Real publishing and real sending are now required (KEP-17), not only "not built".** Marketing must really publish the approved draft (BR-024, T-DP-027) and the people case must really send after approval (BR-030, T-DP-028). Today the publish step is a log-only stub and the people department only drafts.
- **The workflow-scope guard is built with an app-start caller** (BR-031, T-CT-014, T-CT-903, T-UX-906). The scoped sweep is the only send path, the Scheduler checks every run with `RunStarter::tick_in_scope` (the plain `tick` is gone), and `reeve_control::app_start::start_from_file` calls `book_at_start` at app start in `reeve-owner-app` and the Tauri 2 owner shell to restore saved scopes or fail closed. What is left: wiring the live scheduler and persistent outbox store into the app shell.
- **The model check and full spend-limit wiring are not built** (BR-025, BR-023). TypeScript `reeve-core` still only refuses over a Rp0 cap without the 80% warning, 100% hold decision card, or cheapest-model routing. Rust now has the library building blocks (crates/reeve-control/src/spend_limit.rs and crates/reeve-builder/src/spend_gate.rs: Rp100,000 default monthly cap, reserve before paid call, 80% warning once, 100% hold + bilingual decision card, unknown price refused, owner-only cap change, plus `cost_router::choose` over caller-supplied routes), while wiring into real model calls, live provider pricing for cheapest-model routing, and rendered UI screens (D-07 decided as Option B, KEP-19) are not built yet.
- **Real passkey approval and real payment** are not built (BR-027, BR-030).
- **Dynamic workflow building** (the agent builds a workflow from the user's wishes, beyond the marketing and people examples) is covered by the workflow features in the WF feature group of the design pack, not by a rule here.
