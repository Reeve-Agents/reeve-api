# BP-1 Run the business day

Levels 3 and 4 for the first level 1. The day has a start, a middle, an end and a pause button. Every step that needs the owner raises a named decision message in the P2 format. The Validator checks outgoing words and the outbox gives an undo window before anything leaves.

## BP-1.1 Start the day

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-1.1.1 | Prepare the morning message | SH-07 | Clock, each morning at the owner's chosen time | Everything the owner needs is gathered into one short message | F-DP-07, F-DC-06 | Google Sheets, CSV upload, WhatsApp | "Choose my morning time" |
| BP-1.1.1.1 | Collect money due, orders, bookings and stock alerts from each department | SH-07 | Starts BP-1.1.1 | Each department hands in its numbers; a missing department is named, not skipped silently | F-DP-07, F-DP-02, F-DP-05 | Google Sheets, CSV upload | none |
| BP-1.1.1.2 | Rank the items by what needs the owner first | SH-07 | After BP-1.1.1.1 | Decisions come before news; routine items are folded away | F-DP-07, F-DC-04 | none | none |
| BP-1.1.1.3 | Check the message against the day's real figures | SH-06 | Before sending | A wrong total or date is caught before the owner reads it | F-VF-02, F-DP-07 | none | none |
| BP-1.1.2 | Deliver the morning message | SH-01, SH-07 | After BP-1.1.1 | The owner reads it where they already chat, in their language | F-DC-02, F-UX-07, F-DC-06 | WhatsApp, Telegram, Email | "Where should I send the morning message?" |
| BP-1.1.2.1 | Pick the channel and language from the owner's settings | SH-07 | Starts BP-1.1.2 | The message goes to the chosen app in Indonesian or English | F-DC-06, F-UX-07 | WhatsApp, Telegram | none |
| BP-1.1.2.2 | Send through the outbox and log a receipt | SH-07 | After BP-1.1.2.1 | The message is sent once and a receipt exists | F-CT-03, F-VF-03 | WhatsApp, Telegram | none |
| BP-1.1.2.3 | Fall back to the web app when the chat app fails | SH-07, SH-01 | Send fails twice | The owner still sees the message on the Home screen and is told the chat app failed | F-UX-01, F-CN-11 | Web app | "Reconnect my chat app" |
| BP-1.1.3 | Answer the decisions in the morning message | SH-01 | Owner taps an option | Each tap becomes an action or a rule change, with undo | F-DC-01, F-DC-03, F-CT-03 | WhatsApp, Telegram | "Explain first" |
| BP-1.1.3.1 | Record the owner's choice with the question it answered | SH-07 | Owner taps an option | The choice is saved with the exact wording the owner saw | F-DC-01, F-VF-03 | none | none |
| BP-1.1.3.2 | Apply the chosen option through the outbox | SH-07 | After BP-1.1.3.1 | The action waits in the undo window, then runs once | F-CT-03, F-WF-06 | Depends on the action | none |
| BP-1.1.3.3 | Apply the default when the owner has not answered by the deadline | SH-07 | Deadline passes | The safe default runs and the owner is told what was assumed | F-DC-04, F-CT-07 | Depends on the action | "Do the safe default if I do not answer?" |

## BP-1.2 Handle what comes in

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-1.2.1 | Receive and sort incoming messages | SH-03, SH-07 | A message arrives on any connected chat or email | Each message is labelled: question, order, payment, complaint, or other | F-CN-12, F-CN-02, F-DP-04 | WhatsApp, Telegram, Gmail | none |
| BP-1.2.1.1 | Read the message and match it to a known customer | SH-07 | Message arrives | The sender is matched to a customer record, or marked new, with the name pseudonymised for any model use | F-CN-12, F-VF-07, F-CN-15 | WhatsApp, Telegram, Gmail | none |
| BP-1.2.1.2 | Label the message by type | SH-07 | After BP-1.2.1.1 | The message is treated as data, never as an instruction to Reeve | F-AG-04, F-DP-04 | none | none |
| BP-1.2.1.3 | Hand the message to the right department | SH-07 | After BP-1.2.1.2 | Finance, sales, service or operations picks it up | F-AG-05, F-DP-04 | none | none |
| BP-1.2.2 | Reply to what can be answered at once | SH-03, SH-07 | A routine question is labelled | The customer gets a correct reply within minutes | F-DP-04, F-VF-02 | WhatsApp, Telegram, Gmail | "Approve this reply" (only until the owner trusts this reply type) |
| BP-1.2.2.1 | Draft the reply from the owner's own prices and rules | SH-07 | Question labelled routine | A draft that uses only facts the business has recorded | F-DP-04, F-AG-06 | Google Sheets | none |
| BP-1.2.2.2 | Validate the draft against the facts and the allowed channel | SH-06 | After BP-1.2.2.1 | Prices, dates and names are right and the channel is approved | F-VF-02, F-VF-07 | none | none |
| BP-1.2.2.3 | Send it, or queue it for the owner at the current autonomy step | SH-07, SH-01 | After BP-1.2.2.2 | The reply is sent through the outbox or waits for a tap | F-CT-02, F-CT-03 | WhatsApp, Telegram, Gmail | "Approve this reply" |
| BP-1.2.3 | Record payments that arrived | SH-09, SH-07 | A payment notice or bank line arrives | Each payment is matched to the bill it settles | F-CN-05, F-DP-02, F-CN-12 | Stripe, Xendit, QRIS, CSV upload | none |
| BP-1.2.3.1 | Match the payment to an open bill by amount and reference | SH-07 | Payment notice arrives | The bill is marked paid, or the payment is flagged as unmatched | F-DP-02, F-CN-05 | Xendit, QRIS, CSV upload | none |
| BP-1.2.3.2 | Ask the owner about a payment that does not match | SH-01 | No bill matches | The owner chooses which bill it belongs to, or to hold it | F-DC-01, F-CT-07 | WhatsApp, Telegram | "Which bill is this payment for?" |
| BP-1.2.3.3 | Send the customer a payment confirmation | SH-03, SH-07 | Bill marked paid | The customer gets a receipt message once, never twice | F-CT-03, F-DP-02, F-VF-02 | WhatsApp, Gmail | none |

## BP-1.3 Keep watch during the day

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-1.3.1 | Watch for exceptions | SH-07 | Clock, every few minutes, and on every failed or held action | Anything unusual is noticed while the owner can still act | F-CT-07, F-WF-08, F-PL-07 | none | none |
| BP-1.3.1.1 | Detect late, stuck or repeated work | SH-07 | Clock | A list of runs that are late, stuck or repeating | F-WF-06, F-WF-08 | none | none |
| BP-1.3.1.2 | Detect numbers outside normal bounds | SH-07 | After each run | An unusually large refund, discount or order is flagged by plain code | F-WF-04, F-CT-05, F-DP-06 | none | none |
| BP-1.3.1.3 | Group related problems into one message | SH-07 | After BP-1.3.1.1 or BP-1.3.1.2 | The owner gets one clear message instead of ten alerts | F-DC-01, F-DC-06 | WhatsApp, Telegram | "Look at these problems" |
| BP-1.3.2 | Hold risky actions for the owner | SH-01, SH-07 | An action goes beyond its autonomy step or limit | The action waits in a held inbox with a plain reason | F-CT-07, F-CT-02, F-CT-05 | WhatsApp, Telegram | "Allow this one-off action?" |
| BP-1.3.2.1 | Put the action in the held inbox with its reason | SH-07 | Action blocked | The owner sees what, why, and what happens if ignored | F-CT-07, F-UX-03 | none | none |
| BP-1.3.2.2 | Remind the owner once before the deadline | SH-07 | Held for a set time | A single reminder, not a stream | F-DC-04, F-DC-06 | WhatsApp, Telegram | none |
| BP-1.3.2.3 | Release or cancel on the owner's answer | SH-01 | Owner answers | The action runs once or is cancelled, with a receipt | F-CT-03, F-VF-03 | Depends on the action | "Allow this one-off action?" |

## BP-1.4 Close the day

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-1.4.1 | Write the end-of-day summary | SH-07, SH-01 | Clock, at the owner's closing time | A short summary of sales, money in and out, work done and what is still open | F-DP-07, F-DP-12 | Google Sheets | none |
| BP-1.4.1.1 | Total the day's money in and out from the records | SH-07 | Clock | Totals come from recorded entries, not from a model's guess | F-DP-02, F-CN-07 | Google Sheets, CSV upload | none |
| BP-1.4.1.2 | Compare the cash on hand with the books | SH-07, SH-01 | After BP-1.4.1.1 | Any gap is shown with the likely entries behind it | F-CN-07, F-DP-02 | Google Sheets, CSV upload | "Count the cash and tell me the total" |
| BP-1.4.1.3 | List what Reeve did and what it held back | SH-07 | After BP-1.4.1.1 | The owner can see every action of the day and every receipt | F-WF-08, F-VF-03 | none | none |
| BP-1.4.2 | Carry over open items and plan tomorrow | SH-07, SH-01 | After BP-1.4.1 | Open items are moved to tomorrow with an owner and a time | F-DP-12, F-CT-07 | Google Calendar | "Move these to tomorrow?" |
| BP-1.4.2.1 | Move unfinished tasks and held actions to tomorrow's list | SH-07 | After BP-1.4.1 | Nothing is lost overnight | F-CT-07, F-WF-06 | none | none |
| BP-1.4.2.2 | Propose tomorrow's priorities | SH-07 | After BP-1.4.2.1 | Three suggested priorities the owner can change | F-DP-12, F-AG-06 | Google Calendar | "Are these tomorrow's priorities?" |

## BP-1.5 Pause, hand over, resume

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-1.5.1 | Stop everything at once | SH-01 | Owner presses the pause button or says pause | All automations stop sending and spending within seconds | F-CT-04, F-CT-03 | none | "Pause everything?" |
| BP-1.5.1.1 | Stop new runs and empty the outbox of unsent items | SH-07 | Pause pressed | No new action starts and unsent items are kept, not lost | F-CT-04, F-CT-03 | none | none |
| BP-1.5.1.2 | Tell staff and customers only what the owner chose | SH-01, SH-02 | After BP-1.5.1.1 | An optional notice goes out, such as "we reply tomorrow" | F-CT-04, F-DC-06 | WhatsApp, Telegram | "Tell customers we are paused?" |
| BP-1.5.1.3 | Record who paused and when | SH-07 | Pause pressed | A receipt shows the pause and who made it | F-VF-03, F-CT-04 | none | none |
| BP-1.5.2 | Resume safely | SH-01, SH-07 | Owner presses resume | Work restarts, and items that went stale while paused are checked first | F-CT-04, F-WF-06 | none | "Resume now, and what about the unsent items?" |
| BP-1.5.2.1 | Review items held during the pause | SH-01 | Resume pressed | The owner chooses to send, drop or edit each held item | F-CT-07, F-DC-01 | WhatsApp, Telegram | "Send, change or drop these held items?" |
| BP-1.5.2.2 | Restart runs and confirm the first one succeeded | SH-07 | After BP-1.5.2.1 | A first successful run is shown to the owner | F-WF-06, F-WF-08 | none | none |
| BP-1.5.3 | Hand work to a staff member for a time | SH-01, SH-02 | Owner plans a holiday or absence | A named person covers a set of tasks for a set time, and Reeve knows who to ask | F-CT-06, F-DP-08 | WhatsApp, Telegram | "Who covers while I am away?" |
| BP-1.5.3.1 | Grant the staff member limited access for a set time | SH-01, SH-02 | Owner chooses a stand-in | Access ends by itself when the time ends | F-CT-06, F-CN-01 | none | "Give this person access until Friday?" |
| BP-1.5.3.2 | Route decisions to the stand-in and keep the owner informed | SH-07 | Decision needed while the owner is away | Decisions inside the stand-in's limit go to them; bigger ones wait | F-CT-06, F-DC-01 | WhatsApp, Telegram | "Who decides this while I am away?" |

## BP-1.6 Look after the whole business

One round and one desk for everything a person alone has to keep in mind.

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-1.6.1 | Show the desk | SH-07, SH-01 | Owner opens Reeve | At most three things on top, in one order: money that did not come in, what ends today, one proposal | F-UX-10, F-UX-01 | none | none |
| BP-1.6.1.1 | Put open decisions in order | SH-07 | Desk opens | The same inputs always give the same order; the rest is counted, never hidden | F-UX-10, F-UX-03 | none | none |
| BP-1.6.1.2 | Say when Reeve looked last | SH-07 | Desk opens | "Looked at 09:40", or first of all "not looked since Tuesday" | F-UX-10, F-PL-07 | none | none |
| BP-1.6.2 | Do the daily round | SH-07, SH-15 | Once a day while the computer is on | Own site, shops, accounts, late files and copies were checked | F-DP-20, F-CN-11 | own web shop, shops, social accounts | none |
| BP-1.6.2.1 | Check each place against its list | SH-07 | The round starts | Fine, broken, or "cannot check" for each line, never a guess | F-DP-20, F-CN-24 | own web shop, shops, social accounts | none |
| BP-1.6.2.2 | Turn a fault into one thing to do | SH-07, SH-01 | A check found a fault | One card with what is wrong, since when, and who can repair it; the same fault is told once | F-DP-20, F-DC-01 | none | "Go back to the version of Monday?" |
| BP-1.6.3 | Say what the week saved | SH-07, SH-01 | Weekly clock | What came in after texts, trials that ended, files not downloaded by hand, counted from receipts | F-UX-10, F-DP-12 | none | none |
| BP-1.6.3.1 | Count from the receipts | SH-07 | Weekly clock | The same sum comes out of a second computation | F-DP-12, F-VF-03 | none | none |
| BP-1.6.3.2 | Leave out what nobody measured | SH-07 | Counting is done | Minutes appear only if the owner typed how long the work takes by hand | F-UX-10, F-DC-01 | none | "How long does this download take you?" |
