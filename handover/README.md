# Handover of the audits of Worker 7 (24 Dec 2026)

Never merge this branch. It only carries notes and drafts.

## #310, T-DP-956: branch `audit/inc4-replies` (commit 9fffd97, based on #309)
Code and tests are ready; 16 of 16 tests in `inbound_day.rs` passed on that base, and the three new ones failed on the old code.
Left: merge main, run the planted defects in `m6.py`, add the note in `row_956.json` to the row, full run, PR with `pr_replies.md`.
One product choice in it: each answer once a day per customer, instead of one reply a day.

## #300, T-DP-947 and #303, T-CN-950
`i_tests.py` adds the tests, `i_code.py` the fixes. **Neither has ever been compiled or run**, so the four findings come from reading:
1. A form above the source's limit waits in line and nothing takes it out; sent again it is dropped as a repeat.
2. After a restart customer names start at K01 again, so a STOP, a no or an erase request of an earlier person counts for a new one. This matters for T-DP-945 too.
3. A time the customer moved away from is dropped as a repeat.
4. A quote whose last moment is inside the ten minute undo is still sent.
Run `i_tests.py` first and see the tests fail. #316 and #319 changed `form_booking.rs` and `customer_record.rs` after these scripts were written, so an anchor may need a new text.
`m7.py` holds planted defects, `rows_g.json` the row notes, `pr_forms_quotes.md` the PR text (take out what a run does not prove).

## A message queued before a STOP
`g_edit.py tests`, then `g_edit.py code`. Never run. The message ends when its time comes with an `outbox_undone` receipt whose reason is `customer_stop:<alias>`; `contact_stop::stopped_messages` lists them for the owner, and the day page has a line for it. A START later does not bring it back.
I read every reader of `outbox_undone`: none takes it for an undo by the owner that lowers trust.

## T-VF-942 and T-VF-941
`inc4_permission_suite.rs` and `inc4_replay_suite.rs`: full drafts, never compiled. They go to `crates/reeve-control/tests/` and need a `{ name = "...", test = false },` line in `Cargo.toml`. The replay suite uses the public `FormBooking`. T-DP-945 is not covered by the permission suite.

`m*.py` lists are (name, module, text, replacement): replace the text once, run the test files in `B`, put it back.
