# BP-7 Create content and web presence

How the business gets its words, pictures and website made, checked and published. Level 2 rows are declared in [README.md](README.md); this file declares levels 3 and 4.

Rules that apply to every row here:

- Marketing drafts, the owner approves the exact draft, then the approved workflow publishes it through its channel (BR-024). Each draft is checked first, by plain code for exact things and by an AI model for judgment, as the approved workflow declares (BR-025). A person never has to read code to approve.
- An approval is tied to one exact text and runs once (BR-026, BR-027). If one word changes, the owner approves again.
- Facts such as price, phone and opening hours come from the business data, never from what a model remembers.
- Anything that leaves Reeve goes through the outbox with an undo window (F-CT-03).

## BP-7.1 Plan content

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-7.1.1 | Decide what to say this week | SH-01, SH-07 | Every week, or when the owner asks | A short list of topics that fit the business and its customers | F-DP-03, F-AG-06 | Google Sheets | "Pick this week's topics" |
| BP-7.1.1.1 | Read the business profile and brand kit for themes | SH-07 | Start of the weekly planning | The agent knows what the business sells and how it sounds | F-AG-06, F-AS-05 | none | none |
| BP-7.1.1.2 | Propose three topics with a reason for each | SH-07 | After the profile is read | Three options the owner can compare in a minute | F-DP-03, F-AG-02 | none | "Pick this week's topics" |
| BP-7.1.1.3 | Record the owner's pick and the reason | SH-01 | Owner answers the message | The choice is saved so next week's proposals improve | F-AG-06, F-DC-01 | none | none |
| BP-7.1.2 | Build the content calendar | SH-07 | Topics are picked | A simple calendar of what goes where and when | F-DP-03, F-WF-03 | Google Calendar, Google Sheets | none |
| BP-7.1.2.1 | Place each topic on a day and a channel | SH-07 | Topics are picked | Each topic has a date, a channel and a draft deadline | F-DP-03, F-WF-03 | Google Calendar | none |
| BP-7.1.2.2 | Skip closed days and sensitive dates | SH-07 | Calendar is drafted | No post lands on a holiday closure or a date the owner marked as sensitive | F-DP-03, F-AG-06 | Google Calendar | none |
| BP-7.1.3 | Adjust the plan when something changes | SH-01, SH-07 | A promotion starts, stock runs low, or the owner asks | The calendar matches what is really happening in the business | F-DP-03, F-DP-05 | Google Sheets | "Change this week's plan?" |
| BP-7.1.3.1 | Notice the change from business data | SH-07 | Stock, price or schedule data changes | A list of posts that are now wrong or missing | F-DP-05, F-DP-03 | Google Sheets | none |
| BP-7.1.3.2 | Ask the owner whether to change the plan | SH-01 | Affected posts are listed | The owner chooses keep, change or drop for each affected post | F-DC-01, F-DC-04 | WhatsApp, Telegram | "Change this week's plan?" |

## BP-7.2 Make content

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-7.2.1 | Write the text | SH-07 | A calendar slot reaches its draft date | A caption in the owner's language and tone | F-DP-03, F-AS-05 | none | none |
| BP-7.2.1.1 | Draft the caption in the brand tone and language | SH-07 | Draft date reached | A first caption the owner could post as is | F-DP-03, F-AS-05, F-UX-07 | none | none |
| BP-7.2.1.2 | Fill in price, date and contact from business data | SH-07 | Caption is drafted | Every number and contact in the caption matches the business records | F-DP-03, F-VF-02 | Google Sheets | none |
| BP-7.2.2 | Make the picture | SH-07 | Caption is ready | A picture that fits the post and the brand | F-AS-01, F-AS-05 | Google Drive | "Choose a picture" |
| BP-7.2.2.1 | Pick an existing photo or create a new image | SH-07 | Caption is ready | One or two picture options | F-AS-01 | Google Drive | "Choose a picture" |
| BP-7.2.2.2 | Add logo and colours from the brand kit | SH-07 | Owner chooses a picture | The picture follows the brand kit | F-AS-05, F-AS-01 | none | none |
| BP-7.2.3 | Make a short video | SH-07 | The calendar asks for a video | A short clip with captions in the owner's language | F-AS-02, F-AS-05 | Google Drive | "Choose a video version" |
| BP-7.2.3.1 | Write the shot list and spoken text | SH-07 | Video slot reaches its draft date | A plan of a few scenes the owner can read in a minute | F-AS-02, F-DP-03 | none | none |
| BP-7.2.3.2 | Render the clip and attach captions | SH-07 | Shot list is accepted | A video file ready to be checked | F-AS-02, F-PL-03 | Google Drive | "Choose a video version" |

## BP-7.3 Check and publish

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-7.3.1 | Check the draft with plain code | SH-06, SH-07 | A draft is complete | The draft passes every check or is held with the reason | F-VF-02, F-DP-03 | none | none |
| BP-7.3.1.1 | Compare prices, dates and phone numbers with business data | SH-06 | Draft is complete | Any mismatch is listed in plain words | F-VF-02 | Google Sheets | none |
| BP-7.3.1.2 | Check length, banned claims and channel rules | SH-06 | Facts match | The post fits the channel and makes no promise the business cannot keep | F-VF-02, F-DP-03 | Instagram, Facebook, TikTok | none |
| BP-7.3.1.3 | Retry once, then hold and tell the owner why | SH-07, SH-01 | A check fails | A fixed draft, or a held draft with a clear reason | F-CT-07, F-DC-04 | WhatsApp, Telegram | "This post was held" |
| BP-7.3.2 | Ask the owner to approve | SH-01 | A draft passes the checks | The owner approves, edits or rejects this exact text | F-CT-01, F-DC-01, F-DC-03 | WhatsApp, Telegram | "Approve this post" |
| BP-7.3.2.1 | Show the exact text, picture and time | SH-07 | Draft passes the checks | The owner sees what will go out, where and when | F-DC-01, F-DC-02 | WhatsApp, Telegram | "Approve this post" |
| BP-7.3.2.2 | Bind the approval to that text | SH-01 | Owner taps approve | Approval covers only this text; any change needs a new approval | F-CT-01, F-VF-03 | none | none |
| BP-7.3.3 | Publish once | SH-07 | The approval is recorded | The post is live exactly once on the chosen channel | F-CT-03, F-CN-06 | Instagram, Facebook, TikTok | none |
| BP-7.3.3.1 | Place the post in the outbox with an undo window | SH-07 | Approval is recorded | The owner has time to cancel before it goes out | F-CT-03, F-CT-02 | none | none |
| BP-7.3.3.2 | Post and save the receipt | SH-07 | Undo window ends | The post is live and a receipt names the approved text | F-CN-06, F-VF-03 | Instagram, Facebook, TikTok | none |
| BP-7.3.3.3 | Take the post down when the owner asks | SH-01, SH-07 | Owner taps undo or remove | The post is removed where the channel allows it, and the receipt says so | F-CT-03, F-CN-06 | Instagram, Facebook, TikTok | "Remove this post?" |

## BP-7.4 Build and keep a website

The website builder is one worked case of the process tree; the full walk-through with connectors is in the connectors catalogue (`docs/06-design/connectors/README.md`).

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-7.4.1 | Write the brief | SH-01, SH-05 | Owner asks for a website | A one-page brief the owner confirmed in plain words | F-AG-02, F-AG-03, F-AS-04 | none | "Confirm your website brief" |
| BP-7.4.1.1 | Ask what the website is for | SH-05 | Owner asks for a website | The agent knows if the site is to inform, take bookings, or sell | F-AG-03, F-DC-01 | WhatsApp, Telegram | "Tell us about your website" |
| BP-7.4.1.2 | Collect name, address, phone, hours, prices and photos | SH-05, SH-01 | Purpose is known | A fact sheet from the business data, with gaps listed | F-AG-06, F-DP-11 | Google Sheets, Google Drive | "Add the missing details" |
| BP-7.4.1.3 | Offer two or three styles | SH-05 | Fact sheet is complete | The owner picks a look that fits the brand kit | F-AS-05, F-TP-01 | none | "Pick a website style" |
| BP-7.4.2 | Plan the pages and write the words | SH-05 | Brief is confirmed | A page list with the text for each page | F-AS-04, F-DP-11 | none | none |
| BP-7.4.2.1 | Propose the page list | SH-05 | Brief is confirmed | A short list such as home, what we offer, prices, contact | F-AS-04 | none | none |
| BP-7.4.2.2 | Write each page from the fact sheet only | SH-05 | Page list is accepted | Page text where every price, phone and hour comes from the business data | F-AS-04, F-VF-02 | none | none |
| BP-7.4.2.3 | Choose or make the pictures | SH-05 | Page text is written | Every page has pictures the business may use | F-AS-01, F-AS-05 | Google Drive | "Choose your website pictures" |
| BP-7.4.3 | Build the site | SH-05 | Words and pictures are ready | A site that opens in a private preview | F-AS-04, F-PL-03 | WordPress, Webflow, static hosting | none |
| BP-7.4.3.1 | Generate the pages in the sandbox | SH-05 | Words and pictures are ready | A preview link only the owner can open | F-AS-04, F-PL-03 | static hosting | none |
| BP-7.4.3.2 | Send contact form messages to the owner's chat app | SH-05 | Site has a contact form | A message from the form reaches the owner as plain text | F-CN-12, F-CN-02 | WhatsApp, Telegram | none |
| BP-7.4.3.3 | Add a payment link or booking button if asked | SH-05, SH-09 | Owner wants to sell or take bookings | A button that opens a payment or booking page in test mode | F-CN-05, F-CN-15 | Stripe, Xendit, a booking tool | "Add a payment button?" |
| BP-7.4.4 | Audit the site | SH-06 | Preview is ready | A report that says what the Auditor planted and caught | F-VF-01, F-VF-06 | none | none |
| BP-7.4.4.1 | Plant a broken link, a wrong phone number and a missing price | SH-06 | Preview is ready | The Auditor shows each planted fault is caught by the checks | F-VF-01 | none | none |
| BP-7.4.4.2 | Plant a leaked secret, an accessibility fault and instructions hidden in a form entry | SH-06 | Preview is ready | The Auditor shows the secret scan, the readability check and the outside-content rule catch each one | F-VF-01, F-VF-07, F-UX-08 | none | none |
| BP-7.4.4.3 | Fix and test again until every planted fault is caught | SH-05, SH-06 | A planted fault is missed | The site passes only when all planted faults are caught and the real site has none | F-VF-01, F-VF-06 | none | none |
| BP-7.4.5 | Approve the exact version | SH-01 | Audit passes | The owner approves one version of the site | F-CT-01, F-WF-05 | WhatsApp, Telegram | "Approve this website version" |
| BP-7.4.5.1 | Show the preview and the audit result in plain words | SH-01 | Audit passes | The owner sees the site and a short statement of what was checked | F-DC-01, F-DC-03, F-UX-01 | WhatsApp, Telegram | "Approve this website version" |
| BP-7.4.5.2 | Record the passkey approval for that version | SH-01 | Owner approves | Publishing is allowed only for this version | F-CT-01, F-VF-03 | none | none |
| BP-7.4.6 | Choose the web address and hosting | SH-01, SH-08 | Version is approved | A web address and a place where the site lives | F-CN-08, F-CT-05 | a domain registrar, static hosting | "Choose your web address" |
| BP-7.4.6.1 | Suggest web addresses with yearly cost | SH-05, SH-01 | Version is approved | Two or three names with the price in rupiah | F-CN-08, F-CT-05 | a domain registrar | "Choose your web address" |
| BP-7.4.6.2 | Buy or connect the address after the owner pays | SH-01, SH-09 | Owner picks an address | The address belongs to the owner's own account | F-CN-08, F-CN-05 | a domain registrar | "Pay for this web address?" |
| BP-7.4.6.3 | Connect the address to the hosting and check the secure padlock | SH-05 | Address is bought | The site opens on the owner's address with a valid certificate | F-CN-08, F-VF-06 | a domain registrar, static hosting | none |
| BP-7.4.7 | Publish and keep it current | SH-05, SH-07 | Address works | The site is live and stays correct | F-DP-11, F-AS-04 | static hosting, Google Analytics | none |
| BP-7.4.7.1 | Publish the approved version through the outbox | SH-07 | Address works | The site goes live once, with a receipt that names the version | F-CT-03, F-VF-03 | static hosting | none |
| BP-7.4.7.2 | Compare prices, hours and phone with the business data every week | SH-07 | Weekly clock | Any difference is found before a customer sees it | F-DP-11, F-DP-06 | Google Sheets | "Update the website to match?" |
| BP-7.4.7.3 | Send a test message through the contact form | SH-07, SH-06 | Weekly clock | The owner knows the form still reaches them | F-CN-12, F-DP-06 | WhatsApp, Telegram | none |
| BP-7.4.8 | Roll back or take the site down | SH-01 | Owner asks, or a check finds a serious fault | The site returns to the last good version or goes offline | F-WF-05, F-CT-04 | static hosting | "Take the website offline?" |
| BP-7.4.8.1 | Return to the last approved version | SH-01, SH-07 | Owner or a check asks for a rollback | The previous approved version is live again | F-WF-05, F-CT-03 | static hosting | "Go back to the last version?" |
| BP-7.4.8.2 | Take the site offline and show a simple notice | SH-01, SH-07 | Owner asks for take-down | Visitors see a short notice and the owner keeps all files | F-CT-04, F-AS-04 | static hosting | "Take the website offline?" |

## BP-7.5 Keep the brand consistent

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-7.5.1 | Set up the brand kit | SH-01, SH-07 | Setup, or the owner changes the brand | One saved logo, colour set and tone of voice | F-AS-05, F-AG-06 | Google Drive | "Confirm your brand kit" |
| BP-7.5.1.1 | Ask for the logo, colours and how the business should sound | SH-07 | First setup | The owner supplies or approves the kit in a few taps | F-AS-05, F-DC-01 | Google Drive | "Confirm your brand kit" |
| BP-7.5.1.2 | Save the kit where every asset feature can use it | SH-07 | Owner confirms | One kit is the source for images, videos and the website | F-AS-05, F-PL-02 | none | none |
| BP-7.5.2 | Apply the kit everywhere | SH-06, SH-07 | Any asset is made | Off-brand assets are caught before the owner sees them | F-AS-05, F-VF-02 | none | none |
| BP-7.5.2.1 | Check each asset against the kit | SH-06 | Asset is made | A pass or a list of what is off, such as colour or tone | F-AS-05, F-VF-02 | none | none |
| BP-7.5.2.2 | Ask the owner when an asset must break the kit | SH-01 | A check flags the asset and no fix is possible | The owner allows or rejects the exception | F-DC-01 | WhatsApp, Telegram | "Use this off-brand picture?" |

## BP-7.6 Measure reach

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-7.6.1 | Collect the numbers | SH-07 | Weekly clock | Visits, post views and enquiries in one place | F-DP-03, F-DP-12, F-CN-06 | Google Analytics, Instagram, Facebook, TikTok | none |
| BP-7.6.1.1 | Read page and post statistics from connected accounts | SH-07 | Weekly clock | Raw figures stored for the week | F-CN-06, F-CN-12 | Google Analytics, Instagram, Facebook | none |
| BP-7.6.1.2 | Match enquiries and sales to the post or page that led to them | SH-07 | Figures are stored | Each enquiry is linked to its likely source, or marked unknown | F-DP-12, F-DP-09 | Google Sheets | none |
| BP-7.6.2 | Report in plain words | SH-07, SH-01 | Figures are matched | A short note on what worked and what did not | F-DP-12, F-DP-07 | WhatsApp, Telegram | none |
| BP-7.6.2.1 | Write what worked, in a few sentences | SH-07 | Figures are matched | A summary without charts the owner must decode | F-DP-12, F-UX-08 | none | none |
| BP-7.6.2.2 | Suggest what to do more or less of | SH-07, SH-01 | Summary is written | One recommended change for next week | F-DP-03, F-DC-01 | WhatsApp, Telegram | "Do more of this?" |

## BP-7.7 Edit and learn from own content

Text, pictures and cuts of a video.

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-7.7.1 | Edit in versions | SH-01, SH-07 | The owner opens a draft | Versions beside each other, with what changed | F-DP-19, F-AS-05 | none | none |
| BP-7.7.1.1 | Propose a shorter or clearer text | SH-07 | The owner asks, or a text is too long for the place | A second version; the first stays | F-DP-19, F-AG-07 | a model, inside the limit | "Which version?" |
| BP-7.7.1.2 | Edit a picture | SH-07, SH-01 | A picture does not fit | Crop, size, light and background as a new version; what is sold is never changed | F-AS-01, F-DP-19 | none | "Use this picture?" |
| BP-7.7.1.3 | Make a cut list for a video | SH-07, SH-01 | A long recording | Times to keep, title and text on the picture, as a list the owner can follow or let Reeve cut later | F-AS-02, F-DP-19 | none | "Use this cut list?" |
| BP-7.7.2 | Learn from the own posts | SH-07, SH-01 | A week after a post | What worked, by the same rule as every proposal | F-DP-19, F-DP-16 | own social accounts, or typed figures | none |
| BP-7.7.2.1 | Bring in the figures | SH-07, SH-01 | A week after a post | Views and what came of it, read or typed | F-CN-22, F-DP-19 | own social accounts | "How many people wrote because of this post?" |
| BP-7.7.2.2 | Say "not enough posts" | SH-07 | Fewer than five posts of a kind | No advice | F-DP-16 | none | none |

## BP-7.8 Be found by search

No promise of a place in the results, no copied texts, no bought links.

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-7.8.1 | Check the health of a page | SH-07 | Weekly, or a page is new | A list of faults with how to repair each | F-DP-21, F-DP-20 | own web shop, own site | none |
| BP-7.8.1.1 | Read the page like a visitor | SH-07 | The check starts | Title, description, words for pictures, size, links, price, address and hours | F-DP-21 | own site | none |
| BP-7.8.1.2 | Put the worst fault first | SH-07 | Faults were found | One thing to do at a time | F-DP-21, F-UX-10 | none | "Repair the broken order link?" |
| BP-7.8.2 | Use the words buyers use | SH-07, SH-01 | A search report was read | One better title or text as a trial | F-DP-21, F-DP-16 | own search report | "Change the title to this?" |
| BP-7.8.2.1 | Compare the report with the page | SH-07 | A search report was read | Words that bring people and are not on the page | F-DP-21 | own search report | none |
| BP-7.8.2.2 | Try one text for four weeks | SH-07, SH-01 | The owner says yes | A trial with a limit written first | F-DP-16, F-DP-21 | none | "Try this title until 22 January?" |

## BP-7.9 Change a fact once, everywhere

The fact lives in the owner's book. Places follow it.

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-7.9.1 | Find the places that show the old fact | SH-07 | A fact changed | Each place with old and new beside each other | F-DP-22, F-CN-24 | own web shop, shops, own site | "Three places still say Rp80.000. Change them?" |
| BP-7.9.1.1 | Compare each place with the book | SH-07 | A fact changed, or the daily round | Same, different, or "this place has its own price" | F-DP-22, F-DP-20 | own web shop, shops | "This price differs on purpose?" |
| BP-7.9.1.2 | Ask when a place was changed by hand | SH-07, SH-01 | A place shows something nobody in Reeve wrote | The owner says which is right | F-DP-22, F-DC-01 | none | "Which price is right?" |
| BP-7.9.2 | Change them by name | SH-01, SH-07, SH-15 | The owner chose the places | Each place is done, refused, or a thing to do by hand | F-DP-22, F-CT-09 | own web shop, shops | "Change these two places?" |
| BP-7.9.2.1 | Hand each change to the brake | SH-07 | The yes was given | One change for each place, through BP-14.8 | F-CT-09, F-DP-22 | own web shop, shops | none |
| BP-7.9.2.2 | Give the steps for places by hand | SH-07, SH-01 | Reeve may not write there | The text to paste, the steps, and "done?" | F-DP-22, F-CN-24 | none | "Did you change it there?" |
