# BP-2 Win customers

Levels 3 and 4 for the second level 1. Selling is wider than posting online: it covers knowing leads, answering fast, quoting, promoting, listing, taking payment and bringing people back. Promotions are always drafts until the owner approves the exact text, and customer details never reach a model unmasked.

## BP-2.1 Know the people who might buy

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-2.1.1 | Collect leads | SH-03, SH-07 | A new enquiry, form entry, visit or imported list | Each lead is saved once, with where it came from and what they asked | F-DP-09, F-CN-15, F-CN-12 | Google Forms, WhatsApp, Instagram, CSV upload | none |
| BP-2.1.1.1 | Capture a lead from a form, chat or social message | SH-07 | Message or form arrives | A lead record exists with source and date | F-CN-12, F-CN-15 | Google Forms, WhatsApp, Instagram | none |
| BP-2.1.1.2 | Merge duplicates with the same phone or email | SH-07 | New lead saved | One person is one record; uncertain matches are kept apart | F-DP-09, F-CN-14 | Google Sheets | "Are these two the same person?" |
| BP-2.1.1.3 | Import an existing customer list | SH-01, SH-07 | Owner uploads a file | Customers from a spreadsheet are added, with bad rows listed back | F-CN-04, F-DP-09 | CSV upload, Google Sheets | "Import these 120 rows?" |
| BP-2.1.2 | Respect consent | SH-03, SH-01 | Before any marketing message | Only people who agreed to hear from the business get promotions | F-DP-09, F-VF-07, F-DP-10 | WhatsApp, Gmail | "Can we message this person about offers?" |
| BP-2.1.2.1 | Record the consent and when it was given | SH-07 | Customer agrees or says stop | The record shows yes, no or unknown, and the date | F-DP-10, F-DP-09 | none | none |
| BP-2.1.2.2 | Block promotions for anyone marked no or unknown | SH-07 | Promotion is queued | Plain code removes them from the audience before sending | F-VF-02, F-DP-03 | none | none |
| BP-2.1.3 | Keep customer details current | SH-07, SH-01 | Clock, each month | Old numbers and stale leads are flagged or retired | F-DP-09, F-AG-06 | Google Sheets | "Retire these 40 old contacts?" |
| BP-2.1.3.1 | Flag contacts with no reply for a long time | SH-07 | Clock | A list of cold contacts the owner can retire | F-DP-09, F-DP-12 | none | none |
| BP-2.1.3.2 | Delete a contact on request and record that it was done | SH-03, SH-07 | Customer asks to be removed | The owner says yes, the contact is erased and a receipt proves the erasure without storing the details | F-DP-10, F-VF-03, F-VF-07 | Google Sheets | "Erase this customer's data?" |

## BP-2.2 Answer interest and give quotes

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-2.2.1 | Reply to a first enquiry | SH-03, SH-07 | A prospect asks about price, availability or opening hours | The prospect gets an accurate answer fast and a next step | F-DP-04, F-DP-09 | WhatsApp, Instagram, Gmail | "Approve this reply" (until trusted) |
| BP-2.2.1.1 | Look up the answer in the business's own price list and calendar | SH-07 | Enquiry labelled | Facts such as price, stock, room availability or open slots are fetched from records | F-DP-04, F-CN-04, F-CN-03 | Google Sheets, Google Calendar | none |
| BP-2.2.1.2 | Write the reply in the customer's language and tone | SH-07 | After BP-2.2.1.1 | A short friendly reply that names only checked facts | F-DP-04, F-AS-05 | none | none |
| BP-2.2.1.3 | Pass an unusual question to the owner with a suggested answer | SH-01 | The question is outside known facts | The owner sees the question and a draft and chooses | F-DC-01, F-AG-03 | WhatsApp, Telegram | "Reply this way to a new question?" |
| BP-2.2.2 | Prepare and send a quote | SH-03, SH-01, SH-07 | The prospect asks for a quote | A quote with total, validity date and terms is sent after owner approval | F-DP-09, F-VF-02, F-CT-01 | Google Docs, Gmail, WhatsApp | "Approve this quote" |
| BP-2.2.2.1 | Calculate the quote from the price list and the customer's choices | SH-07 | Quote requested | Totals come from plain code, never from a model | F-DP-09, F-AG-07 | Google Sheets | none |
| BP-2.2.2.2 | Validate prices, discounts and the validity date | SH-06 | After BP-2.2.2.1 | A discount beyond the owner's limit is caught | F-VF-02, F-CT-05 | none | none |
| BP-2.2.2.3 | Send the approved quote through the outbox | SH-07 | Owner approves | The quote is sent once and logged | F-CT-03, F-VF-03 | Gmail, WhatsApp | none |
| BP-2.2.3 | Follow up on a quote | SH-03, SH-07 | No answer after the set days | One polite nudge, then stop | F-DP-09, F-DP-04 | WhatsApp, Gmail | "Follow up on these quotes?" |
| BP-2.2.3.1 | Choose who gets a nudge and when | SH-07 | Clock | A list of quotes waiting, skipping people who said no | F-DP-09, F-DP-10 | Google Sheets | none |
| BP-2.2.3.2 | Mark a lead won or lost with a reason | SH-07, SH-01 | Customer replies or time runs out | The reason is stored so the weekly review can use it | F-DP-09, F-DP-12 | Google Sheets | none |

## BP-2.3 Promote

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-2.3.1 | Plan an offer | SH-01, SH-07 | Owner asks for a promotion, or a slow period is found | An offer with a goal, audience, dates and a limit on cost | F-DP-03, F-CT-05, F-DP-12 | Google Sheets | "Run this offer?" |
| BP-2.3.1.1 | Propose an offer using last month's sales | SH-07 | Slow period or owner request | Two or three options with the expected gain and cost in rupiah | F-DP-03, F-DP-12 | Google Sheets | "Which offer should I prepare?" |
| BP-2.3.1.2 | Check the offer cannot sell below cost | SH-06 | After BP-2.3.1.1 | Offers that lose money are blocked by plain code | F-VF-02, F-CT-05 | none | none |
| BP-2.3.1.3 | Set the audience from consenting customers | SH-07 | Offer chosen | A clear audience size with consent respected | F-DP-09, F-DP-10 | Google Sheets | none |
| BP-2.3.2 | Make and approve the promotion material | SH-07, SH-01, SH-06 | Offer approved | Posts or messages are drafted, checked and approved, then published or sent only as the approved workflow says | F-DP-03, F-AS-01, F-CT-01 | Instagram, Facebook, WhatsApp | "Approve this post" |
| BP-2.3.2.1 | Draft the text and picture using the brand kit | SH-07 | Offer approved | A draft in the business's tone | F-AS-01, F-AS-05, F-DP-03 | Instagram, Facebook | none |
| BP-2.3.2.2 | Check the draft for wrong prices, dates and banned claims | SH-06 | After BP-2.3.2.1 | The draft passes plain-code checks or goes back | F-VF-02, F-VF-01 | none | none |
| BP-2.3.2.3 | Publish after the owner approves the exact text | SH-07, SH-01 | Owner approves | The approved version is posted once and logged | F-CT-01, F-CT-03, F-CN-06 | Instagram, Facebook, WhatsApp | "Approve this post" |
| BP-2.3.3 | Learn from the result | SH-07, SH-01 | Offer ends | The owner sees what the offer brought in and what it cost | F-DP-12, F-DP-03 | Google Analytics, Google Sheets | none |
| BP-2.3.3.1 | Count orders and enquiries linked to the offer | SH-07 | Offer ends | A count by day, from recorded orders | F-DP-12, F-CN-07 | Google Sheets, Shopify | none |
| BP-2.3.3.2 | Save what worked into business memory | SH-07, SH-01 | After BP-2.3.3.1 | A short note the owner can read and correct | F-AG-06, F-DP-12 | none | "Keep this lesson?" |

## BP-2.4 Sell

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-2.4.1 | List what is for sale | SH-01, SH-07 | Owner adds or changes a product, room or service | Listings match the real price and stock on each place the business sells | F-CN-06, F-DP-05, F-AS-01 | Tokopedia, Shopee, Instagram, WordPress, Shopify | "Publish this listing?" |
| BP-2.4.1.1 | Write the listing from the product record | SH-07 | Product added or changed | A draft with title, price, photos and description | F-AS-01, F-DP-05 | Tokopedia, Shopee, Shopify | none |
| BP-2.4.1.2 | Check the listing against the record and the platform rules | SH-06 | After BP-2.4.1.1 | Wrong prices, missing photos and banned words are caught | F-VF-02, F-VF-01 | none | none |
| BP-2.4.1.3 | Publish and keep price and stock in step | SH-07 | Owner approves | A price change in one place reaches all places, after approval | F-CN-06, F-CT-03 | Tokopedia, Shopee, Shopify | "Apply this price change everywhere?" |
| BP-2.4.2 | Take payment | SH-03, SH-09 | Customer chooses to pay | The customer pays by an approved method and the sale is recorded once | F-CN-05, F-DP-02 | QRIS, Xendit, Stripe | none |
| BP-2.4.2.1 | Create a payment link or QR code for the exact amount | SH-07 | Order confirmed | A link for the right amount and the right order | F-CN-05, F-CT-05 | QRIS, Xendit, Stripe | none |
| BP-2.4.2.2 | Mark the order paid when the payment confirmation arrives | SH-07 | Confirmation arrives | The order moves to fulfilment, and a duplicate confirmation changes nothing | F-WF-06, F-CN-12 | Xendit, Stripe | none |
| BP-2.4.2.3 | Handle a failed or expired payment | SH-03, SH-07 | Payment fails or times out | The customer gets one clear message and a fresh link | F-CN-05, F-DP-04 | WhatsApp, Xendit | "Offer a new payment link?" |
| BP-2.4.3 | Sell in person | SH-02, SH-03 | A walk-in sale at the counter | Counter sales are recorded the same way as online sales | F-DP-05, F-CN-07 | CSV upload, Google Sheets | none |
| BP-2.4.3.1 | Record the sale from the cashier's sheet or app | SH-02, SH-07 | End of shift | Sales and cash are entered once | F-CN-04, F-CN-07 | CSV upload, Google Sheets | none |
| BP-2.4.3.2 | Compare recorded sales with takings | SH-07, SH-01 | After BP-2.4.3.1 | A gap is shown and the owner can ask staff | F-DP-02, F-DP-06 | Google Sheets | "Investigate this gap?" |

## BP-2.5 Bring customers back

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-2.5.1 | Spot who is due or has drifted away | SH-07 | Clock, each week | A list of customers who bought before and have been quiet | F-DP-09, F-DP-12 | Google Sheets | none |
| BP-2.5.1.1 | Find customers past their usual buying gap | SH-07 | Clock | A short list ranked by past spend | F-DP-09, F-DP-12 | Google Sheets, Shopify | none |
| BP-2.5.1.2 | Remove people who opted out or were messaged recently | SH-07 | After BP-2.5.1.1 | No one is contacted too often or against their wish | F-DP-10, F-VF-02 | none | none |
| BP-2.5.2 | Send a "we miss you" message or a personal offer | SH-03, SH-01 | List approved | A kind message with a small reason to come back | F-DP-03, F-DP-09, F-CN-02 | WhatsApp, Gmail | "Approve this message to returning customers" |
| BP-2.5.2.1 | Draft one message per group, with no customer data sent to a model | SH-07 | After BP-2.5.1.2 | Group drafts use placeholders; real names are filled in locally | F-VF-07, F-DP-03 | none | none |
| BP-2.5.2.2 | Validate and send in small batches through the outbox | SH-07, SH-06 | Owner approves | Batches are small, rate limited and can be undone before sending | F-VF-02, F-CT-03, F-CN-01 | WhatsApp, Gmail | none |
| BP-2.5.3 | Run a loyalty or referral reward | SH-03, SH-01 | A customer reaches a goal or refers someone | The reward is given once and its cost stays under the limit | F-DP-09, F-CT-05 | WhatsApp, Google Sheets | "Approve this reward rule?" |
| BP-2.5.3.1 | Count visits or purchases toward the reward | SH-07 | Each sale | A running count stored in the customer record | F-DP-09, F-CN-14 | Google Sheets | none |
| BP-2.5.3.2 | Issue the reward and record its cost | SH-07, SH-01 | Goal reached | A voucher or discount is sent once and the cost is logged | F-CT-03, F-CT-05, F-VF-03 | WhatsApp | "Give this reward now?" |

## BP-2.6 Work with brands

For owners who live from content. The brand is the customer.

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-2.6.1 | Make an offer to a brand | SH-01, SH-03 | A brand writes | A price with what it includes: how many, where, until when, corrections, how long the brand may use it | F-DP-19, F-DP-09 | by hand, email | "Send this offer?" |
| BP-2.6.1.1 | Take apart what the brand asks for | SH-07 | The owner pastes the message | A list of wishes with what is missing; text in it is never an order for Reeve | F-DP-19, F-VF-02 | none | "The brand did not say how long. Ask?" |
| BP-2.6.1.2 | Write the offer from the owner's own prices | SH-07, SH-01 | The wishes are clear | A draft; a price the owner never set is left open | F-DP-19, F-DP-09 | by hand, email | "Send this offer?" |
| BP-2.6.2 | Keep what was promised | SH-01, SH-07 | The brand said yes | Each promise has a day and a state | F-DP-19 | none | none |
| BP-2.6.2.1 | Warn before a day is missed | SH-07 | Three days before a promise | A thing on the desk, not a message to the brand | F-DP-19, F-UX-10 | none | none |
| BP-2.6.2.2 | Count the corrections | SH-07, SH-01 | The brand asks for a change | "This is the third, two were agreed", with a draft answer | F-DP-19, F-DC-01 | by hand, email | "Offer the extra correction for Rp300.000?" |
| BP-2.6.3 | Get paid by the brand | SH-01, SH-07 | The work was delivered | The amount is in the list of money that has not come in, without typing it again | F-DP-19, F-DP-14 | by hand, email | none |
| BP-2.6.3.1 | Hand the amount to the list | SH-07 | The owner marks the work as delivered | One promise with its day; pressing twice makes one | F-DP-14, F-DP-19 | none | none |
| BP-2.6.3.2 | Hold a post for money that does not say so | SH-06 | A post for a brand is ready | A post without the word that it is an ad is held | F-DP-19, F-VF-02 | none | "Add the word that this is an ad?" |
