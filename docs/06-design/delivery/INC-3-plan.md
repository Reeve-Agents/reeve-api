# INC-3 plan: safe connected reminders

Depends on INC-2. Dates: [AWAITING DATA: INC-1 review]. Scope and exit criteria remain in [increments](increments.md); tasks and individual checks are in [the backlog](INC-3-backlog.md).

- W1: establish mock connector consent, workflow scope, autonomy, budget and safe inbound boundaries. Research unresolved choices without connecting real accounts.
- W2: wire those boundaries into general workflow and bilingual view data, then exercise mock reminders and recovery. Render with Rust core, native web UI in the reeve-web style and Tauri 2 (D-07, Option B).
- W3: independently run connector consent, message validation, autonomy thresholds, retry and planted-defect suites. No planted defect may survive.

Existing INC-1 compilation, sandbox and audit-packaging tasks cover BP-11.3. Hans selected WASI through wasmtime for T-PL-901; untrusted execution stays disabled until that enforcer is implemented and verified.

Reeve starts empty and builds workflows for the owner's stated goal. Example reminders are fixtures, not a preset business. Every automated send, including mock dispatch, must use BR-031 scoped dispatch only; approval allows action only within its approved workflow. INC-3 uses mocks only: no real account, send, payment or production data. Real connector use waits for the relevant decisions and evidence.
