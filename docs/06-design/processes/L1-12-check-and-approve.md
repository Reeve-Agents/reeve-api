# BP-12 Check and approve: levels 3 and 4

The maker-checker chain: the Builder makes, an independent Auditor tests with planted defects, plain code validates every message, and the owner approves one exact version with a passkey. Nothing runs for real before all of these. Levels 1 and 2 are declared in [README.md](README.md).

## BP-12.1 Audit with planted defects

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-12.1.1 | Prepare the audit | SH-06 | A frozen version is submitted | The Auditor holds the recipe, code and tests, and nothing from the Builder's reasoning | F-VF-01, F-WF-05 | none | none |
| BP-12.1.1.1 | Verify the bundle matches the frozen version | SH-06 | Bundle received | A mismatch stops the audit before it starts | F-WF-05, F-VF-03 | none | none |
| BP-12.1.1.2 | Pick the checks for this kind of recipe | SH-06 | Bundle verified | A list of checks for money, messages, dates and limits as they apply | F-VF-01, F-DP-06 | none | none |
| BP-12.1.1.3 | Plant known defects in a copy | SH-06 | Checks picked | Copies with wrong amounts, missing limits or leaked secrets exist | F-VF-01, F-VF-06 | none | none |
| BP-12.1.2 | Run the audit | SH-06 | Defects planted | Every planted defect is caught or the audit fails | F-VF-01, F-VF-06 | none | none |
| BP-12.1.2.1 | Run the recipe against the planted copies | SH-06 | Defects planted | Each planted defect is either caught or missed | F-VF-01 | none | none |
| BP-12.1.2.2 | Run tool-pinning and limit checks | SH-06 | Planted run done | Calls outside the pinned tools and over the limits are refused | F-CN-01, F-CT-05 | none | none |
| BP-12.1.2.3 | Check that outside text cannot give orders | SH-06 | Planted run done | Hidden instructions in messages and files change nothing | F-VF-07, F-VF-02 | none | none |
| BP-12.1.3 | Report the result | SH-06, SH-01 | Audit finished | A pass, or a failed audit with each problem described in plain words | F-VF-01, F-DC-03 | none | "Read the audit result" |
| BP-12.1.3.1 | Write the pass or fail with reasons | SH-06 | Audit finished | One line per problem, with the plain-word risk | F-VF-01, F-AG-08 | none | none |
| BP-12.1.3.2 | Record the audit as a receipt | SH-06, SH-10 | Result written | The result is added to the ledger, pass or fail | F-VF-03 | none | none |
| BP-12.1.4 | Handle a failed audit | SH-05, SH-06, SH-01 | Audit failed | The status becomes FAILED AUDIT; the Builder fixes; the Auditor checks again | F-VF-01, F-AG-01 | none | "Reeve found a problem and is fixing it" |
| BP-12.1.4.1 | Return the problems to the Builder without the answers | SH-06 | Audit failed | The Builder gets what failed, not how to hide it | F-VF-01, F-AG-01 | none | none |
| BP-12.1.4.2 | Allow a small number of fix rounds | SH-05 | Problems returned | After the limit, the owner is told the build is stuck | F-AG-01, F-AG-07 | none | "Reeve found a problem and is fixing it" |
| BP-12.1.4.3 | Offer the owner a simpler recipe if it keeps failing | SH-01 | Fix limit reached | The owner may cut scope, wait or drop the idea | F-DC-01, F-AG-02 | none | "Keep it simple, or drop it" |

## BP-12.2 Ask the owner to approve

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-12.2.1 | Prepare the approval | SH-01, SH-11 | Audit passed | One screen shows what this version does, in plain words | F-CT-01, F-DC-03 | none | "Approve this version" |
| BP-12.2.1.1 | Write the summary: what it does, what it may do alone, what asks | SH-07 | Audit passed | One short card in the owner's language | F-WF-01, F-DC-01 | none | none |
| BP-12.2.1.2 | Show the audit proof in plain words | SH-01 | Card ready | "Checked by a separate Reeve checker" with the result | F-VF-01, F-DC-03 | none | none |
| BP-12.2.1.3 | Show the cost and the limit | SH-01 | Card ready | What the automation costs per month and the cap it must stay under | F-CT-05, F-AG-07 | none | none |
| BP-12.2.2 | Collect the owner's decision | SH-01 | Approval card shown | The owner approves, changes or declines with a passkey | F-CT-01, F-DC-02 | Owner's chat app | "Approve this version" |
| BP-12.2.2.1 | Send the card to the owner's chat app | SH-01 | Approval card ready | The owner can answer from their phone with a button | F-DC-02 | Telegram, WhatsApp | none |
| BP-12.2.2.2 | Verify the passkey for the exact version | SH-01 | Owner taps approve | Approval is bound to that version only (BR-026, proposed) | F-CT-01, F-WF-05 | none | none |
| BP-12.2.2.3 | Record the decision as a receipt | SH-10 | Decision made | The approval, decline or change is in the ledger | F-VF-03 | none | none |
| BP-12.2.3 | Handle no answer or a decline | SH-01, SH-07 | Owner does not answer or says no | Nothing goes live, and the owner is reminded or the work closes cleanly | F-DC-04, F-CT-07 | none | "Still want this automation" |
| BP-12.2.3.1 | Apply the default: do nothing | SH-07 | Deadline passes | Unanswered approvals never turn into a yes | F-DC-04 | none | none |
| BP-12.2.3.2 | Remind once, then park the version | SH-07 | No reply | The version stays safe in the held inbox | F-CT-07, F-DC-06 | Owner's chat app | "Still want this automation" |
| BP-12.2.3.3 | Record a decline as a lesson | SH-05 | Owner declines | The reason, if given, is kept for the next build | F-AG-06, F-AG-08 | none | none |

## BP-12.3 Validate every message

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-12.3.1 | Check a message before it can leave | SH-06, SH-03 | A draft message is queued | Prices, dates, names and tone are checked by plain code | F-VF-02, F-VF-07 | Chat apps, email | none |
| BP-12.3.1.1 | Compare numbers and dates with business records | SH-06 | Draft queued | A wrong price or date blocks the message | F-VF-02, F-DP-02 | none | none |
| BP-12.3.1.2 | Check the tone and the language against the brand kit | SH-06 | Draft queued | Rude, pushy or off-brand wording is flagged | F-VF-02, F-AS-05 | none | none |
| BP-12.3.1.3 | Replace real names with pseudonyms for any model call | SH-06 | Draft queued | Personal data does not leave Reeve in model text | F-VF-07 | none | none |
| BP-12.3.2 | Block, fix or ask | SH-06, SH-01 | Check found a problem | A failing message is fixed once automatically, then held for the owner | F-VF-02, F-CT-07 | none | "This message needs your look" |
| BP-12.3.2.1 | Retry once with a corrected draft | SH-07 | Problem found | A second draft is checked from scratch | F-VF-02 | none | none |
| BP-12.3.2.2 | Hold the message and show why | SH-01 | Retry failed | The owner sees the message and the exact problem | F-CT-07, F-DC-03 | none | "This message needs your look" |
| BP-12.3.2.3 | Never send a message that failed twice | SH-06 | Retry failed | The block cannot be skipped by any agent | F-VF-02, F-CT-02 | none | none |
| BP-12.3.3 | Learn from each blocked message | SH-06, SH-05 | A message was blocked or corrected | A new check is added so the same mistake is caught earlier | F-VF-06, F-AG-06 | none | none |
| BP-12.3.3.1 | Add the blocked case to the recipe's tests | SH-06 | Message blocked | The next version cannot repeat the mistake | F-VF-06 | none | none |
| BP-12.3.3.2 | Count blocked messages per recipe | SH-11 | Message blocked | A recipe with many blocks is flagged for review | F-PL-07 | none | none |

## BP-12.4 Release and roll back

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-12.4.1 | Make a version live | SH-01, SH-07 | Approval recorded | The approved version replaces the old one at a calm moment | F-WF-05, F-PL-04 | none | "Start this version now or at the quiet hour" |
| BP-12.4.1.1 | Check the approval still matches the version | SH-07 | Release requested | A changed version cannot go out on an old approval | F-CT-01, F-WF-05 | none | none |
| BP-12.4.1.2 | Pick the moment: now or at the quiet hour | SH-01 | Release requested | The owner picks, with a quiet-hour default | F-DC-04, F-PL-04 | none | "Start this version now or at the quiet hour" |
| BP-12.4.1.3 | Switch versions and record it | SH-07, SH-10 | Moment reached | Each later run names its version in the ledger | F-WF-05, F-VF-03 | none | none |
| BP-12.4.2 | Watch the first runs closely | SH-07, SH-01 | A version went live | The first runs are shown to the owner and compared with the tests | F-WF-08, F-CT-02 | none | "The first runs look different from the tests" |
| BP-12.4.2.1 | Keep the autonomy at ask-first for new versions | SH-07 | Version live | A new version earns its freedom again | F-CT-02 | none | none |
| BP-12.4.2.2 | Compare real results with the audit cases | SH-06 | First runs done | Anything unlike the tests raises a message | F-VF-06, F-AG-08 | none | "The first runs look different from the tests" |
| BP-12.4.3 | Roll back | SH-01, SH-11 | Owner or a check asks to go back | The previous approved version is live again within minutes | F-WF-05, F-CT-04 | none | "Go back to the earlier version" |
| BP-12.4.3.1 | Stop new runs of the bad version | SH-07 | Rollback requested | No new runs start while the switch happens | F-CT-04, F-WF-06 | none | none |
| BP-12.4.3.2 | Cancel its waiting actions in the outbox | SH-07, SH-01 | Rollback requested | Actions not yet sent are cancelled; sent ones are listed | F-CT-03 | none | "Go back to the earlier version" |
| BP-12.4.3.3 | Restore the earlier version and tell the owner | SH-01 | Outbox cleared | The owner is told what is live now and what was already sent | F-WF-05, F-AG-08 | none | none |
