# apps/owner

Checked against code: 2026-12-25.

## Purpose
The owner's screens and the app around them. The screens are served by the program of `crates/reeve-app`; the Tauri 2 app (`T-PL-961`, `T-UX-906`, `KEP-19`) runs that program inside itself and shows them, so the owner double-clicks Reeve and is in. English and Indonesian.

## Business rules
- [BR-031: Automation executes only the approved workflow](../01-business/business-rules.md) (held by the program, not by the app)

## Code location
- Screens: `apps/owner/app/` (built into the program by `crates/reeve-app/src/screens.rs`)
- On a phone or a narrow window (40em and less) the bar shows Today, Decisions, Chat, People and More; Bills, Lists, Page, Safe copy and Receipts are behind More. A decision card keeps the question, the facts, the text, the code and the buttons together; the rest comes after them, and how it was checked waits under Explain first. The offer to run by itself keeps what changes, what stays and how to take it back before the buttons; only the owner's history waits under Explain first. A card that comes a second time says "Asked again" and why; a message that was not sent stands under Needs attention on the day; neither is drawn like an error. The red box is only for something that was refused or cannot be done now.
- Start page and small windows of the app: `apps/owner/start/`
- App shell: `apps/owner/src-tauri/src/lib.rs`, `apps/owner/src-tauri/src/desk.rs`, `apps/owner/src-tauri/src/bar.rs` (icon and quit)
- Program start shared with the `reeve` command: `crates/reeve-app/src/start.rs`

## In and out
```mermaid
flowchart LR
  OWNER[Owner] --> WINDOW[App window]
  WINDOW -->|first start only, app call| SHELL[src-tauri]
  SHELL --> PROGRAM[reeve-app in the same process]
  WINDOW -->|127.0.0.1 with the key| PROGRAM
  PROGRAM --> FOLDER[Reeve or Reeve-practice folder]
```

## Data
The program keeps everything in the chosen folder. The app keeps the first-start answer, and the language if one was pressed there, in its settings folder (`first-start.json`) and, on a Mac, a lock and a socket so only one app runs. The window keeps nothing on disk (`incognito`), the key least of all. No service worker or PWA manifest.

The language, in this order: what the owner pressed, the business's saved language, the computer's (Indonesian or else English). A press on the start window reaches the screens behind the `#` of the address, also in a later run while there is no business yet. A press on the switch inside the screens is kept by the program with the business (`POST /language`, `chosen_language` in the status), so it is still there after the window is closed and on a new port. It changes the screens only: what goes to customers keeps the business's language.

One press counts once (T-VF-975). The screens call the program in one place (`call` in `app.js`): a change gets the id of its press there, and when the answer is lost it is sent again with the same id, three times in about four seconds. The same amount for the same thing within ten minutes (a part on a promise, a part of a bill, an advance, a typed line) is asked about under the button (`refusal` in `ui.js`): only "Yes, other money" adds it.

Under the empty box stand sentences that are known to work (`GET /ready`, `crates/reeve-app/src/ready.rs`); a press only fills the box. A second wish in one sentence is kept in `GET /tell` as `rest` until the owner says something else. A list that a wish needs and that was empty stays on that screen, row after row, until the owner goes on. A sum or a phone number is never broken over two lines (`.figure`, `ui.js`).

A refusal loses nothing that was typed (an owner code is still emptied). The program names the box at fault (`error.field`), the screen puts the cursor in it, marks it and has the reason read with it (`atFault` and `markRefused`, `ui.js`; a screen's own refusals do the same). When the answer to a wish offers "Use my guess", the guess is in `guess` of the answer and one press sends it as if the owner had typed it, so it still ends at the card with the yes. Words the same in both languages are listed in `SAME_IN_BOTH` (`words.js`); the walk fails on any other word of the other language.

Many people can come in one paste (`POST /people-lines`, `bulk.rs`; one line is read in `pasted_line.rs`). `add: false` only reads and says per line what would happen; `add: true` writes every good line in one save. The text is data: a line is read by the place of its three things, never by what it says. An amount that can be two numbers is asked about (`chosen`). A phone number and an email may stand after the amount; their form is checked (`address.rs`) and they are kept in the state only. Permission is written by the owner only (`contact.rs`, `POST /people-agreed` for many at once); an address that would change is first shown old and new (`PersonDone.check`), and a receipt names the person by code. On the screens: `consent.js` (one question, how), the people list, **Add several** (asked once for the paste) and the cards (`Decision.reach`). Sending (`leaving.rs`, `reach.rs`): nothing that Reeve starts leaves without a permission; the owner's own answer and an answer to somebody who wrote still go. One number or email on two entries is one person for STOP, also after a change. The first message to a new address says who writes and how to stop, and that run asks. A card counts and promises only those who can get it (`reach.rs`, `Reach.gets`): with nobody, there is no yes, only **Not today** and the way to write the permission down. What cannot go ends at once and the day says why. On the screen this is **Add several** (`apps/owner/app/several.js`), in People and where Reeve asks who it is for; what was shown is what gets added.

Reeve is locked at every start and after a while without a press (`KEP-34`, `crates/reeve-app/src/lock.rs`; screens in `lock.js`). The program refuses every call then, so the page forgets all it had read and shows only `GET /lock`. What the owner was typing stays in the memory of the window (`typedIn`, `putBack`), never in the storage of the browser.

Closing the window does not end the program (`T-PL-968`, `KEP-36`, `src-tauri/src/bar.rs`; what it may say comes from `crates/reeve-app/src/outside.rs`):

- The web page is ended, not hidden, and the program is locked. The Dock icon goes, an icon in the menu bar stays, with a number when something waits. Its menu: "2 things wait for you.", Open, Pause everything, Quit. It never says a name or an amount, because anybody can read it, also while Reeve is locked. Going on after a pause needs the window and the code.
- The first time, a small window says so once (`goes-on-read` in the settings folder remembers it). Before the first start is done there is nothing to keep at work, so closing the window ends the program.
- Quit and Cmd-Q ask first, in a small window: how many automations stand still, when the next one was to run, and how many messages on their way wait. With nothing approved, or everything paused, Reeve ends at once.
- Shutting down, logging out and Quit in the menu of the Dock icon do not ask: the system ends Reeve directly, and only the step in hand is finished. That is why the question is a window and not a dialog that holds the program.
- A run that did not happen on its day is said on the day, with its reason (off, or paused by the owner), and asked about for seven days, as long as its date has not passed. It never goes by itself (`tell_missed`, `still_worth_asking` in `core.rs`).

On the morning of a run about money that goes by itself, a card asks who has paid (`T-WF-962`, `crates/reeve-app/src/who_paid.rs`), with one press for each person (`Decision.unpaid`, answer `paid`). It stands before every other card, because it is only open until the run. A card that asks to send reminders has the same press beside each person.

The safe copy (`backup.js`, `GET` and `POST /backup`): the folder, the recovery code, when the last copy worked, the monthly check and the one line on the day. The recovery code is held in memory while it is on the screen, never in the browser's storage, and is gone once the owner says it is written down. A forgotten owner code is made new with the recovery code, on the locked window (`lock.js`, `POST /recover`). A copy is put back with `reeve restore` (T-PL-965), not from a screen; the Reeve that comes out of it shows the card on the day (`restore.js`, `GET` and `POST /restore`), and holds everything until it is answered with the owner code.

The supplier bills (`bills.js`, `GET /bills`, `POST /bills/read`, `POST /bills`): the owner pastes a bill, sees each line, the checks and what Reeve asks, corrects one field or answers, and adds it. A check that holds is added only with the press that says it was read; lines Reeve could not read stay in sight. The week (`GET /bills/week`) has the yes with the owner code and a limit that only warns; a bill is written down as paid in parts, with ten minutes to take it back; the day shows a card when bills are due. The screen says on every visit that Reeve pays nothing.

Money that has not come in (`T-PL-750`, `crates/reeve-app/src/promises.rs`, `GET` and `POST /promises`, `POST /promises/{id}`): who owes what and since when, for one job, trip, order or month of rent, with the parts that came. The owner writes all of it; a part can be taken back for ten minutes. Disputed and given up have their own words. Somebody who owes only such a thing is on the people list without a monthly amount and gets no monthly reminder. Many at once come from one paste (`promise_lines.rs`, `POST /promise-lines`): a name, what it is for, an amount and a day in each line, with commas, cells, a dash, a colon or only spaces between them (`promise_reader.rs`). A name whose end is not sure, an amount with two readings, a day that is missing or can be several, a name two people have and a thing that may be there already are asked. An amount counts only when it stands alone: with a number, "x", "@", "%", "per" or a word that changes a sum beside it (`reeve_control::amounts_in_text`), the owner says how much it is in all, and a line that says it is paid is added only after "not paid yet". Once a day, as long as something is due, Reeve asks "has any of this come in?" (`came_in.rs`, `POST /came-in`); until the owner has answered on that day, no text may be prepared for anybody.

The screen "Not in yet" (`promises.js`, `#promises`): one short entry for each person, the most overdue first, with what is not due, disputed, paid and let go apart; the question of the day (ticked people, or "not yet" as a press of its own, or a part first) and ten minutes to take money back; what was written can be changed (the person, the kind, what for, the amount, the day; money that came in stays, an amount at or below it is refused, another person only while nothing came in, and a text prepared about it is closed because the list changed); one text for one person to change, copy or open, then "did you send it?"; one more or a whole paste, where every line that is not sure is asked; and what came in within 14 days after a text beside the sentence that says what it does not prove. To copy the text is the same press as to open it, so it is asked first if the text is still right. Every refusal is in the core's words. Walked by the `not-in-yet` scenario.

Messages by hand (`hand.js`, `GET /hand`, `POST /hand/{id}/open`, `/answer`, `/came-in`; `reeve --by-hand`): each prepared message with its exact text and one press that opens WhatsApp, or the reason there is no button; then "Did you send it?", a second yes before it is opened again, "has it come in?" and what is still open. The link is used once and is not kept in the page or its storage. In the app's own window, which has no tabs, the page is asked to go to the link and the window hands it to the computer's browser instead (`for_whatsapp` in `apps/owner/src-tauri/src/lib.rs`). The Android app does not open it yet. Walked by the `by-hand` scenario. On this channel the cards, the yes and the day say that messages get ready for the owner to send, never that they go out (checked over every sentence in `tests/hand.rs`).

The pay of a month (`pay.js`, `GET /pay/{month}` and the pay routes): each person's base, what was added or taken off with its reason, money given before pay, the two sums, the yes with the owner code, "I paid this" for each person, the slip to read and copy, a correction that goes into a later month only on the owner's press, and, for an approved month with nobody paid, taking the yes back with the code. It says on every visit that Reeve pays nothing and checks no law. A draft says in one line who was in the last month with a yes and is not in this one, and who is new (`who_changed`): neither computation can see that somebody was forgotten. It holds nothing back. A slip is held in memory while it is on the screen. There is no count of clean runs: INC-5 has none (the plan). Walked by the `pay` scenario.

The desk (`desk.js`, `GET /desk`, T-UX-751) is where Reeve opens: at most three things in the program's order (the screen does not sort), each with the way to the screen where it is decided (a screen this program does not have gets no button), "N more can wait" leading to the day, when Reeve looked last, the first line after days off, what came in after texts, one calm line when nothing waits, and, while nothing runs yet, the one box under the things. While there is no person, no bill, no automation and nothing owed, the desk shows the ways to start instead: the program sends them in the owner's words (`starts` and `first` on `GET /desk`), a press opens that screen with its box open and focused, and nothing is filled in or saved. After the first thing exists they stay behind "What else can Reeve help with?". In practice the first desk says what practice means. A start is added in `desk.rs` only when its part is built. The navigation shows Desk, Today, Decisions, Not in yet and More; the other screens are behind More on every window size, money first and settings last. The words are one list (`docs/06-design/delivery/ux/words.md`); where a person was erased, "Erased person" stands for the name; a refusal outside the window is brought into it. The `keyboard` scenario walks every empty screen and writes one thing and its money with the keyboard only. For somebody who cannot see (`ui.js`): short button words are read with what stands above them, messages and refusals are read out once from one box that stays (`#alert`), and the walk checks every screen it pictures (`scripts/e2e/a11y.mjs`); the `examples` scenario takes the list of screens from the program, so a new one is checked too. Walked by the examples and the `by-hand` scenario.

The text about it (`T-CT-750`, `promise_text.rs`, `POST /promise-text`): after today's answer, one text for one person with everything that is due. Every amount in it, in any way of writing ("900rb", "dua juta", "2 x 750rb"), is checked against the list by the same reader as the pasted lines; a bare number that can be an account or an order is asked about once and kept nowhere. The channel by hand (`hand.rs`) gets the text; the owner opens and sends it. What the person says is wrong is left out, and the owner reads that before the button. At the press the list is looked at again, and a person rests three days after a text, with everybody who has the same number or email (`Core::resting`; BR-032, BR-033).

What came in after a text (`T-DP-751`, `came_after.rs`, `GET /came-after`): the sum within 14 days after a text the owner says was sent. It says "after" and nothing about the reason.

What things cost (`T-DP-756`, `things.rs`, `GET /things`, `POST /things/{id}`; the rule is in `reeve-control`, `book/costs.rs`): every thing in the files that were read, what sells most first, and at most ten questions for each file. One call says one thing: a cost with its first day (today or before), "no cost of its own", "I do not know" (asked again after 30 days), "the same thing as that one", a name that is a thing of its own again, or a cost that is taken away. Rp0 is asked about once more. A price on a supplier bill with the same words is offered with its bill and unit, and goes in only by a press. The same words in another place are said to be alike and never joined. While a file of the book cannot be read there are no figures, and the refusal names the file. The name of a thing can hold the name of a customer: no receipt has it (only a code made with the key of this Reeve), and an erase cleans it in the state.

Ads (`T-DP-757`, `ads.rs`, `GET /ads`, `POST /ads/{place}`; the rule is in `reeve-control`, `book/ads.rs`): for every place and month with a sale, what is known of the ads, and at most ten questions, the newest month first. The answer is an amount for all of it (what the payout took included), "no ads", or "I do not know"; a press takes it back. Until every day of the month is told, every figure of it is "before ads", also when the payout shows a top-up. What tells an owner to keep, raise or stop something takes a `Spent`, which only this rule makes, so a figure before ads does not compile there.

What is left (`T-DP-758`, `earned.rs`, `GET /earned`, `GET /earned/{YYYY-MM}`, `GET /earned/{YYYY-MM}/{id}`; the rule is in `reeve-control`, `book/earned.rs`): for each month and thing what was sold, what is left, and for one piece, with its mark (sure, can still change, not known) and "before ads" beside it. An unknown figure is `null` with the words "not known yet"; a loss is written with the word. The notes say why: a cost that is not said, pieces or names that no file gives, a payout that does not add up, money that is not paid out yet, a refund that came after the payout and changed an old month. The third route gives every line behind a figure, with file and cell, or the rule by its name (`cost`, `spread`, `share`, `payout_check`, `payout_total`); at most 200 for each part, and what is not listed as one sum, so the parts still add up. It is not a tax figure, and says so.

The desk (`T-UX-751`, `desk.rs`, `GET /desk`): at most three things that need the owner, always in the same order (money, "did you send it?", what ends today with the earliest first, what ends later, what may be wrong, a proposal), a number for the rest, when Reeve looked last, and what came in after texts. Money and "did you send it?" are one line each, however many there are, and what ends today always has a place; when more of it is behind the number, the number says so and not "can wait". A text that was opened and not answered leaves the desk after three days and stays "not known" on its list. After two days off its first line says so. The screen is `desk.js`.

Rent on the same list (`T-PL-751`, `month_due.rs`): each monthly due date of the people list is a line of its own beside the other things of that person, from the first day of its month until it is paid. It follows the people list until something happens with it, and paid on one list is paid on the other. An approved reminder and a text by hand never go to one person about it together: a part, a named day, a dispute or a text of the last three days holds the reminder back, and a reminder that asks, waits or went holds the text back and the line says so. The month page counts each part once.

## Config
No secrets and no environment settings. `REEVE_TIMING=1` prints the moment a page has loaded, for measuring the start time, and when the program was held for more than three seconds. A program built for development reads `REEVE_WALK_CLOCK` (a file with the seconds its clock is ahead), for the browser walks; a release build does not.

## Tests
- `apps/owner/test/app-*.test.ts` (screens and start page)
- `crates/reeve-app/tests/pl961_start.rs` (loop, second start, kill, folder that cannot be written)
- `crates/reeve-app/tests/who_paid.rs` (the question before a run by itself)
- `crates/reeve-app/tests/promises.rs` (money that has not come in, with the figures of the INC-10 story)
- `crates/reeve-app/tests/came_in.rs` (no text before the owner has said what came in)
- `crates/reeve-app/tests/promise_text.rs` (one text for one person, held when the list changed, two weeks of the story)
- `crates/reeve-app/tests/came_after.rs` (the sum after texts against a second computation, `scripts/checks/came-after.py`)
- `crates/reeve-app/tests/desk.rs` (the order of the desk, three and "1 more", two days off)
- `crates/reeve-app/tests/window_closed.rs` (what the icon says, what stands still, missed runs)
- `cargo test --offline` in `apps/owner/src-tauri` (choice, folders, second app, what the window may show). CI does not run it.

## Known failures
- The app is built for this Mac only: not signed for other computers.
- VoiceOver cannot open the menu of the icon (the library opens it for a mouse press only). Opening Reeve again from Applications brings the window, and Quit is in the menu at the top.
- The Android package has not been tried on a phone. A release build may read `127.0.0.1` without https and nothing else (`src-tauri/android/release`, added by `build.rs`). To check a built package: `aapt2 dump xmltree --file AndroidManifest.xml <apk>` names `networkSecurityConfig`.
- Excluded from the root Cargo workspace (`Cargo.toml`) so Linux CI runs without `webkit2gtk` system packages.

## Status
`T-PL-961` in `AUDIT`. How to try it: [try Reeve](../runbooks/try-reeve.md).

## History
- 2026-12-21: daily view renderer and Tauri 2 shell (`T-UX-906`).
- 2026-12-24: the app runs the real program (`T-PL-961`).
- 2026-12-25: the window locks (`T-UX-963`).
- 2026-12-25: Reeve goes on when its window is closed (`T-PL-968`).
