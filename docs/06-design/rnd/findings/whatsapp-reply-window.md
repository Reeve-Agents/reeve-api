# WhatsApp reply window and template rules (T-RD-943, RQ-060, RQ-055)

Checked 2026-12-21, desk research only (KEP-20, INC-4). No Meta account, number or template was created, no message was sent and nothing was bought. This builds on section 1 of [connector-prerequisites.md](connector-prerequisites.md) and adds the rules for when Reeve may answer without a template. Every rule names its official page (the WhatsApp Business Platform documentation on developers.facebook.com). Pages were read by a tool that can shorten them; the quoted sentences are from those pages, and a reader should confirm them there before building. Prices not shown stay `[AWAITING DATA]`.

Plain words: when a customer writes first, Reeve may answer freely for 24 hours. After that, Reeve may only send a message that Meta approved beforehand (a "template"), and only to a customer who agreed to be messaged. A reminder that goes out days later is therefore always a template.

## 1. The 24-hour reply window

| Rule | What the official page says | Source |
|---|---|---|
| Window length | The customer service window runs 24 hours from the customer's last message or call. A new message from the customer resets it to 24 hours. | Send messages page (exact path not recorded) |
| After it closes | "When the window closes, you can only send pre-approved template messages." "Template messages are the only type of message that can be sent to WhatsApp users outside of a customer service window." | Same page |
| What an early free-form send returns | Error 131047: "More than 24 hours have passed since the recipient last replied to the sender number." | Error codes page (exact path not recorded) |
| Free entry-point window | A window of up to 7 days, for customers who arrive from an ad or page button on the phone app, opened when the business replies inside the service window. | [Pricing](https://developers.facebook.com/documentation/business-messaging/whatsapp/pricing/) |

Reeve rule that follows (design, not a Meta rule): the connector boundary should check "is the window open" in code before it offers a free-form reply. If the window is closed, the draft is replaced by a template choice or an "ask the owner" note. A model never decides this.

## 2. Which messages need an approved template

| Case | Free-form allowed | Template needed |
|---|---|---|
| Answer to a customer who wrote in the last 24 hours | Yes | No |
| Order status, booking confirmation, payment reminder sent after the window | No | Yes, category utility (what the pages call a utility message) |
| Promotion, "we have new stock" | No | Yes, category marketing |
| Login or one-time code | No | Yes, category authentication |
| Follow-up to a customer who never agreed to be messaged | No | Not allowed without opt-in (section 4) |

Template categories on the pages are marketing, utility and authentication. "Service" appears on the pricing page as a price class for free-form replies, not as a template category. Meta may recategorise a utility template that is really marketing, which changes its price.

## 3. Template review

| Question | What the official page says | Source |
|---|---|---|
| How long does approval take? | "It can take up to 24 hours for an approval decision." Appeals are decided within 24 hours. | Templates pages (exact path not recorded) |
| Why are templates rejected? | Formatting of parameters (a template cannot start or end with a parameter), policy violations (for example sensitive identifiers), character limits, duplicates (authentication templates are exempt). | Same family of pages |
| What if a template is misused? | Rate limits can be applied (error 131064). | Error codes page |

Consequence: the first reminder wording must be written and submitted at least a day before the owner needs it. Nothing was submitted here.
`[AWAITING DATA: the exact addresses of the send-messages, error-codes and template pages; they sit under the platform documentation tree but were not all recorded]`

## 4. Opt-in and quality

| Question | What the official page says |
|---|---|
| Is consent needed? | Opt-in is required before the business messages a customer. The opt-in must say that the customer agrees to messages and name the business. The business chooses the method. Opt-outs must be honoured. |
| What happens to poor quality? | Messages that are blocked or reported can lower quality and lead to limits (for example error 131048 for sending restrictions). `[AWAITING DATA: what each quality level changes; not found]` |
| Who counts as a "unique user" limit? | A new business starts at 250 unique customers per moving 24 hours outside a window. It can rise to 2,000, 10,000, 100,000 and unlimited, through business verification or through delivered volume with good template quality. Quality is read over the past seven days. See [connector-prerequisites.md](connector-prerequisites.md) and the [messaging limits page](https://developers.facebook.com/documentation/business-messaging/whatsapp/messaging-limits). |

This matches the consent store the owner already controls (F-DP-04, BR-004): a reminder is queued only for a customer whose consent record is active, and revoking it stops the queue.

## 5. Price

| Item | What the official page says | Open |
|---|---|---|
| Who pays | Per delivered message, by category and by the customer's country. Messages from a customer to the business are free. | None. |
| Free replies | Service (free-form) messages free until 2026-09-30; from 2026-10-01, 1,000 free service messages per month per phone number. | `[AWAITING DATA: whether a utility template sent inside an open window is free]`. |
| Indonesia | The page says "No change" to IDR rates effective 2027-01-01. | `[AWAITING DATA: the IDR price per message for marketing, utility and authentication; the rate sheet could not be read]`. |

Until the rate sheet is read, a reminder has no rupiah price in the cost model, and BR-020 keeps real sending off for new paid services without Hans.

## 6. Other rules found

- AI replies: the pricing page mentions an "AI Providers policy" (updated 2026-05-12). Its address was not reached. `[AWAITING DATA: whether an AI-written reply to a customer is allowed, and under which conditions]`. Until read, a model-drafted reply stays a draft the owner approves.
- Cross-border: error 130497 says restrictions "can affect messages to Brazil or Indonesia, including replies". `[AWAITING DATA: what this means for an Indonesian business messaging Indonesian customers]`.

## 7. What this means for Reeve

1. Inside 24 hours Reeve may draft a free answer; a reply about price, refund or complaint always asks the owner, and any other reply class may go out alone after 20 clean runs of that class with a 10-minute undo window (D-60 option A, Hans, 2026-12-21, KEP-22).
2. After 24 hours only an approved template goes out, to an opted-in customer; plan one day for approval.
3. Mock sends only until Hans opens the real connector (INC-3 prerequisites).

`[AWAITING DATA: IDR rate card, AI Providers policy, quality-level effects]`
`[AWAITING HANS: creating the Meta business account, number and templates]`
