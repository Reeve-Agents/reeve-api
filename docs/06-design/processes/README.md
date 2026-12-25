# Business processes

Everything a small business does, and everything Reeve does for it, as a tree of processes. Level 1 is the largest ("Run the business day"), level 4 the smallest (one step an agent or a person can finish in one sitting). Each process names who is involved, what starts it, what the owner gets in plain words, which features and connectors serve it, and which decision messages it raises.

Hans, 2026-12-20: finish development from a full declaration first, and business automation is wider than marketing or content. A website request is one case among many.

## How the tree is written

| Level | Example shape | Declared in |
|---|---|---|
| 1 | `BP-1` | This file |
| 2 | `BP-1.2` | This file |
| 3 | `BP-1.2.3` | One file per level 1: `L1-NN-<name>.md` |
| 4 | `BP-1.2.3.4` | The same file as its level 3 |

- A process ID is declared once, as the first cell of a table row. Everywhere else it is only mentioned.
- Stakeholders (`SH-01` and so on) are in [stakeholders.md](../stakeholders.md). Features (`F-AREA-NN`) are in [features/README.md](../features/README.md). Connectors are named in plain words and ranked in [connectors/README.md](../connectors/README.md).
- A decision message is named in quotes, for example "Approve this reminder text". Each one follows the P2 format in [principles.md](../principles.md): one question under 20 words, 2 to 4 options, one recommendation, impact in plain words, "Explain first", a default if unanswered, and undo. Worker 3 turns the names into screens.
- The column "Trigger" says what starts the process: a clock, an incoming message, a person, or another process.
- A process owned by the owner's business is marked in the "Side" column as **Business**. A process that Reeve itself performs for the owner or for the platform is **Reeve**.
- Tasks for this tree live in [processes-backlog.md](processes-backlog.md).

## Level 1 and level 2

| ID | Process | Side | SH | Outcome in plain words | F |
|---|---|---|---|---|---|
| BP-1 | Run the business day | Business | SH-01, SH-02, SH-07 | The owner starts the day knowing what needs a decision, and ends it knowing what happened | F-DP-07, F-UX-01, F-DC-03 |
| BP-1.1 | Start the day | Business | SH-01, SH-07 | One morning message: money due, orders, tasks, and the few decisions only the owner can make | F-DP-07, F-UX-01, F-DC-02 |
| BP-1.2 | Handle what comes in | Business | SH-01, SH-02, SH-03 | Every message, order and payment that arrived is sorted, answered or queued for the owner | F-CN-12, F-CN-02, F-DP-04 |
| BP-1.3 | Keep watch during the day | Business | SH-01, SH-07 | Problems and held actions reach the owner while they can still act | F-CT-07, F-WF-08, F-DC-04 |
| BP-1.4 | Close the day | Business | SH-01, SH-07 | A short summary of money, work done and tomorrow's plan, with open items carried over | F-DP-07, F-DP-12 |
| BP-1.5 | Pause, hand over, resume | Business | SH-01, SH-02 | The owner can stop everything at once, cover a holiday, or hand work to staff, then resume safely | F-CT-04, F-CT-06, F-DC-06 |
| BP-1.6 | Look after the whole business | Business | SH-01, SH-07, SH-15 | One look at one desk shows the few things that need the owner, and everything else was looked at | F-UX-10, F-DP-20 |
| BP-2 | Win customers | Business | SH-01, SH-03, SH-07 | More people find the business, get answers fast and buy | F-DP-03, F-DP-09, F-DP-04 |
| BP-2.1 | Know the people who might buy | Business | SH-01, SH-03 | A tidy list of leads and customers, kept current, with consent respected | F-DP-09, F-CN-15, F-AG-06 |
| BP-2.2 | Answer interest and give quotes | Business | SH-03, SH-07 | A prospect gets a correct, friendly answer or quote in minutes, in their language | F-DP-04, F-DP-09, F-VF-02 |
| BP-2.3 | Promote | Business | SH-01, SH-03 | Offers and campaigns go out as checked drafts the owner approved | F-DP-03, F-AS-01, F-CN-06 |
| BP-2.4 | Sell | Business | SH-03, SH-01 | Listings, orders and payment links are live on the places customers use | F-CN-06, F-CN-05, F-DP-05 |
| BP-2.5 | Bring customers back | Business | SH-03, SH-01 | Past customers hear from the business at the right time, never too often | F-DP-09, F-DP-03, F-CN-02 |
| BP-2.6 | Work with brands | Business | SH-01, SH-03, SH-07 | A creator knows what was promised to which brand, delivers it, and is paid | F-DP-19, F-DP-14 |
| BP-3 | Fulfil and deliver | Business | SH-01, SH-02, SH-04 | What was sold gets prepared, sent and received without mistakes | F-DP-05, F-CN-18, F-CN-07 |
| BP-3.1 | Take and confirm orders | Business | SH-03, SH-02 | Each order is recorded once, confirmed to the customer and passed to whoever prepares it | F-DP-05, F-CN-12, F-WF-03 |
| BP-3.2 | Keep stock right | Business | SH-02, SH-01 | Stock levels and expiry dates are known, and low stock raises a clear message | F-DP-05, F-CN-07, F-CN-14 |
| BP-3.3 | Buy from suppliers | Business | SH-04, SH-01 | Supplier orders go out as approved drafts and deliveries are matched to what was ordered | F-DP-05, F-CN-03, F-CT-02 |
| BP-3.4 | Pack, ship and deliver | Business | SH-02, SH-03 | Parcels or deliveries get a courier, a tracking number and a customer update | F-CN-18, F-CN-02 |
| BP-3.5 | Fix returns and problems | Business | SH-03, SH-01 | Returns, damages and missing items are resolved with a refund, a replacement or an explanation | F-DP-04, F-CN-05, F-CT-02 |
| BP-3.6 | Fill and run a trip | Business | SH-01, SH-03, SH-04, SH-07 | Seats, deposits, papers and suppliers of a trip are in one place, and the day of decision is not missed | F-DP-18, F-DP-14 |
| BP-4 | Serve customers | Business | SH-03, SH-07 | Customers get help, keep their bookings and feel looked after | F-DP-04, F-CN-02, F-CN-15 |
| BP-4.1 | Answer questions | Business | SH-03, SH-07 | Common questions get an instant correct answer; unusual ones go to a person | F-DP-04, F-AG-06, F-VF-02 |
| BP-4.2 | Handle complaints | Business | SH-03, SH-01 | A complaint is acknowledged fast, its cause found, and the owner decides any remedy | F-DP-04, F-DC-01, F-CT-07 |
| BP-4.3 | Manage bookings and appointments | Business | SH-03, SH-02 | Customers book, change and cancel; the calendar and reminders stay correct | F-CN-15, F-CN-03, F-WF-03 |
| BP-4.4 | Gather feedback and reviews | Business | SH-03, SH-01 | Feedback is requested after service, summarised, and replies are drafted for approval | F-DP-04, F-CN-06, F-DP-12 |
| BP-4.5 | Look after regular customers | Business | SH-03, SH-01 | Tenants, members and subscribers get their regular notices and requests handled | F-DP-02, F-DP-04, F-CN-02 |
| BP-4.6 | Call someone | Business | SH-01, SH-03, SH-04, SH-07 | The owner makes the few calls that matter, prepared and written down | F-CN-25, F-DP-14 |
| BP-5 | Manage money | Business | SH-01, SH-09, SH-07 | Money in and out is billed, collected, paid, recorded and reported | F-DP-02, F-CN-05, F-CT-05 |
| BP-5.1 | Bill and collect | Business | SH-03, SH-09 | Invoices and reminders go out on time; late payers get a polite escalation | F-DP-02, F-CN-05, F-VF-02 |
| BP-5.2 | Pay bills and suppliers | Business | SH-01, SH-04, SH-09 | Bills are listed, due ones proposed for payment, and the owner approves each payment | F-CN-05, F-CT-01, F-CT-05 |
| BP-5.3 | Keep the books | Business | SH-01, SH-07 | Every sale and cost is recorded and matched to a bank or cash entry | F-CN-07, F-CN-04, F-DP-02 |
| BP-5.4 | Watch cash and budgets | Business | SH-01, SH-07 | The owner sees cash in the next weeks and spending stays inside the limits set | F-CT-05, F-DP-12, F-DP-07 |
| BP-5.5 | Taxes and statements | Business | SH-01, SH-13 | Tax figures and statements are prepared as drafts, with deadlines shown | F-DP-10, F-CN-07, F-CN-04 |
| BP-5.6 | Lend and set up instalments | Business | SH-03, SH-01 | Instalment plans are agreed, tracked and reminded, with the owner approving each plan | F-DP-02, F-CN-05, F-CT-02 |
| BP-5.7 | Get in money that has not come in | Business | SH-01, SH-03, SH-07 | Everyone who owes something is on one list, gets one kind text at the right time, and nobody who paid is asked again | F-DP-14, F-CN-02 |
| BP-5.8 | Know what each thing really earns | Business | SH-01, SH-07 | The owner sees what is left for each thing sold, and how sure the figure is | F-DP-15, F-CN-19 |
| BP-6 | Manage people | Business | SH-01, SH-02 | Staff are hired, scheduled, paid and given the right access | F-DP-08, F-CT-06 |
| BP-6.1 | Hire and welcome staff | Business | SH-01, SH-02 | A new person gets their role, access and first-week checklist | F-DP-08, F-CT-06, F-CN-16 |
| BP-6.2 | Schedule and track attendance | Business | SH-02, SH-01 | Shifts are drafted, swaps handled, and attendance is recorded | F-DP-08, F-CN-03, F-CN-02 |
| BP-6.3 | Pay staff | Business | SH-02, SH-01, SH-09 | A pay draft is prepared; the owner approves it; nothing is paid without that approval | F-DP-08, F-CT-01, F-CN-05 |
| BP-6.4 | Control who can do what | Business | SH-01, SH-02 | Each staff member sees and does only what their role allows | F-CT-06, F-CN-01 |
| BP-6.5 | Leave and leaving | Business | SH-02, SH-01 | Leave is requested and approved; when someone leaves, access is removed the same day | F-DP-08, F-CT-06 |
| BP-6.6 | Give one job to a person | Business | SH-01, SH-14, SH-07 | A job an AI cannot do gets done by a person, inside a budget, and the owner pays directly | F-DP-17, F-CT-08 |
| BP-7 | Create content and web presence | Business | SH-01, SH-03, SH-07 | The business has a face online that is accurate, on brand and current | F-DP-03, F-DP-11, F-AS-05 |
| BP-7.1 | Plan content | Business | SH-01, SH-07 | A simple calendar of what to say, to whom and when | F-DP-03, F-AG-06 |
| BP-7.2 | Make content | Business | SH-07 | Drafts of text, images and short videos exist, using the brand kit | F-AS-01, F-AS-02, F-AS-05 |
| BP-7.3 | Check and publish | Business | SH-06, SH-01 | A draft passes plain-code checks and the owner approval before it is posted | F-DP-03, F-VF-02, F-CT-01 |
| BP-7.4 | Build and keep a website | Business | SH-01, SH-03, SH-06 | A website is generated, audited, approved, published and kept accurate | F-AS-04, F-CN-08, F-DP-11 |
| BP-7.5 | Keep the brand consistent | Business | SH-01 | Logo, colours and tone are set once and every asset follows them | F-AS-05 |
| BP-7.6 | Measure reach | Business | SH-01, SH-07 | The owner sees which posts and pages brought customers, in plain words | F-DP-03, F-DP-12, F-CN-06 |
| BP-7.7 | Edit and learn from own content | Business | SH-01, SH-07 | Content is written, edited and improved in versions, from what worked in the owner's own posts | F-DP-19, F-AS-01, F-AS-02 |
| BP-7.8 | Be found by search | Business | SH-01, SH-03, SH-07 | Own pages and listings can be read by buyers and search engines, and say the words buyers use | F-DP-21, F-DP-16 |
| BP-7.9 | Change a fact once, everywhere | Business | SH-01, SH-15, SH-07 | A price, name, photo or opening time is changed once, and every place that shows the old one is dealt with | F-DP-22, F-CT-09 |
| BP-8 | Stay compliant and protected | Business | SH-01, SH-13 | Licences, contracts, privacy and records are in order, with proof | F-DP-10, F-VF-03, F-VF-07 |
| BP-8.1 | Track licences and permits | Business | SH-01, SH-13 | Expiry dates are listed with a reminder and the paperwork to renew | F-DP-10, F-CN-13 |
| BP-8.2 | Keep contracts and documents | Business | SH-01, SH-04 | Contracts are stored, key dates extracted, and renewals flagged | F-DP-10, F-CN-13, F-CN-04 |
| BP-8.3 | Protect customer data | Business | SH-03, SH-01, SH-13 | Customer data is minimised, pseudonymised before leaving Reeve, and erased on request | F-VF-07, F-DP-10, F-CN-01 |
| BP-8.4 | Keep records and proof | Business | SH-01, SH-10, SH-13 | Every action has a receipt, and anyone can verify a decision without seeing private data | F-VF-03, F-VF-04, F-VF-05 |
| BP-8.5 | Guard accounts and money | Business | SH-01, SH-09 | Passwords, approvals and spending are protected, and odd activity pauses things | F-CT-01, F-CT-05, F-CT-04 |
| BP-9 | Plan and improve the business | Business | SH-01, SH-07 | The owner sets goals, sees results, and learns what to automate next | F-DP-12, F-AG-02 |
| BP-9.1 | Set goals | Business | SH-01 | A few goals in plain words that agents can track | F-DP-12, F-AG-06 |
| BP-9.2 | Review results | Business | SH-01, SH-07 | A weekly review with the figures that matter and what changed | F-DP-12, F-DP-07 |
| BP-9.3 | Find what to automate next | Business | SH-01, SH-07 | Reeve spots repeated manual work and suggests recipes | F-AG-02, F-TP-01, F-DP-12 |
| BP-9.4 | Learn from mistakes | Business | SH-01, SH-06 | Each failure becomes a new check so it cannot repeat | F-VF-06, F-AG-08, F-DP-06 |
| BP-9.5 | Try one change and check it | Business | SH-01, SH-07 | A change is tried with a limit written before, and then kept or taken back | F-DP-16, F-DP-15 |
| BP-9.6 | Learn facts, wishes and habits | Business | SH-01, SH-07 | What Reeve learned is a list the owner can read, correct and delete | F-DP-16, F-AG-06 |
| BP-10 | Onboard and set up Reeve | Reeve | SH-01, SH-11 | A new owner goes from sign-up to a first working automation in one sitting | F-UX-09, F-TP-01 |
| BP-10.1 | Sign up and confirm identity | Reeve | SH-01 | An account with a passkey, a language and a timezone | F-UX-09, F-CT-01, F-UX-07 |
| BP-10.2 | Describe the business | Reeve | SH-01, SH-07 | A short conversation produces a business profile the owner confirms | F-AG-03, F-AG-06, F-DC-01 |
| BP-10.3 | Pick a starting point | Reeve | SH-01 | A template or department pack that fits the business type | F-TP-01, F-DP-01, F-TP-06 |
| BP-10.4 | Connect the first apps | Reeve | SH-01, SH-08 | The apps the owner already uses are linked with clear consent | F-CN-01, F-CN-02, F-CN-03 |
| BP-10.5 | Go live with one automation | Reeve | SH-01, SH-05, SH-06 | One automation is built, audited, approved and running at low autonomy | F-AG-01, F-VF-01, F-CT-02 |
| BP-11 | Build an automation | Reeve | SH-01, SH-05 | An owner request becomes a recipe and tested code | F-AG-02, F-AG-01, F-WF-01 |
| BP-11.1 | Understand the goal | Reeve | SH-01, SH-05 | The Builder asks the few questions it needs and restates the goal in plain words | F-AG-02, F-AG-03, F-DC-01 |
| BP-11.2 | Draft the recipe | Reeve | SH-05 | A recipe in the form "When X, Reeve does Y, and asks before Z" | F-WF-01, F-WF-02, F-WF-04 |
| BP-11.3 | Generate and test the code | Reeve | SH-05 | Code is made, tested in the sandbox, and packaged with its tests | F-AG-01, F-PL-03, F-VF-06 |
| BP-11.4 | Bring in work from other tools | Reeve | SH-01, SH-05 | An imported workflow file is translated, with unsupported parts listed plainly | F-TP-02, F-CN-10 |
| BP-11.5 | Change an existing automation | Reeve | SH-01, SH-05, SH-06 | A change creates a new version that must be audited and approved again | F-WF-05, F-VF-06, F-CT-01 |
| BP-12 | Check and approve | Reeve | SH-06, SH-01 | Nothing runs for real until an independent check and the owner approved it | F-VF-01, F-CT-01 |
| BP-12.1 | Audit with planted defects | Reeve | SH-06 | The Auditor tests with known defects and a new automation passes only if all are caught | F-VF-01, F-VF-06, F-DP-06 |
| BP-12.2 | Ask the owner to approve | Reeve | SH-01 | The owner approves one exact version with a passkey | F-CT-01, F-DC-01, F-DC-02 |
| BP-12.3 | Validate every message | Reeve | SH-06, SH-03 | Plain code checks each outgoing message for prices, dates, names and tone | F-VF-02, F-VF-07 |
| BP-12.4 | Release and roll back | Reeve | SH-01, SH-11 | An approved version goes live, and the owner can return to the previous one | F-WF-05, F-CT-03 |
| BP-13 | Run and watch automations | Reeve | SH-07, SH-01 | Approved automations run on time, safely, with proof | F-WF-06, F-CT-03, F-VF-03 |
| BP-13.1 | Start a run | Reeve | SH-07 | A clock, an incoming event or the owner starts the right version | F-WF-03, F-CN-12, F-PL-04 |
| BP-13.2 | Send through the outbox | Reeve | SH-07, SH-01 | Outgoing actions wait in the outbox with an undo window, and run only once | F-CT-03, F-CT-02 |
| BP-13.3 | Handle failures | Reeve | SH-07, SH-01 | A failing step retries, then holds and asks, and never repeats a finished action | F-WF-06, F-CT-07, F-DC-04 |
| BP-13.4 | Control cost and limits | Reeve | SH-01, SH-11 | Spend stays under the limits and the owner sees the cost in plain words | F-CT-05, F-AG-07, F-PL-07 |
| BP-13.5 | Record proof | Reeve | SH-10, SH-01 | Each run adds receipts to the ledger; the root is anchored on a testnet | F-VF-03, F-VF-04, F-VF-05 |
| BP-14 | Connect apps | Reeve | SH-01, SH-08 | The owner links, uses and removes apps safely | F-CN-01, F-CN-09, F-CN-10 |
| BP-14.1 | Choose an app | Reeve | SH-01 | The owner finds the app they use, or asks for one that is missing | F-CN-01, F-CN-17 |
| BP-14.2 | Consent and credentials | Reeve | SH-01, SH-08 | The owner sees in plain words what the app may do, and the credential is stored in the vault | F-CN-01, F-PL-06 |
| BP-14.3 | Keep connections healthy | Reeve | SH-01, SH-08 | Expiring or broken connections are noticed early and reconnected with one tap | F-CN-11, F-PL-07 |
| BP-14.4 | Build a missing connector | Reeve | SH-05, SH-06, SH-01 | An agent writes a narrow connector, the Auditor checks it, and the owner approves it | F-CN-10, F-CN-09, F-VF-01 |
| BP-14.5 | Revoke and remove | Reeve | SH-01, SH-08 | Removing an app stops every automation that used it and deletes its credential | F-CN-01, F-CT-04, F-PL-06 |
| BP-14.6 | Connect an own place with an own key | Reeve | SH-01, SH-15, SH-08 | The owner's shop, web shop or account is read with the owner's own key, from the owner's own computer | F-CN-20, F-CN-21, F-CN-22, F-CN-24 |
| BP-14.7 | Use an outside source | Reeve | SH-01, SH-08 | The owner asks search, news or official figures, one source at a time, and sees source, day and price | F-CN-23, F-CN-24 |
| BP-14.8 | Change something in an own place | Reeve | SH-01, SH-15, SH-07 | An approved change happens in the place once, behind a brake, with the way back known before | F-CT-09, F-CN-20, F-CN-21, F-CN-22 |
| BP-14.9 | Bring in a file | Reeve | SH-01, SH-15, SH-07 | A file the owner downloaded is read right, or refused with a reason, and no buyer is kept | F-CN-19, F-CN-24 |
| BP-15 | Bill and support the owner | Reeve | SH-01, SH-11, SH-09 | Fair pricing, clear invoices and quick help | F-CT-05, F-UX-01 |
| BP-15.1 | Choose a plan | Reeve | SH-01 | The owner sees what each plan includes and what it costs, in rupiah | F-CT-05, F-UX-07 |
| BP-15.2 | Pay Reeve | Reeve | SH-01, SH-09 | Payment in test mode for now, with a receipt; no crypto payments in Indonesia | F-CN-05, F-VF-03 |
| BP-15.3 | Get help | Reeve | SH-01, SH-11 | A question reaches a human or an agent and gets an answer with the owner's context | F-DC-05, F-AG-08 |
| BP-15.4 | Export and leave | Reeve | SH-01 | The owner can take their data and recipes out and close the account | F-TP-03, F-PL-08 |
| BP-16 | Operate the Reeve platform | Reeve | SH-11, SH-12, SH-13 | The platform stays up, safe and honest about what it can do | F-PL-07, F-PL-08 |
| BP-16.1 | Release and deploy | Reeve | SH-11 | Each release passes checks, has a rollback, and is described in plain words | F-PL-08, F-PL-02 |
| BP-16.2 | Watch and respond | Reeve | SH-11 | Failures, slow runs and cost spikes raise an alert and have a written response | F-PL-07, F-CT-04 |
| BP-16.3 | Back up and restore | Reeve | SH-11 | Data is backed up and a restore is tried on a schedule | F-PL-08, F-PL-02 |
| BP-16.4 | Maintain templates and connectors | Reeve | SH-11, SH-08 | The template gallery and connector catalogue stay current, ranked by real use | F-TP-04, F-TP-07, F-CN-17 |
| BP-16.5 | Earn trust | Reeve | SH-10, SH-12, SH-13 | Public reports, security reviews and honest status for funders and regulators | F-VF-05, F-PL-07 |
| BP-16.6 | Keep the cards of places true | Reeve | SH-11, SH-15, SH-05, SH-06 | Each place is described by one card that is checked against recorded answers and the terms of the place | F-CN-24, F-UX-11 |

## Level 3 and level 4 files

Each level 1 has one file that declares its levels 3 and 4. Files are named in code style, not linked, so that each one can be reviewed on its own.

| File | Level 1 | L3 rows | L4 rows |
|---|---|---|---|
| [L1-01-run-the-business-day.md](L1-01-run-the-business-day.md) | BP-1 | 16 | 42 |
| [L1-02-win-customers.md](L1-02-win-customers.md) | BP-2 | 18 | 43 |
| [L1-03-fulfil-and-deliver.md](L1-03-fulfil-and-deliver.md) | BP-3 | 18 | 45 |
| [L1-04-serve-customers.md](L1-04-serve-customers.md) | BP-4 | 17 | 42 |
| [L1-05-manage-money.md](L1-05-manage-money.md) | BP-5 | 25 | 59 |
| [L1-06-manage-people.md](L1-06-manage-people.md) | BP-6 | 19 | 42 |
| [L1-07-create-content-and-web-presence.md](L1-07-create-content-and-web-presence.md) | BP-7 | 27 | 64 |
| [L1-08-stay-compliant-and-protected.md](L1-08-stay-compliant-and-protected.md) | BP-8 | 14 | 32 |
| [L1-09-plan-and-improve-the-business.md](L1-09-plan-and-improve-the-business.md) | BP-9 | 15 | 32 |
| [L1-10-onboard-and-set-up-reeve.md](L1-10-onboard-and-set-up-reeve.md) | BP-10 | 15 | 42 |
| [L1-11-build-an-automation.md](L1-11-build-an-automation.md) | BP-11 | 15 | 42 |
| [L1-12-check-and-approve.md](L1-12-check-and-approve.md) | BP-12 | 13 | 36 |
| [L1-13-run-and-watch-automations.md](L1-13-run-and-watch-automations.md) | BP-13 | 15 | 30 |
| [L1-14-connect-apps.md](L1-14-connect-apps.md) | BP-14 | 26 | 52 |
| [L1-15-bill-and-support-the-owner.md](L1-15-bill-and-support-the-owner.md) | BP-15 | 12 | 24 |
| [L1-16-operate-the-reeve-platform.md](L1-16-operate-the-reeve-platform.md) | BP-16 | 17 | 34 |
