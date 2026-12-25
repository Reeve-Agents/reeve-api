# Connectors

What Reeve can plug into, ranked by evidence, with the business reason, the sign-in kind, the risk and what the owner must approve. This file serves the connector features F-CN-02 to F-CN-18 in the [feature catalogue](../features/README.md). The worked case "a business owner asks Reeve for a website" is in [website-builder.md](website-builder.md); the tasks are in [connectors-backlog.md](connectors-backlog.md).

## Purpose

- Give every connector a plain business reason before anyone builds it (P1, P7).
- Pick what to build first from measured use, not from guesses.
- State the risk and the approval each connector needs, so the owner sees them before connecting (P2, P3).
- Keep new paid services at Rp0 until Hans decides otherwise (P5, BR-020).

## Attribution

| Source | Licence | How it is used |
|---|---|---|
| [Zie619/n8n-workflows](https://github.com/Zie619/n8n-workflows) | MIT, Copyright 2025 Zie619 | Counted only. Measured on commit `94007c1445d9258a7da116646b79473e7c7c3282`. No workflow file is copied into this repo. |
| czlonkowski/n8n-mcp and czlonkowski/n8n-skills | MIT | Used only to learn node metadata coverage. Their README states 4,213 nodes (810 core plus 3,403 community), 2,352 templates and 267 AI-capable tool variants. These figures are quoted from that README and not re-measured here. |
| n8n-io/n8n | Sustainable Use License | Patterns only (how a node, a trigger and a credential relate). Nothing is copied. |
| Zie619/n8n-skills, Zie619/n8n-templates, Zie619/n8n-mcp | not applicable | These three addresses returned 404 and were skipped. Hans chose the czlonkowski repos above in their place, with attribution (2026-12-20). |
| [duozokker/bridge-anything](https://github.com/duozokker/bridge-anything) and [morluto/rea](https://github.com/morluto/rea) | MIT | Patterns only (evidence mapping, access-path ladder and responsible-use gate for software with no API). Nothing is copied or bundled into this repo; `bridge-anything` and `rea-agents` 7.2.0 are installed globally for Claude Code and Codex only (spike pending, test copies only, legal gate first) (`RQ-053`, `T-RD-057`). |

## Method

How to reproduce the count:

1. Clone Zie619/n8n-workflows and check out the commit above.
2. Run `node scripts/count-n8n-nodes.mjs <clone>/workflows` for node types, or add `--apps` to merge each app into one row. Point it at the `workflows/` folder, not the clone root: the root also holds documentation JSON and gives a different file count.
3. The script has no dependency, reads files only and adds `--json` for machine output.

Measured result on that commit: `files=2061 parsed=2061 nodes=30774 distinct_types=419`. With `--apps`: 327 distinct apps and engine nodes.

How apps are merged: a trailing `Trigger` or `Tool` is removed from the node type (`gmail`, `gmailTrigger` and `gmailTool` become `gmail`), and a workflow counts once per app, however many of its nodes use that app. Utility nodes are removed from the table and listed below.

Limits, so nobody over-reads the table:

- It is a global sample, not an Indonesian one.
- The files come from an older n8n period, so few use AI nodes.
- No Indonesian app appears in the top of the list. That says nothing about demand: see the overlay below.
- A count says how often a workflow uses an app. It does not say how many businesses need it or how much they would pay.
- Rows below rank 60 are kept because they serve a feature in the catalogue, not because they are common.

## Ranked catalogue

Counts are workflows (of 2061) that use at least one node of the app. Auth values are none, API key, OAuth, bot token or signed webhook. Cost is in words only; numbers wait for data. "Serves" names the feature in the [catalogue](../features/README.md): F-CN-02 chat apps, F-CN-03 email and calendar, F-CN-04 spreadsheets and documents, F-CN-05 payment rails, F-CN-06 social and marketplaces, F-CN-07 accounting and inventory, F-CN-08 website building and hosting, F-CN-09 MCP bridge, F-CN-10 agent-built HTTP connector, F-CN-12 inbound events, F-CN-13 files, F-CN-14 databases and tables, F-CN-15 CRM, forms and bookings, F-CN-16 team chat and tasks, F-CN-18 shipping and delivery.

| Rank | Connector | Serves (F) | Workflows using it (of 2061) | Business purpose in plain words | Auth | Risk | Needs owner approval for | Cost |
|---|---|---|---|---|---|---|---|---|
| 1 | Google Sheets | F-CN-04 | 294 | Keep price lists, customer lists and simple books in a sheet the owner already knows | OAuth | medium: edits the owner's own data | Deleting rows or overwriting a sheet | free tier plus paid, owner's own account |
| 2 | Gmail | F-CN-03 | 210 | Read enquiries and send replies and receipts from the owner's own address | OAuth | high: sends in the owner's name | Every send to a new person, bulk sends, deletes | free tier plus paid, owner's own account |
| 3 | Telegram | F-CN-02 | 185 | Talk to customers and to the owner, including decision buttons | bot token | medium: sends messages in the business name | First message to a new contact, broadcasts | free |
| 4 | Google Drive | F-CN-13 | 174 | Store and find contracts, photos, menus and exports | OAuth | medium: can expose files if sharing is changed | Changing sharing, deleting files | free tier plus paid, owner's own account |
| 5 | Slack | F-CN-16 | 140 | Tell the team what happened and take quick approvals | OAuth | medium: posts in team channels | Posting to a channel with guests | free tier plus paid, owner's own account |
| 6 | Airtable | F-CN-14 | 120 | Keep orders, stock or leads in a friendly table | API key or OAuth | medium: edits records | Bulk edits and deletes | free tier plus paid, owner's own account |
| 7 | Email by SMTP (send) | F-CN-03 | 72 | Send mail from any mailbox, such as a shop's own domain | API key (mailbox password or app key) | high: sends in the owner's name | Every send to a new person, bulk sends | owner's own mail plan |
| 8 | Notion | F-CN-16 | 66 | Keep notes, procedures and task lists the team shares | OAuth | low: mostly notes | Deleting pages | free tier plus paid, owner's own account |
| 9 | Google Calendar | F-CN-03 | 54 | Show bookings, shifts and deadlines; add reminders | OAuth | medium: invites other people | Inviting customers, deleting events | free |
| 10 | PostgreSQL | F-CN-14 | 39 | Read and write the business tables of an existing system | API key (connection string) | high: can change or erase data | Any write or delete | owner's own hosting |
| 11 | GitHub | F-CN-16 | 36 | Keep website files and code in a history that can be rolled back | OAuth | medium: changes published code | Merging, publishing | free tier plus paid, owner's own account |
| 12 | HubSpot | F-CN-15 | 35 | Keep leads, deals and follow-up notes | OAuth | medium: holds customer personal data | Bulk export, delete, sending to lists | free tier plus paid, owner's own account |
| 13 | OpenAI | F-CN-10 | 32 | Draft words and read messages (a model, not a business app) | API key | medium: customer text leaves Reeve, so pseudonyms first | None for drafts; budget cap applies | per-request fee [AWAITING DATA: price per request] |
| 14 | WordPress | F-CN-08 | 31 | Publish pages and posts on the owner's website | OAuth or API key | high: public changes | Publish, update live pages, delete | free tier plus paid, owner's own hosting |
| 15 | RSS feed reader | F-CN-06 | 30 | Read news or a supplier's feed to find content ideas | none | low: read only | None | free |
| 16 | X (Twitter) | F-CN-06 | 30 | Post short updates and watch mentions | OAuth | high: public posting | Every public post | free tier plus paid [AWAITING DATA: current API price] |
| 17 | Microsoft Outlook | F-CN-03 | 29 | Same as Gmail for owners on Outlook mail and calendar | OAuth | high: sends in the owner's name | Every send to a new person, bulk sends | owner's own subscription |
| 18 | Mattermost | F-CN-16 | 29 | Team chat for owners who host their own | API key | medium: posts to team channels | Posting to a channel with guests | owner's own hosting |
| 19 | Email by IMAP (read) | F-CN-03 | 28 | Read incoming mail from any mailbox | API key (mailbox password or app key) | medium: reads private mail | Reading a new mailbox | owner's own mail plan |
| 20 | Discord | F-CN-16 | 26 | Community and customer groups | bot token | medium: posts in public groups | Posting in public groups | free |
| 21 | YouTube | F-CN-06 | 24 | Upload videos and read view numbers | OAuth | high: public posting | Every upload or change of a public video | free |
| 22 | Typeform | F-CN-15 | 24 | Collect enquiries, orders and feedback through forms | OAuth | medium: holds customer answers | None for reading; creating forms is a draft | free tier plus paid |
| 23 | Google Docs | F-CN-04 | 23 | Write quotes, letters and procedures from a template | OAuth | low: owner's own documents | Sharing outside the business | free |
| 24 | Pipedrive | F-CN-15 | 22 | Track sales deals | API key | medium: holds customer personal data | Bulk export, delete | owner's own subscription |
| 25 | Supabase | F-CN-14 | 21 | Hosted database for custom tools | API key | high: can change or erase data | Any write or delete | free tier plus paid |
| 26 | Jira | F-CN-16 | 21 | Track work for larger teams | API key | low: internal tasks | None | owner's own subscription |
| 27 | MySQL | F-CN-14 | 21 | Read and write tables of an existing system | API key (connection string) | high: can change or erase data | Any write or delete | owner's own hosting |
| 28 | Twilio (SMS and calls) | F-CN-02 | 21 | Send text messages and verification codes | API key | high: costs money per message and reaches phones | First message to a new number, bulk sends | per-message fee [AWAITING DATA: Indonesian SMS price] |
| 29 | Redis | F-CN-14 | 20 | Fast temporary storage for apps (rarely a business need) | API key | medium: temporary data | None | owner's own hosting |
| 30 | WhatsApp Business | F-CN-02 | 19 | Talk to customers where they already are | OAuth plus approved templates | high: customers and the provider judge message quality | Every template, first message to a new number | per-message fee [AWAITING DATA: price per conversation] |
| 31 | OpenWeatherMap | F-CN-12 | 16 | Weather to adjust plans (events, deliveries) | API key | low: read only | None | free tier plus paid |
| 32 | Shopify | F-CN-06 | 16 | Read orders and update products and stock in an online shop | OAuth | high: changes live prices and stock | Price changes, refunds, publishing products | owner's own subscription |
| 33 | Zendesk | F-CN-15 | 15 | Support tickets | API key | medium: customer messages | Replies to customers | owner's own subscription |
| 34 | Baserow | F-CN-14 | 14 | Open-source friendly table tool | API key | medium: edits records | Bulk edits and deletes | free tier plus paid |
| 35 | LinkedIn | F-CN-06 | 14 | Post company updates | OAuth | high: public posting | Every public post | free |
| 36 | Dropbox | F-CN-13 | 13 | Store and share files | OAuth | medium: can expose files | Changing sharing, deleting files | free tier plus paid |
| 37 | WooCommerce | F-CN-06 | 13 | Read orders and update products in a WordPress shop | API key | high: changes live prices and stock | Price changes, refunds | free plugin, owner's own hosting |
| 38 | Mautic | F-CN-15 | 12 | Email campaigns and lead scoring | API key | high: bulk email | Every campaign send | owner's own hosting |
| 39 | Clearbit | F-CN-15 | 12 | Look up company details for a lead | API key | medium: customer data leaves Reeve | None | per-request fee [AWAITING DATA] |
| 40 | NocoDB | F-CN-14 | 11 | Spreadsheet-like tables on a database | API key | medium: edits records | Bulk edits and deletes | owner's own hosting |
| 41 | Facebook (Pages) | F-CN-06 | 11 | Post to a business page and read messages | OAuth | high: public posting | Every public post | free |
| 42 | Todoist | F-CN-16 | 10 | Personal and team to-do lists | OAuth | low: internal tasks | None | free tier plus paid |
| 43 | Linear | F-CN-16 | 10 | Track work for software teams | API key | low: internal tasks | None | free tier plus paid |
| 44 | Calendly | F-CN-15 | 10 | Let customers book time slots | OAuth | medium: customers' contact details | Cancelling bookings | free tier plus paid |
| 45 | Google Analytics | F-CN-08 | 9 | See how many people visit the website and where they come from | OAuth | low: read only | None | free |
| 46 | Webflow | F-CN-08 | 9 | Build and publish a visual website | OAuth | high: public changes | Publish, delete | free tier plus paid |
| 47 | Trello | F-CN-16 | 9 | Boards of cards for simple task tracking | API key | low: internal tasks | None | free tier plus paid |
| 48 | MCP client (any MCP server) | F-CN-09 | 8 | Use any tool server that speaks the open tool standard | depends on the server | high: unknown actions until pinned | Every new server and every new tool (pinned by BR-028) | depends on the server |
| 49 | monday.com | F-CN-16 | 8 | Boards for projects | API key | low: internal tasks | None | owner's own subscription |
| 50 | lemlist | F-CN-15 | 8 | Cold email sequences | API key | high: bulk outreach risks spam rules | Every sequence start | owner's own subscription |
| 51 | Mailchimp | F-CN-15 | 8 | Newsletters to subscribers | OAuth | high: bulk email | Every campaign send | free tier plus paid |
| 52 | Clockify | F-CN-16 | 7 | Track staff hours | API key | medium: staff data | None for reading | free tier plus paid |
| 53 | Asana | F-CN-16 | 7 | Track work | OAuth | low: internal tasks | None | free tier plus paid |
| 54 | AWS S3 (and compatible storage) | F-CN-13 | 7 | Cheap storage for backups, photos and exports | API key | medium: can expose files | Public sharing, deletes | per-use fee [AWAITING DATA] |
| 55 | Reddit | F-CN-06 | 7 | Read and post in communities | OAuth | high: public posting | Every public post | free |
| 56 | MongoDB | F-CN-14 | 7 | Flexible database | API key (connection string) | high: can change or erase data | Any write or delete | owner's own hosting |
| 57 | Stripe (payments) | F-CN-05 | 7 | Take card payments and send payment links, test mode only for now | API key | high: moves money | Every charge, refund and payout (BR-020) | per-transaction fee [AWAITING DATA: Indonesia availability and fee] |
| 58 | ClickUp | F-CN-16 | 7 | Track work | API key | low: internal tasks | None | free tier plus paid |
| 59 | Salesforce | F-CN-15 | 6 | Large-company customer records | OAuth | medium: holds customer personal data | Bulk export, delete | owner's own subscription |
| 60 | Nextcloud | F-CN-13 | 6 | Self-hosted file storage | API key | medium: can expose files | Changing sharing, deleting files | owner's own hosting |
| 61 | Onfleet | F-CN-18 | 6 | Plan and track deliveries by drivers | API key | medium: sends customers delivery messages | Dispatching a driver, cancelling a delivery | owner's own subscription |
| 62 | Zoom | F-CN-15 | 6 | Create video meeting links for appointments | OAuth | low: creates links | None | free tier plus paid |
| 63 | Odoo | F-CN-07 | 5 | Accounting, stock and sales in one system | API key | high: changes the books | Posting entries, deletes | free tier plus paid |
| 64 | Google Tasks | F-CN-16 | 5 | Simple to-do lists | OAuth | low: internal tasks | None | free |
| 65 | Microsoft Teams | F-CN-16 | 5 | Team chat for Microsoft users | OAuth | medium: posts to team channels | Posting to channels with guests | owner's own subscription |
| 66 | Microsoft OneDrive | F-CN-13 | 5 | Store and share files | OAuth | medium: can expose files | Changing sharing, deleting files | owner's own subscription |
| 67 | Strapi | F-CN-08 | 5 | Manage website content in one place | API key | high: public changes | Publish, delete | free, owner's own hosting |
| 68 | Amazon SES | F-CN-03 | 4 | Cheap bulk transactional email | API key | high: bulk email | Every campaign send | per-message fee [AWAITING DATA] |
| 69 | Microsoft Excel | F-CN-04 | 4 | Spreadsheets for Microsoft users | OAuth | medium: edits owner's data | Overwriting a workbook | owner's own subscription |
| 70 | Gumroad | F-CN-06 | 4 | Sell digital products | API key | medium: sales data | Price changes | per-transaction fee [AWAITING DATA] |
| 71 | Vonage | F-CN-02 | 4 | Text messages | API key | high: costs money and reaches phones | Bulk sends | per-message fee [AWAITING DATA] |
| 72 | QuickBooks | F-CN-07 | 3 | Accounting for small firms | OAuth | high: changes the books | Posting entries, deletes | owner's own subscription |
| 73 | SendGrid | F-CN-03 | 3 | Transactional email | API key | high: bulk email | Every campaign send | free tier plus paid |
| 74 | Mailgun | F-CN-03 | 3 | Transactional email | API key | high: bulk email | Every campaign send | per-message fee [AWAITING DATA] |
| 75 | Ghost | F-CN-08 | 3 | Blog and newsletter publishing | API key | high: public changes | Publish, delete | free tier plus paid |
| 76 | MailerLite | F-CN-15 | 3 | Newsletters | API key | high: bulk email | Every campaign send | free tier plus paid |
| 77 | Netlify | F-CN-08 | 3 | Static website hosting with rollback | OAuth | high: public changes | Publish, delete site | free tier plus paid |

Not in the table above:

- The n8n community "tool" variants of an app are the same app and are merged.
- F-CN-11 (health), F-CN-17 (demand tracker) and F-CN-10 (agent-built connector) are not apps; they are features about connectors.
- The list is by evidence of use. Where the same feature has two apps (for example Gmail and Outlook), Reeve builds the one the first owners use first.

## Not connectors: engine features

These nodes top the count but are not apps. Reeve's engine already provides the same job, so they need no connector.

| Group | Examples (workflows using them) | Reeve engine feature |
|---|---|---|
| Notes and flow control | sticky note 1327, stop and error 1083, no operation 937, if 660, switch 234, filter 195, wait 149, merge 340, loop over items 224 | Workflow model and logic flow (engine area) |
| Data shaping | set 1069, code 516, split out 295, aggregate 173, sort 28, limit 58, remove duplicates 32, date and time 32, summarize 30, convert to file 70, extract from file 118, HTML 85, markdown 75, crypto 18 | Plain code steps; the language model only writes words (P5) |
| Starting a run | manual 927, schedule 311, cron 108, webhook 313, form 114, respond to webhook 161 | Schedules, and the inbound events gateway (F-CN-12) |
| Calling other things | HTTP request 896, execute workflow 195, read and write file 47 | The agent-built HTTP connector (F-CN-10) and sub-workflows |

HTTP request (896) is the strongest hint: owners and builders often need an app that has no ready node. That is why F-CN-10 exists and why it goes through the Auditor.

## Indonesia overlay, demand unverified

The sample has no Indonesian app. The list below is what the team expects Indonesian owners to ask for. None of it is verified demand. Each row stays unranked until someone collects real requests (F-CN-17).

| Area | Connector | What we know | Open |
|---|---|---|---|
| Chat | WhatsApp Business | Official Meta WhatsApp Cloud API selected as INC-3 default (KEP-20); sign-ups and keys wait for Hans. Approved message templates apply. Unofficial gateways (e.g. OpenWA) are R&D only on a dedicated test number, never default (`RQ-055`). | [AWAITING DATA: share of target owners who use WhatsApp Business as their main customer channel] [AWAITING DATA: price per conversation for Indonesia] |
| Marketplace | Tokopedia and TikTok Shop | Read 2026-12-25: a local seller with one shop may make an own app; asking by the clock is an official way. Limits and lanes: [places](places.md). | [AWAITING DATA: price of the interface; whether ad spend is in the payout file] |
| Marketplace | Shopee | Read 2026-12-25: own app only for the own shop, and only for Mall, Managed or 30 orders in 30 days; no automatic chat replies. Files work for every seller. Limits and lanes: [places](places.md). | [AWAITING DATA: written answers to the prepared letter] |
| Payments | QRIS | Local standard for QR payment. | [AWAITING DATA: which payment providers expose QRIS for test mode and for small business] |
| Payments | Xendit | A rail already exists in `reeve-payments` (test mode). | [AWAITING DATA: fees and which payment methods work for a one-person business] |
| Payments | Midtrans | No rail in the repo. | [AWAITING DECISION: build a second Indonesian rail or stay with Xendit] |
| Delivery | Couriers (local and national) | Onfleet is the only delivery app in the sample. | [AWAITING DATA: which couriers give an API or a signed webhook for small shops] |
| Accounting | Indonesian accounting apps | QuickBooks (3) and Odoo (5) are rare in the sample. | [AWAITING DATA: which accounting apps small Indonesian businesses use and whether they have an API] |

Rules that stay true for every Indonesian row: payments in test mode only, no crypto for Indonesian users (ADR-0005), and nothing is built for a connector until at least one real owner asked for it (F-CN-17).

## What the repo already has

| Existing piece | What it does | Where |
|---|---|---|
| Composio toolkits | Reaches about 1,600 apps through one account. The catalogue marks the featured ones (Gmail, Google Sheets, Google Drive, Google Docs, Google Calendar, Telegram, WhatsApp, Notion, ClickUp, Slack, Shopify, Airtable and others). | `reeve-connectors`, [repo connectors](../../03-modules/repo-connectors.md) |
| MCP servers | Any server listed in `REEVE_MCP_SERVERS` becomes a connector. Each tool is pinned (BR-028). | `reeve-connectors` |
| CSV and app records | Reads a spreadsheet export or the owner's records without any outside account. | `reeve-connectors` |
| Log-only fallback | With no keys set, every tool only writes a log line. Check the receipt `connector` field before believing a send happened. | `reeve-connectors` |
| Payment rails | `stripe`, `xendit` and `mock`, all in test mode. | `reeve-payments` |

How to read the table against the repo: a row whose app is in Composio needs sign-in work and wording, not new code. A row that is not (for example local marketplaces) needs the MCP bridge (F-CN-09) or an agent-built HTTP connector (F-CN-10). For local desktop or back-office business software with no public API (such as offline cash-register or desktop accounting apps), `RQ-053` (`T-RD-057`) tracks an evidence-backed legacy-app connector pattern (read-first by default, writes only through the software's own proven path after owner approval, fail closed on version drift, patterns only from MIT `bridge-anything` and `rea`; installed globally for Claude Code and Codex only, spike pending on test copies with the legal gate first).

## KEP-20 channel and bridge notes (2026-12-21)

- **INC-3 real channels:** both official WhatsApp Cloud API (`F-CN-02`, default; prices `[AWAITING DATA]`, sign-ups and keys wait for Hans) and email via the owner's own mail account (SMTP) or a free-tier provider (`F-CN-03`; `[AWAITING DATA: email provider limits]`). Unofficial WhatsApp gateways (for example OpenWA) are R&D only on a dedicated test number, never a customer's main number and never default (`RQ-055`).
- **Installed agent bridge tools:** `duozokker/bridge-anything` (MIT) and REA (`rea-agents`, MIT) are installed for agents to bridge software outside prepared connectors along the access ladder (vendor API, then interface files, then read-only DB user, then UI automation), with writes only through the software's own path and a legal gate first.
- **Desktop UI-automation candidate:** `lymvista/DeskDive` (Rust, MIT OR Apache-2.0, native desktop control with local Confirm gate) is a candidate for the UI-automation rung (`RQ-054`); it is not installed and Hans has not approved an install.

## Places of a one-person business

Shops, own web shop, social accounts, files, outside sources and helpers are described place by place in [places.md](places.md), with the card that every new place gets (F-CN-24).

## Decision messages for connectors

Every connector question to the owner follows P2 (see [principles](../principles.md)): one question under 20 words, 2 to 4 buttons, exactly one recommended, impact, risk and cost in plain words, "Explain first", a default and an undo line. Four examples (invented wording, not final copy):

| Moment | Question | Buttons (recommended first) | Impact, risk, cost, default, undo |
|---|---|---|---|
| First chat app | "Connect your WhatsApp so Reeve can answer customers?" | Connect WhatsApp (recommended: customers already write there), Not now, Explain first | Impact: customer messages arrive in Reeve. Risk: Reeve can only send messages after you approve each type. Cost: [AWAITING DATA: price per conversation]. Default: stays off. Undo: disconnect any time. |
| Email sending | "Allow Reeve to send emails for you?" | Allow drafts first (recommended: you approve each send, then Reeve sends it for you), Allow sends after my approval, Not now, Explain first | Impact: replies and receipts go out in your name. Risk: a wrong email cannot be recalled after the undo window. Cost: free. Default: drafts only. Undo: 10 minutes after each send [AWAITING DECISION: undo window length]. |
| Payment | "Allow this payment of Rp0 in test mode?" | Allow this payment (recommended: it is a test), Decline, Explain first | Impact: one test charge, no real money. Risk: none in test mode. Cost: Rp0. Default: declined after 24 hours. Undo: refund shown in the receipt. |
| Expired sign-in | "Google asked you to sign in again. Reconnect now?" | Reconnect Google (recommended: your reports stop until you do), Pause those tasks, Explain first | Impact: sheets and mail tasks are paused. Risk: none. Cost: free. Default: tasks stay paused. Undo: not needed. |

The screens belong to the screens area; the flow is a sequence under `sequence/`.
