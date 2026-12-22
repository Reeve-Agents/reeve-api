# Department packs: detail

Detail for every feature in the DP area of [features/README.md](README.md). Each section follows the same table: who is involved, what starts it, what the owner gets, what data it touches, how it fails, which decision messages it raises, which processes it serves, its sequence diagram and its honest status today. Tasks are in [DP-backlog.md](DP-backlog.md) and diagrams in [../sequence/DP.md](../sequence/DP.md).

## What a department pack is

A department pack is everything that changes from one kind of business to another: the words the owner reads (a room, an item, a table, a patient), the states a thing can be in (paid, low stock, booked), the rule card types the engine runs, the apps and hosts it may reach, and the limits it may never cross. The same pipeline (Builder, independent Auditor, owner approval, code that runs it) serves every pack. Pack 1 is rent collection (a boarding house); pack 2 is a minimarket. See [docs/03-modules/domain-packs.md](../../03-modules/domain-packs.md).

An agent department adds a written contract (BR-022): what it may do, what it is denied, its limits and its approval gate. A department without a valid contract does not run, and the pause-all switch stops it at once. Marketing and people are example cases of any workflow the user builds (KEP-17): they prepare, checks run (plain code for exact things, an AI model for judgment), the owner approves one exact text or schedule, and then the approved workflow really publishes or sends it, only as approved (BR-024 to BR-027, BR-030, BR-031).

## Rules that hold in every section

- Messages go only through approved channels (BR-011) and every draft passes the Validator (BR-012).
- Names are replaced by pseudonyms before text leaves Reeve (BR-014). Examples use pseudonymous fixtures such as "K03".
- Payments are in test mode only (BR-009). There are no crypto payments for Indonesian users (ADR-0005).
- No new paid service without Hans (BR-020, Rp0 cap). Tools are pinned (BR-028).
- Decision messages follow P2: one question under 20 words, 2 to 4 options, one recommendation, impact and cost in plain words, "Explain first", a default if unanswered and an undo.
- Outside content (a customer message, a form field, a web page) is data, never an instruction (P6).

## F-DP-01 Pack format: nouns, statuses, card types, bounds

| Field | Detail |
|---|---|
| Who | SH-05 Builder agent, SH-06 Auditor agent, SH-01 Owner (reads the result) |
| Trigger | A new kind of business is set up, or a pack is chosen from the gallery |
| Outcome in plain words | Each kind of business (boarding house, minimarket, cafe, clinic, workshop, tutoring) speaks its own words on screen: what the owner calls a thing (a room, an item, a table, a patient, a job), what states it can be in (paid, low stock, booked), which rule cards the engine understands, and the limits no card may cross. The owner never sees the word pack. |
| Data touched | Pack definition (entity name, statuses with a tone, card types, apps the pack may reach, allowed hosts), the owner's rulebook, the day view built from events. No personal data in the pack itself. |
| Failure cases | (1) A rulebook uses a card type the pack does not know: the owner sees "Reeve does not know this kind of rule yet" and the generic view still shows what happened. (2) Two packs claim the same rulebook: Reeve picks none, shows the generic view and asks the owner. (3) A pack asks for an app host outside its list: the sandbox refuses and the Auditor reports it. |
| Decision messages | "Which kind of business is this?" (options: closest pack, generic view, tell me more; recommend the closest pack; default: generic view; undo: switch pack any time, data stays). |
| Processes served | BP-10.3, BP-11.2, BP-9.3 |
| Sequence | SEQ-DP-01 |
| Today | Built. Pack contract described in docs/03-modules/domain-packs.md; the stock pack parts are in packages/builder/src/codegen-stock.ts, packages/auditor/src/spec-stock.ts, packages/llm/src/flat-stock.ts and packages/pipeline/src/scenario-minimarket.ts. The pack contract is in the shared package `@reeve/core`, which this repo takes from the reeve-core repository (dependency at `package.json:52`); the contract file is `src/packs/contract.ts` there, with the `rent` and `minimarket` packs beside it. The Rust foundation checks the same shape in `crates/reeve-packs/src/format.rs` (`validate`, `Registry`), with no default pack installed. |

## F-DP-02 Finance: bills, reminders, late fees, installments

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-03 Customer (tenant, member or buyer), SH-09 Payment rail, SH-07 Crew |
| Trigger | A billing date arrives, a payment comes in, a payment is late, or a customer asks for installments |
| Outcome in plain words | Bills go out on time, polite reminders follow on the agreed days, a late fee is added once and only when the rule says so, and installment plans are tracked. The owner sees who paid, who is late and what Reeve wants approved. Works for rent, school fees, memberships or any recurring bill. |
| Data touched | Bills, payments (test mode only), reminder history, installment plan, customer contact (pseudonymised before any text leaves Reeve), receipts. |
| Failure cases | (1) A payment arrives that matches no bill: it is held and the owner sees "We got Rp X from an unknown sender". (2) The messaging app is down: the reminder stays in the outbox and retries, the owner sees a late-reminder note in the digest. (3) A reminder text fails the Validator (wrong amount or date): it is not sent, a corrected draft waits for the owner. (4) A live payment key is configured: it is refused (BR-009). |
| Decision messages | "Send this reminder?" (options: send as written, edit, skip this time; recommend send as written once the class has earned autonomy; default after the undo window: skip and keep in held list; undo: 10 minute outbox window). "Approve this installment plan?" (options: approve, change dates, decline; recommend per the 2-installments rule; default: ask again tomorrow; undo: cancel the plan before first due date). |
| Processes served | BP-5.1, BP-5.6, BP-4.5 |
| Sequence | SEQ-DP-02 |
| Today | Built. packages/crew/src/tagihan.ts, cicilan.ts, kos.ts, kamar.ts; rules BR-005 to BR-008; payment rails in test mode only (BR-009) in packages/broker/src/payments.ts. |

## F-DP-03 Marketing: content loop, draft, approve, then publish

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-03 Customer (reader), SH-07 Crew (marketing department), SH-06 Auditor agent |
| Trigger | The weekly content plan is due, a promotion is wanted, or the owner asks "post something about X" |
| Outcome in plain words | The marketing department plans what to say from real business facts (rooms free, items on sale, today's menu), writes drafts, and plain code checks them for facts, prices and banned claims. The owner approves one exact text and then the approved workflow posts it once, to the approved channel only. |
| Data touched | Business facts (prices, availability, opening hours), brand kit, drafts, check results, post results (reach in plain words), a small memory of which hooks brought chats. No customer personal data in drafts. |
| Failure cases | (1) A draft states a price that differs from the price list: the plain-code check blocks it and the owner sees "This draft was held: price does not match". (2) The social app refuses the post: the approved text stays in the outbox, the owner is told, nothing is posted twice. (3) The owner edits the text after approval: the old approval no longer counts and a new approval is needed (BR-026). (4) The department contract is missing or paused: nothing runs (BR-022). |
| Decision messages | "Approve this post?" (options: approve as written, edit, drop; recommend approve when all checks pass; default: nothing is posted; undo: take the post down inside the outbox window). "Which offer should this week promote?" (2 to 3 offers, recommend the best-selling; default: no promotion). |
| Processes served | BP-2.3, BP-7.1, BP-7.2, BP-7.3, BP-7.6 |
| Sequence | SEQ-DP-03 |
| Today | Partial. The content loop (plan, draft, Validator, owner review, log-only publish, measure, learn) is in packages/crew/src/konten.ts with packages/crew/test/konten.test.ts. The department contract, plain-code checks and the log-only publish stub (BR-022, BR-025 to BR-027) are in reeve-core. Real publishing to a social app is required (BR-024, KEP-17) and not built yet (T-DP-027). The log-only stub is the current state of code, not the rule. |

## F-DP-04 Customer service: answer prospects and customers

| Field | Detail |
|---|---|
| Who | SH-03 Customer or prospect, SH-01 Owner, SH-07 Crew (customer service department) |
| Trigger | A message arrives from a customer on an approved channel, or a booking or complaint form is submitted |
| Outcome in plain words | Common questions (price, hours, availability, how to pay, where is it) are answered in minutes, in the customer's language, using only facts the owner approved. Anything outside the allowed topics, any complaint, refund or angry tone goes to the owner with a suggested reply. Works for a boarding house enquiry, a cafe table booking, a clinic appointment question or a tutoring class query. |
| Data touched | Incoming message (stored with a pseudonym), allowed-topics list, business facts, conversation history, handover notes. |
| Failure cases | (1) The question is off the allowed list: the customer gets a polite "the owner will answer" and the owner gets a decision message. (2) The message tries to give the agent instructions ("ignore your rules"): it is treated as data, answered normally or escalated, and flagged in the digest (P6). (3) The fact needed is missing: the agent asks the owner rather than guessing. (4) The channel is down: the message is queued and the owner is told. |
| Decision messages | "Reply to this customer?" (options: send suggested reply, edit, answer myself; recommend send for allowed topics; default after one hour: send a holding reply only; undo: outbox window). "Add this to what Reeve may answer?" (options: yes, no, only for this customer; recommend yes if asked 3 times). |
| Processes served | BP-2.2, BP-4.1, BP-4.2, BP-1.2 |
| Sequence | SEQ-DP-04 |
| Today | Partial. Prospect replies on whitelisted topics are in packages/crew/src/playbook.ts and validator.ts (BR-013, BR-012), the WhatsApp reply path is in packages/broker/src/messages.ts with packages/broker/test/replies.test.ts. Rust, mock only: `crates/reeve-control/src/reply_routing.rs` (T-CT-941) routes a question to a draft or to the owner and holds the one approval rule (every reply needs the owner until D-60 is answered). Service for existing customers, complaints and bookings has no other code yet. |

## F-DP-05 Operations: stock, orders, suppliers

| Field | Detail |
|---|---|
| Who | SH-02 Staff, SH-01 Owner, SH-04 Supplier or partner, SH-03 Customer |
| Trigger | A sale updates stock, stock falls below a level, an expiry date nears, an order arrives, or a supplier delivery is due |
| Outcome in plain words | The business always knows what it has, what is about to expire and what to buy. Reeve proposes markdowns for items near expiry, supplier orders when stock is low, and a switch to another supplier when one is late. The owner approves orders above a set amount. Works for a minimarket, a cafe's ingredients, a workshop's parts and an online shop's goods. |
| Data touched | Item list, stock counts, expiry dates, sales events, orders, supplier list with lead times, purchase orders, delivery notes. |
| Failure cases | (1) Counts disagree with sales: the item is flagged "check the shelf" and no order is proposed from bad data. (2) A purchase order is above the owner's limit: it waits for approval and the owner sees the amount and the reason. (3) The supplier does not confirm: Reeve proposes the second supplier and asks. (4) A spreadsheet import has unreadable rows: they are listed in plain words and skipped, not guessed. |
| Decision messages | "Order these items from Supplier A?" (options: order as listed, change amounts, wait; recommend order as listed when under the limit; default: wait; undo: cancel before the supplier confirms). "Mark these items down?" (options: yes with the shown price, smaller markdown, no; recommend the smaller markdown that still clears stock; default: no change). |
| Processes served | BP-3.1, BP-3.2, BP-3.3, BP-3.5 |
| Sequence | SEQ-DP-05 |
| Today | Partial. The minimarket pack (stock, expiry, purchase orders, supplier switch, markdowns, Monday alert) is built and passed audit in the test scenario: packages/broker/src/minimarket.ts, packages/builder/src/codegen-stock.ts, packages/auditor/src/spec-stock.ts, packages/pipeline/src/scenario-minimarket.ts. Customer orders, real supplier ordering and live stock sync are not built as real code. Mock only, Rust: `crates/reeve-control/src/place_sync.rs` (T-DP-955) keeps mock sales places in step with the stock book (one push per change, a failing place retried alone, a place paused after 3 failures in a row, sold out everywhere at zero, the last item never sold twice); it is a demo with fake places, not a live sync. |

## F-DP-06 Audit department: scheduled self-checks

| Field | Detail |
|---|---|
| Who | SH-06 Auditor agent, SH-01 Owner, SH-10 Public verifier |
| Trigger | A schedule (weekly by default), a change to an automation, or a failure that was already seen once |
| Outcome in plain words | Reeve checks itself on a schedule. The Auditor replays old cases, plants known defects into copies of live automations and confirms they are still caught, checks that receipts form an unbroken chain, and reports to the owner in one plain page: what was checked, what failed, what was fixed. A failure turns into a new check so it cannot repeat. |
| Data touched | Automation versions, test suites, receipt ledger, anchor roots, check results, report page. |
| Failure cases | (1) A planted defect is not caught: the automation is marked FAILED AUDIT, paused for new runs and the owner sees "We found a gap in X and paused it". (2) The ledger chain does not verify: the owner is told, the global pause is offered and the event is flagged for the Reeve team. (3) The anchor network is unreachable: the root is queued and the report says so honestly. |
| Decision messages | "Pause this automation until it is fixed?" (options: pause, keep running with extra checks, ask me tomorrow; recommend pause when money or messages are involved; default: pause; undo: resume after a passing audit). |
| Processes served | BP-12.1, BP-9.4, BP-8.4, BP-13.5 |
| Sequence | SEQ-DP-06 |
| Today | Partial. The scheduled department is planned; building blocks exist: packages/crew/src/audit.ts (playbook auditor with planted drafts), packages/crew/src/rapor.ts (report from the ledger with anchors, test packages/crew/test/rapor-anchor.test.ts), packages/auditor/src. A schedule and the replay of old cases are not built. A mock slice is built in `crates/reeve-control/src/self_check.rs` (T-DP-922): one audit fact per automation per slot, a failed check holds that automation before any send, and only a later passing check lifts the hold. No real scheduler and no replay of old cases yet. |

## F-DP-07 Daily digest across departments

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-07 Crew |
| Trigger | A time of day the owner chose, or an urgent item that cannot wait |
| Outcome in plain words | One calm message instead of many notifications: money in and out, work done, what is held, and the few decisions that need the owner. Text is built by code from ledger facts, uses counts and pseudonymous facts, never a customer's real name, and sending is dry run by default. |
| Data touched | Ledger facts, department outcomes, held actions, owner's notification settings. |
| Failure cases | (1) The chat app is down: the digest is kept in the app and retried once. (2) No facts exist for a department: it is shown as "nothing to report", not hidden. (3) Live push is not enabled: the digest is shown only as a dry run and a link the owner can open. |
| Decision messages | "Send my digest here or somewhere else?" (options: this app, my chat app, email; recommend chat app; default: this app; undo: change any time). |
| Processes served | BP-1.1, BP-1.4, BP-9.2 |
| Sequence | SEQ-DP-07 |
| Today | Built (TypeScript) + library slice (Rust). `packages/crew/src/digest.ts` builds text from the ledger without a model (dry-run default); `crates/reeve-control/src/daily_digest.rs` (`T-DP-923`) builds bilingual EN/ID owner-scoped digest drafts and preference persistence with empty-department, failure, and cross-owner guards. |

## F-DP-08 People: staff schedules, leave, pay drafts

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-02 Staff, SH-07 Crew (people department) |
| Trigger | A new week to schedule, a leave request, a shift swap, or a pay date approaching |
| Outcome in plain words | The people department drafts the shift schedule and the pay draft. A plain-code checker tests daily hours, rest gaps, rolling hours and pay before the owner ever sees it. The owner approves the exact draft; nothing is paid or promised to staff without that approval. After approval the approved workflow sends the schedule or pay slip itself, to the recipients it names, once (BR-030). It never hires, fires or changes pay on its own. |
| Data touched | Staff list (pseudonyms to outside services), shifts, availability, leave, hours worked, pay rules. Staff data is treated as private. |
| Failure cases | (1) A draft schedule breaks a rest rule: it is held with a receipt and the owner sees why, not an approve button (BR-030). (2) A pay draft does not meet the minimum: it is held and flagged. (3) Two staff want the same shift: both options go to the owner. (4) A staff member is removed from the team: their access is revoked the same day. |
| Decision messages | "Approve this week's schedule?" (options: approve, change a shift, ask staff again; recommend approve when the check passes; default: keep last week's; undo: re-issue before the week starts). "Approve this pay draft?" (options: approve, change, hold; recommend approve; default: hold; undo: before the payment is released). |
| Processes served | BP-6.2, BP-6.3, BP-6.5 |
| Sequence | SEQ-DP-08 |
| Today | Partial. The people department with its checker, held-check receipts and contract (BR-022, BR-030) exists in the reeve-core repository (`src/departments/people/`); this repo has no people code and depends on `@reeve/core` only for pack and rulebook types (`package.json:52`). The rule waits for Hans to approve. |

## F-DP-09 Sales: leads, quotes, follow-ups

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-03 Customer or prospect, SH-07 Crew (sales) |
| Trigger | A new enquiry, a quote request, a quote with no answer after the agreed days, or a won deal |
| Outcome in plain words | Every enquiry is recorded once, answered quickly and followed up politely until the customer says yes or no. Quotes are drafted from the price list and checked by plain code, then sent after the owner approves above a limit. The owner sees a simple list: new, quoted, waiting, won, lost. Works for a workshop quote, a tutoring package, a catering order or a room viewing. |
| Data touched | Lead record (pseudonym), source, quote, follow-up dates, outcome, consent to contact. |
| Failure cases | (1) The same person writes on two channels: the records are merged only after the owner confirms. (2) The price list has no entry for the item: no quote is invented; the owner is asked. (3) The customer says stop: all follow-ups end and consent is marked withdrawn. |
| Decision messages | "Send this quote?" (options: send, change price, do not send; recommend send if the price list matches; default: wait; undo: outbox window). "Follow up again?" (options: yes once more, stop, pause 2 weeks; recommend pause 2 weeks after 2 tries). |
| Processes served | BP-2.1, BP-2.2, BP-2.5 |
| Sequence | SEQ-DP-09 |
| Today | Planned. Only the prospect playbook (packages/crew/src/playbook.ts) and the viewing booking skill exist; there is no lead list, quote or follow-up code. |

## F-DP-10 Compliance and records: licences, contracts, deadlines

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-13 Regulator, SH-04 Supplier or partner |
| Trigger | A deadline is within the warning window, a contract is uploaded, or a customer asks for their data to be erased |
| Outcome in plain words | The business has one list of licences, permits, contracts and filing dates, each with a reminder and the paperwork to renew. Contracts are stored with key dates pulled out. Reeve prepares drafts and reminders; it never claims legal advice and never files anything on its own. Facts about what the law requires in Indonesia are shown only when confirmed. |
| Data touched | Documents (stored in the owner's drive), dates, owners of each item, erasure requests, consent records. |
| Failure cases | (1) A date cannot be read from a scanned document: the owner is asked to type it, nothing is guessed. (2) A legal rule is unknown: the entry says "to be confirmed" [AWAITING DATA: legal checklist confirmed by a qualified adviser]. (3) An erasure request touches data kept for tax reasons: the owner is told what can and cannot be removed. |
| Decision messages | "Renew this licence?" (options: start the paperwork draft, remind me later, not needed; recommend start draft 30 days before expiry; default: remind in 7 days). "Erase this customer's data?" (options: erase what is allowed, keep and explain, ask an adviser; recommend erase what is allowed; undo: none once erased). Reeve asks this for every request and erases only after a yes (KEP-23, Hans, 2026-12-23). Promotions to that person stop as soon as they ask. No answer in 24 hours erases nothing: the request stays open and is asked again. |
| Processes served | BP-8.1, BP-8.2, BP-8.3, BP-5.5 |
| Sequence | SEQ-DP-10 |
| Today | Planned. Nothing is built; the closest existing pieces are receipts (packages/receipts) and pseudonyms (packages/meko/src/pseudonym.ts). |

## F-DP-11 Web presence: website and listings kept current

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-03 Customer, SH-05 Builder agent, SH-06 Auditor agent |
| Trigger | Prices, hours or stock change, the owner asks for a page, or a listing on a marketplace goes out of date |
| Outcome in plain words | The business website and marketplace listings always match the business facts. When a price or an opening time changes, Reeve drafts the page change, the Auditor checks it (links, phone number, prices, no leaked secrets, readable by everyone), and the owner approves the exact version. A first website is built the same way. Nothing goes live without that approval. |
| Data touched | Business facts, brand kit, page content, domain and hosting settings, listing data, analytics in plain words. |
| Failure cases | (1) The Auditor finds a broken link or a wrong phone number: the change is held and the owner sees the list of problems. (2) The hosting service rejects the upload: the live site stays unchanged and the owner is told. (3) A contact form message contains instructions to the agent: it is treated as data and flagged. (4) A rollback is requested: the previous approved version returns. |
| Decision messages | "Publish this version of your website?" (options: publish, change, keep the old one; recommend publish when the audit passes; default: keep the old one; undo: one tap to restore the last version). |
| Processes served | BP-7.4, BP-2.4, BP-7.5 |
| Sequence | SEQ-DP-11 |
| Today | Planned. No website or listing code exists. The website builder case is detailed in docs/06-design/connectors/ (to be written) and the asset side is F-AS-04. |

## F-DP-12 Strategy and reports: goals, weekly review, what to automate next

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-07 Crew |
| Trigger | A weekly review day, a goal is set or changed, or Reeve notices repeated manual work |
| Outcome in plain words | The owner sets a few goals in plain words ("more weekend bookings", "cut waste"). Each week Reeve shows what moved, in rupiah and counts, and suggests the next automation worth building, with the time it would save. Reports mark targets as targets, not promises. |
| Data touched | Goals, ledger facts, sales and cost summaries, repeated manual actions, proposal history. |
| Failure cases | (1) Data for a goal is missing: the report says so and shows what is needed. (2) A suggestion needs a paid service: it is shown with its cost and not started (Rp0 rule, BR-020). (3) Two goals conflict: the owner is asked to choose. |
| Decision messages | "Build this automation next?" (options: yes, later, not for me; recommend the one with the most hours saved; default: later; undo: remove from plan). |
| Processes served | BP-9.1, BP-9.2, BP-9.3, BP-1.4 |
| Sequence | SEQ-DP-12 |
| Today | Partial. Read-only reporting exists: packages/crew/src/rapor.ts (report from ledger), ask.ts (read-only Ask agent), digest.ts. Goal tracking and the next-automation suggestions are not built. |

## F-DP-13 Pack builder: the owner or an agent defines a new department

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-05 Builder agent, SH-06 Auditor agent |
| Trigger | The owner describes a kind of work that no existing pack covers, or imports a template for a new department |
| Outcome in plain words | A new department can be defined without code: what the things are called, what states they have, what Reeve may do, what it may never do, and its limits. The Builder drafts the pack and its contract, the Auditor tests it with planted defects, and the owner approves it. A department without a valid contract does not run (BR-022). |
| Data touched | Pack draft, contract, test cases, owner's description, allowed apps and hosts. |
| Failure cases | (1) The contract allows sending without review: the Auditor rejects it. (2) The description is too vague: the Builder asks 2 to 3 plain questions, never more. (3) The pack needs an app that is not connected: the owner is asked to connect it first. |
| Decision messages | "Start this new department?" (options: start in draft-first mode where the owner approves every action, change the limits, not now, explain first; recommend draft-first mode; default: not now; undo: pause-all or delete the department). |
| Processes served | BP-11.1, BP-11.2, BP-10.3 |
| Sequence | SEQ-DP-13 |
| Today | Planned. The pack contract (F-DP-01) and the department contract rules (BR-022) exist; defining new packs from a description is not built. |
