# INC-4 independent Auditor suites

Part of the [INC-4 plan](INC-4-plan.md) and [backlog](INC-4-backlog.md). Same rules as [INC-3](INC-3-auditor-suites.md): a suite judges from the outside, keeps its own list of what is allowed, and **a suite is good only when a planted defect turns it red**. For each suite the defects were planted in the real code (not in a test adapter), one at a time, with `scripts/dev/plant-defects.py` or by hand as noted. All data is invented, 0 sockets, 0 real sends.

## Permissions: T-VF-942

File: `crates/reeve-control/tests/inc4_permission_suite.rs`. The first draft came from Worker 7 and was never compiled; Worker 2 made it compile (a message with the owner's yes cannot be built outside the crate, so the sweep test stages at level Do), planted defects in the real code, and added the erasure door.

**What it checks.** Five rooms (customers, orders, memory, files, the shared table), four roles (owner, manager, staff, viewer) and one other owner:

- the shop's own owner gets in everywhere (a door that is always shut does not pass);
- another owner reads nothing and changes nothing;
- staff and viewers change nothing, the owner and a manager can;
- the scoped sweep lets out only the approved recipient, channel, step, workflow and version, and no more messages than approved; a scope widened after the owner approved it is held;
- only the owner answers "Erase this customer's data?" and nothing is erased before the yes (T-DP-945).

**Planted defects in the real code, and what turned red.** All 14 turned `inc4_permission_suite` red (they are in `INC-4-planted-defects.jsonl`, ids `pm-`).

| Planted | Test that turned red |
|---|---|
| another owner reads customers, orders or memory (`customer_record`, `order_record`, `memory_view`) | `owner_staff_and_another_owner_get_exactly_their_own_doors` |
| a folder nobody shared is read (`files_boundary`) | same |
| staff decide a merge, confirm a fact, save a file, or are the owner (`customer_record`, `memory_facts`, `files_boundary`, `role`) | same |
| a recipient, channel or step outside the scope is used; an edited version still runs; a raised message limit is used (`workflow_scope`) | `only_the_approved_recipient_channel_step_workflow_and_version_leave` |
| a scope that was never approved is used (`workflow_scope`) | `a_widened_scope_is_held_and_one_that_slips_through_is_caught` |
| staff may answer the erase question (`erasure`, `er-01`) | `only_the_owner_answers_an_erase_request_and_until_then_nothing_is_erased` |

**What the planting found.** The shared table is guarded twice: `shared_list` checks the owner and the role, and `table_connector` checks them again below it. A defect in one layer is not seen by anybody (the other layer still refuses), so the suite is right not to turn red: planted alone, the four defects stayed hidden (`shared_list` owner and role check, `table_connector` owner and role check). Planted together, one pair per door, both pairs turned the suite red. A single layer cannot be tested from outside; that is the reason for the second layer.

**Not covered.** A cross-owner read of the day view or the decision inbox (not built as separate data). Erasing a customer of another owner: the erase request carries no owner yet, so there is nothing to refuse. The program of INC-4R (`reeve-app`) is not in this suite.

## Repeated events: T-VF-941

File: `crates/reeve-control/tests/inc4_replay_suite.rs` (2 tests). The first draft came from Worker 7 and had never been compiled; Worker 2 made it run, and changed three things that a first run showed were wrong in the draft: a restart now comes back the way `reeve` does (saved work and the books of customers and orders return, the gate's memory does not), a question is measured by the answers made for it (the routing receipt is written for every message looked at), and the question uses words the shop's memory matches.

**What it checks.** A lead, an order, a booking form, a customer question and a sale each come again: at once, between other events, after an hour and after a restart, five times. Each must leave exactly one record and, where a message is due, exactly one message to the customer (a lead and a sale cause none by themselves). The receipts must still add up and hold no name. A planted shop that gives the repeat a new id, and one that forgets its records, must be caught for every kind (a question that comes again under a new id is still told from its words, so the new id alone does not double it).

**What a defect in the real code does to it.**

| Planted (real code) | Result |
|---|---|
| a repeated lead event is captured again (`customer_record`, `rp-02`) | suite red |
| a form entry that was handled is handled again (`form_booking`, `rp-04`, `form-02`) | suite red |
| a sale that was counted is counted again (`stock_rules`, `rp-05`, `dup-06`) | suite red |
| a repeated order event is captured again, both guards of the order path off together (`order_record` and `order_receive`) | suite red |
| the same, one guard only (`rp-01`) | not seen: the other guard stops the repeat, so nobody sees a difference |
| the outbox never finds that a message was queued before, from the receipts (`outbox`, `rp-06`) | suite red: a question, an order confirmation or a booking confirmation comes again after a restart |
| a repeated question is asked again (`owner_question`, `rp-03`), or the gate, the outbox key, the open-card check or the confirmation book alone | not seen: the receipt mark above still stops the repeat, so nobody sees a difference |

So the suite is proven sensitive for leads, bookings, sales, orders and, through the receipt mark of the outbox, customer questions and every confirmation. A defect in only one of several guards on a path is not seen by anybody, and the suite is right to say nothing; that is why the order path was planted in both of its guards at once.
