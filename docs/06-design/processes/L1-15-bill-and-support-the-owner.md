# Bill and support the owner (BP-15)

Reeve is paid for in a fair and clear way, and the owner can always get help or leave with their data. Payments are in test mode for now. Indonesian users never get a crypto payment option (ADR-0005). This file declares the levels 3 and 4 below BP-15.


## BP-15.1 Choose a plan

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-15.1.1 | Show the plans in plain words | SH-01 | Owner opens the plans screen | Each plan lists what it includes and its price in rupiah | F-CT-05, F-UX-07 | none | none |
| BP-15.1.1.1 | List what each plan includes | SH-01 | Screen opens | Limits are shown in everyday terms such as "up to 3 automations" | F-CT-05, F-UX-08 | none | none |
| BP-15.1.1.2 | Show the price with no surprises | SH-01 | Screen opens | Rupiah price, billing day and cancel rule are all visible | F-CT-05, F-UX-07 | none | none |
| BP-15.1.2 | Pick or change a plan | SH-01 | Owner chooses | The new plan starts at the next billing day unless the owner asks for now | F-CT-05, F-DC-01 | none | "Switch to this plan?" |
| BP-15.1.2.1 | Explain what changes | SH-01 | Owner picks a plan | Gained and lost limits are listed before confirming | F-CT-05, F-DC-03 | none | "Switch to this plan?" |
| BP-15.1.2.2 | Apply the change | SH-07 | Owner confirms | The plan changes and a receipt is written | F-CT-05, F-VF-03 | none | none |
| BP-15.1.3 | Warn before a limit is reached | SH-01 | Usage nears the plan limit | The owner is told in time with options to upgrade or reduce use | F-CT-05, F-DC-06 | none | "You are near your plan limit" |
| BP-15.1.3.1 | Measure usage against the plan | SH-07 | Each run | Usage counters are updated | F-CT-05, F-PL-07 | none | none |
| BP-15.1.3.2 | Send the limit warning | SH-01 | Usage above a set share | One clear message with a default of "do nothing, stay inside the limit" | F-DC-04, F-DC-06 | none | "You are near your plan limit" |

## BP-15.2 Pay Reeve

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-15.2.1 | Collect the plan payment in test mode | SH-01, SH-09 | Billing day arrives | A test payment is made and a receipt is shown; no real money moves yet | F-CN-05 | Stripe, Xendit (test mode) | "Pay this invoice?" |
| BP-15.2.1.1 | Create the invoice | SH-07 | Billing day | An invoice in rupiah with the plan, period and total | F-CN-05, F-CT-05 | none | none |
| BP-15.2.1.2 | Take the test payment | SH-09, SH-01 | Owner confirms | The payment rail confirms a test payment and the invoice is marked paid | F-CN-05, F-VF-03 | Stripe, Xendit (test mode) | "Pay this invoice?" |
| BP-15.2.2 | Offer only allowed payment methods | SH-01, SH-13 | Owner reaches checkout | Indonesian owners see local methods only; crypto is never offered to them | F-CN-05, F-UX-07 | Xendit (test mode) | none |
| BP-15.2.2.1 | Pick methods by country | SH-07 | Checkout opens | The list follows the owner's country setting | F-CN-05 | none | none |
| BP-15.2.2.2 | Block unlisted methods | SH-06 | Checkout request | Any method outside the allowed list is refused and noted | F-CN-05, F-VF-01 | none | none |
| BP-15.2.3 | Handle a failed or late payment | SH-01, SH-11 | Payment fails | The owner is told kindly, gets a grace period, and nothing is deleted | F-CN-05, F-DC-04 | Stripe, Xendit (test mode) | "Payment failed. Try again or change method?" |
| BP-15.2.3.1 | Retry once after a pause | SH-07 | Payment fails | One retry runs on the next day | F-CN-05, F-WF-06 | Stripe, Xendit (test mode) | none |
| BP-15.2.3.2 | Ask the owner what to do | SH-01 | Retry fails | Options are try again, change method, or downgrade, with downgrade as the safe default | F-DC-01, F-DC-04 | none | "Payment failed. Try again or change method?" |

## BP-15.3 Get help

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-15.3.1 | Answer from what Reeve knows | SH-01 | Owner asks a question | A plain answer about the owner's own setup, with a link to the exact screen | F-DC-05, F-AG-08 | none | none |
| BP-15.3.1.1 | Read the owner's setup | SH-07 | Question arrives | The agent uses the owner's own automations and runs, read only | F-DC-05, F-AG-06 | none | none |
| BP-15.3.1.2 | Explain what happened in plain words | SH-07 | Owner asks why | A short explanation of a run or decision with its receipt | F-AG-08, F-VF-03 | none | none |
| BP-15.3.2 | Pass to a person when needed | SH-01, SH-11 | Reeve cannot answer or the owner asks | A person from the Reeve team gets the case with the owner's context and pseudonyms | F-DC-05, F-VF-07 | Email | "Send this to the Reeve team?" |
| BP-15.3.2.1 | Summarise the case without private data | SH-07 | Hand-over chosen | A short summary with pseudonyms and run references | F-VF-07, F-AG-08 | none | "Send this to the Reeve team?" |
| BP-15.3.2.2 | Send and track the case | SH-11 | Owner agrees | The owner sees a case number and an expected reply time | F-DC-05 | Email | none |
| BP-15.3.3 | Report a problem | SH-01, SH-11 | Owner taps report | The report keeps the run reference so the team can reproduce it | F-PL-07, F-DC-05 | none | "Report this problem?" |
| BP-15.3.3.1 | Attach the run reference | SH-07 | Report started | Only reference numbers and plain status are attached, not customer data | F-PL-07, F-VF-07 | none | "Report this problem?" |
| BP-15.3.3.2 | Confirm and follow up | SH-11, SH-01 | Report received | The owner gets a thank-you and a status update when it is fixed | F-DC-06 | Email | none |

## BP-15.4 Export and leave

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-15.4.1 | Export the owner's data | SH-01 | Owner asks to export | A file with the owner's own recipes, history and settings, in a readable form | F-TP-03, F-PL-08 | none | "Export my data?" |
| BP-15.4.1.1 | Collect the owner's recipes and settings | SH-07 | Export confirmed | Recipes are saved as readable text | F-TP-03, F-WF-01 | none | none |
| BP-15.4.1.2 | Collect history and receipts | SH-07 | Export confirmed | Run history and receipts are included, with pseudonyms preserved | F-WF-08, F-VF-03 | none | none |
| BP-15.4.2 | Close the account | SH-01 | Owner chooses to leave | Automations stop, connections are removed, and data is deleted after a clear waiting time | F-PL-08, F-CN-01 | All connected apps | "Close your account?" |
| BP-15.4.2.1 | Stop automations and remove connections | SH-07 | Owner confirms | Nothing keeps running and every permission is deleted | F-CT-04, F-PL-06 | All connected apps | "Close your account?" |
| BP-15.4.2.2 | Delete data after the waiting time | SH-07, SH-13 | Waiting time ends | Data is erased and a receipt of the erasure is kept without personal data | F-PL-08, F-VF-03 | none | none |
| BP-15.4.3 | Change one's mind | SH-01 | Owner returns within the waiting time | The account and data come back exactly as they were | F-PL-08 | none | "Reopen your account?" |
| BP-15.4.3.1 | Keep data during the waiting time | SH-07 | Closing starts | Data is frozen, not deleted | F-PL-08 | none | none |
| BP-15.4.3.2 | Restore the account on request | SH-07 | Owner asks to return | Connections must be re-approved; recipes return as they were | F-PL-08, F-CN-11 | none | "Reopen your account?" |
