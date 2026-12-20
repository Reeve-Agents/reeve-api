# Decision backlog

Feature-level tasks for the DC area (numbers 001 to 099). Format and statuses: [backlog index](../backlog-index.md). Feature detail: [DC.md](DC.md). Screens for the same messages are in [ux-backlog.md](../ux/ux-backlog.md) (600 to 699).

"Done when" is a check another agent can run. Model and chat calls in every test are mocked and the clock is a fake clock.

| ID | Element | Task | Done when | Ref | Owner | Status |
|---|---|---|---|---|---|---|
| T-DC-001 | F-DC-01 | Build the decision message with every P2 field | Test: a held reminder produces a message with question, 2 to 4 options, one recommendation, impact, risk, cost, default and undo; removing the cost field makes the builder hold the item and return a clarification request instead of a message | SEQ-DC-01 | Unassigned | TODO |
| T-DC-007 | F-DC-01 | Lint every message for the P2 rules | Test over every message the builder can produce: question under 20 words, Explain first is present, Explain first is never the recommended option, and no message has a single real option | SEQ-DC-01 | Unassigned | TODO |
| T-DC-017 | F-DC-01 | Resolve an uncertain send with a passkey and the saved action | Mocked tests cover both owner answers, changed action refusal, duplicate retry, original payment key and 24-hour expiry; old questions without a saved action fail closed | SEQ-DC-01, SEQ-DC-04 | Worker 3 | AUDIT |
| T-DC-008 | F-DC-01 | Approving twice sends once | Test: approve the same open held reminder twice; the connector mock is called 1 time and the second call is refused because the item is no longer open (`packages/broker/src/generic.ts:185`) | SEQ-DC-01 | Unassigned | TODO |
| T-DC-002 | F-DC-02 | Chat message carries a link and no private detail | Test: for a held item with a customer name, a phone number and an amount, the chat text contains none of the three and contains one link | SEQ-DC-02 | Unassigned | TODO |
| T-DC-009 | F-DC-02 | Expired link or other identity keeps the item held | Test: open the link after expiry and again from a second identity; both are refused, the item stays open and nothing is released | SEQ-DC-02 | Unassigned | TODO |
| T-DC-010 | F-DC-02 | Failed chat delivery keeps the item held and visible in the app | Test: the chat sender mock returns false; the item stays open, the app shows it as waiting, and no retry sends more than once per hour | SEQ-DC-02 | Unassigned | TODO |
| T-DC-003 | F-DC-03 | Explain first shows the explanation and the same decision | Test: press Explain first; the explanation text is shown with the unchanged action version, and approving afterwards uses that same version | SEQ-DC-03 | Unassigned | TODO |
| T-DC-011 | F-DC-03 | Action changed or explanation unavailable grants no approval | Test: change the action after the explanation, then approve; the approval is refused and a new summary is shown. With the explanation mock failing, the screen offers Ask the manager and no approval is possible until it is read | SEQ-DC-03 | Unassigned | TODO |
| T-DC-004 | F-DC-04 | Held actions expire after 24 hours | Test with a fake clock: at 23 hours 59 minutes 59 seconds the item is open; at 24 hours it is declined and a Ledger receipt records the expiry | SEQ-DC-04 | Unassigned | TODO |
| T-DC-012 | F-DC-04 | Clock or storage failure fails closed | Test: the clock read throws, then the store write throws; in both cases nothing is released and the item stays open or declined, never approved | SEQ-DC-04 | Unassigned | TODO |
| T-DC-013 | F-DC-04 | Deadline visible in words | UI test: an open item shows the time left in plain words such as 5 hours left, and shows expired after 24 hours | SEQ-DC-04 | Unassigned | TODO |
| T-DC-005 | F-DC-05 | Ask Reeve never performs an action | Test: ask send a reminder to everyone; the connector mock is called 0 times and the answer says it can only explain (`packages/crew/src/ask.ts:40`) | SEQ-DC-05 | Unassigned | TODO |
| T-DC-014 | F-DC-05 | No evidence says so and offers a person | Test: a question with no matching record returns the no-answer text and a Ask a person option; the model mock is not asked to guess | SEQ-DC-05 | Unassigned | TODO |
| T-DC-015 | F-DC-05 | Show the records an answer used | UI test: the Show the records option lists every record tag in the answer, and an answer with a tag that has no record is not shown | SEQ-DC-05 | Unassigned | TODO |
| T-DC-006 | F-DC-06 | Preferences apply without hiding held decisions | Test: set Only urgent decisions; the daily summary is not sent and an open held item is still delivered at once | SEQ-DC-06 | Unassigned | TODO |
| T-DC-016 | F-DC-06 | Failed save or delivery keeps prior settings and says so | Test: the save mock fails; the old settings are read back and the screen shows the failure. The sender mock returns false; the app shows the summary was not delivered | SEQ-DC-06 | Unassigned | TODO |

## Already exists (no new task)

| What | Where |
|---|---|
| Held action with open, approved and declined status | `packages/broker/src/generic.ts:105`, `:185`, `apps/api/src/app.ts:1095` |
| Passkey approval that commits to the exact action | `apps/api/src/app.ts:1107`, `:1126` |
| Ask Reeve with fixed question types and a model fallback | `packages/crew/src/ask.ts:129`, `:244`; test `packages/crew/test/ask-llm.test.ts` |
| Daily summary and its senders | `packages/crew/src/digest.ts:40`, `:74`, `:76`; test `packages/crew/test/outbox.test.ts` |
