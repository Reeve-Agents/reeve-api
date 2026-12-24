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

## The three walks (T-VF-952, T-VF-954)

Three more scenarios walk what came after the first path, each in both languages and each in three windows: `--view desktop` (1100 px), `--view phone` (390 px) and `--view phone-big` (390 px with the text at double size: the root text size is set to 200%, which every size on the screens follows). `--pictures <folder>` keeps a picture of the whole screen at each key step as `<scenario>-<view>-<language>-<step>.png`; the pictures of the first run are kept outside the repository, in the shared `reeve-try/pictures` folder, as `walk-*`. A press is only made where the element under the pointer is the button asked for, and each picture is checked for a screen that is wider than the window (`--allow-layout` lets the walk pass with such a finding printed, so that every picture is still made).

```
node scripts/e2e/runnable-reeve.mjs --only walk-kinds,walk-runs,walk-answers --view phone-big --pictures /tmp/pictures
```

| Scenario | What the owner does, and what must hold |
|---|---|
| `walk-kinds` | Four wishes in plain words, each from the words to its approval with the owner code: a post each Monday (the proposal says it is for the page, no wrong code approves), a pay draft on the 25th (needs the pay list first; the proposal and the draft say the total), a stock notice (needs a limit; a row that is not low is not in it) and a reminder after the due day (needs the people). The clock goes on until each has made its card: the pay draft and the notice have no send button and are the same card after a kill; the post is put on the page only after a yes and its ten minutes, once, also across a kill inside them; somebody who paid the date that passed is left out of the reminder, which goes to the other person once. Then: the same shortage is not told twice, a new one is told once and goes when there is enough again. The receipts add up and hold no name and no amount |
| `walk-runs` | A rent reminder for three people. 19 approved runs count one by one on the screen and in the program (also after a kill), no offer at 19. The 20th makes one offer that asks for the code: no code and a wrong code do not say yes and say how many tries are left; the offer is still open after a kill. Yes with the code: the next run makes no card, waits its ten minutes (with a take-back button) and survives a kill inside them. An undo takes a message back and the asking comes back (count 0, level asks), also after a kill. Adding a person and including them needs the code and starts the count again. 20 more runs: the second offer; "Keep asking me" starts the count again; 20 more bring the next offer |
| `walk-answers` | The owner writes the opening hours as a fact, a customer asks, the owner answers in own words. The same question again from three customers: the answer from before is the first button, the count goes up to 19 and no offer is made. The 20th makes the offer for this kind (code needed). The next day the same question is answered by itself after ten minutes, also across a kill; another kind of question still asks. A changed fact brings a card at once, the answer that was on its way does not go, the question asks again, and after the owner looked, the new hours are used |

## Result of the walks (24 December 2026)

All steps pass in 18 runs (3 scenarios, 2 languages, 3 windows) when `--allow-layout` is on; one screen does not fit the 390 px window at double text (see below). In 144 pictures an owner can follow each step. Seven defects were planted for the walks (`w-01` to `w-07`) and all seven turn the walk red: `python3 scripts/dev/plant-defects.py w-`.

| Planted | Walk that fails |
|---|---|
| a post goes on the page without the owner's yes (two places: the plan and the scope check) | `walk-kinds` |
| the total of the pay draft leaves out the first row | `walk-kinds` |
| a shortage that was told is told again | `walk-kinds` |
| the offer is made at 19 clean runs | `walk-runs` |
| an undo does not start the count again | `walk-runs` |
| "keep asking me" does not start the count again | `walk-runs` |
| a message that goes by itself skips its ten minutes | `walk-runs` |

The first plant (`w-01`) lived: the plan and the scope check each stop a post that tries to go without a yes, so one planted defect is not seen. It is planted in both places together (`also` in the jsonl line), and then the walk fails.

**Found, not fixed here (screens and words belong to other workers):**

- At double text on a phone, the card that says an answer needs a look is 122 px wider than the window (the "old answer" box). The page then shrinks on a real phone.
- At double text, a figure in the pay draft is cut in the middle ("Rp2,500,00" and then "0").
- After the first row of the pay or stock list the screen jumps to the proposal, so the owner cannot add the second row there; the button "Look again" for a list can not be reached. More rows are added on the Lists screen under "More".
- The day shows "Ask me each time again" twice for the same automation once it runs by itself.
- A wish that names one item ("let me know when flour is running low") watches every row when the list was empty at that time: the notice then lists sugar too.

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
