# Operate the Reeve platform (BP-16)

The platform side: releasing, watching, recovering and earning trust. Owners see only the results in plain words. This file declares the levels 3 and 4 below BP-16 and may use more technical terms.


## BP-16.1 Release and deploy

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-16.1.1 | Check a change before it ships | SH-11 | A change is proposed | Every change passes automatic checks before anyone merges it | F-PL-08, F-VF-06 | none | none |
| BP-16.1.1.1 | Run the full check set | SH-11 | A pull request opens | Checks for rules, secrets, design IDs and tests all pass | F-PL-08 | none | none |
| BP-16.1.1.2 | Review the change by a second agent or person | SH-11 | Checks are green | A reviewer who did not write it approves | F-VF-01, F-PL-08 | none | none |
| BP-16.1.2 | Release with a way back | SH-11 | Review approves | The new version goes live in steps and the previous one stays ready | F-PL-08, F-PL-02 | none | "Release this version?" |
| BP-16.1.2.1 | Apply database changes with a rollback script | SH-11 | Release starts | Each change to data structure has a tested way back | F-PL-02 | none | none |
| BP-16.1.2.2 | Roll out and watch | SH-11 | Version is live | Error rates are watched for a set time, and a bad version is rolled back | F-PL-07, F-PL-08 | none | none |
| BP-16.1.3 | Tell owners what changed | SH-01, SH-11 | A release ends | A short plain note says what is new and whether anything needs their attention | F-UX-07, F-DC-06 | none | none |
| BP-16.1.3.1 | Write the release note in plain words | SH-11 | Release done | The note uses no technical terms | F-UX-08, F-UX-07 | none | none |
| BP-16.1.3.2 | Warn about changes that need approval again | SH-01 | A change affects an approved automation | The owner is asked to approve the new version | F-WF-05, F-CT-01 | none | "Approve the updated version?" |

## BP-16.2 Watch and respond

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-16.2.1 | Watch health and cost | SH-11 | Continuous | Dashboards show failed runs, slow runs and money spent on models | F-PL-07, F-CT-05 | none | none |
| BP-16.2.1.1 | Collect run logs and costs | SH-11 | Every run | Logs hold no secrets and no private data | F-PL-07, F-VF-07 | none | none |
| BP-16.2.1.2 | Set alert levels | SH-11 | Setup and monthly review | Alerts fire for high error rates and cost spikes | F-PL-07 | none | none |
| BP-16.2.2 | Respond to an incident | SH-11, SH-01 | An alert fires | There is a written response: contain, tell owners, fix, learn | F-PL-07, F-CT-04 | none | "Pause all automations until this is fixed?" |
| BP-16.2.2.1 | Contain the problem | SH-11 | Incident declared | Affected connectors or automations are paused | F-CT-04, F-CN-11 | none | "Pause all automations until this is fixed?" |
| BP-16.2.2.2 | Tell affected owners in plain words | SH-01 | Containment done | Owners get what happened, what is safe, and what to do | F-DC-02, F-DC-06 | none | none |
| BP-16.2.3 | Learn from the incident | SH-11, SH-06 | The incident is closed | A new check is added so the same failure is caught next time | F-VF-06, F-DP-06 | none | none |
| BP-16.2.3.1 | Write a short review | SH-11 | Incident closed | One page covers cause, impact and fix, with no blame | F-PL-07 | none | none |
| BP-16.2.3.2 | Add a planted defect to the Auditor | SH-06 | Review done | The Auditor catches the failure in future | F-VF-01, F-VF-06 | none | none |

## BP-16.3 Back up and restore

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-16.3.1 | Back up data on a schedule | SH-11 | Nightly | A copy of all data is stored encrypted in another place | F-PL-08, F-PL-02 | none | none |
| BP-16.3.1.1 | Take the backup | SH-11 | The clock | A new copy exists and its size and date are logged | F-PL-08 | none | none |
| BP-16.3.1.2 | Check the backup is complete | SH-11 | Backup taken | A count of key tables matches the live data | F-PL-08, F-PL-02 | none | none |
| BP-16.3.2 | Test a restore regularly | SH-11 | Monthly | A restore into a scratch place succeeds, with timing noted | F-PL-08 | none | none |
| BP-16.3.2.1 | Restore into a scratch environment | SH-11 | Monthly | The restored data starts and passes a basic check | F-PL-08 | none | none |
| BP-16.3.2.2 | Record the result | SH-11 | Restore finished | A short note shows pass or fail and how long it took | F-PL-07 | none | none |
| BP-16.3.3 | Restore after real loss | SH-11, SH-01 | Data is lost or damaged | Service returns to the last good copy and owners are told what may be missing | F-PL-08, F-DC-06 | none | none |
| BP-16.3.3.1 | Choose the restore point | SH-11 | Loss confirmed | The last good copy is picked and checked | F-PL-08 | none | none |
| BP-16.3.3.2 | Replay missed actions safely | SH-11 | Restore done | Actions after the restore point are checked against receipts and duplicates blocked | F-VF-03, F-CT-03 | none | none |

## BP-16.4 Maintain templates and connectors

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-16.4.1 | Keep the template gallery current | SH-11, SH-01 | Weekly | Templates are checked, ranked by real use, and old ones are retired | F-TP-04, F-TP-07 | none | none |
| BP-16.4.1.1 | Rank templates by real use | SH-11 | Weekly | The gallery order follows how many owners use and keep each template | F-TP-04 | none | none |
| BP-16.4.1.2 | Notify owners of template updates | SH-01 | A template changes | Owners who use it are told what changed and choose whether to update | F-TP-07, F-WF-05 | none | "Update to the new template version?" |
| BP-16.4.2 | Review shared templates before listing | SH-06, SH-11 | An owner shares a template | The Auditor checks the template carries no private data and no unsafe actions | F-TP-05, F-TP-03, F-VF-01 | none | none |
| BP-16.4.2.1 | Scan the template for private data | SH-06 | Template is submitted | Names, numbers and secrets are found and removed or the template is rejected | F-TP-05, F-VF-07 | none | none |
| BP-16.4.2.2 | Test the template with sample data | SH-06 | Scan passes | The template runs in the sandbox on made-up data | F-TP-05, F-PL-03 | none | none |
| BP-16.4.3 | Keep the connector catalogue current | SH-11, SH-08 | Monthly | Connectors are ranked by demand and broken ones are fixed or hidden | F-CN-17, F-CN-11 | none | none |
| BP-16.4.3.1 | Review demand requests | SH-11 | Monthly | The most asked-for apps are listed with how many owners asked | F-CN-17 | none | none |
| BP-16.4.3.2 | Retire or repair broken connectors | SH-11, SH-08 | A connector fails often | The connector is fixed or hidden, and owners who use it are told | F-CN-11, F-CN-01 | none | none |

## BP-16.5 Earn trust

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-16.5.1 | Publish proof anyone can check | SH-10, SH-12 | Continuous | Public reports show decisions and the anchored fingerprints, with no private data | F-VF-05, F-VF-04 | Testnet | none |
| BP-16.5.1.1 | Generate the public report | SH-11 | Daily | A report lists receipts and the fingerprint reference | F-VF-05 | none | none |
| BP-16.5.1.2 | Check the report against the testnet | SH-10 | A visitor verifies | The visitor's own check matches the stored fingerprint | F-VF-04, F-VF-05 | Testnet | none |
| BP-16.5.2 | Handle security review requests | SH-11, SH-13 | A regulator or partner asks | A short pack explains how data, secrets and approvals are protected | F-PL-07, F-VF-07 | none | none |
| BP-16.5.2.1 | Prepare the security summary | SH-11 | Request received | A plain document lists controls and where they are proved | F-VF-03, F-CT-01 | none | none |
| BP-16.5.2.2 | Answer follow-up questions | SH-11 | Reviewer asks | Each answer points to a check anyone can run | F-VF-06 | none | none |
| BP-16.5.3 | Be honest about what is built | SH-12, SH-11 | A funder or judge asks | A status page shows what is built, partial or planned, with no overclaiming | F-PL-07 | none | none |
| BP-16.5.3.1 | Keep the feature status current | SH-11 | Every release | The Today column is checked against code | F-PL-07 | none | none |
| BP-16.5.3.2 | Mark test-mode payments clearly | SH-12 | A demo or report is shown | Every screen and report says payments are test-mode only | F-CN-05, F-UX-08 | none | none |

## BP-16.6 Keep the cards of places true

A new place is a new card and not new code in the engine.

| ID | Process | SH | Trigger | Outcome | F | Connectors | Decision message |
|---|---|---|---|---|---|---|---|
| BP-16.6.1 | Write or change a card | SH-05, SH-06, SH-11 | A new place, or a platform changed something | A card with right, way in, read, change, limits, cost, terms and what stays | F-CN-24 | none | none |
| BP-16.6.1.1 | Read the terms and note the day | SH-11 | A card is written | The rule that matters in one line, with a link and the day | F-CN-24 | the platform's own page | none |
| BP-16.6.1.2 | Test with recorded answers | SH-06 | A card is written | Good, empty, broken and hostile answers, all invented | F-CN-24, F-VF-01 | none | none |
| BP-16.6.2 | Notice that a place changed | SH-07, SH-11 | Each reading | A new version, a new field or a jump of the middle price stops the reading | F-CN-24, F-CN-11 | the chosen place | "Is Rp85.000 right for Kue Lapis?" |
| BP-16.6.2.1 | Compare form and size of the figures | SH-07 | Each reading | More than five times higher or lower at once: stop and ask | F-CN-24, F-DP-15 | the chosen place | "Is Rp85.000 right for Kue Lapis?" |
| BP-16.6.2.2 | Read the terms again | SH-11 | Every 90 days | Changed terms change the card, and the owner is told what it means | F-CN-24, F-UX-11 | the platform's own page | none |
