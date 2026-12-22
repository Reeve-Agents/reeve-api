# Google Workspace limits, consent scopes and review rules (T-RD-940, RQ-057)

Checked 2026-12-21, desk research only (KEP-20, INC-4). No Google Cloud project, account, key or consent screen was created, no request was sent to any Google API and nothing was bought. A limit is written only where an official Google page states it; everything else stays `[AWAITING DATA]`. Pages were read by a tool that sometimes shortens or summarises them, so each row names its page and a reader should confirm the number there before building on it.

Plain words: the four interfaces (Sheets, Docs, Drive, Calendar) are free to call at the volume of one small shop. The real cost is not money but the consent screen: a file-by-file permission is light, while "read all my files" needs Google's review. Reeve should ask for the lightest permission that works.

## 1. Request limits and price

| Interface | What the official page says | Open |
|---|---|---|
| Sheets | Read: 300 per minute per project and 60 per minute per user per project. Write: the same two numbers. No daily limit while the per-minute limits are kept. Going over returns `429: Too many requests`. "All use of the Google Sheets API is available at no additional cost." Recommended payload 2 MB, maximum time 180 seconds. [Sheets usage limits](https://developers.google.com/workspace/sheets/api/limits) | None for Rp0. |
| Drive | Quota is counted in units: 1,000,000 per minute per project and 325,000 per minute per user per project. Each call costs units (read 5, list 100, edit 50, download 200). A per-day-per-project figure of 1 TiB is listed as "not yet enforced". Largest upload file 5 TB; Workspace users 750 GB per day of uploads. The Standard tier "never produces charges"; a Scaled tier is charged "starting April 1, 2027". [Drive usage limits](https://developers.google.com/workspace/drive/api/guides/limits) | `[AWAITING DATA: which tier a small shop lands in and what the Scaled tier charges, from 2027-04-01]`. |
| Docs | Read: 3,000 per minute per project and 300 per minute per user. Write: 600 per minute per project and 60 per minute per user. `429` when over. No additional cost. [Docs usage limits](https://developers.google.com/workspace/docs/api/limits) | `[AWAITING DATA: a daily limit, if any; none was found]`. |
| Calendar | 10,000 per minute per project and 600 per minute per user per project (sliding window). Over the limit returns 403 or 429 (`usageLimits`). Standard tier no charge; Scaled tier from April 1, 2027. [Calendar quota](https://developers.google.com/workspace/calendar/api/guides/quota) | `[AWAITING DATA: a daily limit, if any; none was found]`. |

Reading for Reeve: the tightest number is the per-user write limit of 60 per minute on Sheets and Docs. One owner's daily routine is far below it, but a bulk import (for example a first load of 5,000 customer rows) must be sent in batches and slowed down; the connector boundary (F-CN-13) should treat a `429` as "wait and retry later", not as a failure.

## 2. Consent scopes (what the owner is asked to allow)

| Scope | Class on Google's page | What it lets the app do |
|---|---|---|
| `drive.file` | Non-sensitive | Only files the app created or the owner picks and shares through Google's picker. (Drive scopes page, Google Workspace developer site) |
| `drive.appdata`, `drive.install` | Non-sensitive | The app's own hidden folder; the "open with" install entry. |
| `drive.apps.readonly` | Sensitive | List of apps. |
| `drive`, `drive.readonly`, `drive.metadata`, `drive.metadata.readonly` | Restricted | All files, or all file names. |
| Docs `documents`, `documents.readonly` | Sensitive | Read or edit any document. |
| Sheets `spreadsheets` | `[AWAITING DATA: class; the Sheets authorisation page returned 404, the scopes page says the class is shown in the Cloud Console]` | Read or edit any spreadsheet. |
| Calendar `calendar.events`, `calendar.events.readonly`, `calendar.events.owned`, `calendar.app.created`, `calendar.readonly` | `[AWAITING DATA: class of each]` | Events. |

The Google scopes page and the Cloud Console are the places to confirm the unknown rows.

Reading for Reeve: `drive.file` is the only file scope that avoids review. It fits the "owner picks the folder or sheet Reeve may use" design of F-CN-13 and its folder grants. A design that needs "see every file in the Drive" would need a restricted scope.

## 3. Review rules for the Reeve app

| Question | What the official pages say | Open |
|---|---|---|
| Can the app be used before review? | Yes in Testing status: up to 100 named test users. Test authorisations, refresh tokens included, expire after 7 days (basic sign-in scopes excepted). An unverified app has a lifetime cap of 100 new users. [Verification](https://support.google.com/cloud/answer/13463073) | `[AWAITING DATA: confirm each number on the Console help page]`. |
| When is verification needed? | Sensitive or restricted scopes must complete verification. An app with only non-sensitive scopes may skip verification (brand verification is for logo and name). [Verification requirements](https://support.google.com/cloud/answer/13464321) | None. |
| Restricted scopes | An annual security assessment is required when the app stores that data on its own servers. [Restricted scope verification](https://support.google.com/cloud/answer/13464323) | `[AWAITING DATA: assessment price and who may perform it; no fee was found]`. |
| User type | "Personal" use is limited to the creating account, with no user cap and no 7-day expiry; "Internal" needs a Cloud Organization. [User type](https://support.google.com/cloud/answer/15549945) | `[AWAITING DECISION: Hans, whether Reeve ships as one shared app or the owner brings their own project]`. |

What this means for Reeve (plain words):
1. Rp0 is possible: all four interfaces are free to call at small-shop volume, and `drive.file` needs no review.
2. A review (and possibly a paid assessment) appears the moment Reeve asks for "all files", "all documents" or a calendar scope classed as sensitive.
3. For a pilot with fewer than 100 named owners, Testing status works, but every owner must reconnect each 7 days. That is a real nuisance and should be shown to Hans as a cost of staying unreviewed.

## 4. Open items

- `[AWAITING DATA: Sheets and Calendar scope classes, daily limits for Docs and Calendar, Scaled tier price, assessment price]`
- `[AWAITING DECISION: Hans, shared Reeve app versus owner's own project, and whether to pay for review]`
- `[AWAITING HANS: any sign-up, consent screen or Cloud project is his to create; nothing here did that]`
