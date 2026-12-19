# Business rules

Owner: Hans. Agents may propose changes; only Hans changes a rule (see Permissions in `CLAUDE.md`). Each rule is Rule / Example / Exception / Decided, plus where it lives in code and which tests cover it. New tests that check a rule start their name with its ID, for example `it("BR-003: late fee is charged once per bill", ...)`.

Checked against code: 2026-12-18 @ 13b85c9.

Rules BR-001 to BR-020 were recorded on 2026-12-18 from code that already ran in the ContextCon demo. They were decided earlier, in the SOPs Hans wrote for the demo workspace; the exact dates are `[AWAITING DATA: decision dates from Hans]`. Running examples use the demo boarding house (30 rooms, rent Rp1,500,000).

## Autonomy and control

### BR-001: Autonomy is earned per action class
- **Rule:** Every action class starts at "ask". It moves up one level (ask → ask if unusual → do and report in the digest → do) only when the owner agrees, on receipt evidence (enough clean runs, no override or complaint). Each class has a ceiling.
- **Example:** Payment reminders may rise after 20 clean runs, up to "do". Late fees, refunds and accepting a tenant never rise above "ask".
- **Exception:** none. A class cannot skip a level.
- **Code:** `packages/crew/src/ladder.ts:8` (levels), `packages/crew/src/ladder.ts:19` (ceilings and thresholds).
- **Tests:** `packages/crew/test/m5.test.ts`, `packages/crew/test/outbox.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-002: Any override, complaint or undo drops a class one level at once
- **Rule:** When the owner overrides an action, a tenant complains, or an action is undone, that class drops one level immediately, without asking.
- **Example:** Reminders run at "do"; the owner undoes one; reminders go back to "do and report in the digest".
- **Exception:** none.
- **Code:** `packages/crew/src/ladder.ts:124`.
- **Tests:** `packages/crew/test/outbox.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-003: Automatic actions wait 10 minutes and can be undone for real
- **Rule:** An action that runs without asking is staged first and waits 10 minutes. Undo inside that window cancels it (it never runs). After the window it has run and cannot be undone.
- **Example:** A reminder staged at 08:00 runs at 08:10. Undo at 08:05 means no message is sent.
- **Exception:** none.
- **Code:** `packages/crew/src/ladder.ts:31`, `packages/crew/src/outbox.ts:1`.
- **Tests:** `packages/crew/test/outbox.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-004: Code decides, the model only writes words
- **Rule:** Amounts, dates, who is billed and whether an action is allowed come from rule cards and code. A model may only draft the wording, and every draft passes the Validator (BR-012).
- **Example:** The late fee of Rp75,000 is computed by code; the model writes the sentence around it.
- **Exception:** the read-only Ask agent (BR-015) may word answers, from cited receipts only.
- **Code:** `packages/crew/src/tagihan.ts:34`, `packages/crew/src/validator.ts:66`.
- **Tests:** `packages/crew/test/livetick.test.ts`, `packages/crew/test/konten.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

## Bills and money

### BR-005: Rent is due on the 1st; reminders on days 3 and 10 late
- **Rule:** Rent is due on day 1 of each month. An unpaid bill gets a reminder when it is 3 days late and again at 10 days late. Reminders never go out before 08:00 WIB.
- **Example:** The December bill is due 2026-12-01; unpaid, it gets reminders on 2026-12-04 and 2026-12-11, during the tick at about 08:00 WIB.
- **Exception:** a late-payment permission the owner gave earlier (found in the context search) holds the fee until that date.
- **Code:** `packages/crew/src/tagihan.ts:15`, `packages/crew/src/tagihan.ts:23`, `packages/crew/src/tagihan.ts:102`, `apps/api/src/meko-ticker.ts:11`.
- **Tests:** `packages/crew/test/livetick.test.ts`, `apps/api/test/meko-ticker.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-006: Late fee 5%, once per bill, from H+7
- **Rule:** A bill unpaid 7 or more days after the due date gets a late fee of 5% of the rent, once per bill. Tenants who have stayed at least 12 months get 3 extra days.
- **Example:** Rent Rp1,500,000, unpaid on the 8th: fee Rp75,000. A tenant of 14 months is charged from the 11th (7 + 3 days).
- **Exception:** a late fee always needs the owner's approval (BR-001 ceiling "ask"). A late-payment permission from the owner holds it; an agreed installment plan waives it when kept (BR-007).
- **Code:** `packages/crew/src/tagihan.ts:15`, `packages/crew/src/tagihan.ts:34`.
- **Tests:** `packages/crew/test/livetick.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-007: Installments: at most 2, paid by the 25th, no fee if on time
- **Rule:** A tenant who asks to pay later may split the bill into at most 2 payments, finished before day 25. If kept, no late fee. Any offer outside this bound goes to the owner.
- **Example:** Two payments of Rp750,000 on the 10th and the 20th: no fee.
- **Exception:** three payments, or paying after the 25th: owner decides.
- **Code:** `packages/crew/src/cicilan.ts:18`.
- **Tests:** `packages/crew/test/m5.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-008: Formal notice at 14 days late
- **Rule:** A bill still unpaid 14 days after the due date gets a formal notice.
- **Example:** The December bill unpaid on 2026-12-15: notice day.
- **Exception:** `[AWAITING DECISION: what the notice says and whether it needs the owner's approval each time]`.
- **Code:** `packages/crew/src/tagihan.ts:17`, `packages/crew/src/tagihan.ts:101`.
- **Tests:** `packages/crew/test/livetick.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-009: Payments in test mode only; live keys are refused
- **Rule:** Payment rails run in test mode only (Stripe, Xendit, plus an offline mock). A live key is refused. Stripe's country restriction is never bypassed with a VPN.
- **Example:** A deposit bill in the demo uses the mock rail.
- **Exception:** none until Hans approves real payments in writing.
- **Code:** `apps/api/src/server.ts:125`, `packages/broker/src/payments.ts:13`.
- **Tests:** `packages/broker/test/payments.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-010: Testnet crypto anchoring for proof
- **Rule:** Indonesian users never pay or get paid in crypto. The proof anchor records the ledger's Merkle root on a testnet in a zero-value transaction; optional foreign crypto checkout is a separate roadmap item under BR-021.
- **Example:** Root of 119 receipts anchored on Monad testnet.
- **Exception:** optional foreign checkout may appear only on the global roadmap slide under BR-021.
- **Code:** `packages/anchor/src/index.ts:8`, `packages/anchor/src/index.ts:12`.
- **Tests:** `packages/anchor/test/anchor.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18). See ADR-0003, amended by ADR-0005.

## Messages and content

### BR-011: Agents message tenants only through approved channels
- **Rule:** Rent messages go only through Telegram, Gmail or the Log connector (recorded, not sent). WhatsApp is a wa.me link the owner opens and sends.
- **Example:** In the demo every message goes to the Log connector.
- **Exception:** none. Sending a real message to a real person needs Hans's approval with a preview.
- **Code:** `packages/broker/src/messages.ts:23`, `packages/crew/src/livetick.ts:21`.
- **Tests:** `packages/broker/test/messages.test.ts`, `apps/api/test/whatsapp.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-012: Every draft passes the Validator
- **Rule:** Each drafted message or post is checked against fixed rules: no health claims, no absolute safety claims, no superlatives without evidence, no competitor bashing, no halal claim without a certificate, no discount without the original price, no price that differs from the record, no testimonial without evidence, the AI label present, length limit, no foreign links, no personal data (ID numbers, phone numbers, cards). A failing draft goes back to the Worker once, then to the owner.
- **Example:** "Kamar paling murah se-Jogja!" fails the superlative rule.
- **Exception:** none.
- **Code:** `packages/crew/src/validator.ts:23`, `packages/crew/src/validator.ts:25`.
- **Tests:** `packages/crew/test/konten.test.ts`, `packages/crew/test/audit.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-013: Prospect replies only on whitelisted topics
- **Rule:** The agent answers prospects alone only on price, facilities, location, availability, viewing schedule and bill status. Other topics go to the owner. A payment step runs alone only inside the approved bound, and passkey approval applies.
- **Example:** "Ada parkir motor?" is answered. "Boleh bawa kucing?" goes to the owner.
- **Exception:** none.
- **Code:** `packages/crew/src/playbook.ts:65`.
- **Tests:** `packages/crew/test/audit.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

## Privacy and proof

### BR-014: Names are replaced before text leaves Reeve
- **Rule:** People's names are replaced by pseudonyms before any text goes to a model or to Meko.
- **Example:** A tenant appears as "K03" in a trace.
- **Exception:** none.
- **Code:** `packages/meko/src/pseudonym.ts:12`.
- **Tests:** `packages/meko/test/trace.test.ts`, `packages/crew/test/discovery.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-015: The Ask agent is read-only
- **Rule:** The owner's question agent ("Tanya usaha") reads receipts and answers with citations. It has no connector and no payment rail. Daily caps: 200 model calls in the owner chat, 50 on the public page.
- **Example:** "Siapa yang belum bayar?" is answered from receipts, names masked.
- **Exception:** none.
- **Code:** `packages/crew/src/ask.ts`, `apps/api/src/ask-llm.ts:9`.
- **Tests:** `packages/crew/test/ask-llm.test.ts`, `apps/api/test/ask-llm.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-016: Every decision leaves a verifiable receipt
- **Rule:** Each decision is a receipt in a hash-chained ledger. Anyone can recompute the hash, check the chain and check the Merkle proof against the anchored root.
- **Example:** The public traces page has a "Cek" button that recomputes the hashes.
- **Exception:** none.
- **Code:** `packages/receipts/src/index.ts`, `packages/meko/src/verify.ts:57`.
- **Tests:** `packages/receipts/test/receipts.test.ts`, `packages/crew/test/rapor-anchor.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-017: Share links are revocable and stored only as a hash
- **Rule:** A share link is a random token. Only its hash is stored; the owner can revoke it; creating and revoking are ledger entries.
- **Example:** The owner shares a report with an auditor and revokes it a week later.
- **Exception:** none.
- **Code:** `packages/crew/src/share.ts:3`.
- **Tests:** `packages/crew/test/share.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

## Learning and limits

### BR-018: SOP changes need 3 cases and the owner's approval
- **Rule:** The agents propose an SOP amendment only after the same exception happens for at least 3 distinct tenant-months. Nothing changes until the owner approves. Discovery of a new rule needs 3 confirmed cases.
- **Example:** Three tenants each got a manual extension in different months: the agents propose a rule.
- **Exception:** the feature is off unless `REEVE_SOP_AMENDMENTS` is set.
- **Code:** `packages/crew/src/amend.ts:21`, `packages/crew/src/discovery.ts:504`.
- **Tests:** `packages/crew/test/amend.test.ts`, `packages/crew/test/discovery.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-019: A failing scheduled operation pauses after 3 failures
- **Rule:** An operation that fails 3 times in a row pauses and waits for the owner.
- **Example:** The Telegram token expires; after the third failed tick the billing loop pauses.
- **Exception:** none.
- **Code:** `apps/api/src/scheduler.ts:18`.
- **Tests:** `apps/api/test/scheduler.test.ts`.
- **Decided:** Hans, before 2026-12-18 (recorded 2026-12-18).

### BR-020: Spending caps and the Rp0 rule
- **Rule:** Model calls have hard caps per run (12 per Operator advance, US$2.50 per token benchmark, 30 per community demo run). No new paid service or spend without Hans's approval; the monthly cap for new spend is Rp0.
- **Example:** A free tier is fine; upgrading it is a question for Hans.
- **Exception:** none.
- **Code:** `apps/api/src/operator-llm.ts:29`, `apps/cli/src/token-bench.ts:37`, `apps/cli/src/gotong-demo.ts:33`.
- **Tests:** `apps/api/test/operator-llm.test.ts`, `apps/cli/test/token-bench.test.ts`.
- **Decided:** Hans, 2026-12-18 (Rp0 cap); caps in code before 2026-12-18.


### BR-021: Payment rails by jurisdiction (roadmap)
- **Rule:** Indonesian users pay only through rupiah rails such as QRIS, bank transfer and local payment gateways and never see crypto checkout. Outside Indonesia, regular global payments may be complemented by optional crypto or stablecoin checkout only where legal and through a licensed processor. Legal review comes before any build.
- **Example:** A foreign user in an approved jurisdiction may be offered an optional crypto checkout alongside regular global payments after legal review.
- **Exception:** none for Indonesian users. This checkout is not built; BR-009 test-mode restrictions remain.
- **Code:** not implemented.
- **Tests:** not yet applicable.
- **Decided:** Hans, 2026-12-19; ADR-0005.
