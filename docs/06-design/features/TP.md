# Template features: detail

Detail for each template feature (F-TP-01 to F-TP-07). Features are declared in [README.md](README.md); tasks are in [TP-backlog.md](TP-backlog.md); diagrams are in [../sequence/TP.md](../sequence/TP.md).

A template is a recipe that someone already proved works, packaged so another business can start from it. It carries no private data. Every template goes through the same chain as any new recipe: build, independent Auditor check, owner approval of the exact version, then run. Decision messages follow the P2 format in [principles.md](../principles.md): one question under 20 words, 2 to 4 options, one recommendation, impact, risk and cost in plain words, "Explain first", a default if nobody answers, and undo.

## Template format

A template is one package with these parts.

| Part | What it holds |
|---|---|
| Recipe | "When X happens, Reeve does Y, and asks before Z" with its rules and bounds |
| Pack | The department pack it belongs to (nouns, statuses, card types, bounds) |
| Connectors needed | App names in plain words, with what each may do and which actions need approval |
| Sample data | Fake data only, with pseudonymous names, so the owner can try it safely |
| Tests | The cases the Auditor runs, including planted defects |
| Version | A number; an approved version is frozen |
| Licence | Who may copy it and whether credit is required |
| Language | Message language and currency it was written for, with notes on adapting |

## Business types

The gallery groups templates by the kind of business, in everyday words. The first list is a starting point and the gallery grows by real demand.

- Boarding house or rental rooms (rent collection, late reminders, instalments)
- Minimarket or kiosk (stock, expiry, supplier orders)
- Cafe or food stall (daily sales digest, stock, staff shifts)
- Online shop (orders, shipping updates, returns)
- Clinic or salon (bookings, reminders, follow-ups)
- Workshop or repair shop (job tracking, quotes, parts)
- Tutoring or small school (class schedule, fee reminders, parents' messages)
- Freelancer or small agency (leads, invoices, content)

## F-TP-01 Template gallery by business type

| Field | Detail |
|---|---|
| Who | SH-01 Owner (browses); SH-11 Reeve team (curates); SH-05 Builder agent (fits a template to the business) |
| Trigger | The owner opens "Start from a ready-made recipe" during first setup or later from Home, or says "I run a cafe" in chat. |
| Outcome in plain words | The owner sees ready-made recipes grouped by business type (boarding house, minimarket, cafe, online shop and so on). Each card says in one sentence what it does, what it needs (for example "WhatsApp and a spreadsheet"), what it costs to run, and whether Reeve has proof it works. One tap starts "Use this recipe", and Reeve fits it to the business with a few questions. |
| Data touched | Reads: template catalogue (public, no owner data), the business profile (type, language, apps connected). Writes: a new draft recipe for the owner, and a receipt that the template was chosen. |
| Failure cases | No template fits the business type: the owner sees "Nothing ready for a workshop yet. Describe what you need and Reeve will build it," and the request is counted for ranking. A template needs an app the owner has not connected: the card says which app and offers "Connect it now" or "Use a spreadsheet instead". The catalogue cannot load: the owner sees the last saved list marked "may be out of date". |
| Decision messages | "Pick a starting recipe": question "Which recipe should Reeve start from?"; 2 to 4 recipes as buttons plus "Build something else"; recommended is the best fit for the business type, with a one-line reason; shows cost per month and time to set up; default if unanswered after 3 days: nothing starts and the digest repeats the question once; undo: the draft is deleted with one tap, nothing ran. "Fit this recipe to my business": asks 1 to 3 plain questions such as opening hours and currency. |
| Processes served | BP-10.3 (pick a starting point), BP-9.3 (find what to automate next), BP-11.1 (understand the goal) |
| Sequence | SEQ-TP-01 in [sequence/TP.md](../sequence/TP.md) |
| Today | Planned. Confirmed against code: no gallery exists. Two pack definitions exist as starting material (rent collection and stock and expiry in the minimarket pack), so the first gallery entries can be built from them. |

## F-TP-02 Import workflow files from other automation tools

| Field | Detail |
|---|---|
| Who | SH-01 Owner (supplies the file); SH-05 Builder agent (translates); SH-06 Auditor agent (checks the result); SH-11 Reeve team (keeps the translation table) |
| Trigger | The owner drops a workflow file into "Bring your automations from another tool", or pastes a link to a public one. |
| Outcome in plain words | Reeve reads the file as untrusted data, never runs it, and turns it into a Reeve recipe in plain words. It shows three lists: "Reeve can do this", "Reeve can do this another way", and "Reeve cannot do this yet" (with the reason in business words). Only the translated recipe goes on to the normal build, audit and approval chain. The owner approves before anything runs. |
| Data touched | Reads: the uploaded file (treated as untrusted text), the connector catalogue and the translation table (public). Writes: a draft recipe, an import report, a count of unsupported parts per step type (feeds F-CN-17). Credentials inside the file are discarded and never stored. Pseudonyms replace any customer names or numbers found in sample data. |
| Failure cases | The file is not a workflow or is damaged: "This file could not be read. Nothing was changed." Most steps are unsupported: Reeve shows "We can build 3 of 11 steps" and offers to build the rest with an agent-built connector (F-CN-10) or to ask for the missing app (F-CN-17). The file contains hidden instructions to the agent or embedded code: it is quarantined, the owner sees "This file tried to give Reeve orders. Reeve ignored them", and the finding is logged (P6). The file contains a key or password: it is removed and the owner is told to change that key. |
| Decision messages | "Import what Reeve can": question "Import the parts Reeve can do?"; options "Import 3 of 11 steps", "Import and ask for the missing apps", "Cancel"; recommended is the first, because the rest would not run; impact lists which steps are missing; default if unanswered after 7 days: cancel, the file is deleted; undo: the draft is deleted. "Remove a secret found in your file": options "Remove it" and "Cancel the import"; recommended is remove. |
| Processes served | BP-11.4 (bring in work from other tools), BP-12.1 (audit with planted defects), BP-14.4 (build a missing connector) |
| Sequence | SEQ-TP-02 in [sequence/TP.md](../sequence/TP.md) |
| Today | Planned. Confirmed against code: none. Public sample data for design: the MIT-licensed Zie619/n8n-workflows collection has 2061 workflow files and 419 step types (counted by `scripts/count-n8n-nodes.mjs`, see the connector catalogue); design must expect most files to use at least one step Reeve will not support. No copied code or text from the n8n-io/n8n project (Sustainable Use License). |

## F-TP-03 Share a recipe as a template, without data

| Field | Detail |
|---|---|
| Who | SH-01 Owner (shares); SH-11 Reeve team (reviews listing); SH-03 Customer of the owner (their data must never leave); SH-10 Public verifier (can verify the shared recipe is the approved one) |
| Trigger | The owner taps "Share this recipe" on an approved recipe, or an agent suggests it after a recipe has run well for 30 days. |
| Outcome in plain words | Reeve creates a copy of the recipe with every private thing removed: customer names and numbers, prices the owner marked private, account links, keys, free-text notes. The owner sees a preview, "This is exactly what others will see", and approves it. The shared copy is a template with a link or a gallery listing, and a receipt proves it came from an approved version. |
| Data touched | Reads: the approved recipe version, the connectors it uses, the owner's privacy marks. Writes: a template record (recipe, pack, connector needs, fake sample data, tests, licence, language), a share link, a receipt. Never copied: customer data, credentials, logs, ledger entries, amounts from real runs. |
| Failure cases | A private detail is left in free text (a phone number in a message): plain code finds it, the owner sees "We found 2 private details and removed them. Check the preview". The owner approves, then wants it back: "Stop sharing" removes the listing and link; copies already made by others stay but get an update notice (F-TP-07). The recipe was never approved: the share button is off with "Approve it first". |
| Decision messages | "Share this recipe": question "Share a copy of this recipe, without your data?"; options "Share with a link", "List in the gallery", "Keep private"; recommended "Share with a link", because it is easy to stop; risk: others can copy the logic; cost: free; default if unanswered: nothing is shared; undo: stop sharing at any time. "Pick a licence": options "Anyone may copy", "Copy but credit me"; recommended "Copy but credit me". |
| Processes served | BP-15.4 (export and leave), BP-16.4 (maintain templates), BP-8.3 (protect customer data) |
| Sequence | SEQ-TP-03 in [sequence/TP.md](../sequence/TP.md) |
| Today | Planned. Confirmed against code: none for sharing. A share link for a verifiable decision exists (`packages/crew/src/share.ts`) and is the closest existing pattern; it shares proof, not recipes. |

## F-TP-04 Rank templates by real use

| Field | Detail |
|---|---|
| Who | SH-01 Owner (benefits); SH-11 Reeve team (owns the rule); SH-12 Funders and judges (see honest numbers) |
| Trigger | Every night, a count runs over finished runs; the gallery refreshes the order once a day. |
| Outcome in plain words | The gallery shows the most useful templates first, by real use: how many businesses kept the recipe running, how many runs finished without a held action or a failed audit, and how often owners undid it. A recipe someone merely opened does not count. Each card shows "Used by 12 businesses" only when the number is real. |
| Data touched | Reads: counts per template from run outcomes (no owner data, no message text, only counts and a template ID). Writes: a ranking table. A count under 5 businesses is shown as "New" without a number so nobody is identifiable. |
| Failure cases | Too little data: the gallery says "New" and sorts by editor pick; no invented numbers. Someone tries to inflate use with fake accounts: only businesses with at least one real approved run for 14 days count, and sudden jumps are held for review by the Reeve team. A template is used often but is undone often: it drops in rank and the owner of the template is told why. |
| Decision messages | "Hide a poor template": for the Reeve team, question "Remove this template from the top?"; options "Hide", "Keep", "Ask the author to fix"; recommended "Ask the author to fix"; default after 14 days: keep and flag; undo: restore ranking. |
| Processes served | BP-16.4 (maintain templates and connectors), BP-9.3 (find what to automate next) |
| Sequence | SEQ-TP-04 in [sequence/TP.md](../sequence/TP.md) |
| Today | Planned. Confirmed against code: none. [AWAITING DECISION: the minimum number of real runs and days before a template can show a use count.] |

## F-TP-05 Template safety review before a template is listed

| Field | Detail |
|---|---|
| Who | SH-06 Auditor agent (independent check); SH-11 Reeve team (final listing); SH-01 Owner (user of the listing); SH-05 Builder agent (fixes defects) |
| Trigger | Someone submits a template to the gallery, or an existing template changes. |
| Outcome in plain words | No template is listed until an independent Auditor has tested it with planted defects and a Reeve team member has read the review. The review looks for hidden instructions to agents, links to unknown sites, steps that spend money, steps that send messages without the outbox, and private data left inside. Owners see a badge "Checked by the Auditor on this date". |
| Data touched | Reads: the template (recipe, tests, sample data), the connector catalogue and risk levels. Writes: an audit report, a receipt, a listing status (Draft, In review, Listed, Rejected). |
| Failure cases | The Auditor misses a planted defect: the review fails and the template stays In review (FAILED AUDIT). The author does not answer for 30 days: the template is delisted with a notice to its users. A listed template later finds a problem: it is pulled at once and owners using it get "Pause and look" via F-TP-07. |
| Decision messages | "List this template": for the Reeve team, question "Add this checked template to the gallery?"; options "List", "Ask for changes", "Reject"; recommended depends on the audit result; default: stays In review; undo: delist at any time. |
| Processes served | BP-12.1 (audit with planted defects), BP-16.4 (maintain templates), BP-11.4 (bring in work from other tools) |
| Sequence | SEQ-TP-05 in [sequence/TP.md](../sequence/TP.md) |
| Today | Planned. Confirmed against code: the Auditor with planted defects exists (F-VF-01) and can be reused; no template-specific cases yet. |

## F-TP-06 Template localisation: language, currency, local apps

| Field | Detail |
|---|---|
| Who | SH-01 Owner; SH-05 Builder agent (adapts); SH-03 Customer of the owner (reads the messages) |
| Trigger | The owner starts a template whose language, currency or apps differ from the business profile. |
| Outcome in plain words | Reeve adapts a template to the owner: messages in Indonesian or English, rupiah and local number format, local dates, and local apps instead of foreign ones (for example a local payment method or marketplace in place of a global one). The owner sees the adapted messages before approving them. Unsupported local apps are listed honestly. |
| Data touched | Reads: the template, the business profile (language, currency, timezone, apps connected). Writes: a localised draft recipe and a list of replaced parts. |
| Failure cases | A needed local app has no connector yet: "Reeve cannot connect to this app yet. Use a spreadsheet for now, or ask for it." A translated message changes meaning (a price or a date): the Validator blocks it and shows the original beside the new text. Mixed language customers: Reeve asks which language to use for each customer group. |
| Decision messages | "Which language for customers?": question "Which language should customer messages use?"; options "Indonesian", "English", "Match each customer"; recommended "Match each customer"; default: Indonesian; undo: change any time before approval. |
| Processes served | BP-10.3 (pick a starting point), BP-2.2 (answer interest and give quotes) |
| Sequence | SEQ-TP-06 in [sequence/TP.md](../sequence/TP.md) |
| Today | Planned. Confirmed against code: Indonesian and English exist for owner screens (F-UX-07, Partial); no template-level localisation. |

## F-TP-07 Template update notices for owners who use it

| Field | Detail |
|---|---|
| Who | SH-01 Owner; SH-11 Reeve team; SH-05 Builder agent (prepares the new version); SH-06 Auditor agent |
| Trigger | A listed template gets a new version, a fix, or is pulled for a safety problem. |
| Outcome in plain words | Owners who started from a template get one plain message: what changed, why, and what it means for them. An update is never applied by itself. The owner can read a side-by-side recipe, approve the new version (a fresh audit and passkey approval apply), keep the old one, or stop using it. A safety pull pauses the recipe until the owner decides. |
| Data touched | Reads: which owners use which template version (counts and IDs only on the owner's own side). Writes: update notices, a new draft version per owner, receipts. |
| Failure cases | The owner has edited the recipe since starting: Reeve shows which of their changes would be lost and offers "Merge my changes" or "Keep mine". The update fails the Auditor for this owner's setup: the old version stays and the owner is told. A notice is ignored: it repeats in the digest at most once a week, and a safety pull pauses the recipe after 3 days with the owner told. |
| Decision messages | "Update this recipe?": question "A new version of your reminder recipe is ready. Update?"; options "Update", "Keep mine", "Show me what changed"; recommended "Update" with the reason from the change note; default after 7 days: keep the old version; for a safety pull the default is pause; undo: roll back to the previous version. |
| Processes served | BP-16.4 (maintain templates), BP-12.4 (release and roll back), BP-11.5 (change an existing automation) |
| Sequence | SEQ-TP-07 in [sequence/TP.md](../sequence/TP.md) |
| Today | Planned. Confirmed against code: version freezing exists in part (F-WF-05, Partial); no template link. |
