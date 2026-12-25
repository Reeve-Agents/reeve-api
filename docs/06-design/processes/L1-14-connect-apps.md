# Connect apps (BP-14)

The owner links, uses and removes apps in plain words. Reeve names each app by what it does for the business. Credentials are stored only in the vault and never shown in chat. This file declares the levels 3 and 4 below BP-14.


## BP-14.1 Choose an app

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-14.1.1 | Find the app the owner already uses | SH-01 | Owner searches or an automation needs an app | The owner sees a short list of familiar apps with a one-line purpose each | F-CN-01, F-CN-17 | Composio app catalogue | none |
| BP-14.1.1.1 | Suggest apps for the business type | SH-01 | Owner opens the apps screen | Apps common for the business type are shown first | F-CN-01, F-TP-01 | Composio app catalogue | none |
| BP-14.1.1.2 | Search by name or by need | SH-01 | Owner types a word | Matching apps appear, with those Reeve can use safely marked | F-CN-01 | Composio app catalogue | none |
| BP-14.1.2 | Ask for a missing app | SH-01, SH-11 | The app is not listed | The request is saved, counted, and the owner is told what happens next | F-CN-17 | none | "Request this app" |
| BP-14.1.2.1 | Record the request with the owner's use case | SH-11 | Owner submits the request | One request row without personal data is added to the demand list | F-CN-17 | none | "Request this app" |
| BP-14.1.2.2 | Offer a stopgap | SH-01 | Request recorded | Reeve suggests a file upload or a manual step until the app arrives | F-CN-04, F-CN-17 | none | "Use a spreadsheet for now?" |

## BP-14.2 Consent and credentials

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-14.2.1 | Explain what the app may do | SH-01, SH-08 | Owner chooses an app | A plain list of what Reeve may read and do, and what needs approval each time | F-CN-01, F-DC-03 | none | "Allow Reeve to use this app?" |
| BP-14.2.1.1 | List allowed actions in plain words | SH-01 | Before connecting | Actions are listed as "read your orders" or "send a message", not technical names | F-CN-01, F-DC-01 | none | "Allow Reeve to use this app?" |
| BP-14.2.1.2 | Mark actions that always need approval | SH-01 | Same screen | Sending, paying and deleting are marked "asks you first" | F-CN-01, F-CT-02 | none | "Allow Reeve to use this app?" |
| BP-14.2.2 | Sign in at the app and keep the secret safe | SH-01, SH-08 | Owner agrees | The owner signs in on the app's own page and Reeve keeps the permission in the vault | F-CN-01, F-PL-06 | The chosen app | none |
| BP-14.2.2.1 | Open the app's own sign-in page | SH-01, SH-08 | Owner taps connect | Reeve never asks for a password in chat | F-CN-01 | The chosen app | none |
| BP-14.2.2.2 | Store the permission in the vault | SH-08 | App returns permission | The permission is encrypted and never printed, logged or sent to a model | F-PL-06, F-CN-01 | none | none |
| BP-14.2.3 | Run a safe test | SH-01, SH-06 | Connection is made | A harmless read test proves it works before any automation uses it | F-CN-01, F-VF-01 | The chosen app | none |
| BP-14.2.3.1 | Read one harmless item | SH-07 | After storing the permission | The test shows the app answered correctly | F-CN-01 | The chosen app | none |
| BP-14.2.3.2 | Confirm to the owner | SH-01 | Test passes | The owner sees "Connected" with the date and what it may do | F-CN-01, F-UX-01 | none | none |

## BP-14.3 Keep connections healthy

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-14.3.1 | Watch for expiring permissions | SH-01, SH-08 | Daily check | The owner gets a warning days before a connection stops working | F-CN-11, F-PL-07 | All connected apps | "Reconnect your app" |
| BP-14.3.1.1 | Check each connection daily | SH-07 | The clock | Every connection is tested with a harmless read | F-CN-11 | All connected apps | none |
| BP-14.3.1.2 | Warn before expiry | SH-01 | Expiry within days | A message says which app, which automations depend on it, and how to reconnect | F-CN-11, F-DC-02 | All connected apps | "Reconnect your app" |
| BP-14.3.2 | Reconnect with one tap | SH-01, SH-08 | The owner taps reconnect | A new sign-in restores the connection and held runs continue | F-CN-11, F-WF-06 | The chosen app | "Reconnect your app" |
| BP-14.3.2.1 | Hold runs that need the broken app | SH-07 | A connection fails | Affected runs wait instead of failing silently | F-CN-11, F-CT-07 | none | none |
| BP-14.3.2.2 | Resume held runs after reconnect | SH-07 | Connection restored | Held runs continue once, without duplicate sends | F-WF-06, F-CT-03 | none | none |
| BP-14.3.3 | Respect app limits | SH-07, SH-08 | Many actions are queued | Reeve stays under each app's rate limits and spreads out sends | F-CN-01, F-CT-03 | All connected apps | none |
| BP-14.3.3.1 | Count actions per app per minute | SH-07 | Every action | Counters keep each app below its limit | F-CN-01 | none | none |
| BP-14.3.3.2 | Delay actions that would exceed the limit | SH-07 | A limit is near | Actions wait their turn and the owner sees the delay if it is long | F-CN-01, F-DC-06 | none | none |

## BP-14.4 Build a missing connector

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-14.4.1 | Bring in an app through an open standard | SH-01, SH-05 | Owner wants an app that offers an MCP server | The app is added with its tools pinned to the audited list | F-CN-09 | Any MCP server the owner names | "Add this app by address?" |
| BP-14.4.1.1 | Read the server's tool list | SH-05 | Owner gives the address | Reeve shows the tools in plain words and flags risky ones | F-CN-09, F-VF-01 | Any MCP server the owner names | "Add this app by address?" |
| BP-14.4.1.2 | Pin the approved tools | SH-06 | Owner approves the list | Only pinned tools can be used; a changed tool must be approved again | F-CN-09, F-CT-01 | none | "A tool of this app changed. Allow it?" |
| BP-14.4.2 | Let the Builder write a narrow connector | SH-05, SH-01 | No ready connector exists | A connector with only the few actions needed is written, never a general one | F-CN-10, F-AG-01 | The app's public web interface | "Let Reeve build this connector?" |
| BP-14.4.2.1 | Read the app's public documentation | SH-05 | Owner approves building | The Builder lists exactly the actions needed | F-CN-10, F-AG-01 | none | none |
| BP-14.4.2.2 | Write the connector and its tests | SH-05 | Action list agreed | Code and tests are made in the sandbox with no secrets inside | F-CN-10, F-PL-03 | none | none |
| BP-14.4.3 | Audit the connector before use | SH-06, SH-01 | Connector is written | The Auditor plants defects such as a leaked secret or a wrong target, and the connector passes only if all are caught | F-CN-10, F-VF-01 | none | "Approve this connector?" |
| BP-14.4.3.1 | Run planted-defect tests on the connector | SH-06 | Connector ready | The Auditor reports which defects it caught | F-VF-01, F-VF-06 | none | none |
| BP-14.4.3.2 | Ask the owner to approve one exact version | SH-01 | Audit passes | The owner approves with a passkey and the connector starts at the lowest autonomy | F-CT-01, F-CT-02 | none | "Approve this connector?" |

## BP-14.5 Revoke and remove

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-14.5.1 | Disconnect an app | SH-01 | Owner taps remove | Every automation using the app pauses and the owner sees which ones | F-CN-01, F-CT-04 | The removed app | "Remove this app?" |
| BP-14.5.1.1 | List automations that use the app | SH-01 | Owner asks to remove | The owner sees affected automations before confirming | F-CN-01, F-WF-08 | none | "Remove this app?" |
| BP-14.5.1.2 | Pause the affected automations | SH-07 | Owner confirms | Those automations stop and keep their history | F-CT-04, F-WF-05 | none | none |
| BP-14.5.2 | Delete the stored permission | SH-08, SH-01 | Removal confirmed | The vault entry is deleted and the app is told to revoke access where possible | F-PL-06, F-CN-01 | The removed app | none |
| BP-14.5.2.1 | Delete the vault entry | SH-07 | After pausing | No copy of the permission remains in Reeve | F-PL-06 | none | none |
| BP-14.5.2.2 | Record the removal as a receipt | SH-10 | Entry deleted | A receipt shows the app was removed and when | F-VF-03 | none | none |
| BP-14.5.3 | Shut off a suspect app at once | SH-01, SH-11 | Odd behaviour or a breach report | The app's actions are blocked at once, before any reconnect | F-CT-04, F-CN-11 | The affected app | "Block this app now?" |
| BP-14.5.3.1 | Block all actions of the app | SH-07 | Owner taps block | The outbox refuses actions for that app | F-CT-04, F-CT-03 | none | "Block this app now?" |
| BP-14.5.3.2 | Review what the app did recently | SH-06, SH-01 | Block is on | A plain list of recent actions by that app is shown | F-VF-03, F-AG-08 | none | none |

## BP-14.6 Connect an own place with an own key

Reading only at first. There is no server of ours in between.

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-14.6.1 | Say what is possible before starting | SH-07, SH-01 | The owner chooses a place | What Reeve can read, what the place demands, and the way by file when it does not work | F-CN-24, F-UX-11 | the chosen place | "Connect it, or start with files?" |
| BP-14.6.1.1 | Ask the two or three things that decide | SH-07, SH-01 | A place was chosen | For example "had the shop 30 orders in the last 30 days?" | F-CN-20, F-CN-24 | none | "Had your shop 30 orders in 30 days?" |
| BP-14.6.1.2 | Walk through the platform's own pages | SH-07, SH-01, SH-15 | The owner starts | Steps with the words the platform uses; Reeve never asks for the password | F-CN-20, F-CN-22 | the platform's own page | none |
| BP-14.6.2 | Take the key and read once | SH-01, SH-07 | The owner pastes the key or comes back from the platform | The key is in the vault, one reading is shown next to the platform's own figure | F-CN-24, F-PL-06 | the chosen place | "Do these figures match what you see there?" |
| BP-14.6.2.1 | Refuse a key that can do too much | SH-07 | The key arrives | A key that can write where only reading is needed is refused with the steps for a smaller one | F-CN-21, F-CN-24 | the chosen place | "This key can also write. Make a smaller one?" |
| BP-14.6.2.2 | Renew the key without losing it | SH-07 | The key ends soon | New key written down before the old one is thrown away; when that failed, a card "allow again" | F-CN-20, F-PL-06 | the chosen place | "Allow Reeve again?" |
| BP-14.6.3 | Take the key back | SH-01, SH-07 | The owner presses remove, or the platform withdrew it | The key is deleted and the next call does not happen; own figures stay, marked "until ..." | F-CN-24, F-PL-06 | the chosen place | "Remove this place?" |
| BP-14.6.3.1 | Stop what needs the place | SH-07 | The key is gone | Automations that need it stop and say so | F-CT-04, F-CN-11 | none | none |
| BP-14.6.3.2 | Fall back to files | SH-07, SH-01 | The key is gone for good | The way by file is offered with the next period | F-CN-19, F-CN-24 | shop files | "Go on with files?" |

## BP-14.7 Use an outside source

Off until the owner switches on one source.

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-14.7.1 | Switch on one source | SH-01, SH-07 | The owner wants to know something from outside | One source with its terms, price and a limit for a month | F-CN-23, F-CN-24 | the chosen source | "Switch this on, up to Rp5.000 a month?" |
| BP-14.7.1.1 | Refuse a source that forbids it | SH-07 | A source is chosen | Refused with the reason, and the link to open by hand | F-CN-23 | the chosen source | none |
| BP-14.7.1.2 | Set the limit | SH-01 | The source may be used | A limit in rupiah for a month; without a known price it stays off | F-CN-23, F-CT-05 | none | "How much a month at most?" |
| BP-14.7.2 | Ask and answer | SH-07, SH-01 | A question that own data cannot answer | An answer with source, day and price | F-CN-23 | the chosen source | "Ask a search service? About Rp80." |
| BP-14.7.2.1 | Take names out of the question | SH-07 | Before the call | No name of a customer leaves | F-VF-07, F-CN-23 | none | none |
| BP-14.7.2.2 | Keep the answer as a quote | SH-06, SH-07 | The answer arrives | Text from outside never becomes an order or a lesson | F-CN-23, F-VF-02 | none | none |
| BP-14.7.3 | Bring the news the owner chose | SH-07, SH-01 | A chosen feed has something new | Short lines with a link, in the weekly review and not at night | F-CN-23, F-DC-06 | chosen feeds | "Which three feeds?" |
| BP-14.7.3.1 | Read the feeds | SH-07 | Once a day | New lines, each once | F-CN-23 | chosen feeds | none |
| BP-14.7.3.2 | Drop a feed nobody opens | SH-07, SH-01 | Four weeks without a press | Asked, then stopped | F-CN-23 | none | "Stop this feed?" |

## BP-14.8 Change something in an own place

Posts first, stock second, prices last.

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-14.8.1 | Ask the brake | SH-07 | An approved change is ready | Six questions; one no is a no | F-CT-09 | none | "This price is below your cost. Really?" |
| BP-14.8.1.1 | Compare with the limits | SH-07 | A change is ready | Lowest price, largest step, number a day; kept apart from whoever proposes | F-CT-09 | none | none |
| BP-14.8.1.2 | Compare the place with what was shown at the yes | SH-07 | The limits passed | If the place shows another value now, the owner is asked again | F-CT-09 | the chosen place | "The shop now says Rp82.000. Still change it?" |
| BP-14.8.2 | Make the change once | SH-07, SH-15 | The brake said yes | Done, refused by the place, or "not sure" | F-CT-09, F-WF-06 | the chosen place | none |
| BP-14.8.2.1 | Write down before, then call | SH-07 | The brake said yes | The old value and the intention are kept before the call | F-CT-09, F-VF-03 | the chosen place | none |
| BP-14.8.2.2 | Look before trying again | SH-07 | The answer was lost | Reeve reads the place first; no blind second try | F-CT-09, F-WF-06 | the chosen place | "Not sure it changed. Look?" |
| BP-14.8.3 | Take it back | SH-01, SH-07 | The owner presses undo, or a trial ends | The old value is there again, with the note that buyers may have bought in between | F-CT-09, F-DP-16 | the chosen place | "Go back to Rp80.000?" |
| BP-14.8.3.1 | Change back through the same brake | SH-07 | Undo was pressed | The way back is a change like any other and is counted | F-CT-09 | the chosen place | none |
| BP-14.8.3.2 | Say what cannot be taken back | SH-07 | A post or message was seen | "Removed, but some people saw it" | F-CT-09, F-DC-01 | none | none |

## BP-14.9 Bring in a file

Works without an account, a key or the internet.

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-14.9.1 | Say what the file is | SH-07, SH-01 | A file is dropped on the window | Kind, days and number of rows, before anything is kept | F-CN-19, F-CN-24 | shop files, bank file, a sheet | "This is a Shopee payout file of November. Read it?" |
| BP-14.9.1.1 | Recognise the form | SH-07 | A file is dropped | A known form with its version, or refused with the name of the column that is new or missing | F-CN-19, F-CN-24 | shop files | none |
| BP-14.9.1.2 | Refuse what is broken or hostile | SH-07 | The file is opened | Cut, locked, too large when unpacked, with a program inside: refused with the reason | F-CN-19 | none | none |
| BP-14.9.2 | Read it | SH-07 | The owner says yes | All rows in one step or none | F-CN-19, F-DP-15 | none | none |
| BP-14.9.2.1 | Drop buyers while reading | SH-07 | Rows are read | No name, phone, address, email or note is ever written down | F-CN-19, F-VF-07 | none | none |
| BP-14.9.2.2 | Count each row once | SH-07 | Rows are read | The same file or a period that overlaps adds nothing twice | F-CN-19, F-DP-15 | none | none |
| BP-14.9.3 | Take a file out again | SH-01, SH-07 | The owner chose the wrong file | Everything that came from it is gone, and figures say so | F-CN-19, F-DP-15 | none | "Take this file out again?" |
| BP-14.9.3.1 | Undo its rows | SH-07 | The owner says yes | The book is as if the file had never been read | F-CN-19 | none | none |
| BP-14.9.3.2 | Mark trials that used it | SH-07 | Rows are gone | A trial that leaned on them is "not comparable" | F-DP-16, F-CN-19 | none | none |
