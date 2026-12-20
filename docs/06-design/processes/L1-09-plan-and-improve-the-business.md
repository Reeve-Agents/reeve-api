# BP-9 Plan and improve the business

How the owner sets goals, sees results, finds the next thing to automate, and turns each mistake into a new check. Level 2 rows are declared in [README.md](README.md); this file declares levels 3 and 4.

Reeve suggests; the owner decides. Any suggested change that touches customers, money or staff goes through the decision messages named below.

## BP-9.1 Set goals

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-9.1.1 | Capture a goal in plain words | SH-01, SH-07 | Setup, or the start of a month | A few goals the owner can say out loud | F-DP-12, F-AG-03 | WhatsApp, Telegram | "What matters most this month?" |
| BP-9.1.1.1 | Ask what matters most | SH-07 | Start of the month, or when the owner asks | The owner picks from a short list or writes their own | F-AG-03, F-DC-01 | WhatsApp, Telegram | "What matters most this month?" |
| BP-9.1.1.2 | Turn the goal into a number and a date | SH-07, SH-01 | Owner states a goal | A target such as "30 new customers by the end of the month", confirmed by the owner | F-DP-12, F-DC-01 | none | "Is this the right target?" |
| BP-9.1.2 | Link goals to work | SH-07 | A target is confirmed | Each goal shows which automations help it | F-DP-12, F-AG-06 | Google Sheets | none |
| BP-9.1.2.1 | Match the goal to running automations | SH-07 | A target is confirmed | A list of automations that affect the goal | F-DP-12, F-WF-08 | none | none |
| BP-9.1.2.2 | Save the goal in business memory | SH-07 | Owner confirms | Every agent knows the goal and the owner can see and correct it | F-AG-06 | none | none |

## BP-9.2 Review results

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-9.2.1 | Collect the figures | SH-07 | Weekly clock | One set of figures for money, orders and enquiries | F-DP-12, F-DP-07 | Google Sheets, Google Analytics | none |
| BP-9.2.1.1 | Gather money, orders and enquiries from connected apps | SH-07 | Weekly clock | Figures with the source of each | F-DP-12, F-CN-07, F-CN-04 | Google Sheets, accounting app, Google Analytics | none |
| BP-9.2.1.2 | Compare each figure with the goal | SH-07 | Figures gathered | Ahead, on track or behind for each goal | F-DP-12, F-AG-06 | none | none |
| BP-9.2.2 | Write the weekly review | SH-07, SH-01 | Figures compared | A one-page review the owner reads in two minutes | F-DP-12, F-DP-07 | WhatsApp, Telegram | none |
| BP-9.2.2.1 | Draft the summary in plain words | SH-07 | Figures compared | Short text on what changed, what helped and what hurt | F-DP-12, F-UX-08 | none | none |
| BP-9.2.2.2 | Suggest one change to try | SH-07, SH-01 | Summary drafted | One recommended change with its impact, risk and cost in plain words | F-DP-12, F-DC-01, F-DC-03 | WhatsApp, Telegram | "Try this change?" |
| BP-9.2.3 | Share and keep the review | SH-01, SH-02 | Review is ready | The review reaches the owner, and staff only if the owner chose that | F-DP-12, F-DC-06 | WhatsApp, Telegram, Gmail | "Share this review with staff?" |
| BP-9.2.3.1 | Send the review through the owner's chat app | SH-07 | Review is ready | The owner gets it where they already read messages | F-DC-02, F-DC-06 | WhatsApp, Telegram | none |
| BP-9.2.3.2 | Save it for the monthly view | SH-07 | Review is sent | Past reviews can be compared month by month | F-DP-12, F-AG-06 | Google Drive | none |

## BP-9.3 Find what to automate next

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-9.3.1 | Spot repeated manual work | SH-07, SH-01 | Monthly clock | A list of tasks the owner or staff repeat by hand | F-AG-02, F-WF-08 | none | none |
| BP-9.3.1.1 | Read run history and owner messages for repeats | SH-07 | Monthly clock | Candidate tasks with how often they happen | F-WF-08, F-AG-06 | WhatsApp, Telegram | none |
| BP-9.3.1.2 | Estimate the time saved | SH-07 | Candidates are found | A rough estimate, marked `[AWAITING DATA: how long each task takes today]` until the owner confirms | F-DP-12, F-AG-08 | none | "How long does this take you?" |
| BP-9.3.2 | Suggest a recipe | SH-07, SH-01 | Candidates are ranked | A suggested automation shown as "When X, Reeve does Y, and asks before Z" | F-AG-02, F-TP-01, F-WF-01 | none | "Build this automation?" |
| BP-9.3.2.1 | Match the task to a template | SH-07 | Candidates are ranked | A template that fits, or a note that none does | F-TP-01, F-TP-04, F-TP-06 | none | none |
| BP-9.3.2.2 | Ask the owner whether to build it | SH-01 | A recipe is suggested | The owner says yes, not now, or never; "never" is remembered | F-DC-01, F-DC-04 | WhatsApp, Telegram | "Build this automation?" |
| BP-9.3.2.3 | Hand the approved idea to the Builder | SH-05, SH-07 | Owner says yes | The Builder starts with the goal and the owner's answers | F-AG-02, F-AG-01 | none | none |

## BP-9.4 Learn from mistakes

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-9.4.1 | Record what went wrong | SH-07, SH-06 | A held action, a complaint, or an owner report | A plain account of what happened and why | F-AG-08, F-VF-03 | none | none |
| BP-9.4.1.1 | Describe the event from the receipts | SH-07 | A mistake is reported | A timeline without guesses | F-VF-03, F-AG-08 | none | none |
| BP-9.4.1.2 | Find the cause | SH-06 | Timeline is ready | One cause named, or the open questions listed | F-AG-08, F-VF-01 | none | none |
| BP-9.4.2 | Turn the mistake into a check | SH-06, SH-05 | The cause is known | The same mistake cannot pass the Auditor again | F-VF-06, F-DP-06 | none | none |
| BP-9.4.2.1 | Add the mistake as a planted defect in the Auditor tests | SH-06 | The cause is known | A new test that fails on the old behaviour | F-VF-01, F-VF-06 | none | none |
| BP-9.4.2.2 | Run the test suite again on every version it could affect | SH-06, SH-07 | A new test is added | A list of versions that pass and versions that need a fix | F-VF-06, F-WF-05 | none | none |
| BP-9.4.3 | Tell the owner and close it | SH-01, SH-07 | A fix is ready | The owner knows what happened, what changed and what they need to do | F-DC-01, F-DP-06 | WhatsApp, Telegram | "Confirm the fix" |
| BP-9.4.3.1 | Explain in plain words what happened and what was fixed | SH-07 | A fix is ready | A short message with impact, cost and what is different now | F-AG-08, F-DC-03 | WhatsApp, Telegram | "Confirm the fix" |
| BP-9.4.3.2 | Offer to approve the fixed version | SH-01 | Owner confirms the fix | The fixed version is approved once and the incident is closed | F-CT-01, F-WF-05 | none | "Approve this fixed version" |
