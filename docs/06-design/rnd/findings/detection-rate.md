# RQ-022: How often the Auditor catches planted defects (T-RD-031)

Measured on 2026-12-21 on a laptop with `reeve-api` at commit `9367cda` (`origin/main`), Python 3.9.6. No paid model call was made: the Auditor has no model in it. Status: **done for the laptop sample**. The number is for this sample only (see "What this does not prove").

Plain words: we wrote 20 small business workflows that have nothing to do with rent (invoices, bills, subscriptions, marketing posts, stock alerts, tickets and similar) and hid 346 mistakes in the code the Builder wrote for them. The Auditor caught **304 of 346, or 87.9%**. It caught every mistake about numbers, dates and "never" rules, and it **missed every wrong destination app (0 of 20) and every wrong word in a message (0 of 14)**. 10 of the 42 misses changed nothing in our test data, so no test could have seen them.

## What was done

- **Workflows:** 20, five types (invoices and bills 4, subscriptions 3, marketing posts 4, stock alerts 3, operations and service 6). Each has 1 to 2 rules, an approval limit, a "never" rule and, in 8 of them, a weekly or monthly KPI check. They are written as a short list in `docs/06-design/rnd/fixtures/detection/workflows.ts` and expanded into full rulebooks by code.
- **Test data:** seed 20261221, 12 records and 30 days per workflow (start Monday 2026-11-02). Values sit just below, on and just above every threshold and approval limit, one number in ten is empty, 3 status changes per run. All names are made up (`customer-1`, `blocked_supplier`), no real people or emails.
- **Planted defects:** 20 kinds of small Builder slips, each put into the generated `rules.py` of every workflow it can attach to, one at a time (346 in total). They are listed in `docs/06-design/rnd/fixtures/detection/run.ts:19`. The "never rules ignored" slip is the one real Builder bug switch (`ignore_never_rules`), the others are text edits of the code.
- **Recorded answers:** the real Auditor was run once (`--record`, about 86 seconds, free) and every answer was saved to `docs/06-design/rnd/fixtures/detection/recorded.json` (20 lines). The default command replays that file in under a second with no Python and no network. Replaying printed exactly the same tables as the recording run.
- **Outcome of one planted defect:** **caught** if the Auditor verdict is fail. Otherwise **missed (changes behaviour)** if the simulated actions differ from the clean code, or **missed (no visible change)** if they are identical on this data.
- **Control:** each workflow is also audited with no defect. All 20 pass (20 of 20).

## Result per workflow type

| Workflow type | Workflows | Planted | Caught | Missed (changes behaviour) | Missed (no visible change) | Caught rate |
|---|---|---|---|---|---|---|
| Invoices and bills | 4 | 70 | 64 | 5 | 1 | 91.4% |
| Subscriptions | 3 | 53 | 45 | 7 | 1 | 84.9% |
| Marketing posts | 4 | 69 | 61 | 6 | 2 | 88.4% |
| Stock alerts | 3 | 57 | 48 | 4 | 5 | 84.2% |
| Operations and service | 6 | 97 | 86 | 10 | 1 | 88.7% |
| **All** | **20** | **346** | **304** | **32** | **10** | **87.9%** |

The per workflow table (W01 to W20, 76.5% to 94.7%) is printed by the replay command (below) and kept in the recorded file.

## Result per kind of defect

| Defect class | Planted | Caught | Missed (changes behaviour) | Missed (no visible change) | Caught rate |
|---|---|---|---|---|---|
| Boundary (a threshold moved by 1, a comparison flipped) | 68 | 68 | 0 | 0 | 100.0% |
| Schedule (wrong weekday or day, weekends skipped) | 31 | 31 | 0 | 0 | 100.0% |
| Missing (a rule that never fires) | 20 | 20 | 0 | 0 | 100.0% |
| Formula (sum swapped for count) | 3 | 3 | 0 | 0 | 100.0% |
| Policy (limit loosened, approval off, "never" off, once flag) | 80 | 79 | 0 | 1 | 98.8% |
| Logic (condition negated, "and" turned "or", empty read as zero) | 50 | 43 | 1 | 6 | 86.0% |
| Wiring (wrong destination app, wrong tool, amount dropped) | 80 | 60 | 17 | 3 | 75.0% |
| Wording (a message uses the wrong field) | 14 | 0 | 14 | 0 | 0.0% |

Every defect kind scored 100% except these (full list in the replay output):

| Defect | Planted | Caught | Why |
|---|---|---|---|
| Wrong destination app (for example email replaced by the log) | 20 | 0 | The Auditor's expected result lists date, record, type, amount and the tool name only (`packages/auditor/src/spec-generic.ts:61`), so a changed destination app and a changed message text are not compared. |
| Wrong field in a message text | 14 | 0 | Same reason: message text is not compared. |
| Empty number read as zero | 7 | 0 | 6 had no empty value in the cells that mattered, so the actions were identical on this data; 1 changed an action and was missed. |
| "Never" rule switched off | 20 | 19 | 1 miss: no record in the data was held back by that rule. |

Without the wiring and wording slips the Auditor caught 244 of 252 (96.8%).

## Side result: the Auditor refused 12 of the 20 first drafts

Before any defect was planted, only 8 of the 20 first-draft workflows passed the clean control. The other 12 were refused as `WEAK_SPEC` or `MUTANT_SURVIVED`: a workflow with no approval limit or no "never" rule left some of the Auditor's own planted defects uncaught, and 3 weekly or monthly KPI checks with a date condition did the same (`packages/auditor/src/index.ts:190`). The workflows were rewritten until all 20 passed, and the table above uses only the rewritten set. A real owner would see that refusal as "add an approval limit and a never rule". This is a design point for the Builder, not a defect count.

## What this does not prove

- **Small, hand-made sample:** 20 workflows, 346 plants, one seed. The defects are mine, not taken from real Builder mistakes, so the rate is a rough guide, not a promise. Real Builder slips may be rarer or stranger.
- **Some plants look like the Auditor's own:** the Auditor plants defects shaped like boundary, policy, logic, missing and schedule changes and must catch all of them before it passes (`packages/auditor/src/index.ts:14` and `:187`). The 100% rows there are close to by construction. The rows that tell us something new are wiring and wording.
- **Only the generic recipe kind** and only the code the Builder writes, not the owner's wording of a rule, so "the recipe does not say what the owner meant" is not tested.
- **Not published as a product claim.** T-VF-102 asks for the number in the AI docs with seed, date and sample size. This file holds those three (seed 20261221, 2026-12-21, 346 plants in 20 workflows). Whether to publish 87.9% or the lower wiring and wording rows is a call for Hans and the orchestrator: `[AWAITING DECISION: publish the measured rate in the AI docs and in which words]`.
- **Suggested follow-up (not a new task ID):** compare the destination app and the message text in the Auditor's expected results, then run this file again. Today those two kinds slip through at 0%.

## How to repeat

```bash
npm ci
npx tsx docs/06-design/rnd/fixtures/detection/run.ts            # replay recorded.json, no Python
npx tsx docs/06-design/rnd/fixtures/detection/run.ts --record   # run the Auditor again (python3, about 90 s, free)
ONLY=W01,W02 npx tsx docs/06-design/rnd/fixtures/detection/run.ts --record   # a few workflows only (writes a short recorded.json, do not commit it)
```

Fixtures path: `docs/06-design/rnd/fixtures/detection/` (`workflows.ts`, `run.ts`, `recorded.json`). The shared `fixtures/` at the repository root is a link into `node_modules` and was not written to.
