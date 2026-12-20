# BP-5 Manage money (levels 3 and 4)

Money in and out is billed, collected, paid, recorded and reported. This file declares the level 3 and level 4 processes under each level 2 of BP-5. Payments run in test mode only, spending stays inside the owner's caps (BR-020), no payment is sent without an approved exact version, and Indonesian users get no crypto checkout (ADR-0005).

Columns: SH is who is involved ([stakeholders.md](../stakeholders.md)); F is the features that serve the step ([features/README.md](../features/README.md)). A decision message is a quoted name in the P2 format ([principles.md](../principles.md)); "none" means no owner decision is needed. Back to the level 1 and 2 index: [README.md](README.md).


## BP-5.1 Bill and collect

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-5.1.1 | Prepare the bills | SH-07, SH-03 | A billing date, an order delivered or a service finished | Each customer has a correct bill ready to send | F-DP-02, F-DP-01 | Google Sheets, CSV upload, accounting app | none |
| BP-5.1.1.1 | List what each customer owes | SH-07 | The billing date arrives | A list of amounts per customer is built from rent, orders or service records | F-DP-02, F-CN-04 | Google Sheets, CSV upload | none |
| BP-5.1.1.2 | Check the amounts against the records | SH-07, SH-06 | The list is built | Any amount that differs from last period or the price list is flagged | F-VF-02, F-VF-06 | none | "Check this unusual bill amount" |
| BP-5.1.1.3 | Add late fees only as the rules allow | SH-07 | A bill is overdue | A late fee is added only if the saved rule and the owner's cap allow it | F-DP-02, F-CT-05 | none | "Approve this late fee?" |
| BP-5.1.2 | Send the bills and reminders | SH-07, SH-03 | Bills are ready, then a due date nears or passes | Customers get the bill, one friendly reminder and one firmer reminder, never more | F-DP-02, F-CN-02, F-CT-03 | WhatsApp, Telegram, Gmail | "Approve this reminder text" |
| BP-5.1.2.1 | Send the bill with a way to pay | SH-07, SH-03 | The bills passed checking | The bill goes out with a payment link or bank details in test mode | F-CN-05, F-CT-03 | WhatsApp, Gmail, Stripe, Xendit, QRIS | "Approve this bill message" |
| BP-5.1.2.2 | Send a reminder before and after the due date | SH-07, SH-03 | The due date is 2 days away or has passed | One reminder per stage goes out on an approved channel | F-WF-03, F-VF-02 | WhatsApp, Telegram | "Approve this reminder text" |
| BP-5.1.2.3 | Stop reminders when payment arrives | SH-07 | A payment is matched to the bill | Reminders for that bill stop at once and a thank-you goes out | F-WF-06, F-DP-02 | WhatsApp, Telegram | none |
| BP-5.1.3 | Match payments to bills | SH-09, SH-07 | A payment arrives or a bank line is uploaded | Each payment is matched to one bill, or held if unclear | F-CN-05, F-CN-04, F-DP-02 | Stripe, Xendit, QRIS, CSV upload | "Which bill is this payment for?" |
| BP-5.1.3.1 | Read the payment record | SH-07, SH-09 | A payment notice or file arrives | Amount, date and sender are read and checked for repeats | F-CN-05, F-CN-12 | Stripe, Xendit, CSV upload | none |
| BP-5.1.3.2 | Match it to the right bill | SH-07 | A record was read | The payment is linked to one bill, or flagged as partial, double or unknown | F-DP-02, F-VF-03 | Google Sheets | "Which bill is this payment for?" |
| BP-5.1.3.3 | Record the receipt | SH-07, SH-06 | The match is confirmed | A receipt is added to the ledger and the customer is told | F-VF-03, F-CT-03 | WhatsApp, Telegram | none |

## BP-5.2 Pay bills and suppliers

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-5.2.1 | Collect the bills to pay | SH-01, SH-04, SH-07 | A supplier invoice or utility bill arrives | Every bill is listed with amount, due date and who it is from | F-DP-02, F-CN-03, F-CN-13 | Gmail, Google Drive, CSV upload | none |
| BP-5.2.1.1 | Read an incoming invoice | SH-07 | An invoice arrives by email, photo or file | Supplier, amount and due date are extracted and shown for checking | F-CN-03, F-CN-13 | Gmail, Google Drive | "Is this invoice read correctly?" |
| BP-5.2.1.2 | Match it to the order and delivery | SH-07 | The invoice is read | A bill with no matching order or delivery is flagged | F-DP-05, F-VF-06 | Google Sheets | "Pay this invoice that has no matching order?" |
| BP-5.2.2 | Propose the payments | SH-07, SH-01 | Bills are due this week | A short list of what to pay, when, and what cash is left after | F-DP-12, F-CT-05, F-DC-01 | Google Sheets, accounting app | "Approve this week's payments" |
| BP-5.2.2.1 | Check each payment against the spending cap | SH-07, SH-06 | The list is drafted | Payments above the cap or to a new payee are marked for extra approval | F-CT-05, F-CT-02 | none | none |
| BP-5.2.2.2 | Ask the owner to approve | SH-01 | The list is checked | The owner approves, edits or skips each payment with a passkey | F-CT-01, F-DC-02 | WhatsApp, Telegram | "Approve this week's payments" |
| BP-5.2.3 | Make the payment | SH-01, SH-09, SH-04 | The owner approved a payment | The money moves once and the supplier is told | F-CN-05, F-CT-03, F-VF-03 | Stripe, Xendit, bank transfer | "Pay now or on the due date?" |
| BP-5.2.3.1 | Send the payment instruction once | SH-07, SH-09 | Approval exists for that exact payment | The payment goes out through the outbox with a key that prevents a double payment | F-CT-03, F-WF-06 | Stripe, Xendit | none |
| BP-5.2.3.2 | Notify the supplier and record the receipt | SH-07, SH-04 | The payment succeeded | The supplier gets a payment note and a receipt enters the ledger | F-VF-03, F-CT-03 | Gmail, WhatsApp | none |
| BP-5.2.3.3 | Hold and ask if a payment fails | SH-07, SH-01 | The payment rail refuses or times out | Nothing is retried blindly; the owner sees the reason in plain words | F-WF-06, F-CT-07 | Stripe, Xendit | "Retry this failed payment?" |

## BP-5.3 Keep the books

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-5.3.1 | Record every sale and cost | SH-07, SH-01 | A sale, payment or bill is confirmed | Each entry is written once with date, amount and category | F-CN-07, F-DP-02, F-CN-04 | Accounting app, Google Sheets, CSV upload | none |
| BP-5.3.1.1 | Turn a confirmed event into an entry | SH-07 | A payment or invoice is matched | A draft entry is created with the right category from the owner's chart | F-CN-07, F-AG-04 | Accounting app, Google Sheets | none |
| BP-5.3.1.2 | Check the entry for duplicates and odd amounts | SH-07, SH-06 | A draft entry exists | Repeats and unusual amounts are held for review | F-VF-02, F-VF-06 | none | "Is this entry correct?" |
| BP-5.3.1.3 | Post the entry | SH-07 | The entry passed | The entry is saved once and the receipt is added to the ledger | F-VF-03, F-CT-03 | Accounting app, Google Sheets | none |
| BP-5.3.2 | Reconcile with the bank | SH-01, SH-07 | A bank statement is uploaded or a month ends | Differences between the books and the bank are listed and explained | F-CN-04, F-CN-07, F-DP-12 | CSV upload, Google Sheets | "Explain this difference in the bank match" |
| BP-5.3.2.1 | Read the bank statement | SH-07 | A statement file is uploaded | Lines are read and sorted by date | F-CN-04, F-CN-13 | CSV upload, Google Drive | none |
| BP-5.3.2.2 | Match lines to entries | SH-07 | Lines are read | Most lines match automatically; the rest form a short question list | F-CN-07, F-DP-02 | Accounting app, Google Sheets | "Explain this difference in the bank match" |
| BP-5.3.2.3 | Resolve the leftover lines | SH-01, SH-07 | The question list exists | Each leftover is explained, corrected or written off by the owner | F-DC-01, F-CT-07 | none | "Write off this small difference?" |
| BP-5.3.3 | Close the month | SH-01, SH-06 | A month ends | Books are locked, a closing check passes and a summary is saved | F-DP-12, F-VF-01, F-DP-10 | Accounting app, Google Sheets | "Close this month?" |
| BP-5.3.3.1 | Run the closing checks | SH-06 | The month ends | The Auditor checks totals, open items and missing receipts with planted defects as proof it works | F-VF-01, F-DP-06 | none | none |
| BP-5.3.3.2 | Lock the month after approval | SH-01, SH-07 | Checks passed | Later changes to that month need a fresh approval | F-CT-01, F-VF-03 | Accounting app | "Close this month?" |

## BP-5.4 Watch cash and budgets

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-5.4.1 | Show cash today and next weeks | SH-01, SH-07 | The morning digest or an owner question | The owner sees money in the bank, money due in, and bills due out | F-DP-07, F-DP-12, F-UX-01 | Google Sheets, accounting app | none |
| BP-5.4.1.1 | Gather balances and due items | SH-07 | The digest time arrives | Balances, unpaid bills and coming bills are listed with their source | F-CN-07, F-CN-04 | Accounting app, Google Sheets | none |
| BP-5.4.1.2 | Warn about a cash gap | SH-07, SH-01 | Coming bills exceed expected cash | The owner gets a warning with options such as chase payers or delay a payment | F-DP-12, F-DC-01 | WhatsApp, Telegram | "Which bill should wait to avoid a cash gap?" |
| BP-5.4.2 | Set and enforce spending limits | SH-01, SH-07 | The owner sets or changes a limit | Agents cannot spend above the limit, and a new paid service stays at Rp0 unless approved | F-CT-05, F-CT-02, F-CN-01 | none | "Set a spending limit" |
| BP-5.4.2.1 | Record the limit per department and per action | SH-01 | The owner chooses | A cap such as per payment, per day and per department is saved | F-CT-05, F-DP-01 | none | "Set a spending limit" |
| BP-5.4.2.2 | Refuse an action above the limit | SH-07, SH-06 | An agent proposes spending | The action is held and the owner is asked, never done silently | F-CT-05, F-CT-07 | Stripe, Xendit | "Allow this spending above the limit?" |
| BP-5.4.2.3 | Report spending against the limit | SH-07, SH-01 | The week ends | The owner sees spending per department and what Reeve itself cost | F-CT-05, F-PL-07 | none | none |
| BP-5.4.3 | Plan a budget | SH-01, SH-07 | A new month or a big purchase | A simple budget with what to spend, save and keep as a buffer | F-DP-12, F-AG-02 | Google Sheets | "Approve this month's budget" |
| BP-5.4.3.1 | Draft the budget from last months | SH-07 | A month starts | A draft budget is built from real past figures, never invented ones | F-DP-12, F-AG-06 | Google Sheets, accounting app | none |
| BP-5.4.3.2 | Ask the owner to adjust and approve | SH-01 | The draft is ready | The owner changes any line and approves the budget | F-DC-01, F-CT-01 | none | "Approve this month's budget" |

## BP-5.5 Taxes and statements

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-5.5.1 | Track tax deadlines | SH-01, SH-13, SH-07 | A tax date nears | The owner knows what is due, when, and what is missing | F-DP-10, F-DP-12 | Google Calendar, accounting app | none |
| BP-5.5.1.1 | List the filing dates that apply | SH-07 | The business profile or its type changes | Dates are listed from the owner's confirmed tax status; unknown ones show as questions | F-DP-10, F-AG-06 | Google Calendar | "Which tax status does the business have?" |
| BP-5.5.1.2 | Remind with enough time to prepare | SH-07, SH-01 | A date is 14 days away | One reminder lists missing documents and figures | F-DP-10, F-WF-03 | WhatsApp, Telegram, Google Calendar | none |
| BP-5.5.2 | Prepare tax figures as a draft | SH-07, SH-01 | A month or period closes | Totals needed for the filing are drafted from the closed books | F-DP-10, F-CN-07, F-CN-04 | Accounting app, Google Sheets | "Check these tax figures" |
| BP-5.5.2.1 | Compute the totals from closed months | SH-07 | The period is closed | Sales, costs and tax lines come from locked entries only | F-CN-07, F-VF-03 | Accounting app, Google Sheets | none |
| BP-5.5.2.2 | Mark what a tax adviser must check | SH-07, SH-06 | The draft is ready | Every figure says whether it is plain arithmetic or needs a professional | F-VF-01, F-DP-10 | none | "Send these figures to your tax adviser?" |
| BP-5.5.3 | File or hand over | SH-01, SH-13 | The owner or adviser is ready to file | Reeve never files alone; the owner or adviser files and the receipt is stored | F-DP-10, F-CT-01, F-CN-13 | Google Drive | "Mark this filing as done?" |
| BP-5.5.3.1 | Hand the pack to the adviser | SH-01 | The owner approves sharing | A folder with figures and documents is shared with only the adviser | F-CN-13, F-VF-07 | Google Drive, Gmail | "Share this folder with your adviser?" |
| BP-5.5.3.2 | Store the filing receipt | SH-01, SH-07 | The filing is done | The receipt is saved and the deadline closed | F-DP-10, F-VF-03 | Google Drive | none |

## BP-5.6 Lend and set up instalments

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-5.6.1 | Offer an instalment plan | SH-03, SH-01 | A customer cannot pay in one go | A plan with amounts and dates is proposed, with the owner choosing the terms | F-DP-02, F-DC-01 | WhatsApp, Telegram, Google Sheets | "Offer this instalment plan?" |
| BP-5.6.1.1 | Draft the plan within the owner's rules | SH-07 | A customer asks for time | A plan is drafted that respects the owner's maximum length and minimum first payment | F-DP-02, F-CT-05 | Google Sheets | none |
| BP-5.6.1.2 | Ask the owner to approve the plan | SH-01 | The draft is ready | The owner approves, edits or declines with a passkey | F-CT-01, F-DC-01 | WhatsApp, Telegram | "Offer this instalment plan?" |
| BP-5.6.1.3 | Send the plan to the customer | SH-07, SH-03 | The owner approved | The customer sees the exact plan and agrees by replying | F-VF-02, F-CT-03 | WhatsApp, Telegram | none |
| BP-5.6.2 | Track each instalment | SH-07, SH-03 | An instalment date nears or passes | Each payment is reminded, matched and recorded | F-DP-02, F-CN-05 | WhatsApp, Telegram, Stripe, Xendit | "Approve this reminder text" |
| BP-5.6.2.1 | Remind before each date | SH-07, SH-03 | An instalment is 2 days away | The customer gets a reminder with the exact amount | F-WF-03, F-VF-02 | WhatsApp, Telegram | none |
| BP-5.6.2.2 | Record the payment and update the balance | SH-07 | A payment is matched | The remaining balance and next date are updated | F-DP-02, F-VF-03 | Google Sheets | none |
| BP-5.6.3 | Handle a missed instalment | SH-07, SH-01, SH-03 | An instalment is more than a few days late | The customer is asked kindly, and the owner chooses whether to reschedule or escalate | F-DP-02, F-DC-01, F-CT-07 | WhatsApp, Telegram | "Reschedule this instalment or escalate?" |
| BP-5.6.3.1 | Ask the customer what happened | SH-07, SH-03 | A grace period ends | A polite message offers help and a new date | F-DP-04, F-VF-02 | WhatsApp, Telegram | none |
| BP-5.6.3.2 | Present the options to the owner | SH-07, SH-01 | The customer replied or stayed silent | The owner sees history and picks reschedule, wait or escalate | F-DC-01, F-DC-04 | WhatsApp, Telegram | "Reschedule this instalment or escalate?" |
