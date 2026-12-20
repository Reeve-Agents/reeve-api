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
