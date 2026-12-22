# INC-4 plan: customer requests and orders

Depends on INC-3. Dates: [AWAITING DATA: INC-1 review]. Scope and exit criteria remain in [increments](increments.md); tasks and individual checks are in [the backlog](INC-4-backlog.md).

- W1: establish mock boundaries for customer records and consent, business memory, reply routing, order and stock rules, bookings, quotes and the spreadsheet, file, table, CRM and calendar connectors. Research every open choice (RQ-057 to RQ-064) without connecting real accounts.
- W2: exercise the mock flows end to end: first enquiry, quote and follow-up, common and unusual questions, orders, stock, bookings and Ask Reeve. Wire them into bilingual view data, including a shared list of requests and orders. Render with Rust core, native web UI in the reeve-web style and Tauri 2 (D-07, Option B).
- W3: independently run the injection, duplicate event, permission, message validation and planted-defect suites, then the exit-criteria audit. No planted defect may survive.

Reeve starts empty and builds workflows for the owner's stated goal. Customers, orders, quotes and bookings here are fixtures, not a preset business, and the examples (a bakery, a shop, a clinic) do not make any department default. Every automated send, including mock dispatch, must use BR-031 scoped dispatch only; approval allows action only within its approved workflow (KEP-17, KEP-19).

Rules that every INC-4 task keeps:
- **Replies:** a customer reply is drafted, checked by the Validator (BR-012) and approved by the owner until the autonomy ladder promotes that reply class (BR-001). Decided 2026-12-21 (KEP-22, D-60): a reply about price, refund or complaint always asks; any other reply class may send alone after 20 clean runs of the same class, with a 10-minute undo window. An unknown request goes to the owner with a suggested answer.
- **Money:** refunds and deposit returns always ask the owner, and so does a discount above the owner-set limit (BR-020, KEP-21, KEP-22, D-61). A routine discount below the limit runs. Each approved workflow declares its crucial steps at build time (money leaving, cannot be undone, a promise to a customer or a legal matter, or different from past clean runs); crucial is never guessed at run time. Quote numbers come from plain code, never from a model. The discount limit is an owner setting with no built-in number `[AWAITING DATA: owner-set discount limit]`.
- **Data:** text inside messages, cells, files and events is data, never an instruction. Names are replaced before text leaves Reeve (BR-014). Deleting a customer on request always asks the owner first (KEP-23) and leaves a receipt (BR-016, BR-029). Transaction records stay without the name for the periods found in RQ-037; the legal check (T-RD-048) comes before any real customer.
- **Cost:** Ask Reeve is read only (BR-015) and stays inside the AI budget (BR-023).

Under KEP-20 (2026-12-21), INC-4 reuses the channels, the local keychain vault and the bridging rules set in the [INC-3 plan](INC-3-plan.md). Spreadsheet, document, file, calendar, table and booking providers are open research questions (RQ-057, RQ-058); unofficial WhatsApp gateways stay R&D only (RQ-055).

INC-4 build tasks use mocks only: no real account, send, payment, refund or production data. Real connector activation waits for Hans's sign-ups, keys and open price, limit and ceiling data.
