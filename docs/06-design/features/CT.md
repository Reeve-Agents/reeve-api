# Control features (CT)

Detail for the features declared in [the catalogue](README.md). Tasks: [CT-backlog.md](CT-backlog.md). Sequences: [sequence/CT.md](../sequence/CT.md). Engine design: [logic-flow.md](../engine/logic-flow.md).

Examples are invented. Decision messages follow the P2 format in [principles](../principles.md#p2-one-decision-at-a-time-with-a-recommendation).

## F-CT-01 Passkey approval of an exact version

- **Who:** Owner approves; Runtime refuses anything that was not approved (BR-026).
- **Trigger:** a new or changed workflow version that passed the Auditor.
- **Outcome:** the owner sees a plain summary of exactly this version and approves with a passkey; the approval is tied to the hash of that version and runs only as approved (BR-027).
- **Data touched:** reads D1; writes D6 (passkey use) and D4 (approval receipt).
- **Failure cases:** version changed after the summary was shown (approval refused, new summary), passkey missing (set up first), approval expired (asked again), a run tries a step, channel, recipient or limit outside the approved workflow (refused, and the owner gets a decision card; BR-031, T-CT-014, library code with fakes; the Scheduler checks every run with it, and the real app start that restores the saved approvals is not written yet).
- **Decision messages:** "Start this workflow? It reminds tenants on day 3 and asks you before any fee." Options: approve with passkey, change something, not now, explain first. Recommend approve if the checker passed; default: nothing starts; undo: pause or roll back to the previous version.
- **Today:** built (`apps/api/src/app.ts:561`, `:582`). Sequence SEQ-CT-01.

## F-CT-02 Autonomy ladder per action class

- **Who:** Owner and code. Trust is earned per action class (BR-001); an override or undo drops the class one level (BR-002).
- **Trigger:** every action; a clean run count; an owner override.
- **Outcome:** each class (for example "send reminder", "refund") sits at ask, ask if unusual, auto with digest, or auto; the owner moves it only through a decision message.
- **Data touched:** D5 and D4.
- **Failure cases:** unknown action class (starts at ask), count corrupted (class drops to ask).
- **Decision messages:** "Reminders went out clean 20 times. Let Reeve send them without asking?" Options: yes with a daily digest, yes fully automatic, keep asking, explain first. Recommend digest; default keep asking; undo: drop one level at any time.
- **Today:** built (`packages/crew/src/ladder.ts:8`, `:41`); clean-run threshold: 20 clean runs for reminders and other messages, 50 for money actions (Hans, 2026-12-20), kept as a setting (T-CT-004). Rust side (mock only): clean runs are counted from receipts in `crates/reeve-control/src/autonomy.rs`, 20 for messages and 50 for money, restarted by an edit, override, complaint or undo, and a move up needs the owner's passkey approval (T-CT-920). Money ceiling (Hans, 2026-12-21, KEP-21): routine money rises at most to "ask if unusual" after 50 clean runs; refunds, late fees and approving someone never rise above "ask" (`ActionClass::AlwaysAsk`). Customer replies (Hans, 2026-12-21, KEP-22, D-60 option A): a reply about price, refund or complaint always asks; any other reply class may send alone after 20 clean runs, with a 10-minute undo window (`crates/reeve-control/src/reply_routing.rs`, `ReplyPolicy::DEFAULT`, `ALWAYS_ASK_TOPICS`, `REPLY_UNDO_MINUTES`). General rule (KEP-22, D-61): a crucial step asks first, a settled or routine step does not; each approved workflow declares its crucial steps at build time (money leaving, cannot be undone, a promise to a customer or a legal matter, or different from past clean runs), never guessed at run time. Sequence SEQ-CT-02.

## F-CT-03 Outbox with an undo window

- **Who:** Runtime stages; Owner may undo; Connector sends after the window.
- **Trigger:** an action at an auto level.
- **Outcome:** the action waits 10 minutes (BR-003) in the outbox with a visible undo; undo costs the class one level; after the window it runs and cannot be recalled.
- **Data touched:** D5, D4.
- **Failure cases:** undo after the window (refused with a plain reason, `packages/crew/src/outbox.ts:41`), action with no undo possible (never auto; always asks first).
- **Decision messages:** "Reminder to tenant 3 goes out in 10 minutes. Undo?" Options: let it go, undo, explain first. Recommend let it go; default let it go; undo for 10 minutes only.
- **Today:** built (`packages/crew/src/ladder.ts:31`, `packages/crew/src/outbox.ts:60`). Sequence SEQ-CT-03.

## F-CT-04 Global pause button

- **Who:** Owner presses; Runtime obeys (BR-022). The owner and a manager may press it (Hans, 2026-12-20).
- **Trigger:** the owner presses pause, or a chain break or spending alarm presses it.
- **Outcome:** zero sends and zero connector calls while paused; every skipped action is recorded; resume is one tap plus a catch-up question.
- **Data touched:** D5 (switch), D4.
- **Failure cases:** a run already in flight (stops at the next step boundary), switch store unreachable (everything stops, the safe side).
- **Decision messages:** on resume: "Paused for 2 hours. 3 reminders were skipped. Send them now?" Recommend send only still-valid ones; default skip; undo: none needed.
- **Today:** planned; the department pause-all exists in reeve-core, apps have only a per-operation pause (`apps/api/src/scheduler.ts:18`). Sequence SEQ-CT-04.

## F-CT-05 Spend limits and cost meter

- **Who:** Owner sets limits in rupiah; code checks before each paid call (BR-020, BR-023).
- **Trigger:** any model call, connector call with a price, or payment test.
- **Outcome:** a visible meter ("Rp80.000 of Rp100.000 this month"); a call over the limit is refused before it happens; code steps cost Rp0. The monthly AI cap is Rp100.000 for the whole workspace for now, with a warning at 80% and a hold at 100% (BR-023).
- **Data touched:** D7.
- **Failure cases:** price unknown (refused), meter store down (paid calls refused), limit lowered below current spend (blocks new calls only).
- **Decision messages:** "You reached 80% of the monthly AI limit. Raise it?" Options: keep, raise by Rp50.000, pause AI drafts, explain first. Recommend keep; default keep; undo: change back.
- **Today:** partial (usage store `apps/api/src/store.ts:98`; cost gate in reeve-core `src/departments/cost-gate.ts:33`). Sequence SEQ-CT-05.

## F-CT-06 Staff roles and permissions

- **Who:** Owner assigns; Staff act inside their role.
- **Trigger:** adding a person, or a person trying an action.
- **Outcome:** four roles (owner, manager, staff, viewer) over 10 actions; a staff member can answer a question for the owner only if the owner allowed that role; refusals say who can do it.
- **Data touched:** D6.
- **Failure cases:** role removed mid-request (refused), a staff approval needing a passkey (only owner passkeys count).
- **Decision messages:** "Give Dewi permission to approve reminders? She can't change fees." Recommend yes for reminders only; default no; undo: remove the role.
- **Today:** planned (`apps/api/src/accounts.ts:15` has accounts only). Sequence SEQ-CT-06.

## F-CT-07 Held actions inbox

- **Who:** Owner reviews; Runtime holds.
- **Trigger:** an action that needs the owner and was not answered (DECISION #3).
- **Outcome:** a short list, one decision at a time, each with a recommendation and a deadline; at the deadline the stated default applies (for money and messages: do nothing).
- **Data touched:** D5, D4.
- **Failure cases:** deadline passes (default applied and recorded), item changed after it was held (the old approval is refused), too many items (batch by class, never auto-approve).
- **Decision messages:** "Fee of Rp50.000 for tenant 3 is on hold. Approve?" Options: approve with passkey, decline, ask me tomorrow, explain first. Recommend decline until the tenant confirms; default decline at 24 hours; undo: re-open within the window.
- **Today:** partial (`apps/api/src/app.ts:1095`, `:1107`, `:1126`); deadline: 24 hours, then the action is declined and recorded (Hans, 2026-12-20); owner exceptions storage is DECISION #3. Sequence SEQ-CT-07.

## F-CT-08 Promises to outsiders: reserve first

- **Who:** Owner sets a budget; code keeps it; helpers and suppliers are outsiders.
- **Trigger:** a job, an order or a booking that costs money when the outsider says yes.
- **Outcome:** the price is taken from the budget **before** the text leaves ("reserved"). Then it is "spent" when the owner says so, or free again when the answer was no, or when the day passed and the text never left. When nobody knows, it counts as spent. Two jobs at the same moment cannot use the same money.
- **Data touched:** budget for a month, reserve with an own key for each job, state, receipts.
- **Failure cases:** the program stops between reserve and text (the reserve stays, a card asks), the budget is made smaller than what is reserved (nothing new, old ones stay), a second press on the same job (one reserve), a clock that jumps to the next month (each reserve belongs to the month in which it was made).
- **Decision messages:** "This job needs Rp75.000 and Rp40.000 are left. Raise the budget?" Options: do not ask for the job (recommended), raise once, raise from now on, explain first. Default: no job. Undo: until the text is sent.
- **Today:** planned. A trial with 10,000 tries, 8 at once and 29 crashes: 0 over the budget, 0 twice; without the reserve 10,625 over a budget of 150,000. `crates/reeve-control/src/spend_limit.rs` is the pattern. Sequence SEQ-CT-08.

## F-CT-09 Brake on changes in outside places

- **Who:** Owner sets the limits; code that the proposer cannot reach keeps them.
- **Trigger:** any change in an outside place: price, stock, text, post.
- **Outcome:** every change passes six questions: is this place on "may change", was exactly this approved, is it inside the limits (lowest price, largest step, number a day), does the place still show what was shown at the yes, is Reeve not paused, is the way back written down. One no is a no. The limits live in a file only the owner screen writes.
- **Data touched:** limits for each place and kind, old value, new value, approval, receipts.
- **Failure cases:** no lowest price known (the cost is missing: price changes are refused), the place shows another value than at the yes (asked again), the answer was lost (looks first, then tries again), too many in a day (rest waits for tomorrow), a limit was lowered to let one change through (needs the owner code).
- **Decision messages:** "This price is below your cost of Rp61.000. Really Rp59.000 until Sunday?" Options: no (recommended), yes with the owner code, explain first. Default: no. Undo: the old price with one press, buyers may have bought in between.
- **Today:** planned. Prices come last inside INC-14. Sequence SEQ-CT-09.
