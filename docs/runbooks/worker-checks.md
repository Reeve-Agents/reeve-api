# Worker checks

How every worker and auditor builds, proves and hands over a task. In plain words: change little, prove the one thing that matters by running it, and leave no mess behind.

Hans asked for this on 2026-12-23. The habits are adapted, in our own words, from [pstack](https://github.com/backnotprop/pstack), a mirror of `cursor/plugins/pstack` (MIT licence, read at commit `8dc8b6a`). Nothing from it is installed or copied. When this page and `CLAUDE.md` disagree, `CLAUDE.md` wins.

## Before you write code

1. Read the backlog row, its auditor check and the code you will touch. Look for an existing part to reuse first.
2. Settle the data shape before the logic. A state that must never exist should not be possible to write down in the types.
3. Split the work into small steps that can each be checked. One PR per backlog row.

## While you build

| Habit | What it means here |
|---|---|
| Failing test first | For a defect, write the test, see it fail for the right reason, then fix. If a test is not practical, say why and what you ran instead |
| Fix the cause | Find the first wrong step, not the place where it showed. Then look for the same fault in other modules and list what you found |
| Safe to repeat | For every step that changes state, test it twice, and test it with a restart in between. What is in memory is gone; only the ledger and the outbox remember. `check_restarts` (`crates/reeve-control/tests/common/restart.rs`) runs your steps with a restart at every point and compares what people see; add your module to `restart_modules.txt` |
| Test what people can observe | A test must fail when the behaviour breaks and keep passing when only the inside changes. Pair "this never happens" with a case where it does happen |
| Smallest change | No extra options, layers or checks "for later". The checks that keep Reeve safe (consent, approval, scope, undo, receipts) are never the thing to cut |

## Before you say done

Write these three lines in the PR text:

- **Safe because:** the one fact the change depends on.
- **Proven by:** the test or command that runs the real code and would fail if that fact were wrong. If there is none, write "unproven".
- **Not covered:** what you did not test, and what is lost in a restart.

Then run the checks in [docs/README.md](../README.md#checks) and the tests of what you changed on the latest `main`, and wait for GitHub Actions on the final commit.

On the Mac every freshly built test program is scanned by the system before its first run (14 seconds on 2026-12-23, up to a minute while others build), so many small test programs mean mostly waiting. The test files of `reeve-control` and `reeve-app` therefore run in one program per crate, `tests/all.rs`. One file alone runs with `cargo test -p reeve-app --test all who_paid::`; where a backlog row says `--test who_paid`, read it like that. A new file joins `all` by itself and is listed nowhere, so two PRs cannot clash over a list, and `check` and `clippy` compile each file once. All files share one process, so a temporary folder needs the name of its file in its name (`own_folder` in `crates/reeve-app/tests/common/mod.rs` does that). The other crates still have one program per file. So push and open the PR as soon as the tests of the parts you touched pass. The full run is the "check" on GitHub. Merge only when it is green.

### Why a test run no longer heats the laptop

Until 24 December 2026 a full run of the `reeve-control` tests used all ten cores for about five minutes. The cause was not the compiler: the receipt chain is hashed and checked again on almost every step, and that code ran without optimisation. `Cargo.toml` now optimises the libraries and `reeve-receipts` in the dev profile. Overflow and debug checks stay on, and no test was removed. Measured on a ten-core laptop, warm unless it says cold:

| What | Before | After |
|---|---|---|
| All 1,291 tests of `reeve-control` | 290 s (other work was running) | 14 s |
| The 27 slowest of them | 59 s | 9 s |
| Whole workspace from a clean start, 2,009 tests | not measured cold | 102 s |

`scripts/dev/test-turn.sh` puts test programs into the same queue as the builds, across all worktrees of this Mac, at a lower priority. It needs nothing from you. `cargo run` is not held back. `REEVE_NO_TURN=1` switches it off.

The same script gives the tests a small disk in memory for their temporary files (`/Volumes/ReeveTests`, 256 MB at most, a full run used 5; made when needed, gone after a restart). The receipts are written to the disk with a real "stored" answer each time, and the tests spent most of their time waiting for that: ten tests took 13.2 s on the SSD and 0.5 s in memory (26 December 2026). The program itself is not changed and still waits for the real disk. `REEVE_TEST_SSD=1` runs the tests on the SSD. A test program that hangs is ended after 10 minutes, so that it cannot hold up the other worktrees.

After you take this change your next build is a full one. Run one `cargo clean` first, so that the old files do not stay on the disk.

### One heavy thing at a time on this Mac

Several projects use Rust on the same Mac, and Hans wants to work on it meanwhile (2026-12-26). So every build **and** every test run waits for its turn, in one queue for all projects. A first version let one build and one test run go together; that filled the processor.

| Step | Command |
|---|---|
| See who is building or testing now | `scripts/dev/rust-queue.sh --who` |
| Look for errors, after you collected your edits | `scripts/dev/rust-queue.sh check -p <crate>` |
| Run the tests of what you changed | `scripts/dev/rust-queue.sh test -p <crate> --test all <file>::`; several files: `--test all -- <file>:: <file>::` |
| Before the PR, once | `scripts/dev/rust-queue.sh clippy -p <crate> --all-targets` |
| Every test of the workspace | GitHub's "check" on your PR. Not on this Mac |

- No test is left out: "check" runs them all on every PR, and nothing is merged before it is green. The Mac only runs what you are working on.
- Three compiler jobs and three test threads. OpenBot, the browser and the screen already take about 30% of the ten cores, and everything together should stay near 60%.
- One cargo command of yours at a time, no background loops. In a run with planted faults, take the queue once per fault.
- The script takes the shared queue, then also waits for a build that did not use the queue, at most five minutes. A plain `cargo test` waits in the same queue for each test program.
- Never put `cargo run` or a server in the queue. Never stop the build of another project.
- `npm run check` also checks the cards of the places with one small Rust program (`scripts/checks/check-cards.mjs`). On a Mac it builds it, through this queue, only when something under `crates/reeve-connectors/` or `crates/reeve-receipts/` differs from `origin/main` (committed or not); otherwise it says "nothing changed, GitHub checks it". On GitHub it always builds. `npm run check:cards:test` tests both roads.

## Landing without blocking others

- Leave `docs/06-design/delivery/coverage.md` and `CHANGELOG.md` out of your PR. They change in every task, so they made every open PR conflict with every other one. Write one line that starts with "Changelog:" in the PR text; the orchestrator updates both files on `main` in batches.
- In a backlog, change only your own row.
- **Merge only with `scripts/dev/merge-pr.sh <number>`** (Hans's Mac; since 2026-12-26). Start it when the PR is open and let it run; not `gh pr merge`, not the button on GitHub. GitHub checks a PR with the `main` of that moment. Four times in one night two PRs were green alone and did not compile together.

| What the script does | What it means for you |
|---|---|
| Waits for a green "check" on the last commit | Nothing to watch |
| `main` has moved since your branch took it in, and either side touched Rust or the screens: it makes the merged tree in `../wt-merge`, compiles all crates through the queue and runs the tests of the screens. `main` moves again meanwhile: once more | "not merged: does not compile with main ...": merge `main` into your branch, repair, push, start it again |
| Squash-merges exactly that commit, one merge at a time on this Mac | A second one waits for its turn |
| Looks at the run on `main` until its Rust step is through | "MAIN IS RED": repairing it comes before new work; tell the orchestrator |

- It compiles and does not run the Rust tests again. When something landed that changes how a part behaves that your PR calls, merge `main` first and let "check" run again.
- For the tests of the screens it takes the packages of any worktree on this Mac that has exactly those of `package-lock.json` (npm's own list of what is installed says so). It installs nothing.
- `../wt-merge` belongs to the script alone: do not work there, it is reset at every run. Its first compile takes some minutes.
- Its own test, with stand-ins for GitHub and the compiler: `npm run check:merge:test`.

## When you audit

- Report a finding only when a run shows it: the command, what it printed, and what it should have printed.
- Anything you only read is marked "unproven", never reported as a defect.
- "No findings" is a valid result. Planted defects show that the suite can catch one.
- When the same kind of defect shows up a third time, propose one structural fix (a type, a shared test helper or a check) instead of a fourth separate fix.

## Build output

Each worktree keeps its own Rust `target` folder, often 1 to 5 GB. On 2026-12-23 the project folder held 130 GB of build output in 142 folders.

- Reuse your worktree for the next task. Make a new one only when two branches must be open at once.
- When a PR is merged and you will not use that worktree again, run `cargo clean` in it. In a worktree you keep, `scripts/dev/rust-queue.sh` does it for you: before a build it removes what older builds of our own crates left, once more than about 10 GB lies there. The packages from outside stay, so the next build costs about a minute more. (The rule "clean by hand over 10 GB" stood here since 2026-12-23 and nobody did it: on 2026-12-26 five worktrees held 137 GB.)
- Only `target` in your own worktree. Never code, `.env`, `.git`, a database, a video, a worktree itself, or another worker's folder. Check first that no `cargo` or `node` process uses it.
- A daily OpenBot routine of the orchestrator clears what is left in the project folder: build output of worktrees whose PR is merged and that nobody used for 24 hours. It skips folders in use, key files, committed folders and ready-made installers. (Hans left this choice to the orchestrator, 2026-12-23)

## Not taken over from pstack, and why

| Part | Why not |
|---|---|
| Swarms, arenas and review panels that start many models | They cost tokens and computer time. Reeve uses the named workers, with one heavy build at a time |
| Landing work while CI is red or flaky | Merges need a green "check" |
| "Never block on the human" as a general rule | Money, messages, deploys, data and business rules go to Hans first |
| No repeated checks inside the system | Reeve checks consent, scope and approval again right before a send, on purpose |
| Removing code comments | Our comments carry backlog IDs and safety reasons |
| Its setup step and automations | They change settings for every project on the computer |
