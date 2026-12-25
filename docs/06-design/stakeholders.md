# Stakeholders

Who uses, pays for, approves, checks or is affected by Reeve. Business processes and data flows use these names.

| Code | Stakeholder | Wants | Fears | Touches Reeve through |
|---|---|---|---|---|
| SH-01 | Owner | Less repeated work, more customers, clear numbers | Losing money or a customer to a wrong automatic action; tech it cannot understand | Home, decision messages, recipes, digest, passkey |
| SH-02 | Staff member | Clear tasks, fewer interruptions | Being blamed for an agent's mistake | Tasks and notes the owner shares; limited role |
| SH-03 | Customer of the owner | Fast, correct, polite answers | Spam, wrong bills, misuse of personal data | Messages on chat apps, email, web forms, bills |
| SH-04 | Supplier or partner | Clear orders, paid on time | Wrong orders | Orders and messages that agents draft and the owner approves |
| SH-05 | Builder agent | A clear brief and the rulebook | Unclear rules | Workflow and code it writes |
| SH-06 | Auditor agent | Independence from the Builder | Being bypassed | Tests, planted defects, audit reports |
| SH-07 | Crew and department agents | Narrow tools, clear limits | Prompt injection through outside content | Connectors, the outbox, the ledger |
| SH-08 | Connector provider | Correct API use within limits | Abuse, rate limit breaches | Official APIs, OAuth consent the owner gives |
| SH-09 | Payment rail | Lawful, test-mode until approved | Fraud, unlicensed flows | Rail adapters (test mode only today) |
| SH-10 | Public verifier | Proof that records were not changed | Hidden edits | Public report, anchored Merkle roots |
| SH-11 | Reeve team (Hans and agents) | A product owners keep using; low running cost | Cost blowups, leaks, broken trust | Repos, docs, routines, the decision queue |
| SH-12 | Funders and judges | Real users, real impact, honest numbers | Inflated claims | Pitch, live demo, public report |
| SH-13 | Regulator | Lawful data and payment handling | Unlicensed payments, personal data misuse | Data rules, payment rules (ADR-0005) |
| SH-14 | Helper hired for one job | A clear job, the agreed pay on time, no surprises | Unpaid work, doing something unlawful without knowing | A job text the owner sends; no account in Reeve, no tracking |
| SH-15 | Marketplace or social platform | Its rules followed, its buyers protected | Robots, copied data, automatic chat replies | Files the owner downloads, official interfaces with the owner's own key |

## Who decides what

| Decision | Who | How |
|---|---|---|
| What the business should do (rules, prices, tone) | Owner | Writes or approves SOP and recipes |
| Whether a workflow may run | Owner, after the Auditor passes it | Decision message plus passkey |
| Whether an action class may run without asking | Owner | Autonomy ladder (BR-001) |
| Whether an outsider gets a job or an order, and at what price | Owner | Decision message inside a budget the owner set (F-CT-08) |
| Whether a place may be read or changed | Owner for the own place; the platform's rules decide what is possible at all | Connection card (F-CN-24) |
| Product direction, paid services, deploy settings | Hans | Decision queue in [tracker](../status/tracker.md) |
| Whether code is good enough to merge | A checker agent other than the maker, then GitHub Actions | PR review and CI |
