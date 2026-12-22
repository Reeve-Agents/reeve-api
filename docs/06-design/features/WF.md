# Workflow features (WF)

Detail for the features declared in [the catalogue](README.md). Engine design: workflow model ([workflow-model.md](../engine/workflow-model.md)), logic flow ([logic-flow.md](../engine/logic-flow.md)). Tasks: [WF-backlog.md](WF-backlog.md). Sequences: [sequence/WF.md](../sequence/WF.md).

Examples are invented (a boarding house, a bakery, a tutoring centre). Decision messages follow the P2 format in [principles](../principles.md#p2-one-decision-at-a-time-with-a-recommendation): one question, 2 to 4 options, one recommendation, impact and risk in plain words, "Explain first", a default, an undo.

## F-WF-01 Recipe view

- **Who:** Owner reads; Staff reads what the owner shares.
- **Trigger:** the owner opens a workflow, or an agent shows one inside a decision message.
- **Outcome:** every workflow reads as "When rent is 5 days late, Reeve drafts a reminder, and asks you before sending." No technical words.
- **Data touched:** reads D1 (graph, version); never writes.
- **Failure cases:** a graph step has no plain-words template: the view shows "Reeve does a step it cannot describe yet" and raises a task to add one; never shows raw names.
- **Decision messages:** none raised; it is the way other messages show what will happen.
- **Today:** planned. Sequence SEQ-WF-01.

## F-WF-02 Workflow graph model

- **Who:** Builder writes it; Auditor and Runtime read it; the owner never sees it directly.
- **Trigger:** the Builder saves a new draft.
- **Outcome:** one typed graph holds triggers, reads, writes, conditions, waits, questions and an end. Loops have a bound. A version is the graph plus its tests.
- **Data touched:** writes D1.
- **Failure cases:** cycle without bound, write step without an undo or approval path, unknown connector: the graph is refused and the Builder gets the reason.
- **Decision messages:** none directly; a refused graph reaches the owner only if three fix rounds fail ("Reeve cannot build this yet. Simplify the goal, or ask the team?").
- **Today:** rule cards in `packages/builder/src/index.ts:35`; graph is planned. Sequence SEQ-WF-02.

## F-WF-03 Triggers

- **Who:** Runtime accepts; Owner picks which triggers a workflow uses.
- **Trigger:** a schedule tick, an incoming message, a form, a webhook, a manual start, a data change.
- **Outcome:** each trigger carries an event key so the same event never runs twice; a schedule keeps the owner's time zone and catches up once after an outage.
- **Data touched:** reads D1; writes D3 (event keys, run).
- **Failure cases:** unknown sender (ignored and recorded), duplicate event (ignored with a receipt), outage longer than a day (one catch-up run, and a message to the owner).
- **Decision messages:** "Reeve was off for 3 days. Run the missed reminders now, or skip them?" Recommend skip when the action is customer-facing and stale; default skip after 24 hours; undo not applicable.
- **Today:** schedule (`apps/api/src/scheduler.ts:78`) and chat message (`apps/api/src/app.ts:916`); form, chat and order events reach an automation in a mock (demo) through `crates/reeve-control/src/workflow_events.rs`; the rest planned. Sequence SEQ-WF-03.

## F-WF-04 Conditions

- **Who:** Builder writes them in business words; Runtime evaluates; Owner reads the recipe.
- **Trigger:** a run reaches a condition step.
- **Outcome:** "if the bill is more than 5 days late and under Rp500.000" is evaluated by plain code on typed fields. No model call.
- **Data touched:** reads D2 and D3.
- **Failure cases:** missing field or wrong type: the branch is not taken, the step is recorded as "could not decide", the run waits for a decision message.
- **Decision messages:** "Reeve could not tell if this tenant has paid. Treat as paid, or as unpaid?" Recommend "ask the tenant" when the data is older than a day; default: do nothing and keep the item open.
- **Today:** rule-card conditions in the builder; typed evaluator planned. Sequence SEQ-WF-04.

## F-WF-05 Versions

- **Who:** Owner approves; Builder creates; Runtime pins.
- **Trigger:** any change to a workflow, or an approval.
- **Outcome:** an approved version is frozen by its content hash. Every run records the version it used. Any change makes a new draft that must be checked and approved again.
- **Data touched:** D1 (versions, approvals), D3 (version name on each run).
- **Failure cases:** hash mismatch at run time: the run is refused and the owner told; approval of an older version after a newer draft exists: refused.
- **Decision messages:** "Switch to the new version of the reminder workflow?" Options: switch now, switch tomorrow, keep the old one, explain. Recommend switch tomorrow so nothing changes mid-day; default keep the old version; undo by switching back.
- **Today:** versions with parent links in `apps/api/src/store.ts:147`; hash-bound approval is planned. Sequence SEQ-WF-05.

## F-WF-06 Durable runs

- **Who:** Runtime.
- **Trigger:** every run.
- **Outcome:** a run writes one record per step; after a crash it resumes at the first step without a finished receipt; a write step carries an idempotency key so it cannot send twice.
- **Data touched:** D3, D5.
- **Failure cases:** crash between "send" and "record" (the key makes a repeat harmless), connector outage (retry with waits, then ask), three failures (the workflow pauses, BR-019).
- **Decision messages:** "The reminders failed 3 times. Retry tomorrow, switch to another channel, or pause?" Recommend retry tomorrow; default pause; undo by resuming.
- **Today:** a scheduled operation pauses after 3 failures (`apps/api/src/scheduler.ts:18`); step-level resume is planned. Sequence SEQ-WF-06.

## F-WF-07 Optional node canvas

- **Who:** Advanced Owner or Staff.
- **Trigger:** the owner taps "Show as a map" on a workflow.
- **Outcome:** the same graph drawn as boxes and arrows. First release is read only; editing comes later and still passes the Auditor.
- **Data touched:** reads D1.
- **Failure cases:** a graph too big to draw: show the recipe and say so.
- **Decision messages:** none.
- **Today:** planned. Sequence SEQ-WF-07.

## F-WF-08 Run history in plain words

- **Who:** Owner, Staff (where allowed), the Ask agent.
- **Trigger:** the owner opens history, or asks "what happened with tenant X?".
- **Outcome:** each run reads "Monday 09:00: reminded 3 tenants, 1 skipped because already paid, 0 problems", with a link to the receipt.
- **Data touched:** reads D3 and D4; writes nothing.
- **Failure cases:** run record missing or chain broken: say so, never guess.
- **Decision messages:** none; history may offer "Undo this" inside the undo window.
- **Today:** run results exist; plain-words history is partial. Sequence SEQ-WF-08.
