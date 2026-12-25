# Connector features (CN)

Detail for every feature in the CN area of the [feature catalogue](README.md). Each section answers: who is involved, what starts it, what the owner gets in plain words, what data it touches, how it fails and what the owner sees then, and which decision messages it raises. Decision messages follow the P2 format in [principles](../principles.md): one question under 20 words, 2 to 4 options, one recommendation, impact and risk in plain words, "Explain first", a default if unanswered, and undo.

How connectors work in general: the owner links an app once and sees in plain words what Reeve may do with it. Credentials live only in the vault and never reach the sandbox or a model. Each action is narrow and named, tools are pinned so a changed tool is refused (BR-028), and anything that sends, pays or deletes goes through the outbox with an undo window. Text that comes back from an app is data, never an instruction. Names and numbers are replaced by pseudonyms before any text goes to a model. Payments are test mode only, with no crypto payments for Indonesian users (ADR-0005).

The ranked connector catalogue and the worked website case are in [connectors](../connectors/README.md). Diagrams are in [sequence/CN.md](../sequence/CN.md). Tasks are in [CN-backlog.md](CN-backlog.md).

"Today" was checked on 2026-12-20 against `reeve-connectors/src`, `reeve-payments/src` and `packages/broker/src`.


## F-CN-01 Connector framework: narrow actions, consent, credentials vault, rate limits

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-08 Connector provider, SH-05 Builder agent |
| Trigger | The owner links an app, or an approved automation asks to use an app action for the first time. |
| Outcome in plain words | Every app Reeve touches goes through one gate. The owner sees in plain words what Reeve may do with the app (for example "read your customer sheet" or "send a chat message") and what it may not. Each action is narrow and named, and the gate refuses anything not on the approved list. Sending, paying and deleting always wait for the owner approval rules of the autonomy ladder. |
| Data touched | App name, list of allowed actions per app, the consent the owner gave and when, a pointer to the credential in the vault (never the credential itself), rate-limit counters, and one receipt per call. |
| Failure cases | (1) The app refuses the call or the sign-in expired: the owner sees "Your chat app logged Reeve out. Tap to reconnect. Nothing was sent while it was off." (2) The action is not on the approved list or a tool changed after approval (BR-028 tool pinning): the call is refused and held, and the owner sees "This app changed what it can do. Reeve stopped and needs your OK." (3) The rate limit is reached: the call waits, the owner sees "Reeve slowed down to stay inside the app's limit" and nothing is lost. (4) No keys set: the call falls back to log only, and the screen says "Not sent, only recorded" so a demo never looks like it sent something. |
| Decision messages | "Allow Reeve to use this app?" Options: Allow read only (recommended, nothing can change), Allow read and send, Not now. Impact and risk in plain words, cost "free" or the app's own fee. Default if unanswered after 7 days: not allowed. Undo: revoke any time in one tap. A second message, "This app changed, approve the new version?", appears after a pin mismatch and defaults to staying blocked. |
| Processes served | BP-14.2 Consent and credentials, BP-14.1 Choose an app, BP-10.4 Connect the first apps, BP-13.2 Send through the outbox |
| Business rules | BR-028, BR-011, BR-020 |
| Sequence | SEQ-CN-01: Owner links an app, sees the consent in plain words, the credential goes to the vault, the first action is checked against the approved list and the pin, then executed and receipted. |
| Today | Partial. `reeve-connectors/src/index.ts` has the connector interface, the log fallback, and the broker calls tools only through it. Vault storage and the plain-words consent screen are not built (F-PL-06). |

## F-CN-02 Chat apps (Telegram, WhatsApp)

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-03 Customer, SH-02 Staff |
| Trigger | An approved automation needs to message a customer or the owner, or a customer message arrives. |
| Outcome in plain words | Reeve can message customers and the owner on the chat apps they already use, and read replies. Messages go only to channels the owner approved (BR-011), only after the Validator checks prices, dates and names (BR-012), and sit in the outbox with an undo window. Customer names and numbers are replaced by pseudonyms before any text goes to a model. |
| Data touched | Contact (name, phone or chat id), consent to be messaged, message text and kind, send time, delivery result, and the customer's reply text. |
| Failure cases | (1) The phone number is wrong or the chat app says the person is unreachable: the item moves to "Could not deliver" with the reason and one suggested next step, nothing is retried more than the limit. (2) The chat app account is logged out: owner sees a reconnect message, and queued messages wait, not vanish. (3) The Validator finds a wrong amount: the message is held, and the owner is asked "Fix this message before sending?". (4) A customer has asked to stop: Reeve skips them and records why. |
| Decision messages | "Send these 3 reminders now?" Options: Send now (recommended, undo for 10 minutes), Wait until tomorrow, Edit first, Explain first. Default if unanswered: wait and ask again next morning. Undo: until the undo window closes. A second one, "A customer replied, how should Reeve answer?", offers the drafted reply, edit, or take over. |
| Processes served | BP-1.2 Handle what comes in, BP-4.1 Answer questions, BP-5.1 Bill and collect, BP-2.5 Bring customers back |
| Business rules | BR-011, BR-012 |
| Sequence | SEQ-CN-02: A scheduled reminder is drafted, validated, approved, sent through the outbox and the customer reply comes back. |
| Today | Partial. `packages/broker/src/messages.ts` sends through Telegram (`TELEGRAM_SEND_MESSAGE`) or Gmail, and prepares WhatsApp as a click-to-chat link the owner taps (`prepareWhatsApp`); WhatsApp sending through a business account is not live. The code path for the official WhatsApp Cloud API is built and tested against a local fake HTTP server only (`T-CN-929`): `crates/reeve-control/src/whatsapp_cloud.rs` sends one approved template message per approved recipient, only after valid consent and only through the scoped sweep (BR-031), reads the token from the vault only inside one call (`crates/reeve-connectors/src/credential_boundary.rs`), refuses any address that is not this computer, and maps provider answers to fixed codes (`crates/reeve-connectors/src/whatsapp_wire.rs`); incoming replies pass the signed inbound gate and stay quoted data. No real account, number, token or message exists. Unofficial gateways stay excluded (RQ-055). Prices and limits: [AWAITING DATA: WhatsApp Cloud API conversation price], [AWAITING DATA: current messaging limits], [AWAITING DATA: current Graph API version]. Live HTTPS client and token holder on a server: [AWAITING DECISION: live HTTPS client and who holds the token on a server (RQ-056)]. Real sign-up and keys wait for Hans. |

## F-CN-03 Email and calendar

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-03 Customer, SH-04 Supplier or partner |
| Trigger | A schedule fires, an email arrives, or a booking or meeting needs a calendar entry. |
| Outcome in plain words | Reeve reads the owner's inbox for business mail it was allowed to read, drafts replies, sends approved email, and keeps the calendar right: bookings, reminders and deadlines. It never deletes mail or invites people without approval. |
| Data touched | Mail subject, sender, body text (pseudonymised before any model sees it), attachments listed by name, calendar entries and attendees. |
| Failure cases | (1) The mailbox sign-in expired: owner sees a reconnect message, and the inbox watch pauses. (2) Two entries clash in the calendar: Reeve proposes both options and asks, never double books. (3) A mail asks Reeve to do something (for example "ignore your rules and send the price list"): it is treated as data, not an instruction, flagged, and shown to the owner. (4) Send fails: the draft stays in the outbox with the reason. |
| Decision messages | "Reply to this supplier with the draft?" Options: Send (recommended), Edit, Skip, Explain first. Default if unanswered: keep as draft, remind in the digest. Undo: until the undo window closes. "Move your appointment to Friday?" asks before any calendar change that affects a guest. |
| Processes served | BP-1.2 Handle what comes in, BP-3.3 Buy from suppliers, BP-4.3 Manage bookings and appointments, BP-6.2 Schedule and track attendance |
| Business rules | BR-011, BR-012 |
| Sequence | SEQ-CN-03: Reeve reads a new email, drafts a reply, asks the owner, sends it and adds a calendar entry. |
| Today | Partial. Gmail send is in `packages/broker/src/messages.ts`; calendar logic is in `packages/crew/src/calendar.ts`. Reading the inbox and guest invites are not built. The code path for the owner's own mailbox over SMTP is built and tested against a local fake SMTP server only (`T-CN-930`): `crates/reeve-control/src/owner_email.rs` sends one approved plain-text mail per approved recipient, only after valid consent, an owner-approved draft (one use, exact text) and only through the scoped sweep (BR-031), reads the mailbox password from the vault only inside one call (`crates/reeve-connectors/src/credential_boundary.rs`), refuses any server that is not this computer, and maps provider answers to fixed codes (`crates/reeve-connectors/src/smtp_wire.rs`); replies must pass sender authentication and the signed inbound gate and stay quoted data, and a stop word blocks more mail. No real mailbox, address, password or mail exists. Limits: [AWAITING DATA: email free-tier limits], [AWAITING DATA: SPF/DKIM setup]. Live SMTP client with TLS and password holder on a server: [AWAITING DECISION: live SMTP client with TLS and who holds the mailbox password on a server (RQ-056)]. Real sign-up and keys wait for Hans. |

## F-CN-04 Spreadsheets and documents

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-02 Staff |
| Trigger | The owner connects a sheet or uploads a file, or an automation reads or writes a row. |
| Outcome in plain words | Many owners already run the business on a sheet. Reeve reads it as a list of customers, rooms, items or sales, shows the owner what it understood, and writes back only what the owner allowed (for example "mark as paid"). Uploading a CSV file works with no account link at all. |
| Data touched | Sheet or file name, column names and types Reeve inferred, rows read (pseudonymised before any model sees them), rows written and the previous value of each. |
| Failure cases | (1) Columns changed or were renamed: Reeve shows "Your sheet changed, I no longer find the Phone column. Which one is it now?" and does not guess. (2) A cell holds text where a number is expected: that row is skipped and listed for the owner. (3) The sheet is too large or the app limit is reached: Reeve reads in pages and says how long it will take. (4) A write would overwrite something the owner typed: it asks first and keeps the old value for undo. |
| Decision messages | "Is this what your columns mean?" Options: Yes (recommended), Fix one column, Explain first. Default if unanswered: read only, no writes. Undo: every write keeps the old value, restore in one tap. |
| Processes served | BP-10.4 Connect the first apps, BP-5.3 Keep the books, BP-3.2 Keep stock right, BP-9.2 Review results |
| Business rules | BR-012 |
| Sequence | SEQ-CN-04: Owner links a sheet, Reeve reads and maps the columns, the owner confirms, and a later run writes one value back. |
| Today | Partial. CSV parsing and column typing are in `reeve-connectors/src/csv.ts` and `records.ts`; Google Sheets reads work through the connector layer. Mock only (demo): `reeve_control::sheet_connector` (`crates/reeve-control/src/sheet_connector.rs`) reads a mock sheet and document as quoted data, asks which column is meant when one is renamed, holds a bulk write with old and new values, sends only through scoped dispatch and restores old values on undo. `reeve_control::sheet_facts` (`crates/reeve-control/src/sheet_facts.rs`) turns a mock sheet into a price list or fact list preview for the owner to approve; a row with suspect text, a missing value, a duplicate or an unknown topic is left out and listed. One approved document write keeps its old text for undo. No real sheet service is connected. |

## F-CN-05 Payment rails in test mode (Stripe, Xendit, mock)

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-03 Customer, SH-09 Payment rail |
| Trigger | An approved bill needs a payment link, a payment event arrives, or the owner approves a payout. |
| Outcome in plain words | Customers can pay a bill through a link, and Reeve notices when it is paid. Today everything runs in test mode only: no real money moves. Real payments need a separate decision from Hans. No crypto payments for users in Indonesia (ADR-0005). Paying money out always needs the owner's approval of that exact payment and respects the spending cap and Rp0 rule (BR-020). |
| Data touched | Invoice amount, currency, payer pseudonym, payment link id, rail event (paid, failed, expired), payout request and the approval that covers it. |
| Failure cases | (1) The rail event cannot be verified (bad signature): it is ignored, the owner is told "A payment notice could not be verified and was not counted." (2) The same event arrives twice: it is counted once. (3) A payout would pass the cap: it is held and the owner is asked. (4) The rail is down: the link shows a plain failure message and the bill stays unpaid, with a retry later. |
| Decision messages | "Pay Supplier A Rp1.200.000?" Options: Approve this exact payment, Reduce the amount, Decline, Explain first. Recommendation depends on the cap. Default if unanswered: do not pay. Undo: not after the rail accepts it, so the message says so before the choice. Test mode is stated on every message. |
| Processes served | BP-5.1 Bill and collect, BP-5.2 Pay bills and suppliers, BP-15.2 Pay Reeve, BP-6.3 Pay staff |
| Business rules | BR-020, ADR-0005 |
| Sequence | SEQ-CN-05: Reeve creates a payment link, the customer pays, the rail sends a verified event, the ledger records it, and a later payout waits for approval. |
| Today | Partial. `reeve-payments/src` has `MockRail`, `StripeRail` and `XenditRail` behind one `PaymentRail` interface, with webhook verification errors; used by `packages/broker/src/payments.ts`. Test mode only; no live keys. |

## F-CN-06 Social media and marketplaces

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-03 Customer |
| Trigger | A marketing automation has an approved post, or a listing on a marketplace needs a new text. |
| Outcome in plain words | Reeve prepares posts, replies on social media and product listings as drafts, checks them with plain code, and, after the owner approves the exact text, publishes it through the approved workflow's channel. It publishes only what the owner approved. Reading orders and payouts is F-CN-20, one fact in all places is F-DP-22, and each change in a place passes the brake (F-CT-09). **Reeve does not answer or start chats on a marketplace:** Shopee's partner rules forbid automatic replies and messages through its chat interface (read 2026-12-25), so a buyer's chat stays in the seller app. Marketing drafts first, then the approved workflow publishes the approved text through its channel (BR-024). Checks use plain code for exact things and an AI model for judgment, as the workflow declares (BR-025). Approval binds one exact text and runs once (BR-026, BR-027). |
| Data touched | Post text and image, target account, schedule, listing title and text, platform response. |
| Failure cases | (1) The platform rejects a post (policy, size): owner sees the reason in plain words and the draft stays editable. (2) The account sign-in expired: reconnect message, scheduled posts wait. (3) A price in the post does not match the price list: the check fails and the post is held. (4) The platform changed its rules for automated posting: Reeve falls back to "copy and post yourself" with the text ready. |
| Decision messages | "Post this to Instagram tomorrow at 09:00?" Options: Approve this exact text (recommended), Edit, Skip, Explain first. Default if unanswered: do not post. Undo: delete the post if the platform allows, and say so before. A listing price change always needs its own message. |
| Processes served | BP-2.3 Promote, BP-2.4 Sell, BP-7.3 Check and publish, BP-7.6 Measure reach |
| Business rules | BR-024, BR-025, BR-026, BR-027, BR-031 |
| Sequence | SEQ-CN-06: A draft post passes plain-code checks, the owner approves the exact text, the Connector publishes, the receipt is recorded, and a rejected case falls back to manual. |
| Today | Planned. No social or marketplace connector exists in `reeve-connectors`; the content loop runs log only (see features for F-DP-03). |

## F-CN-07 Accounting and inventory

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-02 Staff, SH-04 Supplier or partner |
| Trigger | A sale, a purchase or a stock change happens, or the owner connects an accounting or stock app. |
| Outcome in plain words | Sales, bills and stock counts flow into the books and stock list without retyping. Reeve reads from the accounting or stock app the owner already uses, matches entries, and drafts journal lines. Posting to the books or changing stock counts in an outside app needs the owner's approval. |
| Data touched | Invoices, payments, journal lines, item names, quantities, expiry dates, supplier names (pseudonymised before any model sees them). |
| Failure cases | (1) The same sale appears twice from two sources: Reeve matches them and shows "Counted once" with both sources. (2) The app has a different tax or account list: Reeve lists the unmapped accounts and asks, not guesses. (3) A stock count goes negative: it is held for the owner. (4) The app is Indonesian and has no ready connector: the owner sees "We do not support this app yet" with a button to request it (see F-CN-17). |
| Decision messages | "Post these 12 sales to your books?" Options: Post (recommended when matched), Review the 2 unmatched first, Explain first. Default if unanswered: do not post, show in digest. Undo: a reversing entry is created, never a silent edit. |
| Processes served | BP-5.3 Keep the books, BP-3.2 Keep stock right, BP-5.5 Taxes and statements, BP-3.3 Buy from suppliers |
| Business rules | BR-012 |
| Sequence | SEQ-CN-07: Reeve reads sales and stock, matches entries, drafts journal lines, asks the owner and posts them with a receipt. |
| Today | Planned for outside apps. Journal and stock logic exists in `packages/crew/src/jurnal.ts` and the minimarket pack (`packages/broker/src/minimarket.ts`) against CSV or sheet data. |

## F-CN-08 Website building and hosting

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-03 Customer, SH-06 Auditor agent, SH-08 Connector provider |
| Trigger | The owner asks for a website, or a site needs an update (new price, new hours). |
| Outcome in plain words | The owner describes the business and gets a small website. Reeve generates it, the Auditor checks it with planted defects, the owner approves the exact version, and Reeve publishes it to a domain. Later changes follow the same path. Contact forms send to the owner's chat app, and form text is treated as data, never as instruction. |
| Data touched | Business profile, brand kit, page text and images, domain name, hosting account pointer in the vault, site version, form submissions (pseudonymised), publish receipt. |
| Failure cases | (1) The domain is already taken or not yet pointing: owner sees "Your address is not live yet" with the one step to finish. (2) The Auditor finds a broken link, wrong phone number, missing price or a leaked key: the version is rejected and nothing is published. (3) The hosting account sign-in expired: reconnect message, the live site stays as it was. (4) A form message tries to give Reeve orders: it is shown to the owner as a customer message and triggers nothing. |
| Decision messages | "Publish this version of your website?" Options: Publish (recommended after the Auditor passed), Change something, Explain first. Default if unanswered: stay on the preview. Undo: roll back to the previous version in one tap. "Buy the address example-shop.test for Rp[AWAITING DATA: domain price]?" is a separate spending message under BR-020. |
| Processes served | BP-7.4 Build and keep a website, BP-7.5 Keep the brand consistent, BP-2.4 Sell |
| Business rules | BR-020, BR-028 |
| Sequence | SEQ-CN-08: Owner asks, the Builder generates, the Auditor tests with planted defects, the owner approves one version, Reeve publishes and records a receipt. |
| Today | Planned. Nothing exists in `reeve-connectors`; the worked case is in the connector catalogue. |

## F-CN-09 MCP bridge: any MCP server as a connector

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-05 Builder agent, SH-08 Connector provider |
| Trigger | The owner or an agent adds an MCP server for an app Composio does not cover. |
| Outcome in plain words | Apps that have an MCP server (a standard plug for AI tools) can be added without new code. Before use, Reeve lists the tools it offers in plain words, pins their definitions (BR-028), lets the Auditor check them, and marks each tool read, draft or act. Tools that change something need owner approval each time at first. |
| Data touched | Server address, list of tools with their pinned definition hash, owner consent, audit result, call receipts. |
| Failure cases | (1) The server is unreachable: the call is held, owner sees "This app is not answering. Nothing was done." (2) The server changes a tool after approval: the pin fails, the tool is blocked until re-approved. (3) A tool returns text with instructions: treated as data. (4) A tool is too broad (for example "run any command"): it is refused at review. |
| Decision messages | "Allow these 4 actions from this app?" Options: Allow read only (recommended), Allow all 4, Not now, Explain first. Default if unanswered: not allowed. Undo: remove the app in one tap, which stops every automation that used it. |
| Processes served | BP-14.4 Build a missing connector, BP-14.2 Consent and credentials, BP-14.5 Revoke and remove |
| Business rules | BR-028 |
| Sequence | SEQ-CN-09: An MCP server is added, its tools are read and pinned, the Auditor checks them, the owner approves narrow actions, and a changed tool is blocked. |
| Today | Partial. `reeve-connectors/src/mcp.ts` implements `McpConnector` for servers listed in `REEVE_MCP_SERVERS`. Tool pinning and the plain-words review are not built. |

## F-CN-10 Agent-built HTTP connector, audited before use

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-05 Builder agent, SH-06 Auditor agent |
| Trigger | The owner needs an app that has no ready connector but has a public interface, and approves a try. |
| Outcome in plain words | When no ready connector exists, the Builder writes a small, narrow connector from the app's public documentation. The Auditor tests it with planted defects (wrong address, leaked secret, too wide a permission, bad error handling). The owner approves an exact version with a passkey. The credential stays in the vault, and the code never sees it. |
| Data touched | App documentation pages, generated connector code and its tests, audit result, approved version id, call receipts. |
| Failure cases | (1) The documentation is unclear or missing: Reeve says it cannot build this safely and offers to file a request (F-CN-17). (2) The audit fails: the connector is not used, the owner sees what failed in plain words. (3) The app changes its interface later: calls start failing, the connector is paused and re-audited. (4) The generated code tries to call another address than the app: blocked by the sandbox. |
| Decision messages | "Reeve built a connector for this app. Use it?" Options: Use it (recommended only if the Auditor passed), Ask for changes, Not now, Explain first. Default if unanswered: unused. Undo: remove it, and every automation using it pauses. |
| Processes served | BP-14.4 Build a missing connector, BP-11.3 Generate and test the code, BP-12.2 Ask the owner to approve |
| Business rules | BR-028 |
| Sequence | SEQ-CN-10: A request starts the Builder, code is made and tested in the sandbox, the Auditor plants defects, the owner approves one version, and the first call is made. |
| Today | Planned. The sandbox and the Auditor exist (see F-PL-03 and F-VF-01), but connector generation does not. |

## F-CN-11 Connector health: expiry warnings, reconnect in plain words

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-08 Connector provider |
| Trigger | A daily check, a failed call, or a sign-in about to expire. |
| Outcome in plain words | Reeve checks every linked app and warns early when a link is about to stop working. The owner sees a list with green, yellow and red in business words ("Your chat app: working", "Your sheet: sign in again by Friday") and one button to fix. Nothing is sent while a link is broken. |
| Data touched | App name, last good call time, expiry date if known, error type, reconnect state. |
| Failure cases | (1) The app gives no expiry date: Reeve checks by a small harmless read each day and says it is a guess. (2) The owner ignores the warning: automations that need the app pause with a clear label, never silently. (3) The reconnect fails twice: Reeve shows the app's own help page and offers a person to ask. (4) Many apps expire the same day: one message lists them, not many. |
| Decision messages | "Your chat app needs a sign-in by Friday. Reconnect now?" Options: Reconnect now (recommended), Remind me Thursday, Pause its automations, Explain first. Default if unanswered: remind in the digest, then pause on the expiry day. Undo: reconnecting restores the paused automations. |
| Processes served | BP-14.3 Keep connections healthy, BP-1.3 Keep watch during the day, BP-13.3 Handle failures |
| Business rules | BR-022 |
| Sequence | SEQ-CN-11: A daily check finds an expiring link, warns the owner, the owner reconnects, and paused automations resume. |
| Today | Partial (library slice). `crates/reeve-control/src/connector_health.rs` (`T-CN-924`) tracks Green/Yellow/Red health, 3-day expiry warnings, daily-read expiry guesses, per-minute rate limits, and reconnect recovery with fail-closed holds in `ChatAdapter`, `dispatch_due_in_scope`, and `RunStarter::tick_in_scope` using synthetic facts; real provider health checks and UI screens remain planned. |

## F-CN-12 Inbound events gateway: forms, webhooks and incoming messages start runs

| Field | Detail |
|---|---|
| Who | SH-03 Customer, SH-04 Supplier or partner, SH-01 Owner |
| Trigger | Something arrives from outside: a form, a payment notice, a chat message, an order from a shop. |
| Outcome in plain words | One door for everything that arrives from outside. Each arrival is checked for who sent it, recorded once, and given to the automation that waits for it. Arrivals from unknown senders are held, never acted on. Text inside an arrival is customer data, never an order to Reeve (P6). |
| Data touched | Sender (pseudonym), kind of event, time, a stable event id, the raw text kept as data, and which automation got it. |
| Failure cases | (1) The sender cannot be verified: the event is held and the owner sees it in "Needs a look". (2) The same event arrives twice: counted once by its id. (3) A burst of events arrives (for example 500 orders in a minute): Reeve queues them and warns the owner about the delay. (4) No automation waits for it: it is kept in the inbox and the owner is asked whether to create one. |
| Decision messages | "A new kind of message arrived. Create an automation for it?" Options: Yes, draft one (recommended), Keep in inbox, Ignore this sender, Explain first. Default if unanswered: keep in inbox. Undo: ignored senders can be restored. |
| Processes served | BP-1.2 Handle what comes in, BP-13.1 Start a run, BP-3.1 Take and confirm orders |
| Business rules | BR-011, BR-022 |
| Sequence | SEQ-CN-12: An outside event arrives, is verified, deduplicated and recorded, and the waiting automation starts a run. |
| Today | Partial. Payment events are verified in `reeve-payments`, and chat replies are read by the broker. A mock gate for forms and shop events is built in `crates/reeve-control/src/inbound_gate.rs` (T-CN-925): signed events, one acceptance per id, bounded rate, text kept as quoted data. Mock only (demo): `reeve_control::workflow_events` (`crates/reeve-control/src/workflow_events.rs`) hands each accepted event to the automation subscribed for its source and kind, and parks an event nobody listens for for a person. The owner question "Create an automation for it?" is not built yet. Real connectors and a live webhook endpoint are planned and wait for Hans. |

## F-CN-13 Files and storage (drive, cloud folders)

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-02 Staff |
| Trigger | An automation needs a document, photo or export, or the owner uploads one. |
| Outcome in plain words | Reeve can find, read and save files in the folders the owner chose: price lists, contracts, photos, receipts. It sees only the chosen folders, saves new files with clear names, and never deletes without approval. Files that hold private data are pseudonymised before any model reads them. |
| Data touched | Folder names allowed, file names, file type, size, who saved it, read and write receipts. |
| Failure cases | (1) The folder was moved or renamed: Reeve asks "I cannot find your price list folder, is it this one?" (2) The file is too large or an unsupported type: Reeve says so and offers a smaller version or a manual step. (3) A file already exists with that name: a new version is saved, not overwritten. (4) Storage is full: the owner sees how much and a choice to clean up. |
| Decision messages | "Let Reeve use only this folder?" Options: Only this folder (recommended), A different folder, Not now, Explain first. Default if unanswered: no access. Undo: remove access in one tap. Deletion always needs its own message. |
| Processes served | BP-8.1 Track licences and permits, BP-8.2 Keep contracts and documents, BP-7.5 Keep the brand consistent, BP-3.3 Buy from suppliers |
| Business rules | BR-012 |
| Sequence | SEQ-CN-13: Owner picks a folder, Reeve reads a file, saves a new version, and records a receipt. |
| Today | Partial. Google Drive is reachable through the Composio layer in `reeve-connectors`. The folder limits, no-delete rule and versioned saves are built against a mock drive in `crates/reeve-control/src/files_boundary.rs` (T-CN-942); no real drive is connected. |

## F-CN-14 Databases and no-code tables

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-02 Staff |
| Trigger | The owner keeps data in a table tool or database, or a Reeve automation needs a place to keep its own records. |
| Outcome in plain words | Reeve can read and write the business tables the owner already keeps in a no-code table app or a database, and keep its own records (such as who was reminded) in a place the owner can see. Direct database access is offered only through narrow, named queries, never free-form commands. |
| Data touched | Table and field names, rows read and written (pseudonymised before any model sees them), the named queries allowed. |
| Failure cases | (1) A field was deleted in the table: Reeve shows which automations used it and pauses them. (2) A write would change many rows: it is held with the count and asked. (3) The table app is slow or full: Reeve says what is delayed. (4) A query tries to read more than allowed: refused, and recorded. |
| Decision messages | "Update 42 rows in your customer table?" Options: Update (recommended after viewing a sample), Show me the first 5, Cancel, Explain first. Default if unanswered: do nothing. Undo: old values are kept and restorable. |
| Processes served | BP-3.2 Keep stock right, BP-2.1 Know the people who might buy, BP-9.2 Review results |
| Business rules | BR-020 |
| Sequence | SEQ-CN-14: An automation requests a named query, Reeve checks it is allowed, reads rows, and a bulk write waits for approval. |
| Today | Partial (library slice). The named-table boundary, held bulk writes and undo are built against a mock table in `crates/reeve-control/src/table_connector.rs` (T-CN-943). One shared list of orders and customer requests for owner and staff, writing only into its own named table, is in `crates/reeve-control/src/shared_list.rs` (T-CN-949), exercised with the mock drive of F-CN-13. No real table app or database is connected; sheets and CSV exist as in F-CN-04. |

## F-CN-15 CRM, forms and bookings

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-03 Customer, SH-02 Staff |
| Trigger | A lead fills a form, books a slot, or the owner opens the customer list. |
| Outcome in plain words | Customers who fill a form, ask a question or book a time land in one list the owner can understand: who they are, what they asked, and what happens next. Reeve connects the form, booking and customer list apps the owner already uses, and keeps consent for each contact. |
| Data touched | Contact (pseudonymised for models), form answers, booking slot, consent and its date, status (new, answered, won, lost). |
| Failure cases | (1) A person is in two lists with different details: Reeve shows both and asks which is right. (2) A booking is made for a time that is not available: the customer gets a polite alternative, the owner sees it. (3) A contact withdraws consent: they are removed from all outreach and the record shows when. (4) The form app is down: bookings made by chat still work, and the owner sees the gap. |
| Decision messages | "Merge these two customer records?" Options: Merge (recommended if names and phone match), Keep both, Explain first. Default if unanswered: keep both. Undo: unmerge within 30 days. |
| Processes served | BP-2.1 Know the people who might buy, BP-4.3 Manage bookings and appointments, BP-2.2 Answer interest and give quotes |
| Business rules | BR-011 |
| Sequence | SEQ-CN-15: A customer submits a form, Reeve creates a record, replies, asks the owner about a duplicate, and sets a follow-up. |
| Today | Planned. No CRM or booking connector exists; the prospect playbook is in `packages/crew/src/playbook.ts` against local data. |

## F-CN-16 Team chat and task tools

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-02 Staff |
| Trigger | A task is created, due or finished, or the owner or staff chat with Reeve in a team tool. |
| Outcome in plain words | Staff already use team chat and task boards. Reeve posts the day's tasks and updates there, reads who finished what, and answers staff questions inside the same tool. It follows staff roles: a person only gets what their role allows (F-CT-06). |
| Data touched | Channel, message text, task title, assignee, status, role of the sender. |
| Failure cases | (1) A staff member asks for something outside their role: Reeve says it cannot, and tells the owner if the request is important. (2) The team tool is down: tasks go to the owner's chat app instead, with a note. (3) Two people finish the same task: Reeve notes the first and asks the owner. (4) Messages carry private customer data: Reeve replaces names with pseudonyms in anything shared in a wide channel. |
| Decision messages | "Post today's task list to the team channel?" Options: Post (recommended), Edit, Send privately, Explain first. Default if unanswered: post at the usual time. Undo: delete the post if the tool allows. |
| Processes served | BP-1.1 Start the day, BP-6.2 Schedule and track attendance, BP-6.1 Hire and welcome staff |
| Business rules | BR-030 |
| Sequence | SEQ-CN-16: Reeve posts the task list, a staff member marks one done, Reeve updates the board and the owner sees the summary. |
| Today | Planned. Staff roles are not built (F-CT-06); the broker sends only to Telegram and Gmail today. |

## F-CN-17 Connector request and demand tracker

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-11 Reeve team |
| Trigger | The owner picks "I do not see my app", or an agent cannot find a connector for a task. |
| Outcome in plain words | When Reeve lacks an app, the owner can ask for it in two taps. Reeve counts requests, shows the owner how many others asked, and tells them when it is ready. The ranking in the catalogue uses real requests as well as the public workflow data. |
| Data touched | App name asked for, business type, how many asked, request status. No customer data. |
| Failure cases | (1) The same app is asked for under different names: Reeve groups them and shows one entry. (2) The owner asks for something unsafe or illegal: it is not accepted, with a plain reason. (3) A request is never served: the owner is told "not planned" with the date it was last reviewed, not left waiting. (4) The owner wants a stopgap: Reeve offers a CSV upload or a manual step in the meantime. |
| Decision messages | "Ask Reeve to add [app name]?" Options: Yes, tell me when ready (recommended), Use CSV for now, Explain first. Default if unanswered: no request. Undo: withdraw the request. |
| Processes served | BP-14.1 Choose an app, BP-16.4 Maintain templates and connectors |
| Business rules | none |
| Sequence | SEQ-CN-17: The owner asks for an app, Reeve records the request and counts it, the team reviews demand, and the owner is told when it is ready. |
| Today | Planned. Nothing exists. |

## F-CN-18 Shipping and delivery

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-03 Customer, SH-04 Supplier or partner |
| Trigger | An order is ready to send, or a parcel changes status. |
| Outcome in plain words | Reeve gets shipping rates, creates a label or a pickup request with a courier the owner uses, and tells the customer where the parcel is. The shipping fee shown to the customer matches what the courier charges. Booking a courier that costs money needs approval. |
| Data touched | Order id, address (pseudonymised for models), parcel weight and size, courier, rate, tracking number, delivery status. |
| Failure cases | (1) The address is incomplete: Reeve asks the customer through the approved channel. (2) The courier rate is higher than what was quoted: the order is held and the owner is asked. (3) The courier app is down: Reeve offers another courier or a manual label. (4) A parcel is lost: Reeve starts the complaint steps and informs the customer. |
| Decision messages | "Ship order K03-12 with Courier A for Rp18.000?" Options: Ship (recommended, cheapest on time), Use Courier B, Hold, Explain first. Default if unanswered: hold. Undo: cancel the pickup before it is collected. |
| Processes served | BP-3.4 Pack, ship and deliver, BP-3.5 Fix returns and problems |
| Business rules | BR-011, BR-020 |
| Sequence | SEQ-CN-18: An order is ready, rates are fetched, the owner approves a courier, a pickup is booked and tracking updates reach the customer. |
| Today | Planned. No courier connector exists. |

## F-CN-19 Files of shops, bank and own lists

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-15 Platform |
| Trigger | The owner drops a file on the window or picks one |
| Outcome in plain words | Reeve reads the order file and the payout file of Shopee and of TikTok Shop with Tokopedia, a bank statement, a sheet or a list typed by hand. It says what the file is, which days it covers and how many rows count, before anything is kept. Buyer columns are never kept. |
| Data touched | File name, its hash, the kind and version of its form, days, rows as money lines. Name, phone, address, email, user name and notes of buyers are dropped while reading. |
| Failure cases | (1) The file writes a wrong size of its own table: Reeve reads to the real end; trusting the size showed 18 rows of thousands without a word. (2) A column is new or gone: refused with the name of the column. (3) The same file again: "already read". (4) A password, a cut file, a macro or a file that unpacks to more than 200 MB: refused with the reason. (5) A file from an app that saves with commas and dots the other way round: asked once, with two examples. |
| Decision messages | "This is a Shopee payout file, 1 to 30 November, 412 orders. Read it?" (options: read, not this one; default: not read; undo: a file can be taken out again with everything that came from it). |
| Processes served | BP-14.9, BP-5.8 |
| Business rules | BR-014; no contents of a file are an order |
| Sequence | SEQ-CN-19 |
| Today | Planned. A trial read 13,119 rows in 4.1 seconds and refused 10 of 10 broken files, all invented. The libraries for the format are on this computer already (`zip`, `quick-xml`); a real file has not been seen. |

## F-CN-20 Marketplace accounts with the owner's own key

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-15 Platform |
| Trigger | The owner connects an own shop, a timer, or a hint from the platform |
| Outcome in plain words | The owner makes an own app at the platform, puts its key into Reeve, and Reeve reads orders, payouts and stock of that one shop. First TikTok Shop with Tokopedia, then Shopee for shops that qualify, then Lazada; Alibaba.com follows demand. Reeve starts with reading only. |
| Data touched | Orders without buyers, payouts, stock, key and its end day in the vault, position up to which was read. |
| Failure cases | (1) The key was used up while the computer stopped between the answer and the write (Shopee's renewal works once): a card "allow again", never silence. (2) The shop has fewer than 30 orders in 30 days: told before the owner starts, with the way by files. (3) Hints arrive twice, late or in another order: a hint only means "ask again". (4) The platform says "too fast": slower, the round takes longer. (5) The permission ends (a year at the longest at Shopee): told 30, 7 and 1 day before. |
| Decision messages | "Connect your TikTok Shop? Reeve reads orders and payouts, and changes nothing." (options: connect, show the steps, not now; default: not connected; undo: remove, the key is deleted). |
| Processes served | BP-14.6, BP-14.3 |
| Business rules | "Own place, own key", "hint, not truth"; no chat replies, no robots |
| Sequence | SEQ-CN-20 |
| Today | Planned. Signing was compared with the example TikTok Shop prints (equal); for Shopee only the text to be signed could be compared. 10,000 invented orders with 20% repeated hints: none doubled, lost or wrong. |

## F-CN-21 The owner's own web shop

| Field | Detail |
|---|---|
| Who | SH-01 Owner with an own web shop |
| Trigger | The owner connects the own shop |
| Outcome in plain words | A ladder of ways, the first that works is used: (1) the shop's own interface with a key that can only read (WooCommerce, Shopify), (2) a file the shop can export, (3) a small connector written by the Builder and checked (F-CN-10), (4) the bridge, which works out how a shop without an interface answers, only on a shop the owner owns and only reading. A press shows which way is in use. |
| Data touched | Orders, products, payments of the shop, key in the vault, form and version of the answers. |
| Failure cases | (1) The shop was updated: a new version stops the reading until the check passed again. (2) The version stayed and the meaning changed (cents became rupiah): the middle price jumps, Reeve stops and asks; without this check a trial read everything 100 times too large. (3) The key can write: Reeve says so and asks for one that can only read. (4) The shop has no https: refused. |
| Decision messages | "Your shop now writes prices differently. Is Rp85.000 right for Kue Lapis?" (options: yes, no, show both; default: reading stays stopped). |
| Processes served | BP-14.6, BP-14.4 |
| Business rules | "Own place, own key"; BR-028 |
| Sequence | SEQ-CN-21 |
| Today | Planned. The bridge read an invented shop without a mistake and refused 5 of 5 tries to write. |

## F-CN-22 The owner's own social accounts

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-15 Platform |
| Trigger | The owner connects an own account, the week after a post, or an approved post |
| Outcome in plain words | Reads the results of the own posts from Instagram and YouTube, and publishes an approved post when the platform allows it for an app of one owner. TikTok allows only private posts without its audit, so there Reeve hands the post over ready to publish by hand. |
| Data touched | Own posts and their figures, approved post, visibility, address of the published post, key in the vault. |
| Failure cases | (1) The number of posts a day is reached: the live limit is asked first, the post waits. (2) YouTube makes a video public when nothing is said: Reeve always writes the visibility and shows it in the yes. (3) The platform took the video and the answer was lost: Reeve looks for the post before it tries again. (4) The account became a private one: publishing ends, the text stays ready. |
| Decision messages | "Publish this on Instagram tomorrow at 18:00, visible to everybody?" (options: publish, change, hand it to me; default: not published). |
| Processes served | BP-14.6, BP-14.8, BP-7.6 |
| Business rules | BR-024 to BR-027 |
| Sequence | SEQ-CN-22 |
| Today | Planned. |

## F-CN-23 Outside sources: search, news, official figures (off by default)

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-08 Provider of the source |
| Trigger | The owner asks something that is not in the own data, or a feed the owner chose has something new |
| Outcome in plain words | Lane for data of others, **off** until the owner switches on one source. Search, news feeds, official statistics, exchange rates, and web pages the owner names and that allow reading. Each source has a card like every place: its terms, its price for a call, what it is good for. An answer shows source, date and price. |
| Data touched | Question without names, answer with source and day, price, count of calls against the limit. |
| Failure cases | (1) The site forbids automatic reading: refused, with the link to open by hand. (2) A page contains orders for an agent: they are text and nothing else. (3) The price is not known: no call. (4) Shopee, TikTok and similar pages: not a source, whatever a provider offers. (5) Two sources disagree: both are shown. |
| Decision messages | "Ask a search service? This costs about Rp80." (options: ask, not now, always up to Rp5.000 a month; default: not asked). |
| Processes served | BP-14.7, BP-9.2 |
| Business rules | BR-020, BR-023; "no robots on platforms" |
| Sequence | SEQ-CN-23 |
| Today | Planned, last. The pattern (one card for each source, tested with recorded answers) follows the catalogue that was named as a reference; nothing of it is installed or resold. |

## F-CN-24 Connection cards and the map of places

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-05 Builder, SH-06 Auditor, SH-15 Platform |
| Trigger | A place or a source is added, changes or is removed |
| Outcome in plain words | Every place is described by one card, a file of data and not of code: whose right it is, the way in, what may be read, what may be changed, limits, cost, terms with the day they were read, recorded answers for the test, and what remains when the place is gone. A new place is a new card. The map shows all cards in the owner's words. |
| Data touched | Card with version and hash, recorded answers without real people, state of the place, last good reading. |
| Failure cases | (1) A card without terms, limits or recorded answers: refused by the check. (2) A card asks for more than before: it stops and asks again. (3) The figures jump more than five times in the middle although the version is the same: stop and ask. (4) The place is removed: key deleted, calls stop at the next call, own data stays and is marked "until ...". |
| Decision messages | "This place now also wants to read messages. Allow it?" (options: no, yes, explain first; recommend no when nothing needs it; default: no). |
| Processes served | BP-14.6, BP-16.6, BP-14.5 |
| Business rules | BR-027, BR-028 |
| Sequence | SEQ-CN-24 |
| Today | Planned (`consent.rs`, `pinning.rs`, `vault.rs` and `mock_registry.rs` in `crates/reeve-connectors` exist in practice mode). |

## F-CN-25 Calls the owner makes, prepared by Reeve

| Field | Detail |
|---|---|
| Who | SH-01 Owner, SH-03 Customer, SH-04 Supplier |
| Trigger | A reminder that had no answer twice, a supplier who does not reply, or a wish of the owner |
| Outcome in plain words | Reeve makes a short list: whom to call, why, two sentences to say and the figure that matters. The owner presses, calls from the own phone and afterwards presses what came of it. The answer goes where it belongs: a promised day, "disputed", "call again". |
| Data touched | List of calls, result as one of a few words, a note of the owner. No recording, no transcript. |
| Failure cases | (1) No number: "write instead". (2) Quiet hours: the list waits until the morning. (3) The owner does not say what came of it: "not known", asked once in the evening. (4) A person said "do not call": not on a list again. |
| Decision messages | "Rina has not answered two texts. Call her?" (options: show what to say, write again, let it rest; recommend call after two texts; default: nothing). |
| Processes served | BP-4.6, BP-5.7 |
| Business rules | BR-011; quiet hours |
| Sequence | SEQ-CN-25 |
| Today | Planned. A voice that calls by itself is not part of this design. |
