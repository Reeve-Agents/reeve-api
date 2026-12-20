# Coverage report

How much of Reeve's design already has build tasks. An element counts as covered when at least one task names it in the Element or Ref column of a `*-backlog.md` file. A task is finished when its status is DONE. Use this report to plan the next increment and to see the gap shrink ([delivery method](../delivery-method.md#coverage)).

Generated on 2026-12-20 by `npm run design:coverage`. This file is generated: do not edit it by hand; change the design pack or the backlogs and run the command again. `npm run design:coverage -- --check` tells you if it is out of date.

## Coverage by kind

| Kind | Declared | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 96 | 96 | 0 | 100.0% | 304 | 0 |
| Sequences | 96 | 96 | 0 | 100.0% | 199 | 0 |
| DFD processes | 10 | 10 | 0 | 100.0% | 17 | 0 |
| Business processes, level 1 | 16 | 16 | 0 | 100.0% | 37 | 0 |
| Business processes, level 2 | 79 | 9 | 70 | 11.4% | 7 | 0 |
| Business processes, level 3 | 235 | 0 | 235 | 0.0% | 0 | 0 |
| Business processes, level 4 | 564 | 0 | 564 | 0.0% | 0 | 0 |
| **All** | 1096 | 227 | 869 | 20.7% | 326 | 0 |

A task that names several kinds is counted once per kind, so the "Tasks naming them" column does not add up; the last row shows all tasks in the pack. A process counts only when a task names it directly: a task on a level 1 or level 2 process does not cover the level 3 and 4 rows below it.

## Tasks by status

| Status | Tasks |
|---|---|
| TODO | 317 |
| AUDIT | 4 |
| ON HOLD | 5 |
| **All** | 326 |

## Business processes by area

Each cell is processes with a task / processes declared.

| Name | Area | L2 | L3 | L4 |
|---|---|---|---|---|
| Run the business day | BP-1 | 0/5 | 0/13 | 0/36 |
| Win customers | BP-2 | 1/5 | 0/15 | 0/37 |
| Fulfil and deliver | BP-3 | 0/5 | 0/15 | 0/39 |
| Serve customers | BP-4 | 0/5 | 0/15 | 0/38 |
| Manage money | BP-5 | 0/6 | 0/18 | 0/44 |
| Manage people | BP-6 | 0/5 | 0/15 | 0/34 |
| Create content and web presence | BP-7 | 0/6 | 0/21 | 0/51 |
| Stay compliant and protected | BP-8 | 1/5 | 0/14 | 0/32 |
| Plan and improve the business | BP-9 | 1/4 | 0/10 | 0/21 |
| Onboard and set up Reeve | BP-10 | 1/5 | 0/15 | 0/42 |
| Build an automation | BP-11 | 1/5 | 0/15 | 0/42 |
| Check and approve | BP-12 | 2/4 | 0/13 | 0/36 |
| Run and watch automations | BP-13 | 0/5 | 0/15 | 0/30 |
| Connect apps | BP-14 | 0/5 | 0/14 | 0/28 |
| Bill and support the owner | BP-15 | 1/4 | 0/12 | 0/24 |
| Operate the Reeve platform | BP-16 | 1/5 | 0/15 | 0/30 |

## Increments

| Increment | Name | Elements in scope | With a task | Without a task | Coverage | Tasks | DONE |
|---|---|---|---|---|---|---|---|
| INC-0 | Research spikes | 0 | 0 | 0 | n/a | 1 | 0 |
| INC-1 | First trustworthy recipe | 135 | 27 | 108 | 20.0% | 72 | 0 |

Scope is read from the increment tables in the [delivery method](../delivery-method.md#increments) and the [increment plan](increments.md). A listed process brings the level 3 and 4 rows below it; a listed feature brings its sequence. Tasks are those naming an element in scope, plus tasks the scope lists itself.

### INC-0: Research spikes

No design element is listed in this scope.

Tasks the scope lists: T-PL-700 (TODO).

All tasks for this increment: 1, of which DONE: 0.

### INC-1: First trustworthy recipe

| Kind | In scope | With a task | Without a task | Coverage | Tasks naming them | Of those DONE |
|---|---|---|---|---|---|---|
| Features | 13 | 13 | 0 | 100.0% | 68 | 0 |
| Sequences | 13 | 13 | 0 | 100.0% | 39 | 0 |
| Business processes, level 2 | 9 | 1 | 8 | 11.1% | 1 | 0 |
| Business processes, level 3 | 28 | 0 | 28 | 0.0% | 0 | 0 |
| Business processes, level 4 | 72 | 0 | 72 | 0.0% | 0 | 0 |

All tasks for this increment: 72, of which DONE: 0.

## Open markers and research questions

| Item | Count |
|---|---|
| Lines with an open data marker | 46 |
| Lines with an open decision marker | 20 |
| Lines with any open marker | 58 |
| Research questions in the R&D register | 0 |
| Research questions with a written finding | 0 |

Files with the most open markers:

| File | Lines |
|---|---|
| `connectors/README.md` | 15 |
| `features/UX.md` | 9 |
| `features/PL.md` | 8 |
| `connectors/website-builder.md` | 6 |
| `platform/platform.md` | 4 |
| `features/DC.md` | 3 |
| `connectors/connectors-backlog.md` | 2 |
| `features/AS.md` | 2 |
| `features/TP-backlog.md` | 2 |
| `delivery/increments.md` | 1 |

The R&D register has no questions yet, so none of these markers is tracked as a research question.
