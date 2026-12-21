# No-code table, form and booking providers at Rp0 (T-RD-941, RQ-058)

Checked 2026-12-21, desk research only (KEP-20, INC-4). No account was created, no form was built, no key was requested and nothing was bought. Numbers come only from the official pages named in each row; anything the pages did not show stays `[AWAITING DATA]`. Pages were read by a tool that sometimes returns a shortened text, so a reader should confirm a number on the page before relying on it. **No provider is chosen here.** Hans decides (`[AWAITING DECISION: Hans, provider shortlist]`).

Plain words: a shop owner wants a place to keep rows (customers, stock), a form for customers and a booking page. Free tiers exist, but the free row cap decides how long a shop fits. A tool you can run yourself has no cap but needs someone to run it.

## 1. Tables (rows the owner can see and export)

| Provider | Free tier, as the official page says | Export and API | Open |
|---|---|---|---|
| Baserow | Cloud free: 3,000 rows per workspace, 2 GB storage, 2 snapshots, 14 days of row history, 10 concurrent API requests. "Self-hosted version will never have row, storage, or API request limitations." "Almost all of the Baserow code is MIT licensed." [Pricing](https://baserow.io/pricing), [FAQ](https://baserow.io/faq) | API exists; `[AWAITING DATA: whether export and API are on the free plan]` | Which parts of the code are not MIT. |
| NocoDB | Cloud free: 1,000 records, 1 GB storage, 1,000 API calls per month, 1 workspace, 8 forms. "Community is free at any size" under the Sustainable Use License (not an open-source licence in the OSI sense). [Pricing](https://nocodb.com/pricing), [Self-hosting](https://nocodb.com/self-hosting) | `[AWAITING DATA: CSV and JSON export, API rate limit]` | The licence terms for a shop's own use. |
| Airtable | API limit 5 requests per second per base and 50 per second per user token. The page says that going over the plan limits does not delete bases ("we will never remove your data"). (Airtable developer docs, rate limits page; URL not recorded, `[AWAITING DATA: re-link]`) | API yes | `[AWAITING DATA: free-plan record, base, attachment and export limits; the pricing table was not captured]`; self-hosting is not stated. |
| Notion (database) | Free: 5 MB per file, 10 guests, 7 days of history. API 180 requests per minute on average (3 per second); a request may hold 1,000 blocks or 500 KB. A free-workspace block limit starts 2026-09-08. (Notion developer docs, request limits page, and Notion pricing page; URLs not recorded, `[AWAITING DATA: re-link]`) | API yes | `[AWAITING DATA: the free block limit and whether export is free]`. Storage figure on the page was read as 512 MB; unconfirmed. |

## 2. Forms

| Provider | What the official page says | Open |
|---|---|---|
| Tally | "Unlimited forms and submissions, completely free, as long as you stay within our fair usage guidelines." The fair-use page names 50,000 submissions per month and 100 GB per month as heavy use. Free file uploads are 10 MB each (implied by the Pro option "Remove the 10 MB per file size limit"). API: 100 requests per minute. Data hosted in the EU. [Pricing](https://tally.so/pricing), [Fair use](https://tally.so/help/fair-use-policy), [Developer docs](https://developers.tally.so) | `[AWAITING DATA: free-plan API access, export]`. EU hosting needs a note under the personal-data rules (see `duplicate-matching-consent.md`). |
| Google Forms | The official help and product pages returned 404 or a redirect. Export of answers to a Google Sheet was read as "Yes" in a translated page. | `[AWAITING DATA: response limits, file-upload rules and CSV export from an official English page]`. |

## 3. Booking

| Provider | What the official page says | Open |
|---|---|---|
| Cal.com | Individuals "Free forever", unlimited meetings and booking templates. API key limit of 120 requests per minute (the docs path was guessed from a search result, so treat as unverified). | `[AWAITING DATA: free-plan API access, export, and the licence if self-hosted]`. |
| Calendly | Free plan: one event type, one calendar connection, one-on-one scheduling, "always free". (Calendly pricing page; URL not recorded, `[AWAITING DATA: re-link]`) | `[AWAITING DATA: free-plan API, webhooks, export]`. One event type is too few for a salon that offers several services. |

## 4. Comparison on paper (only what a page states)

| Need | Fits at Rp0 on the pages read | Does not fit or unknown |
|---|---|---|
| Customer list of up to 1,000 rows | Baserow (3,000), NocoDB (1,000) | Airtable `[AWAITING DATA]` |
| More than 3,000 rows with no row cap | Baserow or NocoDB self-hosted (someone must run a server) | Cloud free plans |
| Form with unlimited answers | Tally (fair use) | Google Forms `[AWAITING DATA]` |
| Booking with several services | Cal.com (unlimited, per page) | Calendly free (one event type) |
| Data stays in Indonesia | `[AWAITING DATA: no page read states a region choice]` | Tally is EU-hosted |

## 5. What this means for Reeve

1. Reeve's own tables (the `reeve_` ones and the owner's export) should stay the source of truth. A no-code tool is a place the owner may already use, reached through the connector boundary, not a new thing Reeve depends on.
2. The first import must respect a row cap, a per-minute API limit and an export route, in that order; each is a refusal message the owner can read, not a crash.
3. A provider that needs a sign-up, a card or a paid plan is out of scope without Hans (BR-020).

`[AWAITING DECISION: Hans, one table, one form and one booking provider to prototype against, or none]`
`[AWAITING DATA: free-plan export and API for Airtable, NocoDB, Tally, Google Forms, Calendly, Cal.com]`
