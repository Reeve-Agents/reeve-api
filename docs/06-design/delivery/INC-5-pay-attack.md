# INC-5 attack on the second computation of the pay (T-VF-973)

Row: T-VF-973 (F-VF-01, BR-030). The pay of a month is worked twice, by two programs written apart: the first is `crates/reeve-control/src/pay_sheet.rs` with the month in `crates/reeve-app/src/pay.rs`, the second is `crates/reeve-control/src/pay_check.rs` with `crates/reeve-app/src/pay_second.rs`. A draft whose two differ is held and takes no yes. This note says what the second really is, what was planted in both, which roads to a yes were tried on a held draft, what a third computation in Python found, and what is open. None of it changes a figure of a pay: no finding moves a rupiah of a pay that a person gets.

## Is it really a second one?

| What | Shared? | Where |
|---|---|---|
| Code of the arithmetic (rounding, kinds, limits, order of advances) | No: written twice, with their own constants (`MAX_AMOUNT`, `LARGEST`, 60 people, 3 to 120 characters) | `pay_sheet.rs:15`, `pay_check.rs:13` |
| What was typed and what was given | Yes: both read the same saved lines, modes, advances and the same pay list | `pay.rs:392`, `pay_second.rs:71` |
| What an earlier month took off | Yes: both read `advance_taken`, which the first computation wrote at the yes | `pay.rs:1424`, `pay_second.rs:46` |
| The rule of what is still open (a later yes reserves) | The same rule written twice, in a different shape | `pay.rs:291`, `pay_second.rs:39` |
| The people of the month | Yes: both go through the rows of the pay list, one at a time | `pay.rs:391`, `pay_second.rs:63` |
| The days of the month | Almost: the limit on days is the second's own table; the last day of the month for the advances is `schedule::days_in_month` in both | `pay_check.rs:93`, `pay_second.rs:30` |
| The words of the reason | The same two steps in both (spaces made single, characters counted) | `pay_sheet.rs:115`, `pay_check.rs:140` |
| The shown text | The second reads the digits of what the first shows, line by line | `pay_second.rs:107` |
| Not compared at all | `advance_clipped`, the sentence "of Rp600,000, the pay is used up", names, and what is open before the lines | `pay_second.rs:123` |

(Since then the draft says who was in the last month with a yes and is missing now, and who is new: `who_changed`.) What both would get wrong together is therefore what is typed or stored wrongly, a person missing from the list, an advance reserved by the wrong rule, and a rule of the plan that was read the same wrong way twice. The hold sees none of these; only a test with a number or a third computation does (planted `f15`, a person left out, is caught by the numbers and not by the hold).

## What was planted

One piece of text at a time in the code of the pay, the pay tests of both crates run, the file put back (`python3 scripts/dev/plant-defects.py f s` with `SPECS=docs/06-design/delivery/INC-5-pay-planted-defects.jsonl`; about 15 minutes). **30 planted: 18 in the first computation and 12 in the second. The tests that existed before this attack caught 29; one survived (`s10`); the new random months close it. No planted fault was committed.**

| Planted in the first computation | Id |
|---|---|
| half a rupiah rounded down | f01 |
| an advance taken without the limit of what was earned | f02 |
| cuts above the pay no longer refused | f03 |
| a cut that adds; a correction with the wrong sign | f04, f05 |
| whole days for halves | f06 |
| the advance counted twice; the advance left open forgets what was taken | f07, f08 |
| a day more than the month has; a reason of two characters | f09, f10 |
| advances of the next month counted as open; what an earlier month took not taken from it | f11, f12 |
| the total of extra adds the base; the total of the pay adds the base | f13, f18 |
| a line that says the typed amount; a sentence that says "used up" when it is not | f14, f17 |
| the second person of the list left out; the hash without the pay of a person | f15, f16 |

| Planted in the second computation | Id |
|---|---|
| half a rupiah rounded down; whole days for halves | s01, s07 |
| a cut that adds; a correction with the wrong sign | s02, s03 |
| the advance not limited; cuts above the pay not refused | s04, s05 |
| the advance counted twice; the advance left open forgets what was taken | s06, s12 |
| the first advance line not taken first; a day more than the month has | s08, s09 |
| an advance of the last day of the month not counted | s10 (the one the old tests missed) |
| the sign of a shown cut read the wrong way | s11 |

## The hold, by every road

`crates/reeve-app/tests/pay_hold.rs`. The two computations are made to differ without changing the program: Dewi has a line of a kind that a program of another time left in the state. The first computation leaves it out without a word, the second says "no figure". Then, with a draft that is held:

- the hash of the look before the fault, the hash of now, the hash from the screen in the other language, an empty hash, no code and a wrong code: never a yes;
- a start again between the look and the yes, and a change of the pay list between (a new person): the new hash is held too and the old one is "changed";
- the slip: the person with the problem gets none ("No slip yet"), the others say it is a draft;
- no receipt of a yes is written, and nobody can be marked as paid;
- the yes taken back, the fault put in, the old hash and the new hash: held; the line taken away: the new hash takes the yes once;
- a fault that comes after the yes does not move the month or its slip.

## Months that were said yes to

Two months (March with a clipped advance, April that takes what is left open) open with the same hash after a start again, after a pay list that moved, and after a restore from a copy; the two hashes are frozen in the test. A month of a program that kept no copy opens the same only when no later month took advances (the finding below). The case before the lines said what was taken off stays in `pay_kept.rs`.

## Random months against a third computation

`scripts/checks/pay-second.py` is written from the rules of the plan and shares nothing with the program. It plays 250 histories of an owner (a pay list of 2 to 6 people, one of 60 in every fiftieth; advances; modes and lines, also wrong ones; the yes in order and not; the yes taken back; paid marks; a changed pay list; a start again) and says after every step what the program must answer and, at 6,000 checks (the 3,000 months of 250 histories, each one at the end), every figure of the month. `crates/reeve-app/tests/pay_random.rs` plays the same steps on the real program: **0 differences**. It takes about 30 seconds; `REEVE_PAY_HISTORIES=5` plays the first five only.

## Findings

**All repaired on 2026-12-26 (Worker 7); each test below runs.** (1) and (2): a month without a copy is worked out as it was at its yes: what was said yes to, or written down, afterwards is not in it, in both computations. (3): the open advances are in the hash of a draft; a month that was said yes to with the older hash still opens. That older hash does not prove what was open of the advances, so such a month says "What was open of the advances at that time was not kept" and shows no figure for it. (4): a reason needs 3 characters that can be seen (`crates/reeve-control/src/seen.rs`, the one piece that both computations share). The second computation now also compares `advance_clipped` and the sentence beside an advance line. Below is what was found.

None of these changes the pay of a person. Each has a test that is ignored until it is fixed; the fix goes to the builder.

1. **A month of an older program that kept no copy shows other open advances** when a later month took some (`pay_hold::two_months_of_an_older_program_without_a_kept_copy_open_the_same`). The month is worked out again when the program starts and April's yes is counted against it: Dewi had Rp400,000 open and Rp100,000 left, and it now says Rp300,000 and Rp0. The pay and the hash do not move; the wrong numbers are kept from then on. Fix: keep an older month with what was open when it was said yes to (the months before it, and not the later ones).
2. **The same, with a clipped advance, turns the month into a fault** (`pay_hold::a_clipped_advance_of_an_older_program_does_not_turn_the_month_into_a_fault`). Rina asked for Rp600,000 and the pay carried Rp400,000; after April's yes the March line is "more than is open": no pay and no slip for Rina, and the owner is told March no longer matches. The hash is the same only because the pay is Rp0 either way.
3. **The hash of a draft does not hold the open advances** (`pay_hold::an_advance_given_between_the_look_and_the_yes_changes_the_hash`). An advance given in another window after the look changes what the page says, not the hash: the yes keeps numbers the owner never saw. The pay does not move.
4. **A reason of invisible characters is a reason** (`pay_hold::a_reason_that_cannot_be_seen_is_not_a_reason`). Three zero-width spaces are three characters, in both computations; the slip shows nothing. A control character differs even between Rust and Python (`str.split` knows it as a space, `split_whitespace` does not).
5. **Not compared by the second computation:** `advance_clipped` and the sentence beside a line ("of Rp600,000, the pay is used up"). A wrong sentence is not held: `f17` was caught by a test of the text, not by the hold (`f14`, a wrong amount on a line, is held).

## Not covered

- Only months from 2000 to 2100 and 60 people (the limits of the program); amounts up to Rp100,000,000,000.
- The third computation is written by the same worker as the tests: a rule of the plan that was read wrongly there and in the program would pass. The rules were taken from `INC-5-plan.md`, and where the program and the plan disagreed the test says so.
- The planted faults are one at a time; two faults that hide each other were not tried.
