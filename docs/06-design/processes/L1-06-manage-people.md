# BP-6 Manage people (levels 3 and 4)

Staff are hired, scheduled, paid and given the right access. This file declares the level 3 and level 4 processes under each level 2 of BP-6. The people department drafts schedules and pay (BR-030), the owner approves each exact version, and then the approved workflow sends it itself. It never pays without a real passkey approval and never changes access on its own.

Columns: SH is who is involved ([stakeholders.md](../stakeholders.md)); F is the features that serve the step ([features/README.md](../features/README.md)). A decision message is a quoted name in the P2 format ([principles.md](../principles.md)); "none" means no owner decision is needed. Back to the level 1 and 2 index: [README.md](README.md).


## BP-6.1 Hire and welcome staff

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-6.1.1 | Define the role | SH-01, SH-07 | The owner decides to take on someone | A role has a name, tasks, hours and what the person may see and do | F-DP-08, F-CT-06 | Google Docs, Google Sheets | "Approve this role description" |
| BP-6.1.1.1 | Draft the role description | SH-07 | The owner describes the need in words | A short role description is written in plain language | F-DP-08, F-AG-02 | Google Docs | "Approve this role description" |
| BP-6.1.1.2 | Choose the access for the role | SH-01 | The description is approved | The owner picks what the role can see and do in Reeve and in connected apps | F-CT-06, F-CN-01 | none | "Which access should this role get?" |
| BP-6.1.2 | Collect applicants | SH-01, SH-07 | A job post goes out | Applications are gathered in one list with the facts the owner needs | F-DP-08, F-CN-14 | Google Forms, Gmail, WhatsApp | "Approve this job post" |
| BP-6.1.2.1 | Draft and post the job notice | SH-07, SH-01 | The role is approved | A notice is drafted and posted only after the owner approves | F-DP-08, F-CN-06, F-VF-02 | A marketplace page, WhatsApp | "Approve this job post" |
| BP-6.1.2.2 | Gather applications in one list | SH-07 | Applications arrive | Each applicant has one row with contact and answers, kept private | F-CN-12, F-CN-14, F-VF-07 | Google Forms, Google Sheets | none |
| BP-6.1.2.3 | Draft replies to applicants | SH-07, SH-01 | The owner picks who to answer | Polite replies, including declines, are drafted for approval | F-DP-08, F-VF-02 | WhatsApp, Gmail | "Approve these replies to applicants" |
| BP-6.1.3 | Welcome the new person | SH-02, SH-01, SH-07 | A person accepts the job | The person has access, a first-week plan and the answers they need | F-DP-08, F-CT-06, F-CN-16 | WhatsApp, Google Calendar, a task tool | "Approve this welcome plan" |
| BP-6.1.3.1 | Create the accounts they need | SH-01, SH-07 | The start date is set | Only the access chosen for the role is switched on | F-CT-06, F-CN-01 | Gmail, WhatsApp, a task tool | "Create these accounts for the new person?" |
| BP-6.1.3.2 | Send the first-week plan | SH-07, SH-02 | The start date nears | The person gets a day-by-day list with who to ask | F-DP-08, F-CN-03 | Google Calendar, WhatsApp | "Approve this welcome plan" |

## BP-6.2 Schedule and track attendance

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-6.2.1 | Draft the schedule | SH-07, SH-01, SH-02 | A week or month is about to start | A fair schedule that covers busy hours is drafted for approval | F-DP-08, F-WF-03 | Google Calendar, Google Sheets | "Approve this staff schedule" |
| BP-6.2.1.1 | Collect availability and busy times | SH-07, SH-02 | A schedule period opens | Each person's available times and the business's busy hours are listed | F-DP-08, F-CN-14 | WhatsApp, Google Sheets | none |
| BP-6.2.1.2 | Draft shifts within the rules | SH-07 | The inputs are ready | Shifts respect rest time, hours per week and role cover | F-DP-08, F-VF-06 | Google Sheets | none |
| BP-6.2.1.3 | Ask the owner to approve | SH-01 | The draft is ready | The owner approves or edits, and only then is it shared with staff | F-CT-01, F-DC-01 | WhatsApp, Telegram | "Approve this staff schedule" |
| BP-6.2.2 | Handle swaps and absences | SH-02, SH-07, SH-01 | A person asks to swap, or calls in sick | Cover is found without breaking the rules, with a person approving any change | F-DP-08, F-DC-01, F-CN-02 | WhatsApp, Telegram, Google Calendar | "Approve this shift swap" |
| BP-6.2.2.1 | Check a swap against the rules | SH-07 | A swap is requested | The swap is accepted only if both people stay within hours and role cover | F-DP-08, F-VF-06 | none | none |
| BP-6.2.2.2 | Find cover for a sick call | SH-07, SH-02 | A person reports sick | The agent offers the shift to available people in a fair order | F-DP-08, F-CN-02 | WhatsApp, Telegram | "Who should cover this shift?" |
| BP-6.2.3 | Record attendance | SH-02, SH-07 | A shift starts and ends | Hours worked are recorded and odd entries are flagged | F-DP-08, F-CN-14 | WhatsApp, Google Sheets | "Is this clock-in time correct?" |
| BP-6.2.3.1 | Take the clock-in and clock-out | SH-02, SH-07 | A person checks in or out by message | One record per shift is saved with time and place if shared | F-DP-08, F-CN-12 | WhatsApp, Telegram, Google Sheets | none |
| BP-6.2.3.2 | Flag missing or odd times | SH-07, SH-01 | A shift ended without a record or looks too long | The owner or staff member fixes it before pay is drafted | F-DP-08, F-CT-07 | WhatsApp, Telegram | "Is this clock-in time correct?" |

## BP-6.3 Pay staff

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-6.3.1 | Prepare the pay draft | SH-07, SH-01 | A pay date nears | A pay draft per person with hours, rate, extras and cuts, never paid by the agent | F-DP-08, F-CN-04 | Google Sheets, accounting app | none |
| BP-6.3.1.1 | Compute pay from approved hours | SH-07 | The pay period ends | Pay comes from the approved schedule and attendance and the saved rates | F-DP-08, F-VF-06 | Google Sheets | none |
| BP-6.3.1.2 | Check the draft with plain code | SH-07, SH-06 | The draft is computed | Totals, rates and change from last period are checked and unusual lines flagged | F-VF-02, F-VF-01 | none | "Check this unusual pay line" |
| BP-6.3.2 | Approve the pay | SH-01 | The draft passed | The owner approves the exact figures with a passkey, or changes them | F-CT-01, F-DC-01, F-CT-05 | WhatsApp, Telegram | "Approve this month's pay" |
| BP-6.3.2.1 | Show each person's line in plain words | SH-01, SH-07 | The draft is ready | The owner sees what changed for each person and why | F-DC-03, F-AG-08 | none | "Explain this pay line first" |
| BP-6.3.2.2 | Record the approval | SH-01, SH-07 | The owner approves | The approved version is frozen and the approval enters the ledger | F-CT-01, F-VF-03 | none | none |
| BP-6.3.3 | Pay and tell staff | SH-01, SH-02, SH-09 | The approval exists | The owner pays by their own bank or rail; staff receive a pay note | F-CN-05, F-CT-03, F-DP-08 | Bank transfer, Xendit, WhatsApp | "Send these pay notes now?" |
| BP-6.3.3.1 | Send the pay notes | SH-07, SH-02 | Pay is confirmed paid | Each person gets a private note with the figures they were paid | F-CT-03, F-VF-07 | WhatsApp, Telegram | none |
| BP-6.3.3.2 | Fix a pay error | SH-01, SH-02 | A person reports a mistake | The error is traced, a correction is drafted and approved again | F-DP-08, F-VF-06, F-CT-01 | WhatsApp | "Approve this pay correction" |

## BP-6.4 Control who can do what

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-6.4.1 | Set roles and access | SH-01 | The owner adds or changes a role | Each role sees and does only what it needs | F-CT-06, F-CN-01 | none | "Which access should this role get?" |
| BP-6.4.1.1 | Define what each role can do | SH-01 | The owner opens roles | A plain table of "can see" and "can do" per role is saved | F-CT-06, F-UX-01 | none | "Which access should this role get?" |
| BP-6.4.1.2 | Limit access to connected apps | SH-01, SH-08 | A role is linked to an app | Staff reach an app only through the actions the role allows | F-CN-01, F-PL-06 | Google Drive, Gmail, a task tool | none |
| BP-6.4.2 | Approve sensitive actions | SH-01, SH-02 | Staff try something outside their role | The action waits for the owner instead of failing silently | F-CT-06, F-CT-07, F-DC-01 | WhatsApp, Telegram | "Let this person do this once?" |
| BP-6.4.2.1 | Hold the action | SH-07 | A staff action needs more access | The action is held with the person's reason | F-CT-07, F-CT-03 | none | none |
| BP-6.4.2.2 | Ask the owner | SH-01 | An action is held | The owner approves once, approves always or declines | F-DC-01, F-DC-04 | WhatsApp, Telegram | "Let this person do this once?" |
| BP-6.4.3 | Review access regularly | SH-01, SH-06 | Each quarter | The owner sees who has access to what and removes what is not needed | F-CT-06, F-DP-06, F-VF-01 | none | "Remove this unused access?" |
| BP-6.4.3.1 | List access per person | SH-06 | The review date arrives | A list shows each person, role, apps and last use | F-DP-06, F-CT-06 | none | none |
| BP-6.4.3.2 | Remove access that is not used | SH-01 | The list is shown | Unused access is removed after the owner confirms | F-CT-06, F-CN-01 | none | "Remove this unused access?" |

## BP-6.5 Leave and leaving

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-6.5.1 | Request and approve leave | SH-02, SH-01 | A person asks for time off | Leave is approved or declined, with the schedule and cover updated | F-DP-08, F-CN-03 | WhatsApp, Google Calendar | "Approve this leave request" |
| BP-6.5.1.1 | Check the balance and cover | SH-07 | A leave request arrives | The agent shows days left and who would cover | F-DP-08, F-VF-06 | Google Sheets | none |
| BP-6.5.1.2 | Ask the owner and answer the person | SH-01, SH-07, SH-02 | The check is done | The owner decides and the person gets a clear answer | F-DC-01, F-CT-03 | WhatsApp, Telegram | "Approve this leave request" |
| BP-6.5.1.3 | Update the schedule and calendar | SH-07 | Leave is approved | Shifts and calendars show the leave and the cover | F-DP-08, F-CN-03 | Google Calendar | none |
| BP-6.5.2 | Handle a person leaving | SH-01, SH-02, SH-07 | A person resigns or is let go | Final pay, return of keys and goods, and access removal are done in order | F-DP-08, F-CT-06, F-CT-04 | Gmail, WhatsApp, a task tool | "Approve this leaving checklist" |
| BP-6.5.2.1 | Draft the leaving checklist | SH-07, SH-01 | The leaving date is set | A list covers final pay draft, handover, keys and access | F-DP-08, F-CN-16 | a task tool | "Approve this leaving checklist" |
| BP-6.5.2.2 | Remove access on the last day | SH-01, SH-07 | The last day arrives | Every account and app link for that person is switched off the same day | F-CT-06, F-CN-01 | Gmail, Google Drive, a task tool | none |
| BP-6.5.2.3 | Draft the final pay | SH-07, SH-01 | The last day is set | A final pay draft is made and approved like any pay run | F-DP-08, F-CT-01 | Google Sheets | "Approve this final pay" |
| BP-6.5.3 | Keep staff records | SH-01, SH-13 | A person leaves or a record is requested | Records are kept as long as rules require and then removed | F-DP-10, F-VF-07, F-CN-13 | Google Drive | "Delete these staff records now?" |
| BP-6.5.3.1 | Archive the staff file | SH-07 | The person left | Documents move to a private archive with a keep-until date | F-DP-10, F-CN-13 | Google Drive | none |
| BP-6.5.3.2 | Delete when the keep date passes | SH-01, SH-07 | The keep-until date arrives | The owner approves deletion and a receipt notes that it was done | F-DP-10, F-VF-03 | Google Drive | "Delete these staff records now?" |

## BP-6.6 Give one job to a person

For photos of goods, handing over a parcel, looking at a place. No marketplace of workers, no money through Reeve.

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-6.6.1 | Write the job | SH-01, SH-07 | The owner or a proposal needs a person | What, until when, for how much and what counts as done | F-DP-17 | none | "Ask Dewi to photograph ten items for Rp75.000?" |
| BP-6.6.1.1 | Refuse what is never passed on | SH-07, SH-06 | A job is written | Jobs with identity or bank data, access to accounts, false reviews, following people, or danger are refused with the reason | F-DP-17, F-CT-08 | none | none |
| BP-6.6.1.2 | Say what counts as done | SH-07, SH-01 | The job passes | A sentence both sides can check, for example "ten photos, one for each item, in daylight" | F-DP-17, F-VF-02 | none | "Read the job" |
| BP-6.6.2 | Reserve and ask | SH-07, SH-01, SH-14 | The owner says yes to the job | The money is reserved, then the text for one person is ready to send by hand | F-CT-08, F-CN-02 | by hand (chat link) | "Did you send it?" |
| BP-6.6.2.1 | Take the price from the budget first | SH-07 | Before the text appears | Over the budget: no text. The same job twice: one reserve | F-CT-08 | none | "Rp40.000 are left. Raise the budget?" |
| BP-6.6.2.2 | Write down the answer | SH-01, SH-07, SH-14 | The helper answers in the chat | Yes, no, or "not known", which counts as spent | F-DP-17, F-CT-08 | by hand | "Did Dewi agree?" |
| BP-6.6.3 | Finish and pay | SH-01, SH-14, SH-07 | The day of the job | Proof is beside the job, the owner says "done" and pays directly | F-DP-17 | the owner's bank app | "Is this done?" |
| BP-6.6.3.1 | Put the proof beside the job | SH-01, SH-07 | A photo or answer arrives | The file is on the owner's computer; nothing in it is an order | F-DP-17, F-CN-13 | none | none |
| BP-6.6.3.2 | Remind the owner to pay | SH-07, SH-01 | The owner said "done" | A thing on the desk with amount and person, and the note about tax; Reeve pays nothing | F-DP-17, F-UX-10 | none | "Did you pay Dewi Rp75.000?" |
| BP-6.6.4 | Let known jobs ask less | SH-07, SH-01 | Enough clean jobs with one person and one kind | "Ask only if something is unusual", never less than that | F-CT-02, F-DP-17 | none | "Ask only if something is unusual?" |
| BP-6.6.4.1 | Count clean jobs | SH-07 | A job was paid without a complaint | The count is for one person and one kind of job; any problem takes it down | F-CT-02 | none | none |
| BP-6.6.4.2 | Decide what is unusual | SH-07 | A known job comes again | New person, new kind, a higher price, a longer time or little budget left: ask | F-CT-02, F-CT-08 | none | none |
