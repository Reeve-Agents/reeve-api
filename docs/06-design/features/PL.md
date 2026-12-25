# Platform features (PL)

Detail for the features declared in [the catalogue](README.md). Tasks: [PL-backlog.md](PL-backlog.md). Sequences: [sequence/PL.md](../sequence/PL.md). Platform choices: [platform.md](../platform/platform.md) and ADR-0006 (`docs/02-architecture/decisions/ADR-0006-rust-foundation.md`).

Examples are invented. Decision messages follow the P2 format in [principles](../principles.md#p2-one-decision-at-a-time-with-a-recommendation). The platform is the technical layer: the owner's main screens stay plain business words, and agents carry the technical part. The owner sees a platform decision only when money, data or trust is at stake.

Owner decisions that shape this area (Hans, 2026-12-20): the apps are real native web, desktop and mobile applications, never a PWA; the owner and the manager may press global pause; held actions are declined after 24 hours; a class runs by itself after 20 clean runs for reminders and 50 for money.

## F-PL-01 Rust server foundation (ADR-0006)

- **Who:** Hans decides the foundation; technical agents build and measure; the independent Auditor checks parity.
- **Trigger:** a spike on real devices, then one capability at a time after the spike passes.
- **Outcome:** the apps for web, desktop and mobile are real installable applications on a shared Rust core (Dioxus with axum is the proposed default, Tauri 2 the fallback). A capability moves from the TypeScript reference to Rust only after the Rust version passes the same Auditor suites, and the old one stays as the rollback.
- **Data touched:** reads D1 (recipes and rulebooks used as the test set); writes D4 (parity receipts).
- **Failure cases:** the mobile spike fails (use the fallback, test it, else evaluate platform shells), a memory or size ceiling is missed (no pass on an unmeasured number), a Rust capability disagrees with the reference (it stays off).
- **Decision messages:** "Build the Reeve apps on Dioxus after a device test?" Options: test Dioxus first, test Tauri first, keep the current web only, explain first. Recommend test Dioxus first, because one Rust code base for web, desktop and mobile is the cheapest to keep; impact: no change for owners until a test passes; risk: mobile may fail on low-end phones; cost: developer time and devices, [AWAITING DATA: devices and cost]. Default: nothing changes, the current system keeps running; undo: the TypeScript system stays the reference until parity is proven.
- **Today:** planned, no code yet. The framework choice was left to the orchestrator by Hans on 2026-12-20 (never a PWA); ADR-0006 picks Dioxus with axum, subject to the device test, with Tauri 2 as fallback (`docs/06-design/platform/platform.md`). [AWAITING DATA: target devices and numeric ceilings]. Sequence SEQ-PL-01.

## F-PL-02 Storage: Postgres, `reeve_` tables, migrations with rollback

- **Who:** technical agents write changes. A new `reeve_` table needs no approval, only its SQL and rollback logged in `docs/04-data/migrations.md`. Any other schema, access rule (RLS) or grant change needs Hans (ask first).
- **Trigger:** a new field or table is needed.
- **Outcome:** data lives in Postgres under the `reeve_` prefix. A small change inside a document adds an optional field. A schema change is a numbered `migrations/NNNN-<name>.sql` plus a `.down.sql`, run on a local database and a copy first, and logged in `docs/04-data/migrations.md`. Anything beyond a new `reeve_` table is applied only after Hans approves and is logged in `docs/status/decisions.md`. Production rows are never edited by hand.
- **Data touched:** reads and writes D1 to D11 as stored in `reeve_docs` and `reeve_ledger`; writes D4 (ledger rows are append only).
- **Failure cases:** the down script does not restore the old shape (blocked), an old document lacks a new field (the field is optional, so it loads), the migration is slow on the copy (not applied), a duplicate ledger sequence (insert refused by the primary key).
- **Decision messages:** "Change how Reeve stores your existing data? Needs your OK." Options: apply after a test on a copy, wait, explain first. Recommend apply after a test on a copy, because it is tested and can be undone; impact: no visible change; risk: a short pause while it runs; cost: none. Default: nothing is applied; undo: the written rollback script restores the old layout.
- **Today:** partial. Two tables are created at boot (`apps/api/src/pg.ts:32`, `:33`), ledger rows are inserted once per sequence (`apps/api/src/pg.ts:77`), files are the fallback without a database (`apps/api/src/persistence.ts:21`), new fields are optional (`apps/api/src/store.ts:98`). No migration files yet. [AWAITING DECISION: Hans, where owner exceptions are stored]. Sequence SEQ-PL-02.

## F-PL-03 Sandbox for generated code

- **Who:** Runtime runs generated code; the owner never sees the sandbox.
- **Trigger:** the Auditor or the Runtime needs to run a generated workflow.
- **Outcome:** each job runs alone in its own sandbox with no network by default and no real keys inside. Anything it needs from outside goes through a connector that holds the key. The sandbox is deleted when the job ends.
- **Data touched:** reads D1 (the code and test inputs); writes D4 (job receipt).
- **Failure cases:** the sandbox does not start (job fails, nothing runs elsewhere), the job asks for a network address (blocked, one decision message), the sandbox host is down (job waits or fails, never runs unsandboxed).
- **Decision messages:** "Let this workflow reach the bank website?" Options: allow only that address, keep it blocked, explain first. Recommend allow only that address when the workflow cannot work without it; impact: one address opens; risk: data could leave through it; cost: none. Default: stays blocked; undo: remove the address from the allow list.
- **Today:** built (`packages/sandbox/src/index.ts:150` closes outbound traffic by default, `packages/sandbox/src/index.ts:98` is the hosted microVM, `packages/sandbox/src/index.ts:36` is the local one for tests, `packages/sandbox/src/index.ts:205` picks one). Sequence SEQ-PL-03.

## F-PL-04 Job runner and scheduler

- **Who:** Runtime and code; the owner and the manager may press global pause.
- **Trigger:** a timer tick, a webhook tick with a secret, or a due business date.
- **Outcome:** due work runs once, in order, on the business clock (WIB). A job that fails three times in a row waits for a person. Held actions that nobody answers are declined after 24 hours. A class of action runs by itself only after 20 clean runs for reminders and 50 for money, as set by the autonomy ladder (F-CT-02). Global pause stops every run and every send.
- **Data touched:** reads D1 and D5; writes D4 (run receipts), D6 (pause state) and D7 (retry counters).
- **Failure cases:** two instances run the same tick (double send, known gap BL-004), the clock is wrong (dates are computed in WIB), a job is paused by failures (owner is told once), a tick arrives while paused (skipped and recorded).
- **Decision messages:** "Reminders stopped after 3 failures. Try again?" Options: try again now, keep stopped, explain first. Recommend try again now only after the agents report a cause is fixed, because a blind retry may repeat the failure; impact: reminders resume; risk: a repeat failure; cost: none. Default: stays stopped, the owner is not charged or messaged for it; undo: press pause.
- **Today:** partial. Scheduler settings and the three-failure limit (`apps/api/src/scheduler.ts:18`), the pause after failures (`apps/api/src/app.ts:1247`), the timer (`apps/api/src/app.ts:1256`, `apps/api/src/server.ts:156`), the secret-only tick (`apps/api/src/server.ts:99`), retries made safe by the outbox (`packages/crew/src/outbox.ts:41`). Not built: a lock for two instances (BL-004), durable resume (F-WF-06), the 24 hour decline sweep. Sequence SEQ-PL-04.

## F-PL-05 Sync between desktop, mobile and server, works offline

- **Who:** Owner and staff on any device; code reconciles.
- **Trigger:** the device loses or regains the connection; a draft is edited on two devices.
- **Outcome:** offline, the app shows cached data the person may see, labelled "may be out of date", and keeps local drafts. It never says a remote action worked when it did not. On reconnect the app signs in, compares versions, and asks before it discards any edit. Money movement and expired approvals are never replayed on their own. A pause pressed offline is stored and sent first, and the app says it is not confirmed until the server answers. Signing out clears the cache.
- **Data touched:** reads D1 and D5 (cache); writes D1 (drafts) and D4 (conflict receipts).
- **Failure cases:** the same draft changed on two devices (conflict card), an approval expired while offline (asked again), the cache is too old (shown as stale, then hidden), a stolen device (sign-out clears the cache, passkey is needed again).
- **Decision messages:** "Your edit and a newer version both changed this reminder. Which one?" Options: keep both as two drafts, keep mine, keep the newer one, explain first. Recommend keep both as two drafts, because nothing is lost; impact: you choose later; risk: a duplicate to tidy; cost: none. Default: keep both, nothing is sent; undo: delete either draft.
- **Today:** planned, no code yet. Design task T-PL-701 is in the [platform backlog](../platform/platform-backlog.md). [AWAITING DECISION: Hans, how long cached data is kept and the conflict rule]. Sequence SEQ-PL-05.

## F-PL-06 Credentials vault for connectors

- **Who:** Owner connects an account with a consent screen; the connector holds the key; technical agents never see values.
- **Trigger:** the owner connects or disconnects a service, or a key needs to rotate.
- **Outcome:** real keys live only in the vault behind the connector. The owner sees plain words: what Reeve may read or do, and a Disconnect button. Keys never appear in prompts, logs, receipts or the sandbox. Disconnecting removes the key and the next call fails safely.
- **Data touched:** reads D6 (consent); writes D6 and D4 (connect and revoke receipts). Key values stay outside D1 to D11 exports.
- **Failure cases:** a key expires (owner asked to sign in again), a key leaks into a log (blocked by the secret scan and logged as an incident), consent is narrower than the action (action refused), the vault is unreachable (action waits, nothing sent).
- **Decision messages:** "Let Reeve read your bank statements, not move money?" Options: connect read only, connect with sending, not now, explain first. Recommend connect read only, because Reeve can do the reminders without moving money; impact: Reeve can read statements; risk: the provider holds the data it already holds; cost: none for Reeve, [AWAITING DATA: provider fees]. Default: not connected; undo: Disconnect removes the key.
- **Today:** partial. `reeve_connectors::vault` (`crates/reeve-connectors/src/vault.rs`, `T-PL-921`, `keyring` `4.2.0` and `keyring-core` `1.1.0`) provides the local-first OS keychain adapter (`SecretVault`, `KeyringVault`, `InMemoryVault`, `ConnectorSecretBoundary`) behind opaque `SecretRef` handles and fails closed with `VaultHold` and `Blocked` receipts without falling back to files or env vars; 8 tests in `crates/reeve-connectors/tests/vault.rs` verify canary redaction and locked-vault holds against `keyring_core::mock::Store` and `InMemoryVault`. `reeve_connectors::credential_boundary` (`crates/reeve-connectors/src/credential_boundary.rs`, `T-PL-920`) maps an opaque `CredentialRef` to a vault slot and lends the secret value to a connector only inside one closure, holding on a locked or missing vault and scrubbing secrets from provider text (8 tests in `crates/reeve-connectors/tests/credential_boundary.rs`); the Android store gap is an open decision (`RQ-030`). Not wired into live connectors (`T-CN-929`, `T-CN-930`) or the consent screen (`T-PL-026`) yet; keys in the TypeScript API still sit in host settings by name only (`docs/02-architecture/security.md`), and each workspace acts through its own connector user (`apps/api/src/server.ts:130`). Answered 2026-12-21 (KEP-20, orchestrator choice left by Hans): local-first, Rp0 device OS keychain (macOS Keychain, Windows Credential Manager, Android Keystore) through the Rust `keyring` crate, with the master key staying on the owner's device unlocked by OS auth or passkey (`T-PL-921`); any token that must sit on a server remains an open research question (`RQ-056`). Sequence SEQ-PL-06.

## F-PL-07 Observability: run logs, cost, health

- **Who:** Technical agents watch; the owner sees one plain health card and the cost in rupiah.
- **Trigger:** every run, every paid model call, and a periodic health check.
- **Outcome:** each run leaves a log with start, end, result, cost and a receipt link. The owner sees "Everything is running", "Slow", or "Something needs you" with one sentence. Technical alerts go to the technical agent, not the owner's main screen. A cost over its limit stops further paid calls (F-CT-05).
- **Data touched:** reads D4 and D7; writes D7 (run logs and usage).
- **Failure cases:** logs fill the disk (old logs rolled up), the health check itself fails (shown as "unknown", never "fine"), a stack trace reaches an owner screen (test fails), personal data in a log (pseudonyms only).
- **Decision messages:** "Reminders ran late twice this week. Ask the technical agent to look?" Options: ask the technical agent, ignore this week, explain first. Recommend ask the technical agent, because late reminders cost you rent days; impact: no change to your data; risk: none; cost: a small model cost, shown in rupiah. Default: the agent looks and changes nothing; undo: not needed, read only.
- **Today:** partial. A health route (`apps/api/src/app.ts:134`), usage records and monthly totals (`apps/api/src/usage.ts:87`, `apps/api/src/store.ts:98`), a daily cap on the Ask model (`apps/api/src/ask-llm.ts:46`). Not built: the plain health card, a log per run, alerts to the technical agent. Sequence SEQ-PL-07.

## F-PL-08 Deploy, backup and restore

- **Who:** Hans approves every deploy (D1); technical agents prepare; the app updates itself only from signed updates.
- **Trigger:** a release, a nightly backup, or a restore request.
- **Outcome:** a release goes out in the written order with a smoke check and a rollback ready. Updates to the apps are signed, rolled out to a few people first, and can be rolled back. A backup is tested by restoring it on a copy, and the receipt chain is checked after a restore.
- **Data touched:** reads D1 to D11 (backup copy); writes D4 (deploy and restore receipts).
- **Failure cases:** the smoke check fails (roll back), a backup does not restore (alert, previous backup kept), an update signature is wrong (refused, nothing installs), a deploy during a freeze (refused unless Hans asks).
- **Decision messages:** "Install version 1.4 of the app tonight?" Options: install tonight to 10 percent first, later, explain first. Recommend install tonight to 10 percent first, because a small group finds problems before everyone; impact: new features for a few users; risk: a bug reaches that group; cost: none beyond [AWAITING DATA: signing and distribution costs]. Default: not installed; undo: roll back to the previous version.
- **Today:** partial. Deploy, release and rollback checklists (`docs/runbooks/deploy.md`, `docs/runbooks/rollback.md`) and a CI run on every pull request (`.github/workflows/ci.yml:1`). Signed rollout is design task T-PL-702. No backup or restore code. [AWAITING DATA: hosting backup options, distribution account, update signing process and costs]. Sequence SEQ-PL-08.
