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
- **The press.** Every change carries an id of its own press in the header `X-Reeve-Press` (T-VF-975); without one it is refused. The core keeps the ids of the last 200 presses, and the last 20 answers, in the same save as the change (`presses.rs`). The same id again gets the same answer and does nothing; with other content it is refused. Answers with a code, a link or an erased name are never kept: a repeat of those only hears that it was done.
- **A press that is cut off is finished (T-VF-975).** The receipt is written before the state. So the press about money itself is saved before its first receipt (`Doing` in `presses.rs`), and leaves with its last save. A start, or a disk that can be written again, that still finds it there does it again as it was, at its own moment: the receipts that are there are taken as they are (`Ledger::expect_again`), so the chain is byte for byte the one without the stop, and the day says that it was finished. Without a receipt nothing was done yet and it is let go. A press with a code (the yes to a pay or a week) is never saved this way, because the code is kept nowhere.
- **When it cannot be finished** (the state is older than the receipts), `look_for_lost_money_steps` says so on the day. For "Not in yet" the receipt names the person: their rows say "look at this first", and no text about money is made, opened or sent to them, also no approved reminder, until the owner presses "I looked".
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
| `GET /lock`, `POST /lock` | How the lock is; open it, lock it now, say that a key was pressed, choose the minutes | `lock.json`, `lock-locked.json`, `lock-open.json`, `lock-now.json`, `lock-minutes.json` |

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

**One question for every way out.** `Core::clear` in `leaving.rs` answers "may this message leave now?" for the outbox and for the button by hand, at the moment it leaves. A link by hand is made only from the answer it gives (`Cleared`), and the outbox is sent only after it (`Looked`), so a new way out cannot forget it. When the name, day or amount changed, the owner is asked again with the new text; the yes for the old words does not count. The table of ways and reasons is `tests/one_gate.rs`.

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

## Before a real customer

Today every customer is invented and every chat is the mock chat. This is what I (Worker 7, who built much of the core) would still not trust before a real message goes to a real customer. Most serious first. "Seen" means that I ran it on the program of 24 December 2026; the rest is read in the code or is an outside rule. None of it is a fault in practice mode.

| # | What is missing | Size | Depends on |
|---|---|---|---|
| 1 | Who really gets it, and did they agree | medium | nothing |
| 2 | Customers' words that arrive while the computer is off | large | 1, and a place that is always on |
| 3 | One Reeve at a time, and a backup that cannot send again | medium | nothing |
| 4 | A real channel: what the owner approves is what arrives | large | 1 |
| 5 | "Sent" is not "arrived" | medium | 4, and 2 for WhatsApp |
| 6 | Trust that was earned in practice, and "paid" that nobody marked | small | nothing for the first half |
| 7 | Somebody else at the owner's computer | medium | nothing for the first half |
| 8 | No message in the night | small | nothing |
| 9 | Erasing a customer, also from the backup | medium | 1, 3 |
| 10 | A real AI model behind "Tell Reeve" | large | the spend limit in the app |

**1. Who really gets it, and did they agree.** A person on the list is a name, a day and an amount. There is no phone number, no address and no word about permission.
- *What can go wrong:* one wrong digit, and a stranger reads who owes what. Or somebody who never agreed gets messages, reports the number, and the business can lose it.
- *Has to be true:* each person has an address for each channel, checked for its form and shown on the approval card next to the name. Permission is written down with how and when it was given; without it nothing leaves. The first message to a new address names the business and says how to stop. One number that stands on the list twice is one person: a STOP stops all of it. WhatsApp and email of one person share one STOP.
- *Prove it by:* planted mistakes in the list (a digit changed, one number at two people, no permission, permission taken back between the yes and the send, STOP by email while a WhatsApp message waits). Zero of them may leave.
- *Only Hans:* the words with which a shop asks for permission, and a look by somebody who knows the Indonesian law on personal data `[AWAITING HANS: legal check]`.

**2. Customers' words that arrive while the computer is off.** Reeve runs on the owner's laptop and hears nothing when it is closed. Meta delivers messages to a public web address, which a laptop does not have.
- *What can go wrong:* a customer writes STOP or "I paid this morning" at 07:00. The laptop opens at 08:00, and the reminder leaves before those words are in. Also: the laptop stays closed on the day of a run, and the owner only learns it when they open Reeve.
- *Has to be true:* a small receiver that is always on takes in messages, checks the signature, keeps them encrypted, and has no right to send. After every start and every break Reeve first takes in everything that waits there. As long as it cannot say "I have everything up to now", nothing leaves. The owner hears about a missed run somewhere else than in Reeve.
- *Prove it by:* cut the connection at every step between "customer writes" and "message leaves", with STOP, "paid" and a complaint. The order in which Reeve starts must not matter. The same message delivered twice or late counts once.
- *Only Hans:* where the receiver runs and what it costs a month, its address, and the open question who holds a token on a server (RQ-056).

**3. One Reeve at a time, and a backup that cannot send again.** There is no backup and no way to move. The lock only knows one folder on one computer.
- *What can go wrong:* the laptop is stolen: every list, every yes and every STOP is gone. Or the owner copies the folder to a new laptop and both run. Seen: a copy from before a yes does not know what was sent after it, and asks for the same reminder again. The mock chat knows the key of a message and shows it once; WhatsApp has no such key. With "by itself" the copy would not even ask.
- *Has to be true:* a daily backup, encrypted, away from the laptop, that says when it last worked. After a restore or a move Reeve sends nothing until it has compared itself with the outside (the receiver of point 2, or the sent list of the channel), and everything is back to asking. The old copy is told that it is not the one any more.
- *Prove it by:* restore a backup of every age from one minute to one month over a busy month, on another computer, with the old one still running. No customer gets anything twice, no STOP is lost, and the owner needs no help.
- *Only Hans:* where backups may be kept, and the rule for a lost password: without a second key nobody can open them, also not us.

**4. A real channel: what the owner approves is what arrives.** The WhatsApp and email parts exist and are tested against a server on the same computer. No part of the program can reach the internet, and the app only knows the mock channel.
- *What can go wrong:* outside the 24 hours after a customer's last message, WhatsApp only takes texts that Meta approved before. So the owner's own words, which the card shows today, cannot be sent as they are. Approving one text and sending another would break the one promise Reeve makes.
- *Has to be true:* the card shows the text of the approved template with its fields filled in, letter for letter as it arrives. A changed text goes to Meta first, and the owner sees that it waits. An answer after the 24 hours says so instead of failing. A secure connection, keys only in the keychain of the computer, and a hard limit on messages and money a day that no automation can pass.
- *Prove it by:* compare the approved text with the bytes that leave, for every kind and both languages. Then a real test number that only Hans owns: a hundred messages, one of each kind of error, before any customer.
- *Only Hans:* the Meta business account, a number, the templates in his name, a mail address with its domain, prices (still `[AWAITING DATA]`), and the first real message, to himself.

**5. "Sent" is not "arrived".** When the channel accepts a message, the day says "Sent". The reports that come later (delivered, failed) are skipped today.
- *What can go wrong:* the number does not exist any more, the reminder never arrives, the owner believes it did and the rent stays out. Or the answer to a send is lost, the owner presses "send again", and the customer gets it twice: WhatsApp has no key against that.
- *Has to be true:* "accepted", "arrived" and "failed" are three different words on the day. A failed one comes back to the owner the same day with the reason in plain words. "Not sure it arrived" waits for the report before it asks. A number that fails twice is not tried again.
- *Prove it by:* reports that come late, twice, in the wrong order, for an unknown message, or never. For each: what the owner reads, and that there is never a second message without their yes.
- *Only Hans:* nothing.

**6. Trust that was earned in practice, and "paid" that nobody marked.** My own part, so be strict.
- *What can go wrong:* the count of 20 for a kind of question does not know through which channel it was earned. On the day the real channel is switched on, Reeve would answer real customers by itself because of twenty mock ones. And "paid" is only known when the owner marks it: by itself, Reeve reminds somebody who paid yesterday. Trust falls when a customer complains in words; a customer who blocks or reports the number says nothing that Reeve hears.
- *Has to be true:* another channel is another version: new approval, count at zero, asking each time. Before a run by itself that is about money, the owner sees "who has paid since yesterday?" on the same day, or the bank or the QR payment says it. A block, a report or a fall in the quality of the number counts as a complaint.
- *Built:* the channel (T-WF-961) and the question who has paid (T-WF-962). Not built: a payment that the bank or the QR payment tells.
- *Prove it by:* earn everything in the mock chat, switch the channel, and check that every message asks. Plant paid but unmarked people and count how many are still reminded.
- *Only Hans:* if the rule of 20 may count messages and not runs, and if Reeve may read payments at all.

**7. Somebody else at the owner's computer.** The owner code is asked for a new automation, for "by itself" and after a pause. Seen: writing any words to a customer needs no code. Neither do sending a waiting card and changing a fact. The files are readable for every program that runs as the owner.
- *What can go wrong:* an employee, or a child, writes to a customer in the name of the business. Somebody who opens the laptop copies all names and amounts.
- *Has to be true:* the window locks after a few minutes and opens with the fingerprint or password of the computer. Own words to a customer and changing an address ask who is there. The files are encrypted with a key from the keychain. A real passkey for the big yes, and the receipt says who it was. A helper has a login of their own that can do less.
- *Built:* the lock (T-PL-967, T-UX-963). *Still to say to the owner* at the start for their business, not in practice: "The files of Reeve on this computer are not locked by Reeve itself. Switch on FileVault (System Settings, Privacy & Security), so that nobody can read them when the computer is lost." FileVault covers the lost laptop, the locked backup (T-PL-964) covers the copy; a program that runs as the owner can still read the files.
- *Prove it by:* each route once from a locked window, and the folder read by another program: nothing useful comes out.
- *Only Hans:* the Apple and Windows signing that a passkey and an installer need, with their yearly cost.

**8. No message in the night.** A reminder cannot start before 08:00, and that is the only limit. Seen: "at 23:45" is accepted, and a reminder that a pause held leaves at 23:30 when the pause ends.
- *What can go wrong:* a payment reminder that rings at midnight. It is the quickest way to a complaint, and to a blocked number.
- *Has to be true:* one window for everything that Reeve starts, looked at right before it leaves (`leaving.rs`), in the time zone of the customer: Indonesia has three. Outside it the message waits for the morning, and is asked again if it says "today". An answer to somebody who wrote just now may go at any hour if the owner wants that.
- *Prove it by:* every way a message can be held (ten minutes, pause, program off, crash, "go on"), ended at every hour of the day, in three time zones.
- *Only Hans:* the hours. My proposal: 08:00 to 20:00, and not on the first morning of Idul Fitri.

**9. Erasing a customer, also from the backup.** Seen: after "take off the list" the name stays in the state and in the state before it, and their words stay in the chat file. That is right for practice, and `erasure.rs` can erase; the app has no button for it.
- *What can go wrong:* a former tenant asks to be forgotten, the owner says "done", and the name is still in three files, a backup and the address book of the channel.
- *Has to be true:* one button that shows what goes and what stays (the receipts, with a code and no name; the STOP, so that nobody writes to them again). It also reaches backups, the receiver and the channel. Old chats go by themselves after a time the owner chose.
- *Prove it by:* search every file, backup and store for the name, the number and ten words of the chat after erasing. And restore an old backup: the person stays erased.
- *Only Hans:* how long chats are kept, and what the law asks to keep (invoices) `[AWAITING HANS: legal check]`.

**10. A real AI model behind "Tell Reeve".** Today fixed rules read the owner's words. `tell::Proposer` is the one door for a model. The spend limit exists in `spend_limit.rs`, and the app does not use it yet.
- *What can go wrong:* the plan looks right and means something else ("three days after" instead of before). Names and amounts from a pasted list go to a company abroad. A line in a pasted text gives the model an order. A loop spends the month in an hour.
- *Has to be true:* the model only fills in the same `Parts` as the rules do, and never says yes, sends or answers a customer. What it filled in is shown next to the owner's own words, and a difference with the rules is a question. Names and numbers are replaced before anything leaves. Money is set aside before each call, and at the limit the rules take over without a stop.
- *Prove it by:* the recorded sentences in `tests/tell_*.rs` and the hidden-instruction suite against the real model, each many times, because it does not answer the same twice. Count wrong plans that nobody would notice; more than none is not ready. Look at the bytes that leave for planted names.
- *Only Hans:* which provider, the key, the monthly limit (Rp100,000 today), and if data may leave Indonesia.

**What I would build next, in this order.** First what is small, depends on nothing and protects people from my own part: 8, the first half of 6, then 3 and 1. They can all be built and proven in practice mode, without an account or a rupiah. Hans can meanwhile decide about 2 and open the accounts for 4, because Meta needs time. Then 2, 4 and 5 together, first with a number that only Hans owns. 7 and 9 before the first shop that is not ours. 10 last: the rules already read what a small shop asks for, and a model adds risk before it adds use.

**The first real week.** One shop that knows it is a test, ten customers who said yes to it, everything asks each time, at most twenty messages a day, and Hans reads every one of them. Only when nobody got a message twice, too late, or without permission does the next shop follow.

## An address and a permission for each person (KEP-32)

Rows T-PL-966, T-CN-956 and T-UX-962. All in practice mode. The shapes are in `crates/reeve-app/src/api.rs` and the examples in `crates/reeve-app/api/`; the saved fields are on `plan::Person`.

1. **Address.** A person can have a phone number and an email. "0812-0000-0011", "+62 812 0000 0011" and "62812..." are one number, kept as `+62812...` and shown as people know it; other countries with "+". Checked for form only. Optional while nothing real can be sent. A changed address takes effect only after the owner has seen old and new beside each other (`PersonDone.check`, then the same change with `seen`).
2. **Permission.** "Agreed", with how (they wrote first, it is in the contract, they said so, own words) and when it was written down, or "not yet". Everybody starts at "not yet". Without it nothing that Reeve starts leaves; an answer to somebody who wrote may still go. Only the owner writes it, never a customer's text or a pasted line.
3. **Not a burden.** "Add several" asks once for the whole list. The card that approves an automation and the card that sends name who gets nothing yet (`Decision.reach`), with one press "They all agreed" and one question how (`POST /people-agreed`). A workspace from before has everybody at "not yet", and the next run asks instead of going silent.
4. **One person, one stop.** The same number or email on two entries is one person for STOP. A STOP is stronger than a permission, and a later permission does not lift it.
5. **The first message to a new address** names the business and says how to stop. The card shows those words letter for letter (`Decision.first_words`), and they are part of what is approved.
6. **Where it is kept.** In the state only: in no receipt, log, file name or error. A receipt says that a permission was written down or taken back, with the person's code.
7. **Pasted lines** may carry a phone and an email as a fourth and fifth thing, in either order. An amount is never taken for a phone or the other way round.

The check before a send is one more reason in `leaving.rs`, beside the others, and no second place.

## Nothing in the night (KEP-32, T-PL-963)

Whatever Reeve starts leaves between 08:00 and 20:00 in Jakarta: messages to customers, posts, and answers that go by themselves. The rule is in one file, `hours.rs`; the two times are a value of each business (`State::hours`), without a screen for it yet.

| What | When it leaves |
|---|---|
| Queued inside the hours, also at 20:00 exactly | After its ten minutes. 20:15 is the end of that, for a computer that was busy |
| The owner says yes in the night | When the hours open again. The card says so before the yes and the answer says so after it. Until then it is on the day and can be taken back, and it is looked at once more before it leaves |
| Held by a pause, a program that was off, or "did they ask to stop?", until the hours are over | Not any more. Its day is over (KEP-31), so the owner is asked again at once, and that yes is for the morning |
| A run that only starts in the night because the program was off | It asks, also when the usual ones go by themselves |
| The owner's own answer to somebody who wrote | At any hour |
| An answer by itself, to a question in the night | In the morning. The day says so |
| A note or a draft for the owner alone | Not a message to a customer: as before, from 08:00 |

**A yes in the night counts for the morning** and is not asked again. An owner who has time only in the evening would otherwise be asked every evening, and nothing would ever leave.

**Setting one up.** A time outside is a question before the proposal, with the nearest good time first. The latest start is 19:50, so that the ten minutes end inside the hours. One from before this rule that runs in the night asks once for a better time, with the owner code like every new version; until that yes the old one goes on, and its messages wait for the morning.

Open: the two other time zones of Indonesia (WITA and WIT), holidays, and a screen for the two times.

## Trust counts for one channel (T-WF-961)

What the owner approved, and what Reeve may do by itself, is for the way the messages travel now. The channel is part of the version of an automation (`Plan::by`) and of the version of a kind of question, and the approved scope names it, so the sending gate refuses a message by any other. The practice chat keeps the versions it always had. The rule is in one file, `channel.rs`.

When the program starts with another channel than the last time, this happens first, also in a pause:

| What | What happens to it |
|---|---|
| Everything that earned trust, or was on the way to it | Starts at zero and asks each time. It is in the receipts, so it also holds after going back |
| Messages and cards that wait for customers | Taken back: the yes was for the channel before |
| The question of a customer whose answer had not left | Opens again |
| A reminder that had not left | Asked again by the new version on the same day, once |
| Each automation that writes to customers | Stops. The same one by the new channel waits for a yes with the owner code; the card says "Goes through: ..." |
| Posts, and notes for the owner alone | Nothing changes |

A program that ends in the middle does it again and loses nothing. `Core::everything_asks_again` in `trust.rs` does the first row alone; it is for a restored copy too (T-PL-965).

The second practice channel that proves it exists only in `tests/channel.rs`.

Open: a business has one channel for all customers at a time, not one for each person.

## Who has paid? (T-WF-962)

"Paid" is known only when the owner marks it. While every run asks, the owner sees the names first; a run that goes by itself would remind somebody who paid yesterday. `who_paid.rs` asks.

| What | How |
|---|---|
| When | On the day of a run about money that would go by itself, from 08:00 or the first look after it |
| The card | "Rent reminders: has one of these paid since yesterday?", with name, amount, due date and one press "Already paid" for each person, and "Nobody else has paid". It counts as a thing that waits |
| The run | At its own time, but never before 10:00 and never less than an hour after the question. Whoever opens Reeve at 08:00 has two hours. The offer, the day and the quit question say 10:00 |
| No answer | It goes as approved. That is what the owner said yes to |
| Off, asleep or paused in the morning | That time does not count: the hour starts again when Reeve is back. When it would end after 19:50, the run asks on a card instead |
| A run on a card | "Already paid" beside each person. The card stays for the others |
| Safe side | `may_go_unasked`: without the question and its hour the run asks. Whoever is marked later, also in the ten minutes or while a message is tried again, gets nothing (`leaving.rs`) |

Marking somebody as paid is no setback for the trust. Two receipts per run, without a name: that the owner was asked, and that they answered.

## The window locks (KEP-34, T-PL-967)

The first half of point 7 above. The program is locked, not the picture: while it is locked every route answers only `locked` (423), before the call is looked at any further. The rule is in one file, `lock.rs`, and the list of routes is `rooms::ROUTES`; a route that is not in it does not exist, and one that is added is locked by itself.

| What | How it is |
|---|---|
| Locked | At every start, and after 15 minutes without a press or a key. The owner may choose 5, 15 or 60 minutes, not "never" |
| Opens | With the owner code, with the same five tries and five minutes as everywhere, counted together |
| Still answered while locked | `GET /lock`, `POST /lock` with `open`, and `POST /pause` with `on`: a pause only makes things safer. Going on after it is locked |
| What `GET /lock` says | The name of the business, "2 things wait for you", running or paused, the language, the minutes. No name of a customer, no amount, no text |
| A press | Every `POST`, and `still_here`, which a screen sends when a key is pressed. What a screen reads by itself does not count |
| Time | The real clock, also with a practice clock. A computer that slept comes back locked, and so does one whose clock was set back by more than a minute |
| Automations | Go on. Nothing new can be approved |
| Inside an open window | As before: own words to a customer, a fact, an address and a waiting card need no code; a new version, "by itself" and going on after a pause do |
| Before the first start | There is no code yet, and nothing to lock |

Examples: `lock.json`, `lock-locked.json`, `lock-open.json`, `lock-now.json`, `lock-minutes.json`, `error-locked.json`. `lock-wrong.json`, `lock-still-here.json`. In `reeve --examples` the lock can be tried with the code 482915.

**A forgotten code.** There is no way back today. Decided (KEP-35): the recovery code of the backup (T-PL-964) opens it and sets a new owner code, and everything earned goes back to asking; that is the one route that will be let through beside these. `LockView.forgotten` says so, for the moment the code is made and under "Forgot your code?".

**On the screens (T-UX-963).** `apps/owner/app/lock.js` draws it, `app.js` holds the state. It is on for every start, also in practice (`start::open_house_at`).

- The page is emptied first and asks the program afterwards, also when the program does not answer: the page counts the time itself. Other tabs are told at once.
- What the owner was typing waits in the memory of that window only, never a code, and is put back in the same field. What the program had written there is not kept.
- A minute before it locks a line says so. A key or a press is told to the program at most twice a minute; what the page reads by itself is not.
- "Lock now" stands on the day beside the pause; 5, 15 or 60 minutes under More, in Lock.

Open: the files can be read on the disk by whoever runs programs as the owner (the second half of point 7, with the keychain). A stopped Reeve writes nothing, so there a new start gives five new tries.

## Without a window (KEP-36, T-PL-968)

The lock screen says that approved work goes on, so closing the window may not end it. `outside.rs` in `reeve-app` says what the icon may show, `bar.rs` of the app draws it.

| What | How |
|---|---|
| Window closed | The page is ended, the program is locked, the icon stays. Without a finished first start the program ends |
| Icon | A number and a menu: how many things wait, Open, Pause everything, Quit. Never a name or an amount |
| Quit, Cmd-Q | Asks in words when something would stand still, else ends at once |
| Shutting down, logging out | Not asked and not held up: the system ends the program without the menu |
| A missed run | Said on the day with the reason, and asked about on a card marked "Late", for seven days and only while its date has not passed. For the page only the last one. What was allowed to go by itself asks too |

Not built, for a decision:

- **Start with the computer.** Off until the owner chooses it. On a Mac 13 or newer the system has a call for it (`SMAppService`); it shows Reeve under Login Items, where the owner can turn it off as well. It needs the binding `objc2-service-management` (about 100 lines of our own), or the crate `auto-launch` with `tauri-plugin-autostart`, which writes a file to `~/Library/LaunchAgents` instead. Neither is on this Mac. The start should be without a window, with the icon only, and locked. It has to wait until the app is signed: an unsigned app is registered by its place and breaks when it is moved.
- **A system notice "2 things wait".** `tauri-plugin-notification`, or `objc2-user-notifications` for the Mac alone. The system asks the owner for permission once. At most one notice an hour and none at night, with the number only, because it stands on the locked screen of the computer. It needs a signed app too.

## Backup and restore (KEP-32, T-PL-964, T-PL-965)

Rows T-PL-964 and T-PL-965, from point 3 of "Before a real customer". This is the design; nothing is built yet. All of it works with no account, no cost and no network: the owner picks a folder, and a cloud folder they already have is just a folder. The shapes will be in `crates/reeve-app/api/`, with examples, before the screens are built.

### What is in the copy, and what is not

One file holds what is needed to go on: `receipts.jsonl` as it is, `state.json` as it was last saved (with its first line), and in practice mode `mock-chat.jsonl`, because that file stands for the outside world. Since INC-11 the files of the book that are on the list in the state come along (`book/<hash>.jsonl`), and nothing else of that folder. Inside is a small manifest: the number of receipts, the last receipt, the SHA-256 of the state, when the copy was taken, the generation (1, 2, 3 ...), and the lineage (a random number made at the first start, so that copies of one Reeve can be told from another).

Not in it: `reeve.lock`, `state.previous.json`, half-written files, and **the recovery code**. The owner code is in the state only as its salted hash, as it is today. The key of the chat (`chat_key`) is in the state, so it is inside the locked file and nowhere else.

The copy is made inside one step of the core, from the same memory that writes the state, so state and receipts are of the same moment. It changes nothing in the workspace except the line "last copy" in the state, which is saved after the file is complete.

### How it is locked

**Write with a public key, read with the code.** Reeve never keeps the code. At the first setup it makes a recovery code, 24 characters of an alphabet without look-alikes in six groups (120 bits from the system's random source), shows it once, and the owner types it back before the first copy is written: that is the one time it is checked. From the code a slow function (scrypt, 2^17, r 8, p 1, about a second on a small laptop) makes a 32-byte seed, and the seed makes an X25519 key pair. Only the **public** key is kept in the state, with the cost and the day it was made. The salt is one fixed name of ours: the code is random, so a salt of its own adds nothing. Every copy is locked to that public key. So the computer can write copies all day and cannot read one; the code can read them, anywhere.

**The format is `age`** (age-encryption.org/v1: X25519, HKDF, ChaCha20-Poly1305 in 64 KiB chunks), used through the `age` crate, which is the reference implementation of a public, reviewed format. We write no cipher and no mode of our own. The version of the format is in the first line of the file, and a developer can open a copy with the `age` tool and the key made from the code even if Reeve is gone. Our own part is the plain list of files and the manifest inside, with `format: 1` in it. A cut file fails the last chunk, a changed byte fails its chunk, and a wrong code gives a key that opens nothing: Reeve says "wrong code" when the header's key does not match, and "damaged" in every other case, and applies nothing in either.

What is readable without the code: the file name (`reeve-backup-2027-01-25-0900-g12-3fa9c1d2.age`: a date, a minute, a number, and the start of the lineage), its size, and that it is an age file. Nothing else: no name, no number, no business name, no owner code.

Needs: the crates `age` (`=0.12.1`, no default features: no plugins, no ssh keys, no armor), `scrypt` and `bech32`, all from the local cache. The yes for them was given (KEP-35). The reference implementation of `age` is in Go and the Rust crate is not yet 1.0, so one small copy made with a known code is kept as a test file (`tests/fixtures/backup-v1.age`) that every later version must still open.

Two notices from `cargo audit` with `age` in the lock, accepted by the orchestrator with these reasons:

- `RUSTSEC-2026-0620` on `curve25519-dalek 4.1.3`: a bug in the AVX-512 backend. That backend is only used with a nightly compiler on a processor that has it; Reeve is built on stable. The advisory also says that the x-only multiplication of `x25519-dalek`, the only part `age` uses here, is not affected. **Look again** when a build uses a nightly compiler or sets that backend, or when an `age` release may use `curve25519-dalek` 5.1.0 or later (then we move, and the kept test copy must still open).
- `basic-toml` is no longer maintained. It reads translation files at build time and never sees a file of an owner.

### Where it may be kept

In a folder the owner chooses, outside the workspace folder (a folder inside it is refused in words). A test file is written and read back when the folder is chosen. Reeve says plainly that a folder on the same disk does not help if the disk is the thing that is lost, and recommends a folder that a cloud service already syncs. Copies are written under a temporary name, synced, renamed, and the folder is synced; only then is "worked" written down. Stale temporary files are removed at the next start. Two computers writing into one folder never overwrite each other: the name holds the generation and the first eight characters of the instance id.

Decided (KEP-35): any folder outside the workspace is allowed, also one that a cloud service syncs, and the screen recommends the cloud folder. A folder on the same disk is allowed, with a plain warning.

### How often, how old copies go, and what the day says

- At least once a day (the first tick after 02:00 WIB), and after anything that matters (a yes, a STOP, a permission, a send) at most once an hour.
- Kept: the last 24 hours as they are, one a day for 14 days, one a week for 8 weeks (there are no monthly copies). Reeve only deletes files that are its own (the name and the first line say so), never the newest, and never goes under three copies. A copy that cannot be taken away stays in the list and goes at the next pass; it never makes the new copy fail.
- The day shows: when the last copy worked; after three days without one, one attention line with the reason in plain words (folder gone, disk full, no right to write) and one press to choose a folder again. A failure never stops the program: Reeve goes on without copies and says so each day.
- Once a month the day asks the owner to type the code, to see that it still opens the newest copy. The program decrypts it in memory only, and says "it opens" or not.

### When the code is lost

Nobody can open the copies: not Reeve, not its makers. The screen says this **before** the first copy, in the same words as at the end, and the owner must type the code back. While the program still runs, "make a new code" makes a new key pair; copies from then on use it, the state keeps the public keys with their dates, and the screen says which copies need which code. If the code and the computer are both lost, the way out is to start again with an empty Reeve: the people can be pasted in again, the history is gone. The owner-code and the recovery code are two different things, and the screen says so.

### Restore (T-PL-965)

As built (PRs #462, #470 and the marker PR). Restore goes into an **empty** folder only: `reeve restore --from <copy file> --into <folder>` (the recovery code is read from the next line, never from the command line; a screen can come later). In this order:

1. **The file is looked at first.** Opened with the code (the slow function runs once); wrong code, damaged, a newer format, no such file and a folder that is not empty each have fixed words, and nothing is written. The manifest has to match the file: the number of receipts and the last receipt are checked after the folder is made, and a copy that opens but does not match itself is refused as damaged.
2. **The folder is made whole or not at all.** Written under a hidden name beside the asked one, every file synced, started once as a Reeve (the receipt chain and the state label are checked by the program's own start), marked as restored, and only then renamed to the asked name. A program that ends at any step leaves no folder with that name; the next try removes the hidden one. Only the three files of a workspace are written, whatever the copy says.
3. **Everything goes back to asking.** `Core::everything_asks_again(now)` (trust.rs, Worker 7) runs inside the same step. A message that waited out its ten minutes in the copy, an answer of the owner included, is asked again too: the old Reeve may have sent it since.
4. **Nothing leaves until the owner has seen.** The restored folder has a hold (`State.restore`, `answered: false`): `work()` starts no run and sends nothing. `GET /restore` is the card: the time of the copy, one line for each message that was due since (who, which automation, when), the list of what cannot be known, and "somebody you removed since then may be here again". `POST /restore` answers once, with the owner code: for each line "it left" (never again) or "it did not" (asks as usual, by the usual rules: a reminder of an earlier day is not sent late); a line that is not answered does not go. The hold is lifted by that answer only.
5. **A STOP and a permission are never lost without a word.** What the copy knows stays in the receipts and the state. For the time after it, every person is marked like words that may mean stop (receipts, KEP-26): nothing goes to them until the owner says, for each or for all (`nobody_stopped`), on the card or on the question that holds everything to that person today; the card reads both. A person who is said to have stopped gets a STOP.
6. **The old one is told.** The restored Reeve adds an epoch (the lineage stays, the epoch goes up by one) and writes `reeve-current` into the folder of the copies: lineage, epoch, time and a code made with the chat key (a Reeve and its copies have it; whoever only has the folder does not). Its copies have names of their own (`-e1-` after the count). Every Reeve with copies looks at the marker about once a minute and at its start. Same lineage, a higher epoch and a right code: it is **retired** for good: it starts nothing, sends nothing, writes no copy, and says "Another Reeve took over on Wednesday 27 January". A Reeve that cannot read the folder for more than a day asks "Is this your only Reeve?" before anything leaves (the copies, T-PL-964).
7. **A first copy that can be restored.** A copy saves the state first, so that a code that was just typed back is in it (the proof found that the first copy was made before that).

### What cannot be known without a server

Said plainly on the restore card and in the doc:

- **Whether the old computer is still running** and has sent something since the copy. Reeve can only list what it was due to send.
- **What customers wrote to the old computer after the copy**: a STOP, "I paid", a complaint. For a real channel the sent list and the received list of the channel are the only truth (the receiver of point 2); until it exists, the owner is asked.
- **Whether the old one will ever see the marker.** It learns only when it can read the backup folder: a laptop in a drawer, started later without the folder, knows nothing. The marker shortens the time to hours when the folder is synced, and cannot make it zero.
- **A copy of the code in somebody else's hands.** The code is the key to everything in the copies.

### Proof (the auditor check)

All in practice mode, with a fake clock, invented names and the mock chat. Where each is proven:

1. **A busy month with the old Reeve running** (`tests/restore_marker.rs`): copies put back at 1 minute, 1 hour, 1 day, 4 days, 1 week and 4 weeks, with the old Reeve running and the owner saying yes to every reminder; the owner answers the card honestly. Nothing leaves from the restored one before the answer; nobody gets the same message twice; the old one is retired within its next look. A STOP in the copy still stops; a person who may have written one gets nothing until it is said (`tests/restore.rs`).
2. **The file** (`tests/restore.rs`, `tests/backup_file.rs`): cut and changed at many offsets, a wrong code, a code with one character changed, a copy that does not match its own manifest, no file, a folder that is not empty: each refused, nothing written. The fixture `tests/fixtures/backup-v1.age` (a known code) opens in every later version.
3. **The disk** (`tests/backup_copies.rs`): full, no right, folder gone, folder replaced, and a disk that keeps other bytes than written, at each write step: the old copies stay, "last worked" does not move, the reason is a fixed word.
4. **The program ends at every step** (`tests/backup_copies.rs`, `tests/restore.rs`): of a copy and of a restore: the old set, or the old set and the new one, never half a file with our name; a restore has all of its folder or none.
5. **The bytes** (`tests/backup_copies.rs`): the copy, the folder of copies and the workspace searched for every invented name, the amount, the business name, the owner code and the recovery code.
6. **The old folder started later** (`tests/restore_marker.rs`): with the marker it is retired at its first look; without the folder it asks before it sends (`tests/backup_copies.rs`). A marker that is not right (another key, another lineage, the same or an older epoch, a changed time, words, too long) retires nobody.
7. **What the state holds comes back unchanged** (`tests/restore.rs`): bills, pay, people, lists, facts, answers, chat key, setup (and `hand`, when it has data).

### Routes and shapes

Frozen in `crates/reeve-app/api/*.json`: `GET /backup` and `POST /backup` (one thing at a time: `folder`, `make_code`, `typed_back`, `now`, `later`, `only_reeve`, `check_code`, `new_code` with the owner code; the answer shows the recovery code once), `POST /recover` (the recovery code and a new owner code; it works while Reeve is locked and leaves it locked), `GET /restore` and `POST /restore` (the card and its answers). A failure is a fixed word (`folder_gone`, `disk_full`, `no_right`, `other` for a copy; `wrong_code`, `damaged`, `too_new`, `not_empty`, `missing` for a restore), never a text of the owner.

### Decided here, and how to undo it

- Public-key writing with the code kept nowhere, instead of a password the program keeps: undo by keeping a password in the keychain (point 7), which makes a stolen laptop open its own copies.
- `age` as the format: undo by writing a second reader; the manifest inside is ours and does not change.
- Hourly copies after anything that matters: one line of the schedule.

## The channel by hand (KEP-39, T-CN-980)

A business with no account, no cost and no outside service can still use Reeve for messages: Reeve prepares the text, the owner presses one button, WhatsApp opens on her own phone or computer with the text in it, and she sends it herself. Then she tells Reeve what happened. Reeve cannot see whether it was sent or whether it arrived, and never says so.

| What | How |
|---|---|
| The channel | `by-hand`. It is a channel as `T-WF-961` has it: choosing it zeroes the trust counts and everything asks. It never goes by itself, however many clean runs there are, and earns no trust for another channel |
| After the yes | Each message that the yes covers, and that is due and still true, becomes one **hand message** with one button "Open WhatsApp". The message leaves the outbox with the reason `by_hand`; no connector is called and no "sent" receipt is written |
| When it is not true any more | It is closed with the reason in words ("Sari has paid"), and is not prepared again by itself. Changed words, and a text whose day is over, need a new yes, and are asked only when the old text is surely not out. One that was opened stays "not known": the owner still reads that it may be out |
| Who gets a button | Only a person with a valid number, a written permission, no STOP (also on another entry with the same number) and only in the allowed hours, while nothing is paused. Whoever does not qualify has no button and the reason in words. The same question as for the outbox (`leaving.rs`) is asked again when the button is pressed |
| The link | `https://wa.me/<digits>?text=<text, percent-encoded>`, made only when the button is pressed, from the exact approved text. Text that would not fit a link (starting value: 1.500 characters after encoding, [AWAITING DATA: tune on what WhatsApp accepts]) is refused when the plan is drafted, never cut |
| The link holds a name and a number | It is in the answer to the press and nowhere else: not in a log, a receipt, an error, the state or a file name. A restart does not bring it back |
| Practice mode | Nothing opens outside. The button shows a practice page with the text, to whom and the words "Practice: nothing was opened". A real link exists only in business mode |
| After the press | The message is `opened`. Reeve asks "Did you send it?" with three answers: sent, not sent, later. No answer is **not known**, never "sent": it stays on the list, and nothing is resent by itself. A second press warns "You opened this on <day>. It may be out already." and needs a second yes. "Sent" and "came in" are facts of a day: another press adds to them and clears nothing |
| Receipts | `hand_opened`, `hand_closed` and one of `hand_said_sent`, `hand_said_not_sent`, `hand_said_later`: the code of the message and a hash, no name, no number, no text. Words: "You said you sent it", never "Reeve sent" or "arrived" |
| A reminder about money | The chain works: who owes, "who has paid?", the text, by hand, some days later "Has it come in?" for each person who was sent a message, once more with a new yes, and a list "still open" with the sum and what came in within 14 days of the message |
| Not covered | Whether a message arrived. Whether the person read it. Anything by itself. A second channel at the same time |

Shapes: `crates/reeve-app/api/hand*.json`. Rows: T-CN-980, T-UX-980, T-VF-980 in the [INC-4R backlog](INC-4R-backlog.md).

## Erase one customer (KEP-36, T-PL-969)

One button on a person shows what goes, what stays and what the copies do, and erases them for good after the owner code. This is for the person who asks, and for the owner who wants somebody gone. It is not the removal from the list (that one keeps the name, so that a code is never given twice and old receipts read well).

### Where a person is today

| Where | What of the person | What erase does |
|---|---|---|
| `state.json` `people` and `gone` | name, phone, email, the addresses they had (`was`), the words of how they agreed, due day, amount, paid days | The entry stays as an empty **tombstone** (`erased: true`): the code (`K07`) is the name. The money facts (due day, amount, paid days) stay, because the month page and the books count them; so do the keyed codes of a STOP (below). A code is never given twice. |
| `state.json` `work` (waiting messages, open cards, customers' questions, stop words) | the text of what waits for them, what they wrote | Taken back and ended ("erased at your request", receipt `off_list`), their open questions closed with their receipt, their "did they ask us to stop?" question answered as a stop; then the questions made from their lines and the stop words are removed from the desks. Nothing leaves. |
| `state.json` automations (`told`, `owed`, `fresh`, the people of a version) | their code, in lists | Left as they are: only the code is in them. |
| `state.json` `promises` | amounts, their code | **Blocks** the erase while something from them has not come in (the same rule as taking them off the list). |
| `state.json` `answers` (saved answers) | the question as they wrote it | An answer made from their question is found by the code in `asked_by`: when they were the only ones who asked it, it goes; when others asked it too, it stays. The owner's own words in an answer are the owner's and stay. |
| `state.json` `hand`, `greeted`, `restore` | a text with their name, the address that got the first words | Hand messages that still wait are taken back; what the owner said she sent stays as a fact about money, without its text, its number and its line about STOP. Their addresses leave `greeted`. `restore` holds only codes. |
| `state.json` `presses` (the last presses with their answers) | their name in an answer | All of them are emptied. |
| what others wrote that names them (their lines in the chat, their questions, the words of a stop question, the practice mail to others, `agreed.words` of others) | their full name, number or email | The full name, the number (in any way of writing it) and the email become `[dihapus]`, as whole words. The name of somebody whose name holds theirs ("Sari Contoh Dua") is not touched. The keywords made from the changed words are dropped. |
| a text that waits to leave for somebody else and names them (a message in its ten minutes, a card that waits for a yes, a text by hand, mail in its ten minutes) | their name | **Never edited.** It is closed as changed (the receipt says so) and made again from the lists of now, or the customer's question is asked again without the words that named them. |
| Reeve's own lines and the owner's words (the lines of the day, closed questions, notes, a telling, a promise's words, a month line) | their name in a sentence | Reeve's own lines name them by their code afterwards; the owner's words have `[dihapus]`. Only these fields are changed, never a field name, a code or a value of the program. Anything else that holds the name (a bill, a list, the approved words of an automation) is not changed; the search at the end says so. |
| `mock-chat.jsonl` | what they wrote and what was written to them | Each of their lines keeps its place (the numbers of the lines are used), its time, its side and its id, and loses its text. The file is written beside the old one and takes its name when whole. |
| `practice-mail.jsonl` | the address, subject and text of mail to them | Mail to them is emptied (the address becomes their code); mail to others loses only their name, number and email. |
| `receipts.jsonl` | their code, action words, hashes. **No name, no number** (the scanner refuses them) | Stays as it is: it is the proof, and its chain cannot be changed. One receipt is added: `person_erased`, with their code and a count. |
| `state.previous.json` | the state before the last save | Replaced by the next save, which is the finishing step (below). Until then it holds the state before the erase. |
| the locked copies | everything above, as it was on the day of the copy | Cannot be changed (the computer cannot open them). See "The copies". |

### What stays, and why

- **The receipts**: that something was asked, approved and sent to `K07` on a day. No name. The owner needs them as proof, and a person cannot be found from a code once the tombstone is empty.
- **A STOP**: nobody writes to them again. For each address they had (phone, email, and the addresses in `was`) Reeve keeps one code in `keys` on the tombstone. The code is slow on purpose (`erase_codes.rs`): the fast code `HMAC-SHA256(chat_key, "address\n" + normalised address)` is put through scrypt (2^15, 8, 2: 32 MB and about 80 ms on a laptop of today) with a salt made from the chat key, and kept as `s1:` and 64 hex. The chat key lies beside the codes, so a fast code could be tried for every Indonesian mobile number in about two hours on one core; with the slow code the files tell one single number at a time (80 ms for each) and not all of them. The slow code is made from the fast one, not from the number, so an older entry (the fast code only) is changed at the next start without knowing the number, also in `reeve-erased`. The slow code of a live address is worked out only when at least one erased STOP is on the list, kept in memory for the run (never written), and warmed beside the window in a thread of its own; a call that needs one before it is warmed works it out then. `same_person` compares these codes, so a new person with the same address is a stopped one from the start. Only a person who had stopped, or whose words may have meant stop, leaves a code; for anybody else nothing is kept.
- Saved answers that were not made from their words, the business's facts, bills and pay.

### The copies

A copy is locked to a key whose code is not on the computer, so it cannot be changed. Two things make erase real anyway:

1. **They leave the copies by age.** Copies are kept 24 hours, 14 days and 8 weeks and no longer (KEP-35): the last copy that holds the person is gone at most 56 days after the erase. The screen says exactly that.
2. **A restore does not bring them back.** When Reeve erases somebody it writes their code into `reeve-erased` in the folder of the copies (`erase_copies.rs`): per person the code, when, the keyed codes of their addresses if they had stopped, and a code made with the chat key (as for `reeve-current`), so that a file somebody else wrote erases nobody. It never holds a name, a number or an address. `reeve restore` reads it from the folder of the copy file; for every valid entry written after the copy was made and about somebody who is in the copy, the person is erased again with the same engine, in the hidden folder before the card is shown, and if they had stopped a STOP is written into the restored receipts. The card says "2 people you erased since then are erased again" (`erased_again`). If the file is not at hand (the file was moved alone, the folder is gone) the card says so in `removed_again`: somebody removed or erased since then may be here again, and nothing is hidden. If the folder cannot be written when somebody is erased, the owner is told at once and the note is kept in the state (`erased_note`) and written as soon as the folder is there again.

### The erase looks for itself

`erase_files.rs` is the one list of the files of the workspace folder (`state.json`, `state.previous.json`, `state.next`, `receipts.jsonl`, `mock-chat.jsonl`, `mock-page.jsonl`, `practice-mail.jsonl`, `reeve.lock`), with what each is called for the owner. `tests/erase.rs` fails when the program writes a file that is not on the list: a new file has to be put there, and so is looked at by the erase. When the erase is done it searches these files (the values of the JSON, not the names of the fields) for the full name, the number in any way of writing it, the email and every ten words of what they wrote; their own lines in the chat must be empty, and what others wrote is looked at for the name, the number and the email only. It says "all is gone" only when nothing is found. When something is found it runs the cleaning once more, and if it is still there it says which kind of file holds it ("mostly erased ... still in: your records") and keeps a note on the desk until the owner has looked. A name that stands alone in a record that the erase does not change (a bill, a list) is found this way.

### One step that survives a stop

The erase is **one saved step** (`change`): the tombstone, the desks, the lists and the pending mark `erasing: [K07]` are written together. The lines of the chat (and, with the copies, `reeve-erased`) come after it and are idempotent: at each tick (the first one is about a second after a start) whatever `erasing` still names is finished and then cleared, and the finishing save also replaces `state.previous.json`. A program that ends at any point is finished at its next start; until then the chat file and `state.previous.json` still hold them, and the state does not. A search of every file for the name, the number and ten words of the chat finds nothing after the step is finished, also after a restart.

### Words and shapes

- `GET /erase/{alias}` is the card: who, what goes (a list of "label: how many"), what stays, what the copies do (the 56 days, and the restore), whether it is blocked (money that has not come in), and that the owner code is needed.
- `POST /erase/{alias}` with the owner code erases. The answer says what was done.
- Both are in `ROUTES`: locked while Reeve is locked. The code is checked like every other (five tries).
- Proof (the auditor check): search every file of the workspace for the name, the number, the email and ten words of their chat, after the step, after a restart, after a restore from a copy that held them (the folder of the copies has `reeve-erased`), and after a copy of the state in memory; a STOP that was there stays and is applied to a new person with the same number; a program that ends at every step.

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
