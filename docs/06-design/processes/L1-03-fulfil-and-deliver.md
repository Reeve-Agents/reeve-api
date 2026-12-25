# BP-3 Fulfil and deliver

Levels 3 and 4 for the third level 1. It follows what was sold until it is in the customer's hands: taking orders, stock, buying from suppliers, shipping and returns. It fits a minimarket, an online shop, a cafe, a workshop or a boarding house in the same plain steps. Money movement always needs the owner's approval and runs once.

## BP-3.1 Take and confirm orders

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-3.1.1 | Receive an order | SH-03, SH-07 | An order arrives from a marketplace, chat, form, phone or counter | Each order is recorded once with items, price, address and payment status | F-DP-05, F-CN-12, F-WF-03 | Tokopedia, Shopee, Shopify, WhatsApp, Google Forms | none |
| BP-3.1.1.1 | Capture the order from its source | SH-07 | Order arrives | A single record, even if the same order is announced twice | F-CN-12, F-WF-06 | Tokopedia, Shopee, Shopify, WhatsApp | none |
| BP-3.1.1.2 | Check items, quantities and the delivery address | SH-07 | After BP-3.1.1.1 | Missing or odd details are listed | F-DP-05, F-WF-04 | Google Sheets | none |
| BP-3.1.1.3 | Ask the customer to fix a missing detail | SH-03, SH-07 | A detail is missing | One short question, with the order held until answered | F-DP-04, F-VF-02 | WhatsApp | "Send this question to the customer" |
| BP-3.1.2 | Confirm and reserve stock | SH-03, SH-07 | Order is complete and paid or promised | The customer is told the order is confirmed and the items are set aside | F-DP-05, F-DP-04 | WhatsApp, Gmail, Google Sheets | none |
| BP-3.1.2.1 | Reserve each item in the stock record | SH-07 | Order complete | Stock goes down once, and a cancel puts it back | F-DP-05, F-CN-14 | Google Sheets | none |
| BP-3.1.2.2 | Send the confirmation message | SH-07 | After BP-3.1.2.1 | The customer gets order number, total and the expected date | F-DP-04, F-CT-03, F-VF-02 | WhatsApp, Gmail | none |
| BP-3.1.2.3 | Hold the order when stock is short | SH-01, SH-07 | Not enough stock | The owner chooses to split, wait or refund | F-DC-01, F-CT-07 | WhatsApp, Telegram | "Not enough stock: wait, split or refund?" |
| BP-3.1.3 | Pass the order to the people who prepare it | SH-02, SH-07 | Order confirmed | A prepare list reaches the kitchen, shelf, workshop or warehouse | F-DP-05, F-CN-16 | WhatsApp, Slack, Google Sheets | none |
| BP-3.1.3.1 | Create the prepare list in the order of delivery time | SH-07 | Order confirmed | A clear list that staff can tick off | F-DP-05, F-CN-16 | Google Sheets, WhatsApp | none |
| BP-3.1.3.2 | Warn the owner when the list is longer than staff can handle | SH-01 | Too many orders | A message with the choice to slow sales or add help | F-DP-12, F-DC-01 | WhatsApp, Telegram | "Slow new orders or call extra help?" |

## BP-3.2 Keep stock right

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-3.2.1 | Count stock | SH-02, SH-07 | Clock, after each sale or delivery, and at the owner's counting day | Stock figures match what is on the shelf | F-DP-05, F-CN-14, F-CN-04 | Google Sheets, CSV upload | none |
| BP-3.2.1.1 | Update stock after each sale and delivery | SH-07 | Sale or delivery recorded | Counts change once per event | F-DP-05, F-WF-06 | Google Sheets, Shopify | none |
| BP-3.2.1.2 | Take a physical count and compare | SH-02, SH-01 | Counting day | Differences are listed per item | F-DP-05, F-CN-04 | Google Sheets, CSV upload | "Accept these stock corrections?" |
| BP-3.2.1.3 | Explain a large gap | SH-07, SH-01 | Gap above the limit | Likely reasons are listed; theft is never assumed | F-DP-06, F-AG-08 | Google Sheets | "Investigate this stock gap?" |
| BP-3.2.2 | Watch low stock and expiry | SH-07, SH-01 | Clock, each day | Items that are running out or near their expiry date are flagged early | F-DP-05, F-DP-07 | Google Sheets | "Reorder or discount these items?" |
| BP-3.2.2.1 | List items below their reorder level | SH-07 | Clock | A shortlist with how many days remain | F-DP-05, F-DP-07 | Google Sheets | none |
| BP-3.2.2.2 | List items close to expiry and propose a discount | SH-07, SH-01 | Clock | A proposed discount that cannot go below cost | F-DP-05, F-CT-05, F-VF-02 | Google Sheets | "Discount these items before they expire?" |
| BP-3.2.3 | Keep many places in step | SH-07 | A change in one place | Stock shown on each sales place matches the store | F-CN-06, F-CN-07 | Tokopedia, Shopee, Shopify | none |
| BP-3.2.3.1 | Push stock changes to each sales place | SH-07 | Stock changes | Each place shows the same number within minutes | F-CN-06, F-CN-01 | Tokopedia, Shopee, Shopify | none |
| BP-3.2.3.2 | Pause selling an item that hits zero | SH-07, SH-01 | Stock reaches zero | The item is hidden or marked sold out | F-CN-06, F-CT-02 | Tokopedia, Shopee, Shopify | "Hide this item until restocked?" |

## BP-3.3 Buy from suppliers

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-3.3.1 | Prepare a supplier order | SH-04, SH-01, SH-07 | Stock below the reorder level or owner request | A draft order with items, amounts and the expected price | F-DP-05, F-CN-03 | Gmail, WhatsApp, Google Sheets | "Approve this supplier order" |
| BP-3.3.1.1 | Calculate the quantity from recent sales and lead time | SH-07 | Low stock found | A suggested quantity by plain code with a short reason | F-DP-05, F-DP-12 | Google Sheets | none |
| BP-3.3.1.2 | Compare supplier prices and choose the lowest agreed | SH-07 | After BP-3.3.1.1 | A price table of the usual suppliers | F-DP-05, F-CN-04 | Google Sheets | "Buy from the cheaper supplier this time?" |
| BP-3.3.1.3 | Check the order is under the owner's purchase limit | SH-06 | After BP-3.3.1.2 | A larger order goes to the owner for approval | F-CT-05, F-VF-02 | none | none |
| BP-3.3.2 | Send the order and track the answer | SH-04, SH-07 | Owner approves | The supplier receives a clear order and confirms | F-CT-03, F-CT-02, F-VF-02 | Gmail, WhatsApp | none |
| BP-3.3.2.1 | Send the order through the outbox | SH-07 | Approved | The order is sent once; an undo window applies | F-CT-03, F-VF-03 | Gmail, WhatsApp | none |
| BP-3.3.2.2 | Chase a late confirmation once | SH-07, SH-04 | No answer after the set time | A single polite reminder | F-DP-05, F-DP-04 | WhatsApp, Gmail | "Chase this supplier?" |
| BP-3.3.3 | Receive the delivery | SH-02, SH-04 | Goods arrive | What came is compared with what was ordered | F-DP-05, F-CN-04 | Google Sheets, CSV upload | none |
| BP-3.3.3.1 | Tick delivered items against the order | SH-02 | Goods arrive | A list showing what is short, extra or damaged | F-DP-05, F-CN-04 | Google Sheets | none |
| BP-3.3.3.2 | Raise a shortage or damage note to the supplier | SH-01, SH-04 | A difference is found | A draft message with photos for the owner to approve | F-DP-05, F-DC-01 | WhatsApp, Gmail | "Send this complaint to the supplier?" |
| BP-3.3.3.3 | Pass the supplier's bill to payment | SH-01, SH-07 | Bill arrives | The bill is matched to the order and queued for approval | F-DP-02, F-CN-05 | Gmail, Google Drive | "Pay this supplier bill?" |

## BP-3.4 Pack, ship and deliver

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-3.4.1 | Choose how to deliver | SH-03, SH-07 | Order is ready to go | The cheapest sensible courier or the business's own rider is chosen | F-CN-18, F-DP-05 | A courier service, Google Maps | "Use this courier for this order?" |
| BP-3.4.1.1 | Calculate the fee from the weight and address | SH-07 | Order is ready | A fee from the courier's price list | F-CN-18, F-AG-07 | A courier service | none |
| BP-3.4.1.2 | Show the owner the choice when options differ a lot | SH-01 | Prices or times differ widely | Two options with time and cost in plain words | F-DC-01, F-CN-18 | WhatsApp, Telegram | "Choose a courier for this order" |
| BP-3.4.2 | Book and track the shipment | SH-03, SH-07 | Courier chosen | A booking, a label and a tracking number | F-CN-18, F-CT-03 | A courier service | none |
| BP-3.4.2.1 | Book the pick-up and print the label | SH-02, SH-07 | Courier chosen | A booking the courier confirms | F-CN-18, F-CT-03 | A courier service | none |
| BP-3.4.2.2 | Send the tracking link to the customer | SH-03, SH-07 | Booking confirmed | The customer receives it once | F-CN-18, F-CN-02, F-VF-02 | WhatsApp, Gmail | none |
| BP-3.4.2.3 | Watch delivery status and flag a stuck parcel | SH-07, SH-01 | Clock, until delivered | A stuck parcel raises a message after the set days | F-CN-18, F-WF-08 | A courier service | "Contact the courier about this parcel?" |
| BP-3.4.3 | Close the delivery | SH-03, SH-02 | Courier reports delivered | The order is marked done and the customer is invited to give feedback | F-DP-05, F-DP-04 | WhatsApp, A courier service | none |
| BP-3.4.3.1 | Mark the order delivered and release the payment hold | SH-07 | Courier reports delivered | The order state is updated once | F-DP-05, F-WF-06 | Tokopedia, Shopee, Shopify | none |
| BP-3.4.3.2 | Ask for feedback after a short wait | SH-07, SH-03 | Days after delivery | One feedback request, sent through the outbox | F-DP-04, F-CT-03 | WhatsApp | none |

## BP-3.5 Fix returns and problems

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-3.5.1 | Handle a return request | SH-03, SH-01 | A customer asks to return or swap | The request is checked against the return rules and answered the same day | F-DP-04, F-CN-05, F-CT-02 | WhatsApp, Gmail | "Accept this return?" |
| BP-3.5.1.1 | Check the order date, condition and the return rules | SH-07 | Request arrives | A recommendation with the rule that applies | F-DP-04, F-AG-06 | Google Sheets | none |
| BP-3.5.1.2 | Ask for a photo or reason if the rules require it | SH-03, SH-07 | Rules require it | One clear request to the customer | F-DP-04, F-VF-02 | WhatsApp | none |
| BP-3.5.1.3 | Arrange pick-up or drop-off | SH-03, SH-02 | Return accepted | A return label or address is sent | F-CN-18, F-CN-02 | A courier service, WhatsApp | none |
| BP-3.5.2 | Refund or replace | SH-03, SH-01, SH-09 | Return received or fault confirmed | The customer gets a refund or replacement and the books show it | F-CN-05, F-DP-02, F-CT-01 | Xendit, Stripe, QRIS, Google Sheets | "Approve this refund" |
| BP-3.5.2.1 | Prepare the refund within the paid amount | SH-07 | Return accepted | The refund cannot exceed the original payment | F-CN-05, F-CT-05 | Xendit, Stripe | none |
| BP-3.5.2.2 | Validate the amount and approve with a passkey | SH-06, SH-01 | After BP-3.5.2.1 | Money moves only after the owner approves | F-VF-02, F-CT-01 | none | "Approve this refund" |
| BP-3.5.2.3 | Send the refund once and confirm to the customer | SH-07, SH-03 | Approved | A single payment and a message; a retry never pays twice | F-CT-03, F-WF-06 | Xendit, Stripe, WhatsApp | none |
| BP-3.5.3 | Deal with a lost, damaged or wrong item | SH-03, SH-04, SH-01 | Customer or courier reports a problem | The cause is recorded, and a claim is made to the courier or supplier | F-DP-05, F-DP-06, F-DP-04 | WhatsApp, A courier service | "Claim this loss from the courier?" |
| BP-3.5.3.1 | Record the problem with the order, photos and cost | SH-02, SH-07 | Problem reported | A case file with every fact in one place | F-DP-05, F-CN-13 | Google Drive, Google Sheets | none |
| BP-3.5.3.2 | Draft the claim to the courier or supplier | SH-07, SH-01 | Case recorded | A draft claim for the owner to approve | F-DP-05, F-VF-02 | Gmail, WhatsApp | "Send this claim?" |
| BP-3.5.3.3 | Add the case to the monthly problem review | SH-07 | Case closed | Repeated causes show up in the weekly review | F-DP-12, F-DP-06 | Google Sheets | none |

## BP-3.6 Fill and run a trip

For owners who run own trips, classes or events with seats. Reeve sells no travel in its own name.

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-3.6.1 | Set up the trip | SH-01, SH-07 | The owner plans a trip | Seats, price, deposit, lowest number, day of decision, costs | F-DP-18 | none | none |
| BP-3.6.1.1 | Work out what is left for each number of travellers | SH-07 | Price and costs are typed | A small table from the lowest number to full | F-DP-18, F-DP-15 | none | none |
| BP-3.6.1.2 | Write the rule for deposits first | SH-01 | The trip is set up | The sentence travellers get is fixed before the first deposit | F-DP-18, F-DC-01 | none | "What happens with a deposit when somebody cancels?" |
| BP-3.6.2 | Fill the seats | SH-01, SH-03, SH-07 | Somebody asks for a seat | Each seat has one holder until a day | F-DP-18 | by hand | none |
| BP-3.6.2.1 | Hold and free seats | SH-07 | A deposit is written down, or a hold ends | Two people never have the same seat | F-DP-18 | none | "The hold of Rina ended. Free the seat?" |
| BP-3.6.2.2 | Tick what each traveller handed in | SH-01, SH-07 | A paper arrives | "Seen" with a day; the number and the picture are not kept | F-DP-18, F-VF-07 | none | none |
| BP-3.6.3 | Decide and run | SH-01, SH-04, SH-07 | The day of decision comes | Go, move or cancel with the figures of each, and the texts for travellers and suppliers ready | F-DP-18, F-DC-01 | by hand | "Seven of ten seats are taken. Go?" |
| BP-3.6.3.1 | Put three figures side by side | SH-07 | The morning of the day | Go, move and cancel with what each costs | F-DP-18, F-DP-15 | none | "Seven of ten seats are taken. Go?" |
| BP-3.6.3.2 | Count the trip in the book after it ran | SH-07 | The trip ended | Deposits become sales on that day, not before | F-DP-15, F-DP-18 | none | none |
