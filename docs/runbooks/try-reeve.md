# Try Reeve on a Mac

For the owner or anyone who wants to see Reeve work. Nothing real is sent: every message stays in a practice chat inside Reeve.

## Build it and open it

Needs the Rust toolchain and the Tauri command (`cargo tauri`, version 2) that are already on the development Mac.

```sh
cd apps/owner/src-tauri
cargo tauri build --bundles app
open target/release/bundle/macos/Reeve.app
```

After the build, double-click `Reeve.app` in Finder. It needs no terminal, address or key. The app is not signed for other computers.

## A five minute walk

1. Choose **Try it with a practice clock**.
2. Type a business name and an owner code of six digits or more, twice. Press **Start Reeve**. Remember the code: from now on it also opens Reeve.
3. Under "What should Reeve do for you?" type `remind my tenants three days before the rent is due` and press **Tell Reeve**.
4. Add two people: a name (`Tenant A`, `Tenant B`), the day of the month their rent is due (pick a day more than three days from today) and the amount. Press **That is everyone, go on**. With many people, open **Add several** and paste one line each (name, day, amount).
5. Read the example message. Press **Yes, this is what I mean**, then **Open the approval**.
6. Type the owner code and press **Approve**.
7. Press **Next event** at the top. The clock jumps to the reminder time and a message waits for your yes.
8. Press **Send**. You have ten minutes to take it back; **Next event** jumps over them.
9. Open **Chat**, write something as the customer and press **Send as the customer**.
10. Open **Decisions**, choose an answer. Skip once more and read it in **Chat**.
11. Open **Receipts** to see every step. Close the window: everything is there the next time, once you have opened Reeve with your code.

## The lock

Reeve is locked each time it starts, and after 15 minutes without a press or a key. Type your owner code and press Enter. What you approved goes on while it is locked, and what you were typing is still there afterwards.

- **Lock it when you walk away:** **Lock now** at the bottom of **Today**.
- **Another time than 15 minutes:** **Lock**, behind **More** on a narrow window: 5, 15 or 60 minutes.
- **Five wrong codes:** wait five minutes. The window counts down.
- **The code is forgotten:** there is no way back yet. In practice, start the practice over (below).

## Where it keeps things

| Choice at the first start | Folder |
|---|---|
| Try it with a practice clock | `Reeve-practice` in your home folder |
| Start for my business | `Reeve` in your home folder |

- **Start the practice over:** quit Reeve and move `Reeve-practice` to the Trash.
- **Be asked the first question again:** quit Reeve and remove `~/Library/Application Support/app.reeve.owner/first-start.json`. No folder is removed.
- **"Reeve is already open with this folder":** another Reeve, or the `reeve` command, is using it. Close that one and press **Try again**.

## Without the app

`cargo run -p reeve-app --bin reeve -- --practice` starts the same program and prints an address for a browser (`docs/06-design/delivery/INC-4R-plan.md`).
