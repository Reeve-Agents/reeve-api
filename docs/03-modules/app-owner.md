# apps/owner

Checked against code: 2026-12-21.

## Purpose
Non-PWA owner daily view frontend and Tauri 2 desktop/mobile shell for D-07 Option B (`T-UX-906`, `KEP-19`, `KEP-12`). Renders the bilingual English and Indonesian `WebView<DailyView>` contract from `reeve_control::app_start` with the `reeve-web` owner styling documented in [daily view style](../06-design/ux/daily-view-style.md), and restores saved workflow scopes through `book_at_start` at app startup (`BR-031`).

## Business rules
- [BR-031: Automation executes only the approved workflow](../01-business/business-rules.md)

## Code location
- Web UI: `apps/owner/src/owner.css`, `apps/owner/src/daily-view.ts`, `apps/owner/frontend/index.html`
- Tauri 2 shell: `apps/owner/src-tauri/Cargo.toml`, `apps/owner/src-tauri/tauri.conf.json`, `apps/owner/src-tauri/src/lib.rs`, `apps/owner/src-tauri/src/main.rs`
- Rust backend caller: `crates/reeve-control/src/app_start.rs`, `crates/reeve-control/src/bin/reeve-owner-app.rs`

## In and out
```mermaid
flowchart LR
  OWNER[Owner] --> UI[apps/owner]
  UI -->|Tauri IPC or localhost HTTP| START[reeve_control::app_start]
  START --> BOOK[workflow_scope::book_at_start]
  START --> VIEW[daily_view + web_contract]
```

## Data
Reads an optional saved scopes file at app start via `start_from_file`; never writes secrets or installs a service worker or PWA manifest (`installable_pwa: false`).

## Config
No environment secrets. Accepts optional `--scopes <path>`, `--lang en|id`, and `--web <port>` CLI arguments.

## Tests
- `apps/owner/test/daily-view.test.ts`
- `crates/reeve-control/tests/app_start.rs`

## Known failures
- Renders a synthetic daily view only; live scheduler and persistent outbox store wiring remain separate tasks.
- Excluded from the root Cargo workspace (`Cargo.toml`) so Linux CI runs without `webkit2gtk` system packages; macOS/Tauri compilation is verified with `cargo check --manifest-path apps/owner/src-tauri/Cargo.toml --offline`.

## Status
Partial (`T-UX-906` in `AUDIT`; synthetic daily view and app-start `book_at_start` caller wired, mobile device checks open in `T-RD-921`).

## History
- 2026-12-21: initial D-07 Option B daily view renderer, Tauri 2 shell, and `book_at_start` app-start caller (`T-UX-906`).
