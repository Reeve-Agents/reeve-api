# BP-8 Stay compliant and protected

How the business keeps its licences, contracts, customer data and records in order, with proof. Level 2 rows are declared in [README.md](README.md); this file declares levels 3 and 4.

Rules that apply to every row here:

- Reeve drafts and reminds; it does not give legal advice. Every legal fact below that is not confirmed is marked `[AWAITING DATA: ...]` and a person who knows the rule must confirm it.
- Anything about a person is replaced by a pseudonym before text leaves Reeve (F-VF-07).
- Anything that would send a document or message to an authority or a counterparty is a draft until the owner approves it.

## BP-8.1 Track licences and permits

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-8.1.1 | List the licences and permits the business holds | SH-01, SH-07 | Setup, or the owner adds a new one | A list with name, number, issuer and expiry date | F-DP-10, F-CN-13 | Google Drive | "Add your licences" |
| BP-8.1.1.1 | Ask for a photo or file of each licence | SH-07, SH-01 | Setup | The owner uploads what they have in a few taps | F-DP-10, F-CN-13 | Google Drive, WhatsApp | "Add your licences" |
| BP-8.1.1.2 | Read the name, number and expiry date and ask the owner to confirm | SH-07, SH-01 | A file is uploaded | A confirmed record for each licence | F-DP-10, F-DC-01 | Google Drive | "Is this licence correct?" |
| BP-8.1.1.3 | Note which licences the business type usually needs | SH-07 | Setup | A suggestion list; each item is marked `[AWAITING DATA: which licences apply to each business type and place]` until confirmed | F-DP-10, F-AG-06 | none | "Do you need this licence?" |
| BP-8.1.2 | Remind before a licence expires | SH-07, SH-01 | A lead time before expiry, chosen by the owner | The owner hears early enough to renew | F-DP-10, F-DC-04 | WhatsApp, Telegram, Google Calendar | none |
| BP-8.1.2.1 | Set reminder dates from the expiry date | SH-07 | A licence record is confirmed | Calendar entries at the lead times the owner chose | F-DP-10, F-WF-03 | Google Calendar | "How early should we remind you?" |
| BP-8.1.2.2 | Prepare a renewal checklist and draft forms | SH-07 | A reminder date arrives | A checklist of documents, fees and where to go, as a draft | F-DP-10, F-CN-13 | Google Drive | "Start the renewal?" |
| BP-8.1.2.3 | Mark the renewal done and store the new licence | SH-01, SH-07 | Owner reports the renewal | The record shows the new expiry date | F-DP-10, F-VF-03 | Google Drive | none |

## BP-8.2 Keep contracts and documents

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-8.2.1 | Store each contract | SH-01, SH-04 | A contract is signed or uploaded | One place for every contract, with the key facts beside it | F-DP-10, F-CN-13 | Google Drive | none |
| BP-8.2.1.1 | File the document under the right counterparty | SH-07 | A file is uploaded | The file sits in the folder of the supplier, tenant, staff member or customer | F-CN-13, F-DP-10 | Google Drive | none |
| BP-8.2.1.2 | Pull out parties, dates, amounts and notice periods | SH-07, SH-01 | A file is filed | A short summary the owner confirms | F-DP-10, F-AG-06 | Google Drive, Google Docs | "Are these contract details right?" |
| BP-8.2.2 | Watch the dates that matter | SH-07 | Daily clock | The owner is warned before a renewal or notice window closes | F-DP-10, F-DP-07 | Google Calendar | none |
| BP-8.2.2.1 | Flag renewal and notice windows | SH-07 | A date comes within the lead time | A message that says what happens if the owner does nothing | F-DP-10, F-DC-04 | WhatsApp, Telegram | "Renew, change or end this contract?" |
| BP-8.2.2.2 | Draft a message to the other side | SH-07 | Owner chooses to change or end | A draft for the owner to approve; it is never sent alone | F-DP-10, F-VF-02, F-CT-01 | Gmail, WhatsApp | "Approve this message to the supplier" |
| BP-8.2.3 | Draft a standard document | SH-07, SH-01 | Owner asks for a standard letter or agreement | A draft from a saved template, with blanks filled from business data | F-DP-10, F-TP-01 | Google Docs | "Approve this document" |
| BP-8.2.3.1 | Fill the template from business data | SH-07 | Owner asks | A draft where names, amounts and dates come from the records | F-DP-10, F-VF-02 | Google Docs | none |
| BP-8.2.3.2 | Mark that a qualified person should read it if the stakes are high | SH-07 | Draft is ready | A note on the draft: `[AWAITING DATA: which document types need a lawyer or notary]` | F-DP-10, F-DC-03 | none | "Get this document reviewed?" |

## BP-8.3 Protect customer data

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-8.3.1 | Collect only what is needed | SH-01, SH-03 | A new automation is designed, or a form is added | Each automation uses only the customer data it needs | F-DP-10, F-AG-06 | none | none |
| BP-8.3.1.1 | List the customer data each automation reads | SH-05, SH-06 | A recipe is drafted | A plain list such as name, phone, rent amount | F-WF-02, F-AG-01 | none | none |
| BP-8.3.1.2 | Remove fields the automation does not need | SH-05 | The list is reviewed | A smaller list, and a note on why each remaining item is needed | F-AG-01, F-VF-06 | none | "Do you need to keep this detail?" |
| BP-8.3.2 | Replace personal details before text leaves Reeve | SH-07 | Any text is sent to a model or an outside service | The outside service sees pseudonyms, not names or phone numbers | F-VF-07, F-AG-07 | none | none |
| BP-8.3.2.1 | Swap names, phones and addresses for pseudonyms | SH-07 | Text is about to leave Reeve | A copy of the text with pseudonyms and a private key table kept in Reeve | F-VF-07 | none | none |
| BP-8.3.2.2 | Check the outgoing text for any raw personal detail | SH-06 | Text is about to leave Reeve | Sending is blocked and reported if a raw detail is found | F-VF-07, F-VF-02 | none | none |
| BP-8.3.3 | Handle a request to see or erase data | SH-03, SH-01, SH-13 | A customer asks, or a rule requires it | The customer's data is shown or erased, and the owner can prove it was done | F-DP-10, F-VF-03 | Gmail, WhatsApp | "Erase this customer's data?" |
| BP-8.3.3.1 | Confirm who is asking | SH-01, SH-03 | A request arrives | The agent is sure the request is from the person concerned | F-DP-10, F-CT-06 | WhatsApp, Gmail | "Is this the customer?" |
| BP-8.3.3.2 | Find every place the data is kept | SH-07 | Identity is confirmed | A list of tables, files and connected apps that hold the data | F-DP-10, F-CN-14, F-CN-13 | Google Drive, Google Sheets | none |
| BP-8.3.3.3 | Erase or export, then record a receipt that holds no personal data | SH-07, SH-01 | Owner approves | The data is gone or handed over, and a receipt says so; transaction records stay without the name for the periods in the [retention finding](../rnd/findings/retention.md) (KEP-23) `[AWAITING DATA: legal confirmation, T-RD-048]` | F-DP-10, F-VF-03 | Google Drive, Google Sheets | "Erase this customer's data?" |

## BP-8.4 Keep records and proof

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-8.4.1 | Write a receipt for every action | SH-07, SH-01 | Any approved action runs | A permanent note of what was done, which version, who approved | F-VF-03, F-CT-03 | none | none |
| BP-8.4.1.1 | Record the action, its version and the approver | SH-07 | An action runs | A receipt with no private details in it | F-VF-03, F-WF-05 | none | none |
| BP-8.4.1.2 | Link the receipt to the one before it | SH-07 | A receipt is written | Any later change to history is detectable | F-VF-03 | none | none |
| BP-8.4.2 | Anchor and publish the proof | SH-10, SH-07 | Scheduled clock | Anyone can check that history was not changed | F-VF-04, F-VF-05 | a test blockchain | none |
| BP-8.4.2.1 | Anchor the summary of receipts on a testnet | SH-07 | Scheduled clock | A public stamp of the day's records | F-VF-04 | a test blockchain | none |
| BP-8.4.2.2 | Publish a verification page | SH-10 | An anchor is made | A page where a public verifier can check one decision | F-VF-05 | none | "Share this proof page?" |
| BP-8.4.3 | Answer a request from an auditor or regulator | SH-13, SH-01 | The owner or a regulator asks | A report that proves the facts without showing private data | F-VF-05, F-DP-10 | Google Drive | "Share this report?" |
| BP-8.4.3.1 | Collect the receipts for the period asked | SH-07 | A request arrives | A list of receipts and their proof | F-VF-03, F-VF-05 | none | none |
| BP-8.4.3.2 | Build the report and ask the owner before sharing | SH-07, SH-01 | List is collected | A report ready to share, held until the owner agrees | F-VF-05, F-DC-01 | Gmail, Google Drive | "Share this report?" |

## BP-8.5 Guard accounts and money

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-8.5.1 | Protect sign-in and approvals | SH-01, SH-02 | Setup, and each month | Only the right people can sign in and approve | F-CT-01, F-CT-06 | none | none |
| BP-8.5.1.1 | Require a passkey for every approval | SH-01 | Any approval request | An approval cannot be given without the owner's device | F-CT-01 | none | none |
| BP-8.5.1.2 | List who has access and what they can do | SH-07, SH-01 | Monthly clock | The owner sees the list and removes anyone who should not be there | F-CT-06, F-UX-01 | none | "Does this person still need access?" |
| BP-8.5.2 | Keep spending inside the limits | SH-07, SH-01, SH-09 | A step would spend money | No step spends past the owner's limits | F-CT-05, F-CN-05 | Stripe, Xendit | none |
| BP-8.5.2.1 | Stop any step that would pass a limit | SH-07 | A step would spend money | The step is held and nothing is spent | F-CT-05, F-CT-07 | none | "Allow this spend?" |
| BP-8.5.2.2 | Warn the owner when spending nears a limit | SH-07, SH-01 | Spending reaches a share of the limit | A warning with the amount and what drove it | F-CT-05, F-DC-04 | WhatsApp, Telegram | "Raise the spending limit?" |
| BP-8.5.3 | Respond to odd activity | SH-07, SH-01 | A check sees an unusual pattern | Risky work stops until the owner looks | F-CT-04, F-PL-07 | WhatsApp, Telegram | "Pause everything now?" |
| BP-8.5.3.1 | Spot the unusual pattern | SH-07 | Any run | A flag such as many messages at once or a new device | F-PL-07, F-CT-04 | none | none |
| BP-8.5.3.2 | Pause all automations and tell the owner | SH-07, SH-01 | A flag is raised | Every automation is paused with one reason in plain words | F-CT-04, F-DC-02 | WhatsApp, Telegram | "Pause everything now?" |
| BP-8.5.3.3 | Review and resume step by step | SH-01, SH-07 | Owner has checked | Automations restart one at a time, lowest risk first | F-CT-04, F-CT-02 | none | "Resume this automation?" |
