# ADR-0008: Screen framework choice (D-07)

- **Status:** Accepted (KEP-19)
- **Date:** 2026-12-21
- **Decided by:** Hans
- **Supersedes on UI framework:** [ADR-0006](ADR-0006-rust-foundation.md) (which proposed Dioxus with Tauri 2 as the fallback, subject to D-07)
- **Evidence record:** [Screen framework decision record for D-07](../../06-design/platform/d07-screen-framework.md) (`T-UX-905`)

## Context

Reeve keeps its domain logic, workflow verification, and receipt ledger in Rust ([ADR-0006](ADR-0006-rust-foundation.md)). Hans set seven constraints for the screen layer: Rust core foundation, existing frameworks only, real web plus installable desktop (macOS, Windows, Linux) and mobile (Android, iOS) packages, low RAM for entry-level Indonesian devices, never a PWA ([KEP-12](../../status/decisions.md)), English and Indonesian owner UI, and Rp0 tooling/licence cost.

Four options were compared with local laptop and Android phone measurements in the [D-07 decision record](../../06-design/platform/d07-screen-framework.md): Option A (Dioxus 0.7), Option B (Rust core + native web UI using `reeve-web` owner styling + Tauri 2), Option C (Leptos + Tauri 2), and Option D (`flutter_rust_bridge` + Flutter).

## Decision

Hans selected **Option B**: **Rust core (`axum` + shared crates) + native web UI (`reeve-web` owner style) + Tauri 2** for installable desktop and mobile packages.

- **Never a PWA:** Service workers and installable web-app manifests remain forbidden (`KEP-12`, `installable_pwa: false` in `reeve_control::web_contract`). Browser access is an ordinary web app; desktop and mobile use installable Tauri 2 packages.
- **Owner style reuse:** Daily view and INC-2 owner screens match the frozen `reeve-web` owner tokens and classes in [daily view style](../../06-design/ux/daily-view-style.md).
- **Screen tasks unblocked:** `T-UX-906` (`INC-2`) and the 10 UI tasks in `INC-1a` are unblocked on `D-07`.

## Consequences and open follow-ups

- UI code stays in TypeScript/HTML/CSS behind the typed Rust contracts (`reeve_control::web_contract`, `daily_view`, `decision_inbox`, `owner_language`), while Rust enforces all business rules, verification, passkey validation, and receipts.
- **Open data and device follow-ups (separate from closing D-07):**
  - Phone manual checks on the Infinix GT 30 (real fingerprint passkey, soft keyboard, TalkBack screen reader, OS large text) and iPhone/iOS testing remain `[AWAITING DATA]` (`T-RD-012`).
  - Numeric memory, package size, and cold-start ceilings (`D-06`, `RQ-004`, `T-RD-006`) remain open until confirmed with Hans.
  - Mobile passkey handoff must use platform credential bridges or system browser handoff because `WKWebView` rejects custom-scheme WebAuthn (`tauri://localhost`).
