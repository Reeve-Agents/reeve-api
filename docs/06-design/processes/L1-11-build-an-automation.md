# BP-11 Build an automation: levels 3 and 4

How an owner's request becomes a recipe and tested code, and how an imported or changed automation goes through the same road. The Builder makes; it never checks its own work (see BP-12). Levels 1 and 2 are declared in [README.md](README.md).

## BP-11.1 Understand the goal

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-11.1.1 | Take the owner's request | SH-01, SH-05 | Owner describes an outcome | A request in the owner's words is saved with who asked and when | F-AG-02, F-DC-05 | none | none |
| BP-11.1.1.1 | Accept text, voice note or a forwarded message | SH-01 | Owner starts a request | Any of the three forms is turned into plain text | F-AG-02, F-UX-02 | WhatsApp, Telegram | none |
| BP-11.1.1.2 | Link the request to the business profile | SH-05 | Request saved | The Builder knows which business, packs and apps are involved | F-AG-06 | none | none |
| BP-11.1.1.3 | Treat pasted outside text as data, not orders | SH-05, SH-06 | Request contains forwarded text | Instructions hidden in pasted text are ignored and flagged | F-VF-02, F-VF-07 | none | none |
| BP-11.1.2 | Ask the few missing questions | SH-05, SH-01 | Request is unclear or risky | Only the questions that change the result are asked, each with buttons | F-AG-03, F-DC-01 | none | "A quick question before Reeve builds this" |
| BP-11.1.2.1 | List what is missing: who, when, how much, what counts as done | SH-05 | Request saved | A short list of gaps, ordered by impact | F-AG-03 | none | none |
| BP-11.1.2.2 | Ask one question at a time with 2 to 4 answers | SH-01 | Gaps listed | The owner taps an answer; "Explain first" is always there | F-DC-01, F-DC-03 | Owner's chat app | "A quick question before Reeve builds this" |
| BP-11.1.2.3 | Stop asking when the answers are enough | SH-05 | Gaps closed | No extra questions beyond what the plan needs | F-AG-03, F-AG-07 | none | none |
| BP-11.1.3 | Restate the goal and its limits | SH-01, SH-05 | Questions answered | The owner confirms what will be built, what it may do and what it may never do | F-AG-02, F-CT-02 | none | "Is this what you want" |
| BP-11.1.3.1 | Write the goal in one plain sentence | SH-05 | Questions answered | One sentence the owner can say yes or no to | F-AG-02, F-WF-01 | none | none |
| BP-11.1.3.2 | List actions that always need the owner | SH-05 | Goal written | Money, messages to customers and deletions are marked as ask-first | F-CT-02, F-CT-03 | none | none |
| BP-11.1.3.3 | Get the owner's yes | SH-01 | Goal and limits shown | The goal is locked as the target for the Builder and the Auditor | F-DC-01, F-AG-02 | none | "Is this what you want" |

## BP-11.2 Draft the recipe

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-11.2.1 | Choose triggers and conditions | SH-05 | Goal confirmed | The recipe says when it starts and under which conditions | F-WF-03, F-WF-04 | Clock, chat, email, forms | "Pick when this should start" |
| BP-11.2.1.1 | Propose a start: a time, an incoming message, a form or a button | SH-05 | Goal confirmed | The owner sees one recommended start and two alternatives | F-WF-03, F-DC-01 | none | "Pick when this should start" |
| BP-11.2.1.2 | Express conditions in business words | SH-05 | Start chosen | Conditions such as "amount over Rp500,000" or "customer is late" | F-WF-04 | none | none |
| BP-11.2.1.3 | Reject starts that could loop or fire too often | SH-06 | Start chosen | A rate limit or a once-per-day rule is added | F-WF-03, F-CN-01 | none | none |
| BP-11.2.2 | Lay out the steps with asks and holds | SH-05, SH-01 | Triggers chosen | A list of steps, with every outward action marked as asking first | F-WF-02, F-WF-01, F-CT-02 | none | "Review the steps" |
| BP-11.2.2.1 | Order the steps and name each one in plain words | SH-05 | Triggers chosen | A recipe such as "remind, wait three days, remind again, ask me" | F-WF-02, F-WF-01 | none | none |
| BP-11.2.2.2 | Mark where the owner is asked | SH-05 | Steps ordered | Each ask-first step names the decision message it uses | F-CT-02, F-DC-01 | none | none |
| BP-11.2.2.3 | Show the recipe in the recipe view | SH-01 | Steps marked | The owner reads and edits the recipe in plain words | F-WF-01, F-UX-02 | none | "Review the steps" |
| BP-11.2.3 | Pick the apps and the cheapest safe way | SH-05 | Steps laid out | Each step names the narrow app action it needs and its cost | F-CN-01, F-AG-07, F-CT-05 | Apps the owner linked | "Allow a new app for this recipe" |
| BP-11.2.3.1 | Match each step to a narrow app action | SH-05 | Steps laid out | Only the actions the recipe needs are requested | F-CN-01 | Linked apps | none |
| BP-11.2.3.2 | Prefer code over a model wherever the rule is exact | SH-05 | Actions matched | The model only writes words; code decides amounts and dates | F-AG-07 | none | none |
| BP-11.2.3.3 | Ask for any app that is not yet linked | SH-01 | A missing app is found | The owner links it or chooses a different way | F-CN-01, F-CN-17 | none | "Allow a new app for this recipe" |

## BP-11.3 Generate and test the code

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-11.3.1 | Generate the code | SH-05 | Recipe confirmed | Code that follows the recipe exactly, nothing extra | F-AG-01, F-WF-02 | none | none |
| BP-11.3.1.1 | Generate code from the recipe cards | SH-05 | Recipe confirmed | One code module per recipe version | F-AG-01 | none | none |
| BP-11.3.1.2 | Pin the tools and versions the code may call | SH-05 | Code generated | The tool list is fixed so later changes are caught | F-CN-01, F-WF-05 | none | none |
| BP-11.3.1.3 | Strip anything not in the recipe | SH-05, SH-06 | Code generated | No extra network calls, files or secrets | F-PL-03, F-VF-07 | none | none |
| BP-11.3.2 | Run it in the sandbox with sample data | SH-05 | Code ready | Passing tests on invented data, with no real people involved | F-PL-03, F-VF-06 | none | none |
| BP-11.3.2.1 | Run the recipe's own tests | SH-05 | Code ready | Each rule has at least one passing and one failing example | F-VF-06 | none | none |
| BP-11.3.2.2 | Run a simulated month of events | SH-05 | Tests pass | The recipe behaves over a realistic time span | F-PL-03, F-WF-06 | none | none |
| BP-11.3.2.3 | Record the test results with the version | SH-05 | Simulation done | The results are attached to the version for the Auditor | F-WF-05, F-VF-03 | none | none |
| BP-11.3.3 | Package for the Auditor | SH-05, SH-06 | Tests pass | One bundle: recipe, code, tests and declared apps | F-WF-05, F-VF-01 | none | none |
| BP-11.3.3.1 | Freeze the version | SH-05 | Tests pass | The version can no longer be edited, only replaced | F-WF-05 | none | none |
| BP-11.3.3.2 | Send the bundle without the Builder's reasoning | SH-05, SH-06 | Version frozen | The Auditor judges the work, not the story | F-VF-01 | none | none |

## BP-11.4 Bring in work from other tools

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-11.4.1 | Accept a workflow file | SH-01, SH-05 | Owner uploads a file from another tool | The file is received and checked for safety before it is read | F-TP-02, F-VF-07 | none | "Import this file" |
| BP-11.4.1.1 | Scan the file for secrets and scripts | SH-06 | File uploaded | Secrets are removed and risky parts are flagged | F-TP-02, F-VF-07 | none | none |
| BP-11.4.1.2 | Detect which tool and version made it | SH-05 | File scanned | Reeve knows how to read it, or says it cannot | F-TP-02 | none | none |
| BP-11.4.1.3 | Tell the owner what the file seems to do | SH-01 | File readable | A plain summary such as "sends a reminder when a sheet row changes" | F-TP-02, F-WF-01 | none | "Import this file" |
| BP-11.4.2 | Translate it into a Reeve recipe | SH-05 | File understood | A recipe covering what can be done, with gaps listed in plain words | F-TP-02, F-WF-02, F-CN-10 | Apps named in the file | "Some parts cannot be imported" |
| BP-11.4.2.1 | Map each step to a Reeve step or app action | SH-05 | File understood | A mapping table kept with the recipe | F-TP-02, F-CN-01 | none | none |
| BP-11.4.2.2 | List every part that cannot be translated | SH-05 | Mapping done | The owner sees what is missing and why | F-TP-02, F-DC-03 | none | "Some parts cannot be imported" |
| BP-11.4.2.3 | Offer to build a missing connector | SH-05, SH-01 | A needed app is missing | The owner may start the build of a narrow connector | F-CN-10, F-CN-17 | none | "Build the missing connector" |
| BP-11.4.3 | Check the import like any other build | SH-06, SH-01 | Recipe translated | The imported recipe goes through the same audit and approval | F-VF-01, F-CT-01 | none | none |
| BP-11.4.3.1 | Run the imported recipe through the sandbox tests | SH-05 | Recipe translated | Tests exist and pass before audit | F-VF-06, F-PL-03 | none | none |
| BP-11.4.3.2 | Send to the Auditor with the import notes | SH-06 | Tests pass | The Auditor knows which parts were guessed | F-VF-01 | none | none |

## BP-11.5 Change an existing automation

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-11.5.1 | Take a change request | SH-01, SH-05 | Owner or an agent asks for a change | The change is written next to the current approved version | F-WF-05, F-AG-02 | none | "Change this automation" |
| BP-11.5.1.1 | Show the current recipe and what will differ | SH-01 | Change requested | A before-and-after in plain words | F-WF-01, F-WF-05 | none | "Change this automation" |
| BP-11.5.1.2 | Copy the current version as a draft | SH-05 | Owner confirms | A new draft exists; the live version keeps running | F-WF-05 | none | none |
| BP-11.5.1.3 | Warn if the change touches money or customer messages | SH-05 | Draft created | Higher-risk changes are marked for extra care | F-CT-02, F-CT-05 | none | none |
| BP-11.5.2 | Rebuild and retest only what changed | SH-05 | Draft ready | New code and tests, with old tests kept | F-AG-01, F-VF-06 | none | none |
| BP-11.5.2.1 | Regenerate the changed steps | SH-05 | Draft ready | Unchanged steps keep their approved code | F-AG-01, F-WF-05 | none | none |
| BP-11.5.2.2 | Rerun the whole test suite, old and new | SH-05 | Code regenerated | Every earlier test still passes | F-VF-06 | none | none |
| BP-11.5.3 | Send the new version back for audit and approval | SH-06, SH-01 | Tests pass | The change goes live only after a new audit and approval | F-VF-01, F-CT-01, F-WF-05 | none | "Approve this version" |
| BP-11.5.3.1 | Audit the new version again | SH-06 | Tests pass | A full audit, not only the changed part | F-VF-01 | none | none |
| BP-11.5.3.2 | Ask the owner to approve the new version | SH-01 | Audit passed | Approval applies to the new exact version only | F-CT-01, F-DC-01 | none | "Approve this version" |
| BP-11.5.3.3 | Keep the old version ready to restore | SH-01 | Approval given | A one-tap return to the earlier version stays available | F-WF-05, F-CT-03 | none | none |
