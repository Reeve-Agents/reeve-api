# Coverage report

How much of Reeve's design already has build tasks. An element counts as covered when at least one task names it in the Element or Ref column of a `*-backlog.md` file. A task is finished when its status is DONE. Use this report to plan the next increment and to see the gap shrink ([delivery method](../delivery-method.md#coverage)).

Generated on 2026-12-21 by `npm run design:coverage`. This file is generated: do not edit it by hand; change the design pack or the backlogs and run the command again. `npm run design:coverage -- --check` tells you if it is out of date.

## Coverage by kind

| Kind | Declared | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 96 | 96 | 0 | 100.0% | 422 | 0 |
| Sequences | 96 | 96 | 0 | 100.0% | 261 | 0 |
| DFD processes | 10 | 10 | 0 | 100.0% | 24 | 0 |
| Business processes, level 1 | 16 | 16 | 0 | 100.0% | 42 | 0 |
| Business processes, level 2 | 79 | 21 | 58 | 26.6% | 23 | 0 |
| Business processes, level 3 | 235 | 26 | 209 | 11.1% | 26 | 0 |
| Business processes, level 4 | 564 | 66 | 498 | 11.7% | 67 | 0 |
| **All** | 1096 | 331 | 765 | 30.2% | 500 | 10 |

A task that names several kinds is counted once per kind, so the "Tasks naming them" column does not add up; the last row shows all tasks in the pack. A process counts when a task names it, or when every process directly below it is covered. A task on a level 1 or level 2 process does not cover the level 3 and 4 rows below it.

## Tasks by status

| Status | Tasks |
|---|---|
| TODO | 336 |
| IN PROGRESS | 2 |
| AUDIT | 134 |
| DONE | 10 |
| ON HOLD | 18 |
| **All** | 500 |

## Business processes by area

Each cell is processes with a task / processes declared.

| Name | Area | L2 | L3 | L4 |
|---|---|---|---|---|
| Run the business day | BP-1 | 2/5 | 0/13 | 0/36 |
| Win customers | BP-2 | 1/5 | 0/15 | 0/37 |
| Fulfil and deliver | BP-3 | 0/5 | 0/15 | 0/39 |
| Serve customers | BP-4 | 0/5 | 0/15 | 0/38 |
| Manage money | BP-5 | 0/6 | 0/18 | 0/44 |
| Manage people | BP-6 | 0/5 | 0/15 | 0/34 |
| Create content and web presence | BP-7 | 0/6 | 0/21 | 0/51 |
| Stay compliant and protected | BP-8 | 2/5 | 0/14 | 0/32 |
| Plan and improve the business | BP-9 | 1/4 | 0/10 | 0/21 |
| Onboard and set up Reeve | BP-10 | 1/5 | 0/15 | 0/42 |
| Build an automation | BP-11 | 1/5 | 9/15 | 26/42 |
| Check and approve | BP-12 | 2/4 | 10/13 | 28/36 |
| Run and watch automations | BP-13 | 2/5 | 5/15 | 12/30 |
| Connect apps | BP-14 | 0/5 | 0/14 | 0/28 |
| Bill and support the owner | BP-15 | 1/4 | 0/12 | 0/24 |
| Operate the Reeve platform | BP-16 | 2/5 | 0/15 | 0/30 |

## Increments

| Increment | Name | Elements in scope | With a task | Without a task | Coverage | Tasks | DONE |
|---|---|---|---|---|---|---|---|
| INC-0 | Research spikes | 0 | 0 | 0 | n/a | 1 | 0 |
| INC-1 | First trustworthy recipe | 124 | 124 | 0 | 100.0% | 167 | 0 |
| INC-2 | Safe daily view | 245 | 68 | 177 | 27.8% | 141 | 0 |
| INC-3 | Safe connected reminders | 214 | 83 | 131 | 38.8% | 120 | 0 |
| INC-4 | Customer requests and orders | 197 | 24 | 173 | 12.2% | 38 | 0 |
| INC-5 | Money and people drafts | 173 | 12 | 161 | 6.9% | 20 | 0 |
| INC-6 | Creative drafts and presence | 109 | 19 | 90 | 17.4% | 37 | 0 |
| INC-7 | Installed apps and offline drafts | 41 | 7 | 34 | 17.1% | 11 | 0 |
| INC-8 | Reusable recipes and broader tools | 170 | 40 | 130 | 23.5% | 62 | 0 |
| INC-9 | Public proof | 34 | 8 | 26 | 23.5% | 9 | 0 |

Scope is read from the increment tables in the [delivery method](../delivery-method.md#increments) and the [increment plan](increments.md). A listed process brings the level 3 and 4 rows below it; a listed feature brings its sequence. Tasks are those naming an element in scope, plus tasks the scope lists itself.

### INC-0: Research spikes

No design element is listed in this scope.

Tasks the scope lists: T-PL-700 (TODO).

All tasks for this increment: 1, of which DONE: 0.

### INC-1: First trustworthy recipe

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 13 | 13 | 0 | 100.0% | 138 | 0 |
| Sequences | 13 | 13 | 0 | 100.0% | 69 | 0 |
| Business processes, level 2 | 7 | 7 | 0 | 100.0% | 1 | 0 |
| Business processes, level 3 | 25 | 25 | 0 | 100.0% | 25 | 0 |
| Business processes, level 4 | 66 | 66 | 0 | 100.0% | 67 | 0 |

All tasks for this increment: 167, of which DONE: 0.

### INC-2: Safe daily view

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 18 | 18 | 0 | 100.0% | 113 | 0 |
| Sequences | 18 | 18 | 0 | 100.0% | 75 | 0 |
| Business processes, level 1 | 4 | 4 | 0 | 100.0% | 15 | 0 |
| Business processes, level 2 | 20 | 9 | 11 | 45.0% | 20 | 0 |
| Business processes, level 3 | 57 | 7 | 50 | 12.3% | 5 | 0 |
| Business processes, level 4 | 128 | 12 | 116 | 9.4% | 12 | 0 |

All tasks for this increment: 141, of which DONE: 0.

### INC-3: Safe connected reminders

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 20 | 20 | 0 | 100.0% | 95 | 0 |
| Sequences | 20 | 20 | 0 | 100.0% | 39 | 0 |
| Business processes, level 1 | 3 | 3 | 0 | 100.0% | 7 | 0 |
| Business processes, level 2 | 15 | 5 | 10 | 33.3% | 3 | 0 |
| Business processes, level 3 | 44 | 9 | 35 | 20.5% | 11 | 0 |
| Business processes, level 4 | 112 | 26 | 86 | 23.2% | 26 | 0 |

All tasks for this increment: 120, of which DONE: 0.

### INC-4: Customer requests and orders

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 10 | 10 | 0 | 100.0% | 31 | 0 |
| Sequences | 10 | 10 | 0 | 100.0% | 18 | 0 |
| Business processes, level 1 | 3 | 3 | 0 | 100.0% | 6 | 0 |
| Business processes, level 2 | 15 | 1 | 14 | 6.7% | 1 | 0 |
| Business processes, level 3 | 45 | 0 | 45 | 0.0% | 0 | 0 |
| Business processes, level 4 | 114 | 0 | 114 | 0.0% | 0 | 0 |

All tasks for this increment: 38, of which DONE: 0.

### INC-5: Money and people drafts

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 4 | 4 | 0 | 100.0% | 13 | 0 |
| Sequences | 4 | 4 | 0 | 100.0% | 6 | 0 |
| Business processes, level 1 | 3 | 3 | 0 | 100.0% | 7 | 0 |
| Business processes, level 2 | 15 | 1 | 14 | 6.7% | 1 | 0 |
| Business processes, level 3 | 45 | 0 | 45 | 0.0% | 0 | 0 |
| Business processes, level 4 | 102 | 0 | 102 | 0.0% | 0 | 0 |

All tasks for this increment: 20, of which DONE: 0.

### INC-6: Creative drafts and presence

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 9 | 9 | 0 | 100.0% | 34 | 0 |
| Sequences | 9 | 9 | 0 | 100.0% | 27 | 0 |
| Business processes, level 1 | 1 | 1 | 0 | 100.0% | 2 | 0 |
| Business processes, level 2 | 7 | 0 | 7 | 0.0% | 0 | 0 |
| Business processes, level 3 | 24 | 0 | 24 | 0.0% | 0 | 0 |
| Business processes, level 4 | 59 | 0 | 59 | 0.0% | 0 | 0 |

All tasks for this increment: 37, of which DONE: 0.

### INC-7: Installed apps and offline drafts

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 3 | 3 | 0 | 100.0% | 9 | 0 |
| Sequences | 3 | 3 | 0 | 100.0% | 8 | 0 |
| Business processes, level 2 | 3 | 1 | 2 | 33.3% | 2 | 0 |
| Business processes, level 3 | 9 | 0 | 9 | 0.0% | 0 | 0 |
| Business processes, level 4 | 23 | 0 | 23 | 0.0% | 0 | 0 |

All tasks for this increment: 11, of which DONE: 0.

### INC-8: Reusable recipes and broader tools

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 17 | 17 | 0 | 100.0% | 57 | 0 |
| Sequences | 17 | 17 | 0 | 100.0% | 23 | 0 |
| Business processes, level 1 | 2 | 2 | 0 | 100.0% | 5 | 0 |
| Business processes, level 2 | 14 | 4 | 10 | 28.6% | 5 | 0 |
| Business processes, level 3 | 38 | 0 | 38 | 0.0% | 0 | 0 |
| Business processes, level 4 | 82 | 0 | 82 | 0.0% | 0 | 0 |

All tasks for this increment: 62, of which DONE: 0.

### INC-9: Public proof

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 2 | 2 | 0 | 100.0% | 6 | 0 |
| Sequences | 2 | 2 | 0 | 100.0% | 3 | 0 |
| Business processes, level 2 | 3 | 0 | 3 | 0.0% | 0 | 0 |
| Business processes, level 3 | 9 | 2 | 7 | 22.2% | 2 | 0 |
| Business processes, level 4 | 18 | 2 | 16 | 11.1% | 2 | 0 |

All tasks for this increment: 9, of which DONE: 0.

## Open markers and research questions

| Item | Count |
|---|---|
| Lines with an open data marker | 88 |
| Lines with an open decision marker | 29 |
| Lines with any open marker | 106 |
| Research questions in the R&D register | 52 |
| Research questions with a written finding | 37 |

Files with the most open markers:

| File | Lines |
|---|---|
| `connectors/README.md` | 15 |
| `delivery/increments.md` | 11 |
| `features/UX.md` | 9 |
| `features/PL.md` | 8 |
| `connectors/website-builder.md` | 6 |
| `rnd/rnd-backlog.md` | 6 |
| `rnd/findings/bank-statements.md` | 5 |
| `platform/platform.md` | 4 |
| `rnd/findings/connector-apis.md` | 4 |
| `delivery/INC-2-backlog.md` | 3 |

Each open marker should become a research question in the [R&D register](../rnd/README.md).
