# BP-10 Onboard and set up Reeve: levels 3 and 4

How a new owner goes from sign-up to one working, checked and approved automation. This is the guided first setup (F-UX-09). Technical steps such as passkeys, sign-in pages and the vault are handled by Reeve and explained as short decision messages. Levels 1 and 2 are declared in [README.md](README.md).

## BP-10.1 Sign up and confirm identity

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-10.1.1 | Create the account | SH-01 | Owner opens Reeve for the first time | An account exists with a name, a language and a timezone | F-UX-09, F-UX-07 | none | "Pick your language" |
| BP-10.1.1.1 | Ask for a name, business name and contact | SH-01 | Sign-up screen opened | The owner types three short answers, nothing more | F-UX-09 | none | none |
| BP-10.1.1.2 | Set Indonesian or English and the timezone | SH-01 | Contact saved | Every screen and message from now on uses the owner's language | F-UX-07 | none | "Pick your language" |
| BP-10.1.1.3 | Confirm the contact by a one-time code | SH-01 | Contact saved | Reeve knows the contact is really the owner's | F-UX-09, F-CT-01 | WhatsApp or email | none |
| BP-10.1.2 | Protect the account with a passkey | SH-01 | Contact confirmed | The owner's phone or laptop becomes the key for every approval | F-CT-01, F-UX-09 | none | "Set up your passkey" |
| BP-10.1.2.1 | Explain in one sentence why a passkey is used | SH-01 | Passkey step opened | The owner knows approvals need their own device | F-DC-03, F-CT-01 | none | "Explain first: what is a passkey" |
| BP-10.1.2.2 | Register the passkey on the owner's device | SH-01 | Owner agrees | One tap proves the owner; no password to remember | F-CT-01 | none | "Set up your passkey" |
| BP-10.1.2.3 | Offer a second device as a backup | SH-01 | Passkey registered | The owner can still approve if a phone is lost | F-CT-01, F-UX-05 | none | "Add a backup device now or later" |
| BP-10.1.3 | Accept terms and privacy in plain words | SH-01, SH-13 | Account created | The owner has read a short summary and agreed, with a copy saved | F-VF-07, F-UX-09 | none | "Agree to how Reeve handles your data" |
| BP-10.1.3.1 | Show a one-page summary of what Reeve does with data | SH-01 | Terms step opened | The owner sees what stays private and what is pseudonymised | F-VF-07, F-DC-03 | none | "Explain first: what leaves Reeve" |
| BP-10.1.3.2 | Record the owner's agreement as a receipt | SH-01, SH-10 | Owner agrees | A dated receipt exists for the agreement | F-VF-03 | none | none |

## BP-10.2 Describe the business

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-10.2.1 | Hold a short conversation about the business | SH-01, SH-07 | Account ready | A first picture of what the business sells, to whom and how | F-AG-03, F-AG-06 | none | "Tell Reeve about your business" |
| BP-10.2.1.1 | Ask what the business does, in the owner's own words | SH-01, SH-07 | Conversation started | One free-text answer or voice note is captured | F-AG-03, F-DC-05 | none | none |
| BP-10.2.1.2 | Ask follow-up questions only where needed | SH-07 | Answer captured | At most a handful of extra questions, each with buttons | F-AG-03, F-DC-01 | none | "Which of these describes you" |
| BP-10.2.1.3 | Detect the business type and propose a fit | SH-07 | Questions answered | Reeve names the closest business type and why | F-AG-06, F-TP-01 | none | "Is this your kind of business" |
| BP-10.2.2 | Write down the profile the owner confirms | SH-01 | Conversation finished | A readable business profile the owner can correct | F-AG-06, F-UX-01 | none | "Check your business profile" |
| BP-10.2.2.1 | Draft the profile: offers, prices, hours, areas, people | SH-07 | Conversation finished | A one-screen profile in plain words | F-AG-06 | none | none |
| BP-10.2.2.2 | Mark every unknown fact as missing, never guess | SH-06 | Profile drafted | Gaps are shown as open questions, not invented values | F-AG-06, F-VF-02 | none | "Fill in the missing details" |
| BP-10.2.2.3 | Save the profile after the owner confirms | SH-01 | Owner confirms | The profile is stored as business memory the owner can edit later | F-AG-06, F-VF-03 | none | "Check your business profile" |
| BP-10.2.3 | Set the first limits and comfort level | SH-01 | Profile confirmed | Spending limits and how much Reeve may do alone are chosen | F-CT-05, F-CT-02 | none | "How careful should Reeve be" |
| BP-10.2.3.1 | Offer three comfort levels with a safe default | SH-01 | Profile confirmed | The owner picks "ask me first", "ask for money and messages" or "ask for big things" | F-CT-02, F-DC-04 | none | "How careful should Reeve be" |
| BP-10.2.3.2 | Set a monthly spending cap, starting at zero | SH-01 | Comfort level picked | No cost can happen without the owner raising the cap | F-CT-05 | none | "Set your monthly spending limit" |

## BP-10.3 Pick a starting point

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-10.3.1 | Suggest templates and department packs for this business | SH-01, SH-07 | Business type known | A short list of ready-made starting points, ranked by real use | F-TP-01, F-TP-04, F-DP-01 | none | "Pick a starting template" |
| BP-10.3.1.1 | Rank templates by business type and past use | SH-07 | Business type known | The best three fit the owner's type and language | F-TP-04, F-TP-06 | none | none |
| BP-10.3.1.2 | Show each template as a plain sentence | SH-01 | Shortlist ready | "When X happens, Reeve does Y, and asks before Z" for each | F-WF-01, F-TP-01 | none | "Pick a starting template" |
| BP-10.3.1.3 | Hide templates that fail the safety review | SH-06 | Shortlist ready | Only reviewed templates are shown | F-TP-05 | none | none |
| BP-10.3.2 | Adapt the choice to this business | SH-07, SH-01 | Template picked | Names, prices, language and currency are filled in from the profile | F-TP-06, F-AG-06 | none | "Check the adapted template" |
| BP-10.3.2.1 | Replace placeholders with the owner's facts | SH-07 | Template picked | The template speaks about this business, not a sample one | F-TP-06, F-AG-06 | none | none |
| BP-10.3.2.2 | Swap in local apps and currency | SH-07 | Placeholders filled | Rupiah, local payment methods and chat apps are used | F-TP-06, F-CN-02 | WhatsApp, Telegram | none |
| BP-10.3.2.3 | Show what will change and what will not | SH-01 | Adaptation done | The owner sees a before-and-after in plain words | F-WF-01, F-DC-03 | none | "Check the adapted template" |
| BP-10.3.3 | Start without a template | SH-01, SH-05 | Owner prefers to describe a goal | The owner's own request becomes the starting point | F-AG-02, F-TP-01 | none | "Describe what you want" |
| BP-10.3.3.1 | Offer a free-text box next to the gallery | SH-01 | Gallery opened | The owner can skip the gallery at any time | F-AG-02, F-UX-09 | none | none |
| BP-10.3.3.2 | Pass the request to the build process | SH-05 | Request written | The Builder receives the goal and the profile | F-AG-02, F-AG-01 | none | none |

## BP-10.4 Connect the first apps

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-10.4.1 | Find which apps the owner already uses | SH-01, SH-07 | Starting point chosen | A short list of the apps this automation needs | F-CN-01, F-CN-17 | none | "Which of these apps do you use" |
| BP-10.4.1.1 | List the apps the chosen starting point needs | SH-07 | Starting point chosen | The owner sees only apps that matter now | F-CN-01 | none | none |
| BP-10.4.1.2 | Ask which ones the owner already has | SH-01 | List shown | Yes or no per app, with a way to ask for a missing app | F-CN-17 | none | "Which of these apps do you use" |
| BP-10.4.1.3 | Note requests for apps Reeve cannot reach yet | SH-11 | Owner names a missing app | The request is counted in the connector demand list | F-CN-17 | none | none |
| BP-10.4.2 | Give consent app by app | SH-01, SH-08 | Owner picks an app | Each app is linked after the owner reads what it may do | F-CN-01, F-PL-06 | Chat apps, email, calendar, spreadsheets | "Allow Reeve to use this app" |
| BP-10.4.2.1 | Show the allowed actions in plain words | SH-01 | App picked | A list such as "read new messages" and "send a message after you approve" | F-CN-01, F-DC-03 | none | "Allow Reeve to use this app" |
| BP-10.4.2.2 | Send the owner to the app's own sign-in page | SH-01, SH-08 | Owner agrees | The owner signs in at the app, never inside Reeve | F-CN-01 | App's sign-in page | none |
| BP-10.4.2.3 | Store the credential in the vault | SH-08 | Sign-in done | The credential is kept safely and never shown again | F-PL-06, F-CN-01 | none | none |
| BP-10.4.3 | Test each connection with a harmless action | SH-07, SH-01 | App linked | Reeve proves it can reach the app, without changing anything real | F-CN-11, F-CN-01 | Linked app, test mode where offered | "Run a safe test" |
| BP-10.4.3.1 | Run a read-only check | SH-07 | App linked | Reeve reads one item and shows it to the owner | F-CN-11 | Linked app | none |
| BP-10.4.3.2 | Send a test message to the owner only | SH-07, SH-01 | Read check passed | The owner receives a clearly marked test message | F-CN-02, F-VF-02 | Telegram, WhatsApp, email | "Run a safe test" |
| BP-10.4.3.3 | Record the result in the connection list | SH-07 | Test finished | Each app shows green, yellow or red in plain words | F-CN-11, F-PL-07 | none | none |

## BP-10.5 Go live with one automation

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-10.5.1 | Build the first automation | SH-05, SH-01 | Apps connected | A first recipe and its tested code are ready for checking | F-AG-01, F-WF-01 | none | "Review your first recipe" |
| BP-10.5.1.1 | Hand the profile and starting point to the Builder | SH-05 | Apps connected | The Builder has everything it needs in one brief | F-AG-01, F-AG-06 | none | none |
| BP-10.5.1.2 | Show the draft recipe in plain words | SH-01 | Builder finished | The owner reads one sentence per rule and can correct it | F-WF-01, F-UX-02 | none | "Review your first recipe" |
| BP-10.5.1.3 | Test the code in the sandbox | SH-05 | Recipe confirmed | The code passes its own tests before anyone else sees it | F-PL-03, F-VF-06 | none | none |
| BP-10.5.2 | Check and approve it | SH-06, SH-01 | Build finished | An independent check passed and the owner approved one exact version | F-VF-01, F-CT-01 | none | "Approve this version" |
| BP-10.5.2.1 | Hand the build to the independent Auditor | SH-06 | Build finished | The Auditor receives the code and recipe, not the Builder's notes | F-VF-01 | none | none |
| BP-10.5.2.2 | Show the audit result in plain words | SH-01 | Audit passed | "Reeve tried 12 known mistakes and caught all of them" style summary | F-VF-01, F-DC-03 | none | none |
| BP-10.5.2.3 | Approve with a passkey | SH-01 | Audit passed | The owner approves this exact version once | F-CT-01, F-DC-01 | none | "Approve this version" |
| BP-10.5.3 | Start at the lowest autonomy and watch | SH-01, SH-07 | Version approved | The first runs ask before every action, and the owner sees them happen | F-CT-02, F-CT-03, F-WF-08 | none | "Let Reeve act on its own for this task" |
| BP-10.5.3.1 | Set the autonomy ladder to ask-first | SH-07 | Version approved | Every outgoing action waits for the owner at first | F-CT-02 | none | none |
| BP-10.5.3.2 | Run once in front of the owner | SH-07, SH-01 | Autonomy set | The owner sees the run, its result and a receipt | F-WF-08, F-VF-03 | Linked app | none |
| BP-10.5.3.3 | Offer a higher autonomy step after enough good runs | SH-01 | Several runs approved without edits | The owner is asked whether Reeve may do this task alone | F-CT-02, F-DC-04 | none | "Let Reeve act on its own for this task" |
