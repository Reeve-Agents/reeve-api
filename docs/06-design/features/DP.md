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

## Departments for a one-person business

F-DP-14 to F-DP-22 serve [one person, one whole digital business](../one-person-business.md). They are packs like the others: nouns, states and limits on the same engine.

## F-DP-14 Money that has not come in yet

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-03 Customer (client, traveller, brand, tenant), SH-07 Crew |
| Trigger | A day on which money was due has passed, the owner adds something that is owed, or 14 days went by after a text |
| Outcome in plain words | One list says who owes what since when, for services, trips, brand work, pre-orders and rent. Reeve writes the text for one person, the owner reads it, presses the link and sends it in the own chat app, then tells Reeve "sent" or "not sent". Before anybody is reminded again Reeve asks "has it come in?". Parts and a promised day are written down. After 14 days the owner sees how much came in after the texts. Reeve says "after", not "because of". |
| Data touched | Promises (who owes, what for, amount, day, promised day), money that came in (amount, day, how known), texts prepared and their state, the person's code. Names and numbers stay in the state on the owner's computer; receipts hold codes and sums. |
| Failure cases | (1) The person paid yesterday and nobody told Reeve: the question comes before the text; without an answer the text by hand is not prepared. (2) The owner pressed the link and closed the chat: the state is "not known", Reeve asks once and never says "sent". (3) Two debts of one person: one text with both. (4) More came in than was owed: held, "what is the rest for?". (5) The person says they never ordered: the promise is marked "disputed" and gets no text. |
| Decision messages | "Three people owe Rp2.350.000. Write to them?" (options: show the texts, only the oldest, not today; recommend show the texts; default: nothing is prepared; undo: a prepared text can be thrown away). "Has one of these come in?" (options: a press beside each person, none yet; default: ask again tomorrow, no text). |
| Processes served | BP-5.7, BP-5.1, BP-1.6 |
| Business rules | BR-001, BR-005, BR-011, BR-012; "by hand means unknown" and "ask before asking again" |
| Sequence | SEQ-DP-14 |
| Today | Partial. The channel "by hand" is planned as T-CN-980, T-UX-980 and T-VF-980 by Worker 2: a prepared text is **ready**, then **opened** when the link was made by a press, then **sent**, **not sent** or **later** by the owner's word, and **not known** without one. The link is made only when pressed, after a check of number, written permission, STOP and allowed hours; in practice mode it is a practice page and never a link. This channel never goes by itself and earns no clean runs for any other channel. `crates/reeve-app/src/who_paid.rs` asks before a reminder goes, `reach.rs` and `contact.rs` hold permission and address, `parts.rs` knows a due day. The people list has one day a month and one amount for a person; a promise with its own day, several promises for a person, parts and the 14 day sum are not built. |

## F-DP-15 One book and what each thing really earns

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-07 Crew |
| Trigger | A file was read, a place was read, or the owner typed a cost |
| Outcome in plain words | One book holds what came in and what it cost, whatever the business is. For each thing sold the owner sees what is left after the fees of the platform and the own cost, with one of three marks: **sure** (paid out and every cost known), **provisional** (sold, not paid out or can still be returned) and **unknown** (a cost is missing). While the ad spend of the period is not known, the figure is called "before ads". A press on a figure opens the lines it came from. |
| Data touched | Money lines with kind, amount, day, place, source and origin (file and cell, or the name of the rule and its inputs), things sold, costs with the day they start, ad spend for a period and place. No buyer data. |
| Failure cases | (1) The rows do not add up to the payout: the difference is a line of its own and no proposal is made. (2) A deduction with a name nobody knows: it is counted and shown by its name. (3) The same period twice, or two files that overlap: each row counts once by its number. (4) A cost changed on the 10th: earlier sales keep the old one. (5) Ads were paid outside the payout: "before ads" until typed or read. |
| Decision messages | "Did you buy ads in November?" (options: type the amount, no ads, I do not know; no recommendation without a reason, default: "before ads"). "What did one piece cost you?" for at most ten things at a time (options: type it, unknown; default: unknown). |
| Processes served | BP-5.8, BP-9.2 |
| Business rules | "Before ads", "payout is the judge" |
| Sequence | SEQ-DP-15 |
| Today | Planned. A trial script showed one form for six sources with three repairs, now part of this design: the place is kept apart from the source (Tokopedia arrives through TikTok Shop), a computed figure names its inputs and its rule, and a deposit is not a sale before the work is done. |

## F-DP-16 Propose, measure, keep or go back

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-07 Crew, SH-06 Auditor agent |
| Trigger | Once a week, when the book has something new; or the promised day of a trial |
| Outcome in plain words | Six steps: write down, compare, propose, approve, measure, keep or go back. Reeve shows at most one new proposal a week with its evidence, its cost and the sentence "it worked if ... by ...". The owner approves the change and the limit together. On the promised day Reeve says keep, go back, or "not enough data", and offers the way back with one press. What was learned is a list the owner can read, correct and delete, in three kinds: measured facts, what the owner said, and trials. |
| Data touched | Proposal, evidence (lines of the book), limit, days, people or orders needed, result, lesson with kind and source. |
| Failure cases | (1) Too little data: no proposal, and the owner sees what is missing. (2) A habit is only proposed after at least 5 cases with at least 75% in the same direction; a weaker rule gave more than 5% false proposals in our trial. (3) Somebody looks before the promised day: the figure is hidden behind "runs until ...", because looking daily made 15 of 100 wins false. (4) Something else changed at the same time (a sale day): the result is "not comparable". (5) The figure is "before ads": no proposal to keep, raise or stop. |
| Decision messages | "Try this until 14 January? It worked if at least 12 more are sold." (options: try it, not now, never this kind; recommend by evidence; default: not tried; undo: the old state is written down first). "It did not reach the limit. Go back?" (options: go back, keep it anyway; recommend go back; default: asked again the next day, nothing changes by itself. For a change in a place, from INC-14 on, the first yes can already say "put the old value back on the day"). |
| Processes served | BP-9.5, BP-9.6, BP-9.4 |
| Business rules | "Limit first"; BR-001 |
| Sequence | SEQ-DP-16 |
| Today | Planned. The trial script on 1,000 invented businesses gave a gain of 2.5% to 2.9% and false proposals in at most 0.4%; real businesses are less tidy. This is the way every proposal works, not what we sell. |

## F-DP-17 Help from people within a budget

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-14 Helper |
| Trigger | The owner or a proposal needs something an AI cannot do: a photo of goods, a parcel handed over, a look at a place |
| Outcome in plain words | The owner sets a budget for a month. Reeve writes the job in plain words with a price, a day and what counts as done, reserves the money in the budget and prepares the text for one person the owner knows. The owner sends it. The helper answers in the chat, the owner tells Reeve, the photo or answer is put beside the job, the owner says "done" and pays directly. At first every job is asked. After 50 clean jobs (the rule for money, BR-001) the owner may allow "ask only if unusual" for a known person, a known kind of job and a price inside the budget. |
| Data touched | Job (kind, text, price, day, state), code of the helper, budget and reserve, proof as a file, times the owner confirmed. No identity number, no bank account, no place where the helper is. |
| Failure cases | (1) The text was never opened and the day passed: the job ends and the reserve is free again. (2) The text left and nobody knows whether the person agreed: it counts as spent, and nobody else is asked until the owner says no. (3) The result is poor: "ask for a better one" once, then the owner decides the pay. (4) The kind is on the list of refusals: Reeve says so and names the reason. (5) The person asks for more money: a new price is a new yes. |
| Decision messages | "Ask Dewi to photograph ten items for Rp75.000 by Friday?" (options: show the text, change, no; default: nothing is prepared; undo: until the text is sent). "Dewi has done 50 clean jobs like this. Ask only if something is unusual?" (options: keep asking, only if unusual; recommend keep asking until the owner knows the cost of an error; default: keep asking). |
| Processes served | BP-6.6, BP-5.2 |
| Business rules | BR-001, BR-003, BR-009; "reserve first" |
| Sequence | SEQ-DP-17 |
| Today | Planned. The reserve passed a trial with 10,000 tries. Tax on pay to a person has to be read by an adviser before INC-15. |

## F-DP-18 Trips and seats

| Field | Detail |
|---|---|
| Who | SH-01 Owner who runs trips, SH-03 Traveller, SH-04 Boat, driver or guide |
| Trigger | The owner plans a trip, somebody asks for a seat, a deposit arrives, or the go or no-go day comes |
| Outcome in plain words | A trip has seats, a price, a deposit, a lowest number and a day on which it is decided. Reeve keeps who holds which seat until when, what each traveller still has to hand in, what the suppliers want and by when, and what is left if it goes with the present number. The rest payments are promises in F-DP-14. |
| Data touched | Trip, seats, holds, deposits (kept apart from sales), supplier costs with their last free day of cancelling, a tick for each document ("seen", never the number). |
| Failure cases | (1) Two people for the last seat: the first deposit written down holds it, the other is told by a text the owner sends. (2) Below the lowest number on the day: a proposal with three figures (go, move, cancel) and what each costs. (3) A traveller leaves: the rule for the deposit that was written before is shown, Reeve does not judge. (4) The boat raises its price: the margin of each seat is shown again. |
| Decision messages | "Seven of ten seats are taken. Go on 12 January?" (options: go, move, cancel; the figures under each; no default, asked again the next morning until the day ends, then nothing is confirmed to anybody). |
| Processes served | BP-3.6, BP-5.7 |
| Business rules | BR-001; Reeve sells no travel in its own name |
| Sequence | SEQ-DP-18 |
| Today | Planned. The seat rules can reuse `crates/reeve-control/src/booking_slot.rs` and `booking_take.rs`. |

## F-DP-19 Creator desk: content, brands, own results

| Field | Detail |
|---|---|
| Who | SH-01 Owner who makes content, SH-03 Brand or viewer, SH-07 Crew |
| Trigger | An idea, a brand that writes, a finished cut, or the week after a post |
| Outcome in plain words | One desk for a person who lives from content. **Edit:** text, pictures and cuts are versions beside each other, with a note what changed; Reeve proposes a shorter text, another title or a cut list, and the owner decides. **Brands:** offer, what was promised (how many, where, until when, how long the brand may use it), delivery, invoice, and then the list of money that has not come in. **Learn:** what worked in the own posts, with the same rule as every proposal. |
| Data touched | Drafts and versions, files on the owner's computer, brand work with its promises, own figures for each post. |
| Failure cases | (1) The brand asks for one more change than agreed: Reeve shows the promise and prepares the answer. (2) A post for money without the word that it is an ad: held. (3) A version was changed after the yes: it needs a new yes. (4) Too few posts: "not enough data". (5) The brand has not paid on the day: the promise appears in F-DP-14 by itself. |
| Decision messages | "Which title do you want to use?" (2 to 3 versions with the reason; default: the present one). "The brand asks for a third correction. Two were agreed. Offer it for Rp300.000?" (options: offer, do it for free, say no; default: nothing is sent). |
| Processes served | BP-2.6, BP-7.7, BP-7.2 |
| Business rules | BR-024 to BR-027 |
| Sequence | SEQ-DP-19 |
| Today | Planned. The loop of drafts exists in TypeScript (F-DP-03). Pictures and video come from F-AS-01 and F-AS-02; cutting a video is a list of cuts at first, not an editor. |

## F-DP-20 Look after the whole business

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-07 Crew, SH-15 Platform |
| Trigger | A round once a day while the computer is on, or a fault that a place reports |
| Outcome in plain words | One round looks at everything the owner runs: the own site (does it open, does the order form work, does the certificate end soon), the shops (sold out, text missing, price differs from the book), the accounts (key ends, permission taken away), files that are late, and copies of the data. What is fine is one line. What is not is a thing to do with who can do it: Reeve after a yes, or the owner by hand with the steps. |
| Data touched | List of checks for each place, last result and time, faults with their state. No content of buyers. |
| Failure cases | (1) The computer was off: the round says "not looked since ...", it never says "fine". (2) A place does not answer: tried again, after three times a card. (3) The same fault each day: told once, then in the weekly review. (4) A check itself is broken: "cannot check", not "fine". |
| Decision messages | "Your order form gives an error since this morning. Go back to the version of Monday?" (options: go back, I look myself, later; recommend go back when that version was approved; default: only told). |
| Processes served | BP-1.6, BP-14.3, BP-7.4 |
| Business rules | BR-019; a check never repairs without a yes |
| Sequence | SEQ-DP-20 |
| Today | Planned. `crates/reeve-control/src/connector_health.rs` and `self_check.rs` hold parts of it in practice mode. |

## F-DP-21 Being found: search words and page health

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-03 Buyer who searches |
| Trigger | The weekly round, or a new page or listing |
| Outcome in plain words | Reeve reads the owner's own pages and listings as a buyer and a search engine would: title, description, words for pictures, size of pictures, broken links, price that is visible, address and hours. It proposes one better text at a time through F-DP-16. Which words brought people comes from the owner's own search report, as a file or with an own key. |
| Data touched | Own pages and listings, the owner's own search report, proposals. |
| Failure cases | (1) No report: only the health of the page is checked. (2) A page is new: "too early to say". (3) Somebody promises the first place: Reeve never does. (4) A listing rule of the marketplace forbids a word: the proposal leaves it out and says why. |
| Decision messages | "People find you with 'nasi kotak rapat', your title does not say it. Change the title?" (options: try it for four weeks, not now; default: unchanged). |
| Processes served | BP-7.8, BP-9.5 |
| Business rules | "Limit first"; no copied texts, no bought links |
| Sequence | SEQ-DP-21 |
| Today | Planned. |

## F-DP-22 Change a fact once, everywhere

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-15 Platform |
| Trigger | The owner changes a fact (name, price, photo, hours, stock) in the book or on one place |
| Outcome in plain words | The fact is changed once. Reeve lists every place that shows the old one, with old and new beside each other. The owner approves by name of the place. Where Reeve may write, it changes it once behind the brake. Where it may not, the owner gets the text and the steps for doing it by hand, and Reeve asks whether it was done. |
| Data touched | Fact with its versions, places that show it, state for each place. |
| Failure cases | (1) One place refuses: the others stay, this one is a thing to do. (2) Prices differ on purpose: "this place has its own price" is remembered. (3) The place shows something else than after the last change: somebody changed it by hand, Reeve asks which is right. (4) Moving a whole list of products from one marketplace to another: not offered, Shopee's rules do not allow it. |
| Decision messages | "The price of Kue Lapis is now Rp85.000. Three places still say Rp80.000. Change them?" (options: all three, choose, not now; recommend choose when a price rises more than 10%; default: unchanged; undo: the old price is kept for one press). |
| Processes served | BP-7.9, BP-14.8, BP-3.2 |
| Business rules | BR-019, BR-026; "the brake is elsewhere" |
| Sequence | SEQ-DP-22 |
| Today | Planned. `crates/reeve-control/src/place_sync.rs` keeps the stock number of invented places in step and is the pattern. |
