# Screen framework decision record for D-07

- **Status:** Proposed, [AWAITING DECISION: D-07] (screen rendering remains blocked until Hans decides)
- **Date:** 2026-12-21
- **Prepared by:** Worker 5 (research task T-UX-905, BP-16, F-UX-06, F-UX-08)
- **Decided by:** Hans (pending; agents do not pick on Hans's behalf)
- **Related:** [ADR-0006](../../02-architecture/decisions/ADR-0006-rust-foundation.md), [platform](platform.md), [daily view style](../ux/daily-view-style.md), [owner experience](../ux/experience.md), [R&D backlog](../rnd/rnd-backlog.md) (D-07, T-RD-007), [INC-2 backlog](../delivery/INC-2-backlog.md) (T-UX-905, T-UX-906)

## Context and fixed constraints

Reeve's backend, verification, and receipt ledger are moving to Rust (ADR-0006). Every screen task in INC-1 and INC-2 (including T-UX-906 and the 10 UI tasks in [the INC-1a plan](../delivery/INC-1a-plan.md)) is gated on decision D-07.

Hans set seven non-negotiable constraints for the screen layer:

1. **Rust foundation:** Core business rules, verification, receipts, and API stay in Rust (ADR-0006, [product direction](../00-product-direction.md)).
2. **Existing frameworks only:** Never build a UI toolkit, WebView wrapper, or cross-platform bridge from scratch.
3. **Native web, desktop, and mobile:** Deliver a real browser web application (F-UX-06) plus installable desktop packages for macOS, Windows, and Linux (F-UX-04) and installable mobile packages for Android and iOS (F-UX-05).
4. **Light on RAM for entry-level devices:** Must run smoothly on low-cost Indonesian Android phones and entry-level laptops (F-UX-08, [owner experience](../ux/experience.md)).
5. **Never a PWA:** No service worker, no web app manifest install prompt, and no browser-bookmark shell (ADR-0006, [daily view style](../ux/daily-view-style.md)).
6. **English and Indonesian UI:** Every owner screen supports English (source keys) and Indonesian, switched by the owner in Settings (F-UX-07).
7. **Rp0 tooling and licence cap:** Framework and library licences must allow closed-source or commercial distribution at Rp0 per month (BR-020). Store distribution accounts are tracked separately in [distribution costs](../rnd/findings/distribution-costs.md).

## Options compared

Four real options cover the three architectural paths (pure-Rust UI framework, Rust core with native web UI plus WebView shells, pure-Rust WebAssembly UI plus WebView shells, and Rust core with a cross-platform native-rendered shell):

- **Option A: Dioxus 0.7 (`dioxus` 0.7.10 + `axum` 0.8.9).** One Rust RSX codebase compiled to WebAssembly for browsers and wrapped in system WebViews (`wry` / `tao`) for desktop and mobile. The experimental `Dioxus Native` (Blitz WGPU) renderer is excluded from production because it lacks mature accessibility and platform coverage.
- **Option B: Rust core (`axum` + shared crates) + Native Web Frontend (`reeve-web`, React 19 / TypeScript / Vite 8) + Tauri 2 (`tauri` 2.13.1).** Rust owns domain logic, receipts, and local/API boundaries; a plain HTML/CSS/TypeScript web app (with PWA manifest and service worker removed) serves browser users directly and ships inside Tauri 2 system WebView packages on desktop and mobile.
- **Option C: Rust core (`axum`) + Leptos (`leptos` 0.8.23) + Tauri 2 (`tauri` 2.13.1).** ADR-0006 Option C: Rust end-to-end, with Leptos compiling fine-grained reactive DOM updates to WebAssembly for browsers and running inside Tauri 2 system WebViews on desktop and mobile.
- **Option D: Rust core via FFI (`flutter_rust_bridge` 2.13.0) + Flutter.** Rust owns domain logic, verification, and receipts behind generated FFI bindings; Flutter renders widgets directly with Impeller/Skia on desktop and mobile and via JS / WasmGC on web, without OS WebViews.

## Side-by-side matrix

| Criterion | Option A: Dioxus 0.7 | Option B: Rust core + Web UI (`reeve-web`) + Tauri 2 | Option C: Leptos + Tauri 2 | Option D: Rust core (`flutter_rust_bridge`) + Flutter |
|---|---|---|---|---|
| **Web (non-PWA)** | Yes: compiles to WebAssembly (`wasm32-unknown-unknown`) | Yes: standard HTML/CSS/JS in browsers, no WASM required | Yes: compiles to WebAssembly via `cargo-leptos` / Trunk | Yes: JS and WasmGC (`flutter build web --wasm`) |
| **macOS** | Yes: `WKWebView` bundle (`.app` / `.dmg`) | Yes: `WKWebView` via Tauri 2 (macOS 10.15+) | Yes: `WKWebView` via Tauri 2 (macOS 10.15+) | Yes: native macOS embedder (x64/Arm64; Intel deprecated) |
| **Windows** | Yes: Edge `WebView2` | Yes: Edge `WebView2` via Tauri 2 (Windows 10+) | Yes: Edge `WebView2` via Tauri 2 (Windows 10+) | Yes: native Win32/C++ embedder (x64/Arm64) |
| **Linux** | Yes: `WebKitGTK` | Yes: `WebKitGTK 4.1` via Tauri 2 | Yes: `WebKitGTK 4.1` via Tauri 2 | Yes: native GTK/Wayland/X11 embedder (x64/Arm64) |
| **Android** | Yes: `Android System WebView` (API 24+); `dx bundle` outputs `.aab` | Yes: `Android System WebView` (API 24+, 8+ recommended) | Yes: `Android System WebView` via Tauri 2 | Yes: native NDK + Impeller/Skia `.apk` / `.aab` |
| **iOS** | Yes: `WKWebView` (`.ipa`) | Yes: `WKWebView` via Tauri 2 (iOS 9+) | Yes: `WKWebView` via Tauri 2 (iOS 9+) | Yes: native Metal/Impeller `.ipa` (Arm64) |
| **Screen readers and large text** | Web/desktop DOM + ARIA + Radix primitives verified on Chrome AX (`12` role groups) and macOS AX (`9` buttons); CSS scaling; phone TalkBack/VoiceOver pending Hans | Web/desktop DOM + ARIA verified on Chrome AX (`11` nodes) and macOS AX (`33` nodes) plus `Tab`/`Space`/`Enter`; CSS `rem` scaling; phone TalkBack/VoiceOver pending Hans | Real semantic HTML/ARIA without virtual-DOM diff churn; same OS WebView accessibility and phone caveats as Option B | Native `Semantics` tree for TalkBack, VoiceOver, desktop assistive APIs, and OS text scaling; web renders canvas plus semantic DOM overlay |
| **Memory footprint evidence** | Measured ([Dioxus spike](../rnd/findings/dioxus-spike.md)): Web `42.0 MiB` tab (`386.0 MiB` Chrome tree); macOS `68.7 MiB` idle / `170.1 MiB` peak; Android `189.6 MiB` PSS idle / `227.1 MiB` PSS peak | Measured ([Baseline](../rnd/findings/baseline.md), [Tauri spike](../rnd/findings/tauri-spike.md)): Web `43.0 MiB` tab laptop, `50.0 MiB` tab Android Chrome; macOS `173.4 MB` idle / `185.1 MB` peak; Android `143.3 MiB` PSS idle (`176.8 MiB` PSS signed-in) | `[AWAITING DATA: no Reeve spike run]` (WASM linear memory on top of Tauri 2 WebView) | `[AWAITING DATA: no Reeve spike run]` (Dart VM heap + Impeller/Skia GPU caches + Rust FFI) |
| **Download and package size** | Web `776.9 KiB` raw (`271.3 KiB` gzip); macOS `.app` `4.88 MiB` / `.dmg` `1.95 MiB`; Android `.apk` `8.63 MiB` | `reeve-web` `152.0 KiB` wire (`167.9 KiB` mobile); Tauri macOS `.app` `10.95 MiB` / `.dmg` `2.95 MiB`; Android `.apk` `12.34 MiB` | `[AWAITING DATA: no Reeve spike run]` | `[AWAITING DATA: no Reeve spike run]` (bundles Dart runtime and Impeller/Skia engine) |
| **English + Indonesian** | `dioxus-i18n` (Project Fluent `.ftl`) or Rust view-model keys | Typed TypeScript/JSON maps or Rust `daily_view.rs` EN/ID strings; matches [daily view style](../ux/daily-view-style.md) directly | `leptos_i18n` (compile-time checked JSON) or Rust view-model strings | Built-in `flutter_localizations` + `intl` ARB (`flutter gen-l10n`) |
| **Maturity** | `0.7.10` active; standalone `dioxus-mobile` lagged (`0.6.2`, [licences](../rnd/findings/licences.md)); native Blitz renderer experimental | `tauri 2.13.1` stable desktop + mobile v2; React 19 / Vite 8 production-proven in `reeve-web` | `leptos 0.8.23` mature for Rust web; Tauri v2 template official, mobile pairing untested in Reeve | Flutter and `flutter_rust_bridge 2.13.0` mature on mobile/desktop; WasmGC web newer; adds Dart toolchain |
| **Licence** | `MIT OR Apache-2.0` | Tauri `Apache-2.0 OR MIT`; React `MIT` | Leptos `MIT`; Tauri `Apache-2.0 OR MIT` | Flutter `BSD-3-Clause`; `flutter_rust_bridge` `MIT` |
| **Direct cost** | Rp0 | Rp0 | Rp0 | Rp0 |

## Detailed evidence and tradeoffs

### Option A: Dioxus 0.7 (Rust UI framework)

- **Official sources:** [Dioxus 0.7 docs](https://dioxuslabs.com/learn/0.7/), [Dioxus 0.7 release notes](https://dioxuslabs.com/blog/release-070/), [full-stack setup](https://dioxuslabs.com/learn/0.7/essentials/fullstack/project_setup/), [Dioxus repository and MIT licence](https://github.com/DioxusLabs/dioxus/blob/main/LICENSE-MIT).
- **Local measurements ([dioxus-spike.md](../rnd/findings/dioxus-spike.md)):** On the M5 laptop (5 runs, median), web loaded in `43.7 ms` (`132.9 ms` at 4x CPU throttle) with `2.4 ms` tap delay (`5.1 ms` throttled) and `776.9 KiB` raw download (`271.3 KiB` gzip). The macOS desktop package (`.app` `4.88 MiB`, `.dmg` `1.95 MiB`) used `68.7 MiB` physical footprint at rest and `170.1 MiB` peak, starting in `343.9 ms` (`948.4 ms` throttled). On the Infinix GT 30 Android 16 phone, the debug-signed `.apk` (`8.63 MiB`) started in `723 ms`, used `189.6 MiB` PSS (`324.5 MiB` RSS) at rest and `227.1 MiB` PSS (`364.1 MiB` RSS) at peak, with `13.5 ms` median frame time (`p95 21 ms`).
- **Accessibility and passkeys:** Web passed keyboard (`Tab`, `Enter`, `Space`) and Chrome `Accessibility.getFullAXTree` (`12` role groups, `9` buttons); macOS desktop exposed `AXWebArea` with `9 AXButton`, `2 AXHeading`, and `12 AXStaticText` nodes, though VoiceOver audio was not toggled on. Direct WebAuthn inside desktop `WKWebView` failed (`NotAllowedError` on `dioxus://`), so desktop passkey approval uses the system browser loopback handoff ([native passkey spike](../rnd/findings/native-passkey.md)). Phone passkey, soft keyboard, and TalkBack/large-text checks remain `[AWAITING DATA: needs Hans on the phone]`, and iPhone remains `[AWAITING DATA: no iPhone available]`.
- **Main risk:** Higher Android memory (`189.6` to `227.1 MiB` PSS) and slower Android cold start (`723 ms`) than Tauri 2 on the same phone, larger initial web download (`776.9 KiB` vs `152.0 KiB`) for slow Indonesian mobile connections, and CSS/components from `reeve-web` must be ported into Rust RSX rather than reused directly.

### Option B: Rust core + native web UI (`reeve-web`) + Tauri 2

- **Official sources:** [Tauri v2 start](https://v2.tauri.app/start/), [prerequisites](https://v2.tauri.app/start/prerequisites/), [architecture](https://v2.tauri.app/concept/architecture/), [security ACL](https://v2.tauri.app/reference/acl/), [WebView versions](https://v2.tauri.app/reference/webview-versions/), [mobile plugins](https://v2.tauri.app/plugin/), [React docs](https://react.dev/learn), [React MIT licence](https://github.com/react/react/blob/main/LICENSE), [Android WebView](https://developer.android.com/develop/ui/views/layout/webapps/webview), [Apple WKWebView](https://developer.apple.com/documentation/webkit/wkwebview).
- **Local measurements ([baseline.md](../rnd/findings/baseline.md), [tauri-spike.md](../rnd/findings/tauri-spike.md)):**
  - **Browser web (`reeve-web`):** On M5 Chrome (7 runs, median), `43.0 MiB` tab idle / `87.0 MiB` tab peak, `152.0 KiB` wire download, `83.8 ms` cold start (`230.2 ms` at 4x CPU throttle), and `5.0 ms` tap delay (`8.3 ms` throttled). On the Infinix GT 30 in Android Chrome, `50.0 MiB` tab idle / `74.6 MiB` tab peak, `167.9 KiB` wire download, `271.2 ms` cold start, and `52.5 ms` tap delay.
  - **Tauri 2 installable shells:** macOS `.app` `10.95 MiB` / `.dmg` `2.95 MiB`, `173.4 MB` idle / `185.1 MB` peak, `782 ms` cold start (`854 ms` throttled), `8.0 ms` tap delay (`105.0 ms` throttled). Android `.apk` `12.34 MiB`, `267 ms` cold start, `143.3 MiB` PSS idle on the signed-out screen (`176.8 MiB` PSS median after 200 taps on the signed-in screen), and `8.1 ms` handler-to-frame tap delay (`23.0 ms` from system touch event timestamp).
- **Accessibility and passkeys:** Chrome (`11` AX nodes) and macOS (`33` AX nodes) accessibility trees and keyboard navigation passed without live VoiceOver audio toggled on. Like Dioxus, desktop `WKWebView` rejects custom-scheme WebAuthn (`tauri://localhost`), so desktop uses system browser loopback handoff ([native passkey spike](../rnd/findings/native-passkey.md)). Note from [licences.md](../rnd/findings/licences.md): third-party `tauri-plugin-webauthn` `0.2.0` excludes macOS and iOS, so real mobile passkeys require verified platform credential bridges (Android Credential Manager / Chrome Custom Tabs and iOS `ASWebAuthenticationSession` or associated domains). Phone TalkBack, large text, and iPhone remain `[AWAITING DATA]`.
- **Main risk:** UI stays in TypeScript/HTML/CSS (two-language boundary with Rust core) and Android WebView versions vary by device manufacturer (`v2.tauri.app/reference/webview-versions/`). On the upside, `reeve-web` already exists, its `owner.css` classes and tokens are frozen in [daily view style](../ux/daily-view-style.md), and Android PSS and web wire bytes are smaller than Dioxus 0.7 in current tests.

### Option C: Leptos + Tauri 2

- **Official sources:** [Leptos book](https://book.leptos.dev/), [Leptos repository and MIT licence](https://github.com/leptos-rs/leptos/blob/main/LICENSE), [Tauri v2 start](https://v2.tauri.app/start/).
- **Platform, accessibility, and i18n:** Leptos (`0.8.23`) compiles fine-grained reactive DOM views to WebAssembly and pairs with Tauri 2 for Windows, macOS, Linux, Android, and iOS. Because `view!` renders standard HTML/ARIA directly without virtual-DOM diffing, focus order and screen reader updates stay predictable in browsers and OS WebViews. Bilingual strings use `leptos_i18n` (compile-time checked JSON) or Rust view-model structs.
- **Memory and maturity gaps:** `[AWAITING DATA: no Reeve spike run]`. Compared with Option B, Leptos eliminates TypeScript in the UI layer, but adds WebAssembly download/compile cost on entry-level phones, requires porting `reeve-web` HTML/CSS patterns into Rust macros, and still inherits Tauri 2's OS WebView fragmentation and `WKWebView` passkey handoff constraints.

### Option D: Rust core (`flutter_rust_bridge`) + Flutter

- **Official sources:** [Flutter supported platforms](https://docs.flutter.dev/reference/supported-platforms), [Flutter accessibility](https://docs.flutter.dev/ui/accessibility), [Flutter internationalization](https://docs.flutter.dev/ui/internationalization), [Flutter web Wasm](https://docs.flutter.dev/platform-integration/web/wasm), [Flutter app size](https://docs.flutter.dev/perf/app-size), [Flutter DevTools memory](https://docs.flutter.dev/tools/devtools/memory), [Flutter BSD-3-Clause licence](https://github.com/flutter/flutter/blob/master/LICENSE), [flutter_rust_bridge docs](https://cjycode.com/flutter_rust_bridge/), [flutter_rust_bridge MIT licence](https://github.com/fzyzcjy/flutter_rust_bridge/blob/master/LICENSE).
- **Platform, accessibility, and i18n:** Covers all six targets (web via JS/WasmGC, macOS, Windows, Linux, Android, iOS) without relying on OS WebView versions. Accessibility is first-class on mobile/desktop via Flutter's parallel `Semantics` tree (`TalkBack`, `VoiceOver`, OS large-text `MediaQuery` scaling), and localization is built into `flutter_localizations` + `intl` ARB generation. On web, Flutter paints onto a canvas/Wasm surface with a hidden semantic DOM layer, which differs from ordinary HTML accessibility and browser text selection.
- **Memory and maturity gaps:** `[AWAITING DATA: no Reeve spike run]`. While `flutter_rust_bridge` (`2.13.0`) is mature and widely shipped, bundling the Dart VM and Impeller/Skia rendering engine alongside the Rust core adds baseline binary size and native graphics memory, introduces a second language and large mobile/desktop build toolchain, and cannot reuse `reeve-web`'s `owner.css` directly.

## Recommendation and blocked state

**Screen rendering stays blocked (`[AWAITING DECISION: D-07]`).** No UI framework is chosen here, and no screen rendering work (including T-UX-906 and the 10 `needs D-07` tasks in [INC-1a](../delivery/INC-1a-plan.md)) may start until Hans decides. Typed view-model and integration-contract work (`T-UX-900` to `T-UX-904`) remains framework-free.

**Non-binding research recommendation:** On the evidence collected so far, **Option B (Rust core + native web UI + Tauri 2)** best satisfies all seven constraints at Rp0:

- It recorded lower Android RAM (`143.3` to `176.8 MiB` PSS vs Dioxus `189.6` to `227.1 MiB` PSS) and faster Android cold start (`267 ms` vs `723 ms`).
- It keeps the browser web app tiny (`152.0 KiB` wire in `reeve-web`, `83.8 ms` laptop / `271.2 ms` phone cold start) without requiring WebAssembly or a PWA manifest.
- It directly reuses the `reeve-web` owner styling already selected for the daily view ([daily view style](../ux/daily-view-style.md)).

If Hans strictly prefers a single-language Rust UI over Option B's TypeScript frontend, **Option A (Dioxus 0.7)** already has measured laptop and Android numbers (noting its higher Android PSS and larger WASM download), while **Option C (Leptos + Tauri 2)** and **Option D (Flutter + `flutter_rust_bridge`)** would require a dedicated device spike before commitment.

## Questions Hans must answer

1. **Choice for D-07:** Which option should Reeve adopt for screens: Option A (Dioxus 0.7), Option B (Rust core + web UI + Tauri 2), Option C (Leptos + Tauri 2, after a spike), or Option D (Flutter + `flutter_rust_bridge`, after a spike)?
2. **Language boundary vs speed/RAM:** Do you accept a TypeScript/CSS UI layer over the Rust core (Option B) to keep Android RAM and web download smaller and reuse `reeve-web`'s `owner.css` style, or must the UI layer itself be written in Rust (Option A or C)?
3. **Phone verification and iOS gate:** When can you complete the postponed Infinix GT 30 manual checks (real fingerprint passkey, soft keyboard, TalkBack screen reader, and OS large text), and may D-07 close before an iPhone/iOS device is tested (marking iOS `[AWAITING DATA]`)?
4. **Numeric ceilings (D-06, RQ-004):** What maximum idle/peak RAM, download/package size, and cold-start limits should be set for entry-level Android phones (2 to 4 GB RAM) and entry-level laptops?
5. **Unmeasured options:** If you prefer Option C or Option D over Options A and B, do you authorise a time-boxed spike on the same Infinix GT 30 and laptop harness before unlocking screen rendering?
