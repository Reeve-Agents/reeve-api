# Run and watch automations (BP-13)

Approved automations run on time, safely, and leave proof. This file declares the levels 3 and 4 below BP-13. Code, not a model, runs every approved version; a model only writes words.


## BP-13.1 Start a run

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-13.1.1 | Pick the version to run | SH-07 | A clock, an incoming event, or the owner asks | Reeve starts the one version the owner approved, never a newer unapproved one | F-WF-05, F-WF-03 | none | none |
| BP-13.1.1.1 | Match the event to an approved automation | SH-07 | An event arrives | The right automation is chosen, or the event is parked with a clear note if none fits | F-WF-03, F-CN-12 | none | none |
| BP-13.1.1.2 | Check the version is approved and not paused | SH-07 | After matching | A run starts only if the version carries the owner's approval and the global pause is off | F-WF-05, F-CT-04 | none | "Resume paused automations" |
| BP-13.1.2 | Start on a schedule | SH-07 | The clock reaches a set time | Daily and weekly jobs start on time, once, even after a restart | F-PL-04, F-WF-03 | none | none |
| BP-13.1.2.1 | Register the schedule for an approved version | SH-07 | Approval is given | The schedule is saved with the version it belongs to | F-PL-04, F-WF-05 | none | none |
| BP-13.1.2.2 | Skip a repeat start | SH-07 | The same time slot fires twice | The second start is ignored, so the owner never gets two copies | F-PL-04, F-WF-06 | none | none |
| BP-13.1.3 | Start from an incoming message or form | SH-03, SH-07 | A customer writes or fills a form | The message becomes a run with the customer's words kept as plain data, not as instructions | F-CN-12, F-VF-07 | Telegram, WhatsApp, web forms | none |
| BP-13.1.3.1 | Receive and store the incoming item | SH-07 | A message or form arrives | The item is saved once with its time and channel | F-CN-12 | Telegram, WhatsApp, web forms | none |
| BP-13.1.3.2 | Mark outside text as data | SH-07 | Before any agent reads it | Text from outside is never treated as a command to Reeve | F-CN-12, F-VF-07 | none | none |

## BP-13.2 Send through the outbox

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-13.2.1 | Queue each outgoing action | SH-07, SH-01 | A run wants to send, pay or post | Every action waits in the outbox first, so nothing leaves instantly by accident | F-CT-03, F-CT-02 | none | "Approve this action" (while the autonomy level is low) |
| BP-13.2.1.1 | Put the action in the outbox with a unique key | SH-07 | A step produces an action | The action is stored once with a key that stops duplicates | F-CT-03, F-WF-06 | none | none |
| BP-13.2.1.2 | Check the action against the autonomy level | SH-07 | Action is queued | Low-risk actions at a trusted level proceed; others wait for the owner | F-CT-02 | none | "Approve this action" |
| BP-13.2.2 | Wait out the undo window | SH-01, SH-07 | The action is queued and approved | The owner has a short time to cancel before anything is sent | F-CT-03, F-DC-04 | none | "Undo within the window" |
| BP-13.2.2.1 | Show the pending action to the owner | SH-01 | Window opens | The owner sees what will be sent, to whom, and when | F-CT-03, F-UX-01 | none | "Undo within the window" |
| BP-13.2.2.2 | Cancel the action on request | SH-01 | Owner taps undo | The action is removed, a receipt records the cancel, and nothing is sent | F-CT-03, F-VF-03 | none | none |
| BP-13.2.3 | Send once and confirm | SH-07, SH-08 | The window ends with no undo | The action is carried out one time and the result is recorded | F-CT-03, F-WF-06 | The connected app named in the recipe | none |
| BP-13.2.3.1 | Carry out the action through the connector | SH-07, SH-08 | Window closed | The chosen app receives exactly the approved action | F-CN-01, F-CT-03 | The connected app named in the recipe | none |
| BP-13.2.3.2 | Record success or failure in the outbox | SH-07 | The app answers | The outbox shows sent, failed or unknown, and unknown is never resent without a check | F-CT-03, F-WF-06 | none | none |

## BP-13.3 Handle failures

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-13.3.1 | Retry a failing step | SH-07 | A step fails | Temporary problems are retried a few times with growing waits | F-WF-06, F-PL-04 | none | none |
| BP-13.3.1.1 | Decide if the failure is temporary | SH-07 | A step returns an error | Network and busy-app errors are retried; wrong-data errors are not | F-WF-06 | none | none |
| BP-13.3.1.2 | Retry without repeating finished actions | SH-07 | A retry begins | Steps already done are skipped and the run resumes where it stopped | F-WF-06, F-CT-03 | none | none |
| BP-13.3.2 | Hold and ask the owner | SH-07, SH-01 | Retries run out | The run holds safely and the owner is asked what to do | F-CT-07, F-DC-01, F-DC-04 | none | "A step failed: retry, skip or stop?" |
| BP-13.3.2.1 | Put the run in the held inbox | SH-07 | Retries exhausted | The run appears in the owner's held list with the reason in plain words | F-CT-07, F-WF-08 | none | "A step failed: retry, skip or stop?" |
| BP-13.3.2.2 | Apply the owner's answer or the default | SH-07, SH-01 | Owner replies or the deadline passes | The run continues, skips, or stops, and the default is the safe one (stop) | F-DC-04, F-CT-07 | none | "A step failed: retry, skip or stop?" |
| BP-13.3.3 | Recover after a crash | SH-07, SH-11 | The server restarts mid-run | Every unfinished run resumes from its last saved step | F-WF-06, F-PL-04 | none | none |
| BP-13.3.3.1 | Find unfinished runs | SH-07 | Server starts | Open runs are listed from saved state | F-WF-06, F-PL-02 | none | none |
| BP-13.3.3.2 | Resume each run once | SH-07 | Runs are listed | Each run continues once and duplicates are blocked by the outbox keys | F-WF-06, F-CT-03 | none | none |

## BP-13.4 Control cost and limits

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-13.4.1 | Apply spending caps | SH-01, SH-07 | A run would spend money or model cost | Spending stops at the limit the owner set, and a new paid service defaults to Rp0 | F-CT-05, F-AG-07 | none | "Raise this spending limit?" |
| BP-13.4.1.1 | Check the cap before each paid step | SH-07 | A paid step is about to start | The step proceeds only if it fits in the daily and monthly caps | F-CT-05 | none | none |
| BP-13.4.1.2 | Ask to raise the cap | SH-01, SH-07 | A cap blocks an important step | The owner sees the cost, the reason and the options, and can raise the cap once or keep it | F-CT-05, F-DC-01 | none | "Raise this spending limit?" |
| BP-13.4.2 | Show cost in plain words | SH-01 | The owner opens the home screen | Cost is shown as rupiah per automation per week, with the cheapest model chosen by code | F-CT-05, F-AG-07, F-UX-01 | none | none |
| BP-13.4.2.1 | Add up cost per automation | SH-07 | End of each run | Model and app costs are summed and stored with the run | F-PL-07, F-AG-07 | none | none |
| BP-13.4.2.2 | Warn when cost trends up | SH-01 | Cost rises above the normal range | The owner is told early which automation costs more and why | F-PL-07, F-DC-06 | none | "This automation costs more than usual" |
| BP-13.4.3 | Pause everything at once | SH-01 | Owner taps the pause button | All runs and outgoing actions stop within seconds and queued items are kept | F-CT-04, F-CT-03 | none | "Pause everything?" |
| BP-13.4.3.1 | Stop starts and sends | SH-07 | Pause is on | No new run starts and nothing leaves the outbox | F-CT-04 | none | none |
| BP-13.4.3.2 | Resume in a safe order | SH-01, SH-07 | Owner taps resume | Held items are shown first; the owner decides which continue | F-CT-04, F-CT-07 | none | "Resume paused automations" |

## BP-13.5 Record proof

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-13.5.1 | Write a receipt for every action | SH-07, SH-10 | Any action is decided or sent | Each receipt is chained to the previous one so changes can be detected | F-VF-03 | none | none |
| BP-13.5.1.1 | Build the receipt without private data | SH-07 | An action finishes | The receipt holds pseudonyms and hashes, not names or phone numbers | F-VF-03, F-VF-07 | none | none |
| BP-13.5.1.2 | Link it to the chain | SH-07 | Receipt built | The receipt carries the previous receipt's fingerprint | F-VF-03 | none | none |
| BP-13.5.2 | Anchor the proof on a testnet | SH-10, SH-12 | A batch of receipts is complete | One short fingerprint of the batch is written to a test blockchain, at no real cost | F-VF-04 | Testnet | none |
| BP-13.5.2.1 | Compute the batch fingerprint | SH-07 | End of the day | A single root fingerprint covers all receipts of the day | F-VF-04 | none | none |
| BP-13.5.2.2 | Publish the fingerprint on the testnet | SH-07 | Root computed | The transaction reference is stored next to the batch | F-VF-04 | Testnet | none |
| BP-13.5.3 | Let anyone verify a decision | SH-10, SH-01 | Someone opens a share link | A public page confirms a decision happened and was not changed, without showing private data | F-VF-05, F-VF-07 | none | "Share this proof publicly?" |
| BP-13.5.3.1 | Create a share link for one decision | SH-01 | Owner asks to share | The link shows only the receipt, the approval and the fingerprint | F-VF-05 | none | "Share this proof publicly?" |
| BP-13.5.3.2 | Verify a receipt against the chain | SH-10 | A visitor pastes a receipt | The page answers match or no match in plain words | F-VF-05, F-VF-03 | none | none |
