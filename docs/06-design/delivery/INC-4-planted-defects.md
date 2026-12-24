# INC-4 planted defects (T-VF-944)

Row: T-VF-944 (F-VF-01, F-DP-04, F-DP-05, F-DP-09). One defect at a time was planted in the code that INC-4 built, the tests were run, and the file was put back. A defect that no test turns red is a gap, and a gap fails the audit.

**Result: 239 defects planted, 231 caught, 8 equivalent (no change anyone can see), 0 gaps left.** The first run left 21 defects alive. Each got a test (21 new tests in all); the defect then turned that test red. Three planted texts did not compile or were badly made (`files-15`, `sheet-17`, `take-08`) and were written again; the table counts the rewritten ones.

## How it was done

- Each defect replaces one piece of text in one source file, and the tests of that crate are run. The planted code is never committed.
- Everything that decides is in `docs/06-design/delivery/INC-4-planted-defects.jsonl`, one defect per line: what it breaks, the file, the old and new text, which test group runs it, and which test turned red.
- Run all of it: `python3 scripts/dev/plant-defects.py` (about 1 hour with nothing else building). One area: `python3 scripts/dev/plant-defects.py slot- files-`. It exits with 1 when a defect that must be caught survives. The two test groups are `reeve-control` (one program, `tests/all.rs`) and `reeve-verify`.
- Only code that this worker did not write was planted. The rows below were written by this worker and are not planted here.

## What was planted

| Area | Row | Planted | Caught first time | Closed by a new test | Equivalent |
|---|---|---|---|---|---|
| Files and storage (`files_boundary`) | T-CN-942 | 18 | 17 | 1 | 0 |
| Booking time (`booking_slot`) | T-CN-940 | 15 | 7 | 8 | 0 |
| Take a booking (`booking_take`) | T-CN-945 | 8 | 6 | 1 | 1 |
| Change or cancel (`booking_change`) | T-CN-946 | 9 | 7 | 2 | 0 |
| Calendar (`calendar_boundary`) | T-CN-944 | 9 | 7 | 1 | 1 |
| Mock form (`form_booking`) | T-CN-950 | 6 | 5 | 1 | 0 |
| Sheet and document (`sheet_connector`) | T-CN-941, T-CN-948 | 19 | 17 | 1 | 1 |
| Hidden instructions in text (`sanitize`) | T-VF-940 | 7 | 6 | 1 | 0 |
| Draft and quote checks (`validator`, `quote`) | T-VF-943 | 11 | 11 | 0 | 0 |
| Names in text (`pseudonym`) | T-VF-943 | 4 | 4 | 0 | 0 |
| Repeated events and sales (`inbound_gate`, `stock_rules`) | T-VF-941 | 8 | 7 | 0 | 1 |
| Scope proof, roles, owner lists (`workflow_scope`, `role`, `list_view`, `stock_rules`) | T-VF-942 | 10 | 8 | 2 | 0 |
| Erase a customer (`erasure`) | T-DP-945 | 12 | 9 | 3 | 0 |
| Parts that hold customer data (`erasure_holders`) | T-DP-945 | 7 | 6 | 0 | 1 |
| Permission suite `inc4_permission_suite` (customers, orders, memory, files, scope) | T-VF-942 | 14 | 14 | 0 | 0 |
| Repeat-event suite `inc4_replay_suite` (lead, order, booking, question, sale) | T-VF-941 | 6 | 4 | 0 | 2 |
| The whole path in a browser (`reeve` program, `scripts/e2e/runnable-reeve.mjs`) | T-VF-950 | 10 | 9 | 0 | 1 |
| The walks in a browser: the three new kinds, the first run by itself (`walk-kinds`, `walk-runs`) | T-VF-952, T-VF-954 | 7 | 7 | 0 | 0 |

The four suites T-VF-940 to T-VF-943 are not on `main` yet. Until they are, the area rows above plant in the code each suite will check. When a suite lands, run its tests against the defects of its area; every defect of the area must turn it red, or the suite has a gap.

## Gaps found, and the test that closes each

| Defect | The test that now turns red |
|---|---|
| A time that has passed is booked when asked for directly (`slot-03`) | `inc4_planted_defects::a_time_that_has_passed_cannot_be_booked` |
| A booking whose date is not the date of its time (`slot-06`) | `a_booking_whose_date_is_not_the_date_of_its_time_is_refused` |
| A booking is moved to a time that has passed (`slot-08`) | `a_booking_cannot_be_moved_to_a_time_that_has_passed` |
| Another room offered as a new time (`slot-09`) | `another_room_is_never_offered_as_a_new_time` |
| A past time listed as free (`slot-10`) | `free_times_never_include_one_that_has_passed` |
| A time with no length is valid (`slot-11`) | `a_time_with_no_length_is_refused` |
| After a restart, a time held in the receipts is offered as new (`slot-13`) | `after_a_restart_a_time_in_the_receipts_is_not_offered_as_a_new_time` |
| A booking that has started is cancelled (`slot-15`) | `a_booking_that_has_started_cannot_be_cancelled` |
| A refund is answered for a booking with no deposit (`change-06`) | `a_refund_cannot_be_answered_for_a_booking_that_had_no_deposit` |
| Staff set the free cancel time (`change-07`) | `staff_and_viewers_cannot_set_the_free_cancel_time_but_a_manager_can` |
| An event that ends after closing is created (`cal-09`) | `an_event_that_ends_a_little_after_closing_is_not_created` |
| A file is read when its receipt cannot be written (`files-18`) | `a_file_is_not_read_when_the_receipt_cannot_be_written` |
| A message of another step reaches the sheet (`sheet-09`) | `sheet_connector::a_proof_for_a_step_that_is_not_a_sheet_write_step_writes_nothing` |
| An event of another kind is read as a form (`form-06`) | `form_booking::an_event_of_another_kind_from_the_form_source_is_not_read_as_a_form` |
| A past time outside the hours is told as "outside the hours" (`take-01`) | `booking_take::a_time_that_has_passed_is_refused_as_passed_even_when_it_is_outside_the_hours` |
| A scope proof for one channel or one step covers another (`perm-02`, `perm-04`) | `a_scope_proof_covers_one_channel_one_message_one_person_and_one_step` |
| A hidden-instruction rule loses one of its words (`inj-02`) | `reeve-verify` `inc4_audit::every_word_of_every_hidden_instruction_rule_is_flagged_and_removed` |
| A part says it erased and still holds the data (`er-08`) | `erasure::a_part_that_still_holds_the_data_after_erasing_leaves_the_request_unfinished` |
| A part that got new data before the request ended is skipped (`er-10`) | `erasure::a_part_that_was_erased_and_got_new_data_before_the_request_ended_is_erased_again` |
| The erase card does not say that an open order makes it wait (`er-03b`) | `erasure::the_card_says_that_erasing_waits_for_an_open_order_or_booking` |

None of these was a defect in the shipped code: each was a check that no test used. The shipped code is unchanged.

## Equivalent defects (the planted text changes nothing anyone can see, or cannot be reached from where it is run)

| Defect | Why nobody can see it |
|---|---|
| `take-08b` the confirmation text is not checked again before it is queued | The text is built from a fixed template, so no input can fail the check |
| `cal-07` busy times are listed in reverse | They are sorted again afterwards |
| `sheet-06` the per-cell check of the old value is dropped | The check of the whole row comes first, so a row that passes it cannot fail the cell check |
| `dup-07` the in-memory list of counted sales is dropped | The receipt check next to it always agrees |
| `eh-07` the messages part does not count a waiting card as data | It cancels the card when it erases, so it cannot still hold one |
| `rp-01` a repeated order event is captured again (one guard of two) | The order book and `order_receive` both stop it; with both off the suite is red |
| `rp-03` a question that was asked is asked again | Masked by the outbox key, the answer desk and the routing receipt |
| `e2e-04` a run that already started starts again on every look | A browser cannot kill the program between the start receipt and the saved state; the core test `a_program_that_ends_between_any_two_writes_neither_repeats_nor_loses_a_message` catches it |

## Rows this worker wrote, so somebody else must plant in them

T-DP-944, T-DP-946, T-DP-948, T-DP-950, T-DP-951, T-DP-956 (the first version), T-CN-947, T-DC-941, T-RD-947, T-UX-941, T-CN-949 (`shared_list`), the repairs of T-DP-940, T-DP-941 and T-CN-943 (`customer_record`, `order_record`, `table_connector`), and T-AG-801, T-AG-804, T-AG-808 of INC-1a.

## Not covered

- The suites T-VF-940, T-VF-941, T-VF-942 and T-VF-943 are written and each turns red for the defects of its area (`INC-4-auditor-suites.md`). T-VF-943 (message validation) is written and turns red for the 22 defects of its area (`vp-`, `vd-`, `vl-`, `vn-`, `vq-`).
- `reeve-app` (the program of INC-4R): only the three ways pasted and second-wish words could reach a plan are planted (`ha-01` to `ha-03`). The screens in `apps/owner` are walked in a browser by `scripts/e2e/runnable-reeve.mjs` (`e2e-` list).
- Quote sending (`quote_send`, T-DP-947) and the form of a stock watch (`stock_watch`) were read, not planted.
- A defect inside a test helper is not planted: the tests are the checker.
