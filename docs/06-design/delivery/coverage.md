# Coverage report

How much of Reeve's design already has build tasks. An element counts as covered when at least one task names it in the Element or Ref column of a `*-backlog.md` file. A task is finished when its status is DONE. Use this report to plan the next increment and to see the gap shrink ([delivery method](../delivery-method.md#coverage)).

Generated on 2026-12-26 by `npm run design:coverage`. This file is generated: do not edit it by hand; change the design pack or the backlogs and run the command again. `npm run design:coverage -- --check` tells you if it is out of date.

## Coverage by kind

| Kind | Declared | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 116 | 116 | 0 | 100.0% | 696 | 136 |
| Sequences | 116 | 116 | 0 | 100.0% | 413 | 70 |
| DFD processes | 12 | 12 | 0 | 100.0% | 41 | 10 |
| Business processes, level 1 | 16 | 16 | 0 | 100.0% | 61 | 13 |
| Business processes, level 2 | 96 | 58 | 38 | 60.4% | 130 | 21 |
| Business processes, level 3 | 282 | 118 | 164 | 41.8% | 162 | 53 |
| Business processes, level 4 | 661 | 265 | 396 | 40.1% | 200 | 94 |
| **All** | 1299 | 701 | 598 | 54.0% | 775 | 155 |

A task that names several kinds is counted once per kind, so the "Tasks naming them" column does not add up; the last row shows all tasks in the pack. A process counts when a task names it, or when every process directly below it is covered. A task on a level 1 or level 2 process does not cover the level 3 and 4 rows below it.

## Tasks by status

| Status | Tasks |
|---|---|
| TODO | 407 |
| IN PROGRESS | 7 |
| AUDIT | 191 |
| DONE | 155 |
| ON HOLD | 14 |
| Worker 2 | 1 |
| **All** | 775 |

## Business processes by area

Each cell is processes with a task / processes declared.

| Name | Area | L2 | L3 | L4 |
|---|---|---|---|---|
| Run the business day | BP-1 | 3/6 | 3/16 | 6/42 |
| Win customers | BP-2 | 2/6 | 10/18 | 21/43 |
| Fulfil and deliver | BP-3 | 2/6 | 9/18 | 21/45 |
| Serve customers | BP-4 | 2/6 | 8/17 | 20/42 |
| Manage money | BP-5 | 4/8 | 11/25 | 21/59 |
| Manage people | BP-6 | 2/6 | 5/19 | 13/42 |
| Create content and web presence | BP-7 | 5/9 | 6/27 | 13/64 |
| Stay compliant and protected | BP-8 | 2/5 | 0/14 | 0/32 |
| Plan and improve the business | BP-9 | 3/6 | 5/15 | 11/32 |
| Onboard and set up Reeve | BP-10 | 3/5 | 6/15 | 17/42 |
| Build an automation | BP-11 | 3/5 | 9/15 | 26/42 |
| Check and approve | BP-12 | 3/4 | 10/13 | 28/36 |
| Run and watch automations | BP-13 | 2/5 | 5/15 | 12/30 |
| Connect apps | BP-14 | 7/9 | 26/26 | 52/52 |
| Bill and support the owner | BP-15 | 2/4 | 0/12 | 0/24 |
| Operate the Reeve platform | BP-16 | 4/6 | 2/17 | 4/34 |

## Increments

| Increment | Name | Elements in scope | With a task | Without a task | Coverage | Tasks | DONE |
|---|---|---|---|---|---|---|---|
| INC-0 | Research spikes | 0 | 0 | 0 | n/a | 1 | 0 |
| INC-1 | First trustworthy recipe | 124 | 124 | 0 | 100.0% | 262 | 61 |
| INC-2 | Safe daily view | 262 | 86 | 176 | 32.8% | 233 | 51 |
| INC-3 | Safe connected reminders | 256 | 197 | 59 | 77.0% | 246 | 53 |
| INC-4 | Customer requests and orders | 224 | 122 | 102 | 54.5% | 121 | 51 |
| INC-5 | Money and people drafts | 210 | 70 | 140 | 33.3% | 72 | 32 |
| INC-6 | Creative drafts and presence | 131 | 44 | 87 | 33.6% | 54 | 0 |
| INC-7 | Installed apps and offline drafts | 41 | 19 | 22 | 46.3% | 27 | 5 |
| INC-8 | Reusable recipes and broader tools | 188 | 76 | 112 | 40.4% | 85 | 3 |
| INC-9 | Public proof | 34 | 8 | 26 | 23.5% | 9 | 0 |
| INC-10 | Money that has not come in | 30 | 30 | 0 | 100.0% | 50 | 26 |
| INC-11 | Honest numbers from files | 36 | 36 | 0 | 100.0% | 27 | 3 |
| INC-12 | Propose and measure | 66 | 66 | 0 | 100.0% | 37 | 8 |
| INC-13 | Own places, reading | 34 | 34 | 0 | 100.0% | 40 | 8 |
| INC-14 | Do what was approved in a place | 22 | 22 | 0 | 100.0% | 19 | 5 |
| INC-15 | Help from people within a budget | 18 | 18 | 0 | 100.0% | 18 | 5 |
| INC-16 | Outside sources | 14 | 14 | 0 | 100.0% | 22 | 8 |

Scope is read from the increment tables in the [delivery method](../delivery-method.md#increments) and the [increment plan](increments.md). A listed process brings the level 3 and 4 rows below it; a listed feature brings its sequence. Tasks are those naming an element in scope, plus tasks the scope lists itself.

### INC-0: Research spikes

No design element is listed in this scope.

Tasks the scope lists: T-PL-700 (TODO).

All tasks for this increment: 1, of which DONE: 0.

### INC-1: First trustworthy recipe

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 13 | 13 | 0 | 100.0% | 204 | 44 |
| Sequences | 13 | 13 | 0 | 100.0% | 75 | 9 |
| Business processes, level 2 | 7 | 7 | 0 | 100.0% | 17 | 1 |
| Business processes, level 3 | 25 | 25 | 0 | 100.0% | 44 | 5 |
| Business processes, level 4 | 66 | 66 | 0 | 100.0% | 76 | 28 |

All tasks for this increment: 262, of which DONE: 61.

### INC-2: Safe daily view

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 18 | 18 | 0 | 100.0% | 187 | 39 |
| Sequences | 18 | 18 | 0 | 100.0% | 79 | 6 |
| Business processes, level 1 | 4 | 4 | 0 | 100.0% | 21 | 4 |
| Business processes, level 2 | 22 | 12 | 10 | 54.5% | 60 | 13 |
| Business processes, level 3 | 62 | 12 | 50 | 19.4% | 18 | 2 |
| Business processes, level 4 | 138 | 22 | 116 | 15.9% | 17 | 8 |

All tasks for this increment: 233, of which DONE: 51.

### INC-3: Safe connected reminders

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 21 | 21 | 0 | 100.0% | 186 | 51 |
| Sequences | 21 | 21 | 0 | 100.0% | 79 | 20 |
| Business processes, level 1 | 3 | 3 | 0 | 100.0% | 16 | 6 |
| Business processes, level 2 | 19 | 16 | 3 | 84.2% | 36 | 2 |
| Business processes, level 3 | 56 | 41 | 15 | 73.2% | 53 | 10 |
| Business processes, level 4 | 136 | 95 | 41 | 69.9% | 62 | 13 |

All tasks for this increment: 246, of which DONE: 53.

### INC-4: Customer requests and orders

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 10 | 10 | 0 | 100.0% | 94 | 45 |
| Sequences | 10 | 10 | 0 | 100.0% | 55 | 32 |
| Business processes, level 1 | 3 | 3 | 0 | 100.0% | 10 | 3 |
| Business processes, level 2 | 18 | 10 | 8 | 55.6% | 10 | 2 |
| Business processes, level 3 | 53 | 27 | 26 | 50.9% | 52 | 28 |
| Business processes, level 4 | 130 | 62 | 68 | 47.7% | 53 | 42 |

All tasks for this increment: 121, of which DONE: 51.

### INC-5: Money and people drafts

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 4 | 4 | 0 | 100.0% | 25 | 11 |
| Sequences | 4 | 4 | 0 | 100.0% | 6 | 0 |
| Business processes, level 1 | 3 | 3 | 0 | 100.0% | 7 | 0 |
| Business processes, level 2 | 18 | 8 | 10 | 44.4% | 20 | 8 |
| Business processes, level 3 | 56 | 17 | 39 | 30.4% | 19 | 11 |
| Business processes, level 4 | 125 | 34 | 91 | 27.2% | 29 | 19 |

All tasks for this increment: 72, of which DONE: 32.

### INC-6: Creative drafts and presence

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 9 | 9 | 0 | 100.0% | 39 | 0 |
| Sequences | 9 | 9 | 0 | 100.0% | 27 | 0 |
| Business processes, level 1 | 1 | 1 | 0 | 100.0% | 2 | 0 |
| Business processes, level 2 | 10 | 5 | 5 | 50.0% | 11 | 0 |
| Business processes, level 3 | 30 | 7 | 23 | 23.3% | 8 | 0 |
| Business processes, level 4 | 72 | 13 | 59 | 18.1% | 7 | 0 |

All tasks for this increment: 54, of which DONE: 0.

### INC-7: Installed apps and offline drafts

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 3 | 3 | 0 | 100.0% | 10 | 0 |
| Sequences | 3 | 3 | 0 | 100.0% | 9 | 0 |
| Business processes, level 2 | 3 | 2 | 1 | 66.7% | 17 | 5 |
| Business processes, level 3 | 9 | 3 | 6 | 33.3% | 1 | 0 |
| Business processes, level 4 | 23 | 8 | 15 | 34.8% | 1 | 0 |

All tasks for this increment: 27, of which DONE: 5.

### INC-8: Reusable recipes and broader tools

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 17 | 17 | 0 | 100.0% | 68 | 3 |
| Sequences | 17 | 17 | 0 | 100.0% | 23 | 0 |
| Business processes, level 1 | 2 | 2 | 0 | 100.0% | 5 | 0 |
| Business processes, level 2 | 16 | 9 | 7 | 56.3% | 13 | 0 |
| Business processes, level 3 | 43 | 10 | 33 | 23.3% | 7 | 0 |
| Business processes, level 4 | 93 | 21 | 72 | 22.6% | 7 | 0 |

All tasks for this increment: 85, of which DONE: 3.

### INC-9: Public proof

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 2 | 2 | 0 | 100.0% | 6 | 0 |
| Sequences | 2 | 2 | 0 | 100.0% | 3 | 0 |
| Business processes, level 2 | 3 | 0 | 3 | 0.0% | 0 | 0 |
| Business processes, level 3 | 9 | 2 | 7 | 22.2% | 2 | 0 |
| Business processes, level 4 | 18 | 2 | 16 | 11.1% | 2 | 0 |

All tasks for this increment: 9, of which DONE: 0.

### INC-10: Money that has not come in

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 4 | 4 | 0 | 100.0% | 38 | 22 |
| Sequences | 4 | 4 | 0 | 100.0% | 21 | 14 |
| DFD processes | 2 | 2 | 0 | 100.0% | 11 | 4 |
| Business processes, level 2 | 1 | 1 | 0 | 100.0% | 3 | 3 |
| Business processes, level 3 | 6 | 6 | 0 | 100.0% | 7 | 6 |
| Business processes, level 4 | 13 | 13 | 0 | 100.0% | 7 | 7 |

All tasks for this increment: 50, of which DONE: 26.

### INC-11: Honest numbers from files

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 4 | 4 | 0 | 100.0% | 23 | 2 |
| Sequences | 4 | 4 | 0 | 100.0% | 15 | 2 |
| DFD processes | 1 | 1 | 0 | 100.0% | 6 | 3 |
| Business processes, level 2 | 3 | 3 | 0 | 100.0% | 8 | 2 |
| Business processes, level 3 | 8 | 8 | 0 | 100.0% | 8 | 2 |
| Business processes, level 4 | 16 | 16 | 0 | 100.0% | 10 | 2 |

All tasks for this increment: 27, of which DONE: 3.

### INC-12: Propose and measure

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 6 | 6 | 0 | 100.0% | 35 | 8 |
| Sequences | 6 | 6 | 0 | 100.0% | 23 | 5 |
| DFD processes | 1 | 1 | 0 | 100.0% | 3 | 1 |
| Business processes, level 2 | 6 | 6 | 0 | 100.0% | 12 | 0 |
| Business processes, level 3 | 15 | 15 | 0 | 100.0% | 12 | 0 |
| Business processes, level 4 | 32 | 32 | 0 | 100.0% | 13 | 0 |

All tasks for this increment: 37, of which DONE: 8.

### INC-13: Own places, reading

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 6 | 6 | 0 | 100.0% | 21 | 0 |
| Sequences | 6 | 6 | 0 | 100.0% | 20 | 0 |
| DFD processes | 2 | 2 | 0 | 100.0% | 17 | 8 |
| Business processes, level 2 | 2 | 2 | 0 | 100.0% | 7 | 0 |
| Business processes, level 3 | 6 | 6 | 0 | 100.0% | 12 | 0 |
| Business processes, level 4 | 12 | 12 | 0 | 100.0% | 10 | 0 |

All tasks for this increment: 40, of which DONE: 8.

### INC-14: Do what was approved in a place

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 2 | 2 | 0 | 100.0% | 7 | 0 |
| Sequences | 2 | 2 | 0 | 100.0% | 7 | 0 |
| DFD processes | 1 | 1 | 0 | 100.0% | 11 | 5 |
| Business processes, level 2 | 2 | 2 | 0 | 100.0% | 5 | 0 |
| Business processes, level 3 | 5 | 5 | 0 | 100.0% | 6 | 0 |
| Business processes, level 4 | 10 | 10 | 0 | 100.0% | 5 | 0 |

All tasks for this increment: 19, of which DONE: 5.

### INC-15: Help from people within a budget

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 2 | 2 | 0 | 100.0% | 7 | 0 |
| Sequences | 2 | 2 | 0 | 100.0% | 5 | 0 |
| DFD processes | 1 | 1 | 0 | 100.0% | 11 | 5 |
| Business processes, level 2 | 1 | 1 | 0 | 100.0% | 4 | 0 |
| Business processes, level 3 | 4 | 4 | 0 | 100.0% | 4 | 0 |
| Business processes, level 4 | 8 | 8 | 0 | 100.0% | 5 | 0 |

All tasks for this increment: 18, of which DONE: 5.

### INC-16: Outside sources

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 1 | 1 | 0 | 100.0% | 6 | 0 |
| Sequences | 1 | 1 | 0 | 100.0% | 5 | 0 |
| DFD processes | 2 | 2 | 0 | 100.0% | 17 | 8 |
| Business processes, level 2 | 1 | 1 | 0 | 100.0% | 3 | 0 |
| Business processes, level 3 | 3 | 3 | 0 | 100.0% | 4 | 0 |
| Business processes, level 4 | 6 | 6 | 0 | 100.0% | 3 | 0 |

All tasks for this increment: 22, of which DONE: 8.

## Open markers and research questions

| Item | Count |
|---|---|
| Lines with an open data marker | 118 |
| Lines with an open decision marker | 32 |
| Lines with any open marker | 134 |
| Research questions in the R&D register | 64 |
| Research questions with a written finding | 41 |

Files with the most open markers:

| File | Lines |
|---|---|
| `delivery/increments.md` | 18 |
| `connectors/README.md` | 15 |
| `features/UX.md` | 9 |
| `delivery/INC-4-backlog.md` | 8 |
| `delivery/INC-5-plan.md` | 8 |
| `features/PL.md` | 7 |
| `connectors/website-builder.md` | 6 |
| `delivery/INC-3-backlog.md` | 5 |
| `rnd/findings/bank-statements.md` | 5 |
| `platform/platform.md` | 4 |

Each open marker should become a research question in the [R&D register](../rnd/README.md).
