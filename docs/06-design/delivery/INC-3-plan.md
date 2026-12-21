# INC-3 plan: safe connected reminders

Depends on INC-2. Dates: [AWAITING DATA: INC-1 review]. Scope and exit criteria remain in [increments](increments.md); tasks and individual checks are in [the backlog](INC-3-backlog.md).

- W1: establish mock connector consent, workflow scope, autonomy, budget and safe inbound boundaries. Research unresolved choices without connecting real accounts.
- W2: wire those boundaries into general workflow and bilingual view data, then exercise mock reminders and recovery. Render with Rust core, native web UI in the reeve-web style and Tauri 2 (D-07, Option B).
- W3: independently run connector consent, message validation, autonomy thresholds, retry and planted-defect suites. No planted defect may survive.

Existing INC-1 compilation, sandbox and audit-packaging tasks cover BP-11.3. Hans selected WASI through wasmtime for T-PL-901; untrusted execution stays disabled until that enforcer is implemented and verified.

Reeve starts empty and builds workflows for the owner's stated goal. Example reminders are fixtures, not a preset business. Every automated send, including mock dispatch, must use BR-031 scoped dispatch only; approval allows action only within its approved workflow.

Under KEP-20 (2026-12-21):
- **Real channels:** both official WhatsApp Cloud API (`F-CN-02`, default; prices `[AWAITING DATA]`, sign-ups and keys wait for Hans) and email via the owner's own SMTP account or a free-tier provider (`F-CN-03`; limits `[AWAITING DATA]`). Unofficial WhatsApp gateways (e.g. OpenWA) are R&D only on a dedicated test number, never a customer's main number and never default (`RQ-055`).
- **Vault and master key:** local-first, Rp0. Secrets live in the device OS keychain (macOS Keychain, Windows Credential Manager, Android Keystore) through the Rust `keyring` crate (`T-PL-921`), and the master key never leaves the owner's device (unlocked by OS auth or passkey). Any token that must sit on a server remains an open research question (`RQ-056`).
- **Bridging platforms outside prepared connectors:** agents have `duozokker/bridge-anything` (MIT) and REA (`rea-agents`, MIT) installed (access ladder: vendor API, interface files, read-only DB user, UI automation; writes only through the software's own path; legal gate first). `lymvista/DeskDive` (Rust, MIT OR Apache-2.0, native desktop control with local Confirm gate) is an uninstalled candidate for the UI-automation rung (`RQ-054`; no install approved).

INC-3 build tasks use mocks only: no real account, send, payment or production data. Real connector activation waits for Hans's sign-ups, keys and open price/limit data.
