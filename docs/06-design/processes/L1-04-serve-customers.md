# BP-4 Serve customers (levels 3 and 4)

Customers get help, keep their bookings and feel looked after. This file declares the level 3 and level 4 processes under each level 2 of BP-4. Every reply that leaves the business passes the Validator and the outbox, and anything about money waits for the owner.

Columns: SH is who is involved ([stakeholders.md](../stakeholders.md)); F is the features that serve the step ([features/README.md](../features/README.md)). A decision message is a quoted name in the P2 format ([principles.md](../principles.md)); "none" means no owner decision is needed. Back to the level 1 and 2 index: [README.md](README.md).


## BP-4.1 Answer questions

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-4.1.1 | Answer a common question | SH-03, SH-07 | A customer asks about price, hours, stock or location | The customer gets a correct answer in their language within a minute | F-DP-04, F-AG-06 | WhatsApp, Telegram | none |
| BP-4.1.1.1 | Match the question to what the business has written down | SH-07 | A new customer message arrives | The agent finds the matching fact in the business memory, or notes that none exists | F-AG-06, F-DP-04 | none | none |
| BP-4.1.1.2 | Draft the reply and check prices and dates | SH-07, SH-06 | A matching fact was found | The Validator checks every price, date and name in the draft against the records before it is sent | F-VF-02, F-VF-07 | WhatsApp, Telegram | none |
| BP-4.1.1.3 | Send the reply through the outbox | SH-07, SH-03 | The draft passed the Validator | The reply goes out on an approved channel once, with an undo window for sensitive replies | F-CT-03, F-DP-04 | WhatsApp, Telegram | none |
| BP-4.1.2 | Pass an unusual question to a person | SH-07, SH-01, SH-02 | No fact matches, or the agent is unsure | The question reaches the right person with the customer's history, and the customer is told someone will reply | F-DP-04, F-CT-07, F-DC-01 | WhatsApp, Telegram | "Who should answer this customer?" |
| BP-4.1.2.1 | Tell the customer a person will answer | SH-07, SH-03 | The agent decides it cannot answer | The customer gets a short honest holding message with an expected time | F-DP-04, F-VF-02 | WhatsApp, Telegram | none |
| BP-4.1.2.2 | Ask the owner or staff to take it | SH-07, SH-01, SH-02 | The holding message was sent | The owner sees the question, the customer's history and two suggested answers, and picks one or writes their own | F-DC-01, F-DC-02, F-CT-07 | WhatsApp, Telegram | "Choose how to answer this customer" |
| BP-4.1.2.3 | Save the final answer as a new fact | SH-07, SH-01 | A person answered | With the owner's consent the answer is added to the business memory so the next customer gets it instantly | F-AG-06, F-DP-04 | none | "Remember this answer for next time?" |
| BP-4.1.3 | Keep the answers up to date | SH-01, SH-07 | A price, hour or policy changes | Old answers are replaced everywhere they were used, and wrong ones are never sent again | F-AG-06, F-DP-04 | Google Sheets, CSV upload | "Update the old answers to the new price?" |
| BP-4.1.3.1 | Find answers that use the changed fact | SH-07 | The owner edits a price, hour or policy | Every saved answer and open draft that mentions it is listed | F-AG-06, F-WF-05 | none | none |
| BP-4.1.3.2 | Replace or retire the old answers | SH-07, SH-01 | The list is ready | The owner approves the new wording once and the old answers are retired | F-AG-06, F-CT-01 | none | "Update the old answers to the new price?" |

## BP-4.2 Handle complaints

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-4.2.1 | Receive and acknowledge a complaint | SH-03, SH-07 | A customer says something went wrong, by message, review or call note | The customer is thanked and told what happens next within minutes | F-DP-04, F-CN-02 | WhatsApp, Telegram, Gmail | none |
| BP-4.2.1.1 | Recognise that a message is a complaint | SH-07 | A message arrives with anger, a refund request or a safety word | It is marked urgent and kept away from normal auto-replies | F-DP-04, F-AG-04 | none | none |
| BP-4.2.1.2 | Send a calm acknowledgement | SH-07, SH-03 | The complaint was marked | The customer gets a short, polite message that promises no remedy yet | F-VF-02, F-CT-03 | WhatsApp, Telegram, Gmail | none |
| BP-4.2.1.3 | Open a case with the facts so far | SH-07 | The acknowledgement was sent | One case holds the message, the order or booking, and past contact | F-DP-04, F-WF-08 | Google Sheets | none |
| BP-4.2.2 | Find the cause and propose a remedy | SH-07, SH-01 | A case is open | The owner sees what happened and two or three remedies with their cost | F-DP-04, F-DC-01, F-CT-07 | Google Sheets, Stripe, Xendit | "Choose a remedy for this complaint" |
| BP-4.2.2.1 | Collect the records that explain the problem | SH-07 | A case is open | Order, payment, delivery and chat records for the case are gathered in one place | F-DP-04, F-AG-08 | Google Sheets, accounting app | none |
| BP-4.2.2.2 | Write the options in plain words | SH-07 | The records are collected | The owner reads cause, options, cost and recommendation on one card | F-DC-01, F-DC-03 | none | "Choose a remedy for this complaint" |
| BP-4.2.2.3 | Hold any refund above the owner's limit | SH-07, SH-01 | A remedy involves money | A refund over the spending cap waits for the owner and never goes out alone | F-CT-05, F-CT-02 | Stripe, Xendit | "Approve this refund?" |
| BP-4.2.3 | Close the case and learn from it | SH-07, SH-01 | The remedy was done | The customer is told the result, and a repeated cause becomes a new check | F-DP-04, F-VF-06, F-DP-12 | WhatsApp, Telegram | "Add a check so this does not repeat?" |
| BP-4.2.3.1 | Tell the customer the outcome | SH-07, SH-03 | The remedy was carried out | The customer gets a Validator-checked message about what was done | F-VF-02, F-CT-03 | WhatsApp, Telegram, Gmail | none |
| BP-4.2.3.2 | Record the cause and the fix | SH-07, SH-06 | The case closes | The cause is saved so the Auditor can plant it as a test later | F-VF-06, F-DP-06 | none | none |

## BP-4.3 Manage bookings and appointments

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-4.3.1 | Take a booking | SH-03, SH-07 | A customer asks for a time, a room, a table or a class seat | A confirmed booking appears in the calendar and the customer gets a confirmation | F-CN-15, F-CN-03 | Google Calendar, WhatsApp, a booking form | none |
| BP-4.3.1.1 | Offer free times | SH-07, SH-03 | A customer asks for availability | Only times that are really free are shown | F-CN-15, F-CN-03 | Google Calendar | none |
| BP-4.3.1.2 | Record the booking once | SH-07 | The customer picks a time | One booking is saved and a double booking is refused | F-CN-15, F-WF-06 | Google Calendar, Google Sheets | none |
| BP-4.3.1.3 | Confirm to the customer | SH-07, SH-03 | The booking is saved | The customer gets the time, place and cancel rule | F-VF-02, F-CT-03 | WhatsApp, Telegram, Gmail | none |
| BP-4.3.2 | Change or cancel a booking | SH-03, SH-02 | A customer asks to move or cancel | The calendar, staff and any deposit are updated together | F-CN-15, F-CN-05 | Google Calendar, WhatsApp | "Refund this deposit?" |
| BP-4.3.2.1 | Apply the cancel rule | SH-07 | A cancel request arrives | The agent checks the notice time and says whether a fee or deposit rule applies | F-CN-15, F-DP-02 | none | none |
| BP-4.3.2.2 | Release or move the slot | SH-07 | The change is accepted | The old slot opens for others and the new one is held | F-CN-15, F-CN-03 | Google Calendar | none |
| BP-4.3.2.3 | Ask the owner about a deposit exception | SH-07, SH-01 | The rule would charge a loyal or distressed customer | The owner decides to keep or return the deposit | F-DC-01, F-CT-05 | Stripe, Xendit | "Refund this deposit?" |
| BP-4.3.3 | Remind and follow up | SH-07, SH-03 | A booking is one day away, or a customer did not come | Fewer missed appointments and an easy way to rebook | F-CN-15, F-WF-03 | WhatsApp, Telegram, Google Calendar | "Approve this reminder text" |
| BP-4.3.3.1 | Send the reminder | SH-07 | One day before the booking | The customer is reminded once with a reply option to confirm or cancel | F-WF-03, F-CT-03 | WhatsApp, Telegram | "Approve this reminder text" |
| BP-4.3.3.2 | Offer a new time after a no-show | SH-07, SH-03 | The customer did not come | A gentle message offers rebooking and never scolds | F-DP-04, F-VF-02 | WhatsApp, Telegram | none |

## BP-4.4 Gather feedback and reviews

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-4.4.1 | Ask for feedback | SH-03, SH-07 | A service, order or stay has just finished | A short question reaches the customer at a good time | F-DP-04, F-WF-03 | WhatsApp, Telegram, Gmail, a form | "Approve this feedback request" |
| BP-4.4.1.1 | Pick who to ask and when | SH-07 | A job closes | Customers already asked recently or in dispute are skipped | F-DP-04, F-WF-04 | Google Sheets | none |
| BP-4.4.1.2 | Send one short question | SH-07, SH-03 | The customer was selected | The customer gets one question and a way to answer in a single tap | F-CT-03, F-VF-02 | WhatsApp, Telegram, Gmail | "Approve this feedback request" |
| BP-4.4.2 | Summarise what customers say | SH-07, SH-01 | Enough answers have arrived or a week has passed | The owner reads a plain summary of praise, problems and trends | F-DP-12, F-DP-07 | Google Sheets | none |
| BP-4.4.2.1 | Group answers by topic | SH-07 | New answers exist | Answers are sorted into themes such as price, speed and cleanliness | F-DP-12, F-AG-04 | Google Sheets | none |
| BP-4.4.2.2 | Add the summary to the weekly review | SH-07, SH-01 | Themes are ready | The owner sees the three most important themes with examples that hide personal details | F-DP-07, F-VF-07 | none | none |
| BP-4.4.3 | Reply to public reviews | SH-01, SH-07, SH-03 | A new review appears on a map or marketplace page | A reply is drafted for the owner to approve before it is posted | F-CN-06, F-DP-03, F-CT-01 | A maps listing, a marketplace page | "Approve this review reply" |
| BP-4.4.3.1 | Draft a calm reply | SH-07 | A review arrives | The draft thanks the customer and never argues | F-DP-04, F-VF-02 | A maps listing, a marketplace page | none |
| BP-4.4.3.2 | Hold the reply until the owner approves | SH-01, SH-07 | The draft is ready | Nothing is posted until the owner approves the exact words | F-CT-01, F-CT-03 | A maps listing, a marketplace page | "Approve this review reply" |

## BP-4.5 Look after regular customers

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-4.5.1 | Send regular notices | SH-07, SH-03 | A fixed date, such as monthly rent, a class start or a subscription renewal | Regular customers get clear notices without the owner writing each one | F-DP-02, F-DP-04, F-CN-02 | WhatsApp, Telegram, Google Sheets | "Approve this notice template" |
| BP-4.5.1.1 | Build the list for this period | SH-07 | The notice date nears | The agent lists who gets the notice from the customer records | F-DP-02, F-DP-01 | Google Sheets, CSV upload | none |
| BP-4.5.1.2 | Check each notice against the records | SH-07, SH-06 | The list is ready | Names, amounts and dates in every notice are checked by the Validator | F-VF-02, F-VF-07 | none | none |
| BP-4.5.1.3 | Send the notices | SH-07, SH-03 | All notices passed | Each customer gets one notice and the outbox records it | F-CT-03, F-VF-03 | WhatsApp, Telegram | none |
| BP-4.5.2 | Handle a request from a regular customer | SH-03, SH-07, SH-02 | A tenant, member or subscriber asks for a repair, a change or a pause | The request is logged, assigned and followed until done | F-DP-04, F-CN-16, F-DP-05 | WhatsApp, Telegram, a task tool | "Who should handle this request?" |
| BP-4.5.2.1 | Log the request with a photo or note | SH-07 | A customer sends a request | One request is created with the place, the issue and the customer | F-DP-04, F-WF-03 | WhatsApp, Telegram | none |
| BP-4.5.2.2 | Assign it to staff or a supplier | SH-07, SH-02, SH-04 | The request is logged | The right person is told, with the customer's contact kept private until needed | F-CN-16, F-VF-07 | WhatsApp, a task tool | "Who should handle this request?" |
| BP-4.5.2.3 | Tell the customer when it is done | SH-07, SH-03 | Staff mark it done | The customer confirms or reopens it | F-DP-04, F-CT-03 | WhatsApp, Telegram | none |
| BP-4.5.3 | Handle a customer who leaves or pauses | SH-03, SH-01 | A customer gives notice or stops paying and replying | Final bills, deposits and goodbyes are handled in a fair order | F-DP-02, F-DP-04, F-CN-05 | WhatsApp, Stripe, Xendit | "Return this deposit, in full or part?" |
| BP-4.5.3.1 | Prepare the final statement | SH-07 | Notice was received | A final bill and deposit calculation is drafted from the records | F-DP-02, F-VF-02 | Google Sheets, accounting app | none |
| BP-4.5.3.2 | Ask the owner to approve the deposit return | SH-07, SH-01 | The statement is ready | The owner approves, adjusts or disputes the return | F-DC-01, F-CT-05 | Stripe, Xendit | "Return this deposit, in full or part?" |

## BP-4.6 Call someone

Reeve prepares and the owner dials. Nothing is recorded.

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-4.6.1 | Prepare the call | SH-07, SH-01 | Two texts had no answer, or the owner wants to call | Whom, why, two sentences and the figure that matters | F-CN-25 | the owner's phone | "Rina has not answered two texts. Call her?" |
| BP-4.6.1.1 | Choose who is worth a call | SH-07 | Each morning | A short list; nobody who said "do not call" and nobody in quiet hours | F-CN-25, F-DC-06 | none | none |
| BP-4.6.1.2 | Write what to say | SH-07 | A person is on the list | Two sentences without blame, with the open amount and the last promise | F-CN-25, F-VF-02 | none | none |
| BP-4.6.2 | Write down what came of it | SH-01, SH-07 | The call ended | A promised day, "disputed", "no answer" or "do not call again" | F-CN-25 | none | "What came of it?" |
| BP-4.6.2.1 | Carry the result to where it belongs | SH-07 | The owner pressed a result | The promise in the money list, or the state of a supplier order, is changed | F-DP-14, F-CN-25 | none | none |
| BP-4.6.2.2 | Ask once when nothing was pressed | SH-07 | The evening of that day | "Not known" stays until the owner says it | F-CN-25, F-DC-04 | none | "Did you reach Rina?" |
