# Coverage report

How much of Reeve's design already has build tasks. An element counts as covered when at least one task names it in the Element or Ref column of a `*-backlog.md` file. A task is finished when its status is DONE. Use this report to plan the next increment and to see the gap shrink ([delivery method](../delivery-method.md#coverage)).

Generated on 2026-12-25 by `npm run design:coverage`. This file is generated: do not edit it by hand; change the design pack or the backlogs and run the command again. `npm run design:coverage -- --check` tells you if it is out of date.

## Coverage by kind

| Kind | Declared | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 116 | 96 | 20 | 82.8% | 597 | 101 |
| Sequences | 116 | 96 | 20 | 82.8% | 336 | 58 |
| DFD processes | 12 | 10 | 2 | 83.3% | 24 | 4 |
| Business processes, level 1 | 16 | 16 | 0 | 100.0% | 61 | 13 |
| Business processes, level 2 | 96 | 38 | 58 | 39.6% | 77 | 11 |
| Business processes, level 3 | 282 | 71 | 211 | 25.2% | 107 | 40 |
| Business processes, level 4 | 661 | 168 | 493 | 25.4% | 147 | 73 |
| **All** | 1299 | 495 | 804 | 38.1% | 675 | 120 |

A task that names several kinds is counted once per kind, so the "Tasks naming them" column does not add up; the last row shows all tasks in the pack. A process counts when a task names it, or when every process directly below it is covered. A task on a level 1 or level 2 process does not cover the level 3 and 4 rows below it.

## Tasks by status

| Status | Tasks |
|---|---|
| TODO | 345 |
| IN PROGRESS | 6 |
| AUDIT | 190 |
| DONE | 120 |
| ON HOLD | 14 |
| **All** | 675 |

## Business processes by area

Each cell is processes with a task / processes declared.

| Name | Area | L2 | L3 | L4 |
|---|---|---|---|---|
| Run the business day | BP-1 | 2/6 | 0/16 | 0/42 |
| Win customers | BP-2 | 1/6 | 7/18 | 15/43 |
| Fulfil and deliver | BP-3 | 1/6 | 6/18 | 15/45 |
| Serve customers | BP-4 | 1/6 | 6/17 | 16/42 |
| Manage money | BP-5 | 2/8 | 4/25 | 6/59 |
| Manage people | BP-6 | 1/6 | 1/19 | 5/42 |
| Create content and web presence | BP-7 | 0/9 | 0/27 | 0/64 |
| Stay compliant and protected | BP-8 | 2/5 | 0/14 | 0/32 |
| Plan and improve the business | BP-9 | 1/6 | 0/15 | 0/32 |
| Onboard and set up Reeve | BP-10 | 3/5 | 6/15 | 17/42 |
| Build an automation | BP-11 | 3/5 | 9/15 | 26/42 |
| Check and approve | BP-12 | 3/4 | 10/13 | 28/36 |
| Run and watch automations | BP-13 | 2/5 | 5/15 | 12/30 |
| Connect apps | BP-14 | 0/9 | 14/26 | 28/52 |
| Bill and support the owner | BP-15 | 1/4 | 0/12 | 0/24 |
| Operate the Reeve platform | BP-16 | 3/6 | 0/17 | 0/34 |

## Increments

| Increment | Name | Elements in scope | With a task | Without a task | Coverage | Tasks | DONE |
|---|---|---|---|---|---|---|---|
| INC-0 | Research spikes | 0 | 0 | 0 | n/a | 1 | 0 |
| INC-1 | First trustworthy recipe | 124 | 124 | 0 | 100.0% | 235 | 49 |
| INC-2 | Safe daily view | 262 | 69 | 193 | 26.3% | 206 | 35 |
| INC-3 | Safe connected reminders | 256 | 157 | 99 | 61.3% | 204 | 49 |
| INC-4 | Customer requests and orders | 224 | 95 | 129 | 42.4% | 108 | 50 |
| INC-5 | Money and people drafts | 210 | 32 | 178 | 15.2% | 43 | 1 |
| INC-6 | Creative drafts and presence | 131 | 20 | 111 | 15.3% | 39 | 0 |
| INC-7 | Installed apps and offline drafts | 41 | 19 | 22 | 46.3% | 24 | 4 |
| INC-8 | Reusable recipes and broader tools | 188 | 57 | 131 | 30.3% | 72 | 2 |
| INC-9 | Public proof | 34 | 8 | 26 | 23.5% | 9 | 0 |
| INC-10 | Money that has not come in | 30 | 5 | 25 | 16.7% | 27 | 12 |
| INC-11 | Honest numbers from files | 34 | 0 | 34 | 0.0% | 0 | 0 |
| INC-12 | Propose and measure | 64 | 2 | 62 | 3.1% | 13 | 6 |
| INC-13 | Own places, reading | 34 | 1 | 33 | 2.9% | 6 | 4 |
| INC-14 | Do what was approved in a place | 22 | 1 | 21 | 4.5% | 6 | 4 |
| INC-15 | Help from people within a budget | 18 | 1 | 17 | 5.6% | 6 | 4 |
| INC-16 | Outside sources | 14 | 1 | 13 | 7.1% | 6 | 4 |

Scope is read from the increment tables in the [delivery method](../delivery-method.md#increments) and the [increment plan](increments.md). A listed process brings the level 3 and 4 rows below it; a listed feature brings its sequence. Tasks are those naming an element in scope, plus tasks the scope lists itself.

### INC-0: Research spikes

No design element is listed in this scope.

Tasks the scope lists: T-PL-700 (TODO).

All tasks for this increment: 1, of which DONE: 0.

### INC-1: First trustworthy recipe

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 13 | 13 | 0 | 100.0% | 178 | 32 |
| Sequences | 13 | 13 | 0 | 100.0% | 75 | 9 |
| Business processes, level 2 | 7 | 7 | 0 | 100.0% | 16 | 1 |
| Business processes, level 3 | 25 | 25 | 0 | 100.0% | 42 | 5 |
| Business processes, level 4 | 66 | 66 | 0 | 100.0% | 76 | 28 |

All tasks for this increment: 235, of which DONE: 49.

### INC-2: Safe daily view

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 18 | 18 | 0 | 100.0% | 167 | 28 |
| Sequences | 18 | 18 | 0 | 100.0% | 77 | 5 |
| Business processes, level 1 | 4 | 4 | 0 | 100.0% | 21 | 4 |
| Business processes, level 2 | 22 | 10 | 12 | 45.5% | 53 | 8 |
| Business processes, level 3 | 62 | 7 | 55 | 11.3% | 10 | 0 |
| Business processes, level 4 | 138 | 12 | 126 | 8.7% | 12 | 6 |

All tasks for this increment: 206, of which DONE: 35.

### INC-3: Safe connected reminders

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 21 | 21 | 0 | 100.0% | 175 | 48 |
| Sequences | 21 | 21 | 0 | 100.0% | 78 | 19 |
| Business processes, level 1 | 3 | 3 | 0 | 100.0% | 16 | 6 |
| Business processes, level 2 | 19 | 12 | 7 | 63.2% | 17 | 1 |
| Business processes, level 3 | 56 | 29 | 27 | 51.8% | 34 | 9 |
| Business processes, level 4 | 136 | 71 | 65 | 52.2% | 45 | 12 |

All tasks for this increment: 204, of which DONE: 49.

### INC-4: Customer requests and orders

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 10 | 10 | 0 | 100.0% | 90 | 44 |
| Sequences | 10 | 10 | 0 | 100.0% | 54 | 31 |
| Business processes, level 1 | 3 | 3 | 0 | 100.0% | 10 | 3 |
| Business processes, level 2 | 18 | 7 | 11 | 38.9% | 3 | 2 |
| Business processes, level 3 | 53 | 19 | 34 | 35.8% | 46 | 28 |
| Business processes, level 4 | 130 | 46 | 84 | 35.4% | 47 | 42 |

All tasks for this increment: 108, of which DONE: 50.

### INC-5: Money and people drafts

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 4 | 4 | 0 | 100.0% | 25 | 1 |
| Sequences | 4 | 4 | 0 | 100.0% | 6 | 0 |
| Business processes, level 1 | 3 | 3 | 0 | 100.0% | 7 | 0 |
| Business processes, level 2 | 18 | 4 | 14 | 22.2% | 7 | 0 |
| Business processes, level 3 | 56 | 6 | 50 | 10.7% | 6 | 0 |
| Business processes, level 4 | 125 | 11 | 114 | 8.8% | 14 | 0 |

All tasks for this increment: 43, of which DONE: 1.

### INC-6: Creative drafts and presence

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 9 | 9 | 0 | 100.0% | 36 | 0 |
| Sequences | 9 | 9 | 0 | 100.0% | 27 | 0 |
| Business processes, level 1 | 1 | 1 | 0 | 100.0% | 2 | 0 |
| Business processes, level 2 | 10 | 0 | 10 | 0.0% | 0 | 0 |
| Business processes, level 3 | 30 | 1 | 29 | 3.3% | 2 | 0 |
| Business processes, level 4 | 72 | 0 | 72 | 0.0% | 0 | 0 |

All tasks for this increment: 39, of which DONE: 0.

### INC-7: Installed apps and offline drafts

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 3 | 3 | 0 | 100.0% | 9 | 0 |
| Sequences | 3 | 3 | 0 | 100.0% | 8 | 0 |
| Business processes, level 2 | 3 | 2 | 1 | 66.7% | 15 | 4 |
| Business processes, level 3 | 9 | 3 | 6 | 33.3% | 1 | 0 |
| Business processes, level 4 | 23 | 8 | 15 | 34.8% | 1 | 0 |

All tasks for this increment: 24, of which DONE: 4.

### INC-8: Reusable recipes and broader tools

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 17 | 17 | 0 | 100.0% | 64 | 2 |
| Sequences | 17 | 17 | 0 | 100.0% | 23 | 0 |
| Business processes, level 1 | 2 | 2 | 0 | 100.0% | 5 | 0 |
| Business processes, level 2 | 16 | 6 | 10 | 37.5% | 5 | 0 |
| Business processes, level 3 | 43 | 5 | 38 | 11.6% | 3 | 0 |
| Business processes, level 4 | 93 | 10 | 83 | 10.8% | 3 | 0 |

All tasks for this increment: 72, of which DONE: 2.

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
| Features | 4 | 2 | 2 | 50.0% | 25 | 12 |
| Sequences | 4 | 2 | 2 | 50.0% | 11 | 5 |
| DFD processes | 2 | 1 | 1 | 50.0% | 2 | 0 |
| Business processes, level 2 | 1 | 0 | 1 | 0.0% | 0 | 0 |
| Business processes, level 3 | 6 | 0 | 6 | 0.0% | 0 | 0 |
| Business processes, level 4 | 13 | 0 | 13 | 0.0% | 0 | 0 |

All tasks for this increment: 27, of which DONE: 12.

### INC-11: Honest numbers from files

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 3 | 0 | 3 | 0.0% | 0 | 0 |
| Sequences | 3 | 0 | 3 | 0.0% | 0 | 0 |
| DFD processes | 1 | 0 | 1 | 0.0% | 0 | 0 |
| Business processes, level 2 | 3 | 0 | 3 | 0.0% | 0 | 0 |
| Business processes, level 3 | 8 | 0 | 8 | 0.0% | 0 | 0 |
| Business processes, level 4 | 16 | 0 | 16 | 0.0% | 0 | 0 |

All tasks for this increment: 0, of which DONE: 0.

### INC-12: Propose and measure

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 5 | 1 | 4 | 20.0% | 13 | 6 |
| Sequences | 5 | 1 | 4 | 20.0% | 5 | 3 |
| DFD processes | 1 | 0 | 1 | 0.0% | 0 | 0 |
| Business processes, level 2 | 6 | 0 | 6 | 0.0% | 0 | 0 |
| Business processes, level 3 | 15 | 0 | 15 | 0.0% | 0 | 0 |
| Business processes, level 4 | 32 | 0 | 32 | 0.0% | 0 | 0 |

All tasks for this increment: 13, of which DONE: 6.

### INC-13: Own places, reading

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 6 | 0 | 6 | 0.0% | 0 | 0 |
| Sequences | 6 | 0 | 6 | 0.0% | 0 | 0 |
| DFD processes | 2 | 1 | 1 | 50.0% | 6 | 4 |
| Business processes, level 2 | 2 | 0 | 2 | 0.0% | 0 | 0 |
| Business processes, level 3 | 6 | 0 | 6 | 0.0% | 0 | 0 |
| Business processes, level 4 | 12 | 0 | 12 | 0.0% | 0 | 0 |

All tasks for this increment: 6, of which DONE: 4.

### INC-14: Do what was approved in a place

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 2 | 0 | 2 | 0.0% | 0 | 0 |
| Sequences | 2 | 0 | 2 | 0.0% | 0 | 0 |
| DFD processes | 1 | 1 | 0 | 100.0% | 6 | 4 |
| Business processes, level 2 | 2 | 0 | 2 | 0.0% | 0 | 0 |
| Business processes, level 3 | 5 | 0 | 5 | 0.0% | 0 | 0 |
| Business processes, level 4 | 10 | 0 | 10 | 0.0% | 0 | 0 |

All tasks for this increment: 6, of which DONE: 4.

### INC-15: Help from people within a budget

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 2 | 0 | 2 | 0.0% | 0 | 0 |
| Sequences | 2 | 0 | 2 | 0.0% | 0 | 0 |
| DFD processes | 1 | 1 | 0 | 100.0% | 6 | 4 |
| Business processes, level 2 | 1 | 0 | 1 | 0.0% | 0 | 0 |
| Business processes, level 3 | 4 | 0 | 4 | 0.0% | 0 | 0 |
| Business processes, level 4 | 8 | 0 | 8 | 0.0% | 0 | 0 |

All tasks for this increment: 6, of which DONE: 4.

### INC-16: Outside sources

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 1 | 0 | 1 | 0.0% | 0 | 0 |
| Sequences | 1 | 0 | 1 | 0.0% | 0 | 0 |
| DFD processes | 2 | 1 | 1 | 50.0% | 6 | 4 |
| Business processes, level 2 | 1 | 0 | 1 | 0.0% | 0 | 0 |
| Business processes, level 3 | 3 | 0 | 3 | 0.0% | 0 | 0 |
| Business processes, level 4 | 6 | 0 | 6 | 0.0% | 0 | 0 |

All tasks for this increment: 6, of which DONE: 4.

## Open markers and research questions

| Item | Count |
|---|---|
| Lines with an open data marker | 117 |
| Lines with an open decision marker | 32 |
| Lines with any open marker | 133 |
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
