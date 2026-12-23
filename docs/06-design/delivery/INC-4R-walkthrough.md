# Runnable Reeve in a real browser window (T-VF-950)

The whole path of [INC-4R](INC-4R-plan.md), walked like an owner walks it, in Google Chrome with a new profile and a visible window: from an empty folder to a restart, in English and in Indonesian. One script, no installs: `scripts/e2e/runnable-reeve.mjs` (Node and the Chrome that is on the computer).

```
cargo build -p reeve-app --bin reeve
node scripts/e2e/runnable-reeve.mjs                      # every scenario, both languages, about 2 minutes
node scripts/e2e/runnable-reeve.mjs --lang id --only main
node scripts/e2e/runnable-reeve.mjs --headless           # no window (for a machine that has none)
```

Each scenario gets a new folder, the program in practice mode on a free port, and its own Chrome profile. The script presses real buttons with the mouse, types in the fields and judges by what the page shows and by what the program says to the page (the same calls the screens make). Every person, text and clock is invented and the chat is the practice chat. On a failure it prints the step, the words on the page, the open and answered decisions and the program's last lines, and saves a picture.

## What is walked

| Scenario | What the owner does, and what must hold |
|---|---|
| `examples` | `reeve --examples`: each screen shows what its frozen example file says, in both languages (the script was written against this first) |
| `main` | Empty start (only name and code, no menu). Too short a code and two different codes are refused in words. Start. One box. A wish in plain words. Who is it for: two people. The proposal says the day (three days before the next 1st) and 08:00 and names both people; nothing was sent. One approval card, nothing runs yet. A wrong owner code is refused and says 4 tries are left; the right one approves. The clock skips to the run: one card with both exact texts and the AI label, nothing sent. Yes: both messages wait ten minutes with a take-back button each. Program killed (`kill -9`) inside the ten minutes: the screen says it lost the program. Started again with a new key: both messages still wait, none went, the receipts add up. The time passes: each person has the message exactly once, also a day later. A customer writes a question: it lands in the inbox, the owner answers with the suggested words. The other customer writes STOP: shown, and nothing more goes to them. Killed and started again: everything is still there. A second copy on the same folder is refused in words and the first goes on |
| `crash-with-cards` | Killed with the approval card open, and again with the card of the run open: the same card (same id, same two texts), no second card, one yes, each message once, also after two more crashes |
| `leave-one-out` | Nobody ticked: told in words, card stays, nothing sent. One person left out: that person gets nothing, the other gets it once |
| `paid-and-take-back` | One message taken back in the ten minutes never goes, also not a day later. Marking a person as paid is shown and kept after a kill |
| `pause` | Paused, the run day and the day after pass: nothing asked, nothing sent. A wrong code does not end the pause; the right one does. The run that fell in the pause is told as missed ("Reeve was off or paused then"), not sent late |
| `no-answer` | 24 hours without an answer: the card ends, nothing is sent, nothing waits, and the ended card is in the answered list |
| `two-windows` | Two windows press yes on the same card at the same moment: two messages wait, not four, and each person gets one |

Each scenario runs in English and in Indonesian: 16 runs, 170 steps.

## Result (main, 24 December 2026)

All 170 steps passed in both languages, in about 2 minutes 20 seconds.

**Found by the first run, fixed:** the sentence "ingetin penghuni kos 3 hari sebelum bayar sewa ya" was answered "Reeve never moves money" in a new workspace. The reader let `ingatkan` and the English `remind` pass the money rule, but not the everyday `ingetin`, so `bayar` alone made it a money request. Fixed in #363 (three words, three test sentences); the script now uses that sentence.

**Seen, not a defect:** a new workspace opens in Indonesian until the owner picks English (the program says `language: id` before the first setup); the script presses the language button first.

## Planted defects: the script must fail

Ten defects were planted in the program (`e2e-01` to `e2e-10` in [`INC-4-planted-defects.jsonl`](INC-4-planted-defects.jsonl)); for each the program was built and the whole path walked in English. Run: `python3 scripts/dev/plant-defects.py e2e-`.

| Planted | Result |
|---|---|
| a card that waits for the owner is lost when the program is killed | the script fails (`crash-with-cards`) |
| a message in its ten minutes is lost when the program is killed | the script fails (`main`) |
| a message that was sent is sent again | the script fails |
| a customer who wrote STOP is written to | the script fails |
| any short code is taken as the owner code | the script fails |
| a person left out of the card gets the message | the script fails |
| a pause does not stop the runs | the script fails |
| a card nobody answered in 24 hours stays open | the script fails |
| a run of an earlier day is asked for late, not told as missed | the script fails |
| a run that already started starts again on every look | **not reachable from a browser**: it needs a kill between the start receipt and the saved state. It is caught by the core test `a_program_that_ends_between_any_two_writes_neither_repeats_nor_loses_a_message` (#348) |

9 of 10 turn the script red; the tenth is recorded as equivalent for the browser, with the test that holds it.

## Not covered

- **A day missed while the computer was off.** The practice clock only moves with the button and with real time; a real missed day needs hours. The same message is walked with a pause (`pause`), and the kill-at-every-write test of the core covers a missed run after a restart.
- **Phone, a real passkey, real messages, two owners on one computer:** not in this slice.
- **The window is Chrome only.** Safari and Firefox were not tried.
- **Stopping one automation and including a person added later** (their buttons exist): not walked.
