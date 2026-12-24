# INC-4R plan: Runnable Reeve

INC-4R is a slice between INC-4 and INC-5. It adds no new business area. It joins the parts that INC-1 to INC-4 built into one program a business owner can use.

**Goal.** One program on one computer. The owner starts it empty, writes what they want in plain words, sees a proposed automation, approves it, and it really runs: on the clock, inside the approved scope (BR-031), to a mock chat that is visible in the app. The customer answers there, what matters lands in the decision inbox, the owner decides, every step leaves a receipt, and after a restart everything is still there.

Tasks and checks: [INC-4R backlog](INC-4R-backlog.md). Example data for every route: [`crates/reeve-app/api`](../../../crates/reeve-app/api).

## Not in this slice

Real messages, real payments, sign-ups, an AI key, a phone, a real passkey, two owners on one computer. Every customer is invented and every chat is the mock chat.

## The path, and what carries each step

```mermaid
flowchart LR
  A[Start empty] --> B[Tell Reeve]
  B --> C[Proposal]
  C --> D[Checked by the plan checker]
  D --> E[Owner approves with the owner code]
  E --> F[Clock starts a run]
  F --> G[Card: send these messages?]
  G --> H[10 minute undo]
  H --> I[Mock chat]
  I --> J[Customer answers]
  J --> K[Decision inbox]
  K --> H
```

| Step | Parts that exist | What is missing between them |
|---|---|---|
| Words to a goal | `intake`, `goal_draft`, `goal_question`, `limits` | A typed plan that can run. Today the proposal ends as text (T-WF-951) |
| Who it is for | `customer_record` (names, phones, merge) | A due day, an amount and "paid". A small people list in the app (T-PL-954) |
| A version nobody can change | `bundle`, `freeze`, `attachments` | The schedule and the text are not in the version today, found by the audit of T-WF-811. The whole plan goes into the frozen version (T-WF-950) |
| Checked before approval | `ledger_bridge::append_audit`, `version_audit` | `audit_version` tests a stand-in recipe, not the code that will run. The plan checker plants faults in the plan and runs the real planner (T-WF-950) |
| Approval | `approval_hold`, `ScopeBook::approve` | A way to know the owner is there without a passkey (T-PL-952) |
| Clock | `run_start::tick_in_scope`, `schedule` (dates, 08:00) | A loop, and a memory of runs already started. `Registry` holds one due day per automation and its lease is in memory, so the loop reads the ledger (T-PL-955) |
| Messages | `validator`, `outbox_gate`, `outbox`, `dispatch_due_in_scope` | Waiting messages and cards are lost in a restart. They need to be saved (T-PL-951) |
| Mock chat | `Connector`, `inbound_gate`, `contact_stop` | A chat that keeps both sides and is shown in the app (T-CN-951, T-CN-952) |
| Customer answers | `inbound_day`, `owner_question` | Replies are filed under a code made from the sender, not under the customer (T-CN-952) |
| Screens | the look of the owner app, `web_contract` rules | Everything shows a made-up day today (T-UX-950 to T-UX-954) |

New code goes in one new crate, `crates/reeve-app` (library and the program `reeve`). It holds the folder, the clock, the web door and the wiring. A rule that decides something stays in, or is added to, the crate that owns it. The synthetic day in `app_start.rs` is removed when the real home screen is in.

## The workspace folder

Default `~/Reeve`, or `reeve --workspace <folder>`. Plain files, owner-only rights (0700 and 0600).

| File | What is in it | Written |
|---|---|---|
| `receipts.jsonl` | The receipt chain. The truth about what was approved, started, sent, stopped | Appended and synced, before the thing happens |
| `state.json` | Everything else: settings, people, plans and versions, scopes, waiting messages and cards, open questions. Holds a checksum and the last receipt it knows | Whole file: written beside, synced, then swapped in |
| `state.previous.json` | The state before the last write | By the swap |
| `mock-chat.jsonl` | Both sides of the mock chat. It stands for the outside world, so it has its own file | Appended and synced |
| `mock-page.jsonl` | The practice page of wave 2, for the same reason | Appended and synced |
| `reeve.lock` | Held by the running copy | Released by the system when the program ends, also after a crash |

Names, amounts and message texts are in `state.json` and `mock-chat.jsonl` only. The receipts hold codes (K01), hashes and ids.

**At start** Reeve reads the receipts first, checks the chain, then reads the state and lets the receipts win: a message the receipts call sent or taken back is never due again, and a send that was cut off becomes a "not sure it arrived" card (`send_record::recover`).

**When something is broken** nothing runs and the owner is told in plain words. Reeve never repairs by guessing.

| What is wrong | What Reeve does |
|---|---|
| No folder yet | First start: empty |
| The last receipt line is half written | That receipt was never confirmed, so nothing followed from it. The half line is set aside, Reeve goes on and says so |
| The chain does not add up, or receipts the state knows are missing | **Stopped.** The screens can be read, nothing can be changed or sent |
| `state.json` unreadable | The previous state is used, the receipts correct it, and the owner is told what may be missing |
| Both states unreadable, or the receipts exist without a state | **Stopped**, as above |
| The disk refuses a write | The step does not happen. Reeve pauses until a write works again |
| A second copy is started on the same folder | It says that Reeve is already open and ends |

## The owner's yes on this computer

The rule stays: no approval, no run. A real passkey needs a web address or an app signature that this first version does not have, so it uses an **owner code**: six digits or more, chosen at the first start. The app says: "This version asks for your owner code. It is not a passkey: anyone who knows the code can approve."

- Asked for: approving an automation or a changed one, and switching Reeve on again after a pause. Not for a card about one run, and never for stopping something.
- Only a slow salted hash is saved. Five wrong tries close the door for five minutes, also after a restart.
- The approval receipt says `owner-code-<id>`, so a later passkey can be told apart from it. No screen and no text calls it a passkey.
- The owner code is asked by the server for each approval. It is not kept in the page.

**Undo this choice:** replace `owner_code.rs` behind the one function that returns the credential id.

## When it asks

BR-001 and D-16: the owner approves each of the first 20 runs of a new kind of message. So a run does not send by itself. It makes **one card with every exact text**, the owner can leave out a person, and after the yes the messages wait ten minutes and go. No answer in 24 hours: nothing is sent.

A person added later is not in the approved list, so they get nothing until the owner approves the changed automation (BR-031). The app offers that.

If the computer was off on the day of a run, Reeve does not send late by itself. It says which run was missed.

## Practice clock

Nobody waits three days to try it. A workspace made with `reeve --practice` has its own clock that can skip ahead, never back, and every screen says so. Another workspace has no such button and the route answers 404.

## The web door

The program serves its own screens and data on `127.0.0.1` only, on a free port unless one is given. It prints one line: `REEVE_READY http://127.0.0.1:<port>/#key=<key>`.

- **The key** is random for each start. It sits behind the `#`, so it is never sent in an address and never in a log. The page keeps it for its own tab and sends it as the header `X-Reeve-Key` with every call. There is no cookie, so another website has nothing to ride on.
- **Refused before anything is read:** a missing or wrong key, a `Host` that is not this address (stops a foreign name that points here), an `Origin` from elsewhere, a changing call that is not JSON, a body over 64 KB. There are no CORS headers.
- **Screens** come with a content policy that allows only the program's own files, no inline script and no framing.

What it does not stop: another program that runs as the same user on this computer can read the files and the key.

## Routes

All under `/api/v1`, all with the key, texts in the language of `?lang=en` or `?lang=id`. The types are in `crates/reeve-app/src/api.rs`; a test reads every example file into them, so types and examples cannot drift apart.

| Route | What it is for | Example |
|---|---|---|
| `GET /status` | Small and polled: revision, clock, stopped or paused, how many decisions wait | `status.json` |
| `POST /setup` | First start: business name, language, owner code | `setup.json` |
| `GET /home` | The day: summary, automations, attention, activity | `home.json` |
| `GET /tell` | What the owner was busy with, also after a restart | `tell-now.json` |
| `POST /tell` | "Tell Reeve what you want" | `tell.json`, `tell-question.json` |
| `POST /tell/{id}` | Answer its question, change the proposal, or say "yes, this is what I mean" | `tell-answer.json` |
| `GET /people`, `POST /people` | The people an automation is about, add one | `people.json`, `people-add.json` |
| `POST /people/{alias}` | Change, mark as paid, take off the list | `people-change.json` |
| `GET /decisions` | The decision inbox: open and answered | `decisions.json` |
| `POST /decisions/{id}` | The owner's answer | `decision-answer.json`, `decision-approve.json` |
| `POST /automations/{id}` | Stop it, or include new people | `automation-change.json` |
| `GET /chat` | Both sides of the mock chat | `chat.json` |
| `POST /chat/{alias}` | The customer writes (practice: you play the customer) | `chat-say.json` |
| `POST /undo/{id}` | Take back a message in its ten minutes | `undo.json` |
| `GET /receipts` | Every receipt in plain words, and if the chain adds up | `receipts.json` |
| `POST /pause` | Pause or resume everything | `pause.json` |
| `POST /practice/skip` | Move the practice clock | `practice-skip.json` |

A refusal is always `{"error": {"code", "message", "next_step"}}` with a matching HTTP status (`error.json`). A changing call answers with its own result and the new `revision`; the screens then read again. Fields may be added later; none is renamed or removed in this slice.

**Undo this choice:** the crate can be deleted without touching the others; the changes in `reeve-control` only add saving and reading back.

## Wave 2: more than one kind of automation

Decided as KEP-29. The first version runs one kind of plan: a reminder before a due day. Wave 2 splits a plan into four parts, so that "post the cake promo every Monday", "prepare the pay draft every 25th" and "tell me when the flour is almost gone" run through the same program. The types are in `crates/reeve-app/src/parts.rs`, and `Parts::fits` is the one place that says which four belong together.

| Part | Choices |
|---|---|
| **When** | Before or after the due day of each person; each week on some days; each month on one day; when a number in a list is at its limit |
| **For whom** | People on the people list; the owner only; a public page |
| **What** | A text with fields; a prepared draft with one line for each row and a total |
| **Where** | The practice chat; the owner's decision inbox; the practice page |

What fits together:

| When | Customers (chat) | Owner (inbox) | Page |
|---|---|---|---|
| Before or after a due day | Text | Text: who is due, and the total | Never: a page may not say who owes something |
| Each week or month | Not yet: it may be advertising, and that needs consent (BP-2.1.2) | Text, or a draft | Text |
| A number at its limit | Never | Text | Never |

**Money is never moved.** There is no part that could say it. A pay draft is a text for the owner, who pays by themselves.

**The same for all:** the plan checker with planted mistakes, the frozen version, the owner code, the scope, the clock with "a missed day is told, not sent late", the receipts. A text that leaves the business (chat or page) also has the card with the exact text and the ten minutes.

**Different for the owner's inbox:** nothing leaves, so there is nothing to approve twice or take back. The card itself is where the text arrives (`for_you`), with "done" and "tomorrow". Without an answer it comes again the next day, three times at most.

**Lists with numbers.** Two lists are there from the start, empty: `stock` (how many, unit, limit) and `pay` (the pay of each person who works here). The owner writes the numbers; Reeve counts nothing by itself yet. Whole numbers only: half a kilo is 500 g. Low stock is told once for each shortage, and again only after the number was above the limit.

**Paid after the due day.** "Paid" was always about the next due date. A reminder three days after the due day needs the one before it too, so a person has `last_due` and `last_paid`: the date that just passed, for 28 days, and only when they were on the list then.

**Late, for the owner only.** A missed text to a customer or the page is told, not sent late. A notice or a draft for the owner does come late, once, for the last day that was missed: nobody else is waiting for it.

**Still true when it leaves.** Between the yes and the send there can be ten minutes, a whole pause, or a week with the program off. So each message is looked at once more right before it leaves (`leaving.rs`, the only place): the automation is on and the same version, the person is on the list and has not paid, name, day and amount are the same, no STOP, the date in it has not passed, and a post still names nobody. What is no longer true is not sent, with the reason on the day and in the receipts. A yes holds until the end of the day (Jakarta) on which the message was to leave; after that the owner is asked again, because their own words may say "today". Words that may mean stop still hold the message until the owner has said so (KEP-26).

**No names on the page.** A post with the name of somebody on the people or pay list is refused, when it is written and again on the day.

**Undo these choices:** the refused pairs are three lines in `Parts::fits`; an owner's text can get the ten minutes by sending it through the outbox like the others.

New routes and examples, all with the rules above:

| Route | What it is for | Example |
|---|---|---|
| `POST /tell`, `POST /tell/{id}` | The new kinds: a question that can be answered in own words (`can_write`, `text`), a list that has to be filled in (`needs_list`), and proposals with `schedule`, `place`, `draft` and `fields` | `tell-post-question.json`, `tell-post.json`, `tell-draft.json`, `tell-stock.json` |
| `GET /lists` | Both lists with their rows | `lists.json` |
| `POST /lists/{list}`, `POST /lists/{list}/{row}` | Add a row; change it or take it off | `lists-add.json`, `lists-change.json` |
| `GET /page` | The practice page | `page.json` |
| `GET /home`, `GET /decisions` | One of each kind is in the example now | `home.json`, `decisions.json` |

**Between the words and the core** (T-WF-956, T-WF-957): "Tell Reeve" ends in one `Parts` value. It picks from the owner's own words only, asks for what is missing one thing at a time, and never fills in a price, a number or a limit the owner did not write.

## Wave 3: Reeve earns trust

Decided as KEP-30. The rules are BR-001, BR-002, KEP-12, KEP-21 and KEP-22, and they do not change here. This part says what they mean in the running program.

**Two levels only.** Everything starts at "asks". The next and last level in this program is "by itself, when it is usual". There is nothing above it, because the unusual always asks.

| Word | What it means here |
|---|---|
| **Clean run** | One planned run of one approved version: the owner said yes to every message in it, every message was sent, and none was changed, left out, refused or taken back. It counts once, when its last message has left |
| **Not counted** | A run with nothing to send, a run nobody answered, a run where a message was dropped because the person paid or left the list. The count stays |
| **Back to zero** | A no or a person left out by the owner; an undo; a STOP, a complaint, angry words or a refund question from somebody in this automation. A changed version starts at zero too |
| **Usual** | This version has sent to this person before, with the same amount; nothing this person wrote is open; and the run is not larger than the largest clean one |
| **Unusual** | Everything else. These messages come as a card; the usual ones in the same run do not wait for them |

**The offer.** One card (`more_trust`) at 20: what changes, what stays, how to take it back. Only the owner answers it, with the owner code. It stays open for a week. "Keep asking" starts the count again, so the next offer comes after 20 more clean runs, not earlier. Silence is not a no: the card closes, the count stays, and the next clean run brings the offer again. A shop with one due day a month needs 20 months for 20 runs, and one missed week may not cost it that. Nothing in the program can set the number below 20.

**One place for the rule.** The number is `PROMOTE_AFTER_APPROVED_RUNS` in `limits.rs`; every other name for it points there. What counts as one is `proof` in `autonomy.rs`, today one for each run, however many messages it had. The words for it on the screen are `COUNTED` in `offer.rs`.

**By itself** still means: only the approved scope, on the day ten minutes before it leaves, a receipt for each message, and one press (`ask_again`, no code) to go back to asking. What waits in its ten minutes at that press comes back as a card. Anything that sets the count to zero also ends the level, at once.

**The receipts decide.** The count and the level are read from the receipts, never from the state file. If the program stops between the owner's yes and the new scope, it asks: the lower one of the two always wins.

**A receipt says what happened.** Only a no of the owner is written down as one. A card that closes because nobody answered, the person paid or left the list, the automation stopped or the customer wrote STOP has a receipt that says so, and holds like a no. "Ask me each time again" and another answer than the one from before have their own words too.

**Never by itself:** a post on the page. A text for the owner only has nothing to ask, so it has no count.

**Questions from customers.** What the owner answers in own words is kept with the question, without the customer. When a later question has the same words that matter, in any order, that answer is the first button on the card (`from_before`). Trust is counted for each kind of question on its own:

| Kind | May go by itself after 20 |
|---|---|
| Opening hours, address, facilities, what is available | Yes, when every number and time in the answer is in a fact that did not change |
| Price, a bill, anything with an amount, a date or a promise, anything Reeve cannot place | Never |

A message with two questions, an order to Reeve, a refund, a complaint or angry words is never a common question. It goes to the owner, also when the rest of it is one.

A clean answer is one the owner took from before, unchanged, and that was sent. Another answer, "I will look at it", an undo, a STOP or a complaint of somebody who got one starts the count of that kind again. Before a kind counts at all, its rule is checked with planted mistakes (`answer_check.rs`), and the check is in the receipts. By itself then means: the people who were on the list at the yes, each kind of question at most once a day for each of them, nothing else of theirs open, ten minutes, and one more look at the facts when it leaves. A new person, or another language of the business, needs a new offer.

**Facts.** A fact is one thing the business says about itself, such as "Opening hours: 08:00 to 17:00". When it changes, every answer that says the old value is put aside until the owner has looked (`look_at_answer`). The prices on the people list work the same way: an amount in an answer that no list knows any more puts it aside. It is found by comparing each time the answer could be used, so it does not matter how the fact changed, and changing it back makes the answer right again. An answer that is already on its way when its fact changes is not sent.

**No customer is left without an answer because the business changed.** When an answer ends before it left, on its way or on a card, its question opens again by itself: after a changed fact, a stopped or replaced automation, an undo, or a no to an answer that Reeve gave by itself. The first button has the owner's words with what is so now, and pressing it counts as having looked at the kept answer. Those words are new, so they add nothing to the count of 20 and take nothing from it. After an undo or a removed fact the usual two answers are offered instead. It stays closed after a STOP, for somebody off the list, when the owner closed the question, and after a day without an answer (`reopen.rs`).

A question or an answer with the name of somebody on a list in it is never kept.

**Where a module says something else, these rules win:** `ReplyStanding` counts all replies of a version together, here each kind counts alone; the ceiling of `ActionClass` for messages is higher than "by itself, when it is usual"; the promotion card gives 60 minutes to take it back, here it is always possible; and a manager may promote in `Role`, here only the owner with the code.

**Undo these choices:** the four words of the table above are one function each in `trust.rs`.

New fields and routes. The core fills them in slices; until then `trust` is `null` and the new routes answer "not here":

| Route | What is new | Example |
|---|---|---|
| `GET /home` | `trust` on an automation: `level`, `clean`, `needed`, `text`, `can_step_back`; `by_itself`: what went out today without a question; `by_itself` on a message in its ten minutes | `home.json` |
| `GET /decisions`, `POST /decisions/{id}` | The kinds `more_trust` (`approve` with the code, `keep_asking`) and `look_at_answer` (`use_new`, `own_words` with `text`, `later`, `remove`); `from_before` on a customer's question | `decisions.json` |
| `POST /automations/{id}` | The action `ask_again` | shape as in `automation.json` |
| `GET /answers` | Answers by kind of question, their trust, and the facts | `answers.json` |
| `POST /answers/{id}`, `POST /answer-classes/{id}` | Change or remove an answer; go back to asking for one kind | `answers-change.json`, `answer-class.json` |
| `POST /facts`, `POST /facts/{id}` | Add, change or remove a fact | `facts-add.json`, `facts-change.json` |

## Who builds what

| Worker | Work | Starts from |
|---|---|---|
| 7 | Folder, clock, runs, owner code, web door, routes, mock chat, plan type and its checker | this plan |
| 1 | "Tell Reeve" up to the approval card: `tell.rs`, from words to a plan, questions, missing people | `plan.rs`, `tell.json`, `tell-answer.json` |
| 3 | The screens in `apps/owner/app` (`index.html`, `app.js`, `app.css`), first the decision inbox (T-UX-942) | the example files; `reeve --examples` serves them |
| 2 | The whole path in a real browser window, from empty to after a restart | the path above |
| 6 | Audits the core, with crashes and attacks on the web door | each merged PR |

Order: this plan; types, examples and `reeve --examples`; folder and lock; owner code and door; plan and checker; clock and runs; mock chat; then the first full run.

## Later, behind the same interface

- **A real model** for the proposal: `tell::Proposer` is the only door. The rules version is the first one behind it. A model version has to go through the spend limit first (BR-023), and what it proposes is still only a plan that the checker and the owner have to pass.
- **The Tauri window** opens the same address, so there is one set of screens.
