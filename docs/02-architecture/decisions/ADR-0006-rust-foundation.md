# ADR-0006: Rust application foundation

- **Status:** Accepted for the Rust core; UI framework choice resolved in [ADR-0008](ADR-0008-screen-framework-tauri-web.md) (`D-07`, `KEP-19`, 2026-12-21: Option B, Rust core + native web UI + Tauri 2; never a PWA). Numeric device pass marks (`D-06`) and phone manual checks remain open.
- **Date:** 2026-12-20
- **Decided by:** Orchestrator. On 2026-12-20 Hans left the framework choice to the orchestrator, with one fixed rule: never a PWA, only real web, desktop and mobile apps (see [decisions](../../status/decisions.md)). If the device test misses its ceilings, the Tauri 2 fallback below applies without a new decision.

## Context

Hans requires a real web application and installable desktop and mobile application packages, not a PWA or browser bookmark. Reeve needs an accessible experience that works on entry-level devices. Rust is the intended shared foundation, but its use alone does not prove small size, low memory use, native controls or accessibility. The existing TypeScript system remains the reference until the corresponding Rust implementation passes the same independent Auditor suites. Migrate one capability at a time, preserve rollback, and do not switch a capability on claims of parity alone.

## Options

| Option | Gain | Cost | Reversible? |
|---|---|---|---|
| A. Dioxus UI with shared Rust core | One Rust-oriented UI across web, desktop and mobile | Webview and experimental native renderer need device and accessibility tests | Yes, before adoption |
| B. Tauri 2 shells with web UI and Rust core | Reuse web skills and platform webviews across desktop and mobile | UI and Rust remain separate; webview versions vary by device | Yes, before adoption |
| C. Leptos web UI with a separate desktop and mobile shell | Rust web UI with server and browser rendering | Extra shell integration and mobile validation | Yes, before adoption |
| D. Keep TypeScript UI and add Rust core selectively | Lowest immediate migration risk | Two languages and separate UI maintenance | Yes |

[Dioxus](https://github.com/DioxusLabs/dioxus) describes web, desktop and mobile support and an experimental native renderer; it is MIT OR Apache-2.0. [Tauri](https://github.com/tauri-apps/tauri) supports desktop and mobile shells; its [webview documentation](https://tauri.app/reference/webview-versions/) explains that the device supplies the webview. [Leptos](https://github.com/leptos-rs/leptos) targets web applications. Review each pinned release, its full dependency licences and maintenance before adoption; current repository activity does not guarantee future support. A webview shell is not proof of native widgets.

## Recommendation

Recommend Dioxus with an axum backend, using installable system-webview desktop and mobile packages and a browser web application. Prototype A first against B as a control. Retain D as the delivery fallback while Rust is evaluated; do not replace a working feature until its corresponding Auditor suites pass. Make no production framework commitment until the spike has measured device performance, accessibility and platform-specific authentication. The Dioxus mobile webview route needs real-device validation before production. Its native renderer remains experimental and is not a production commitment. If the Dioxus mobile spike fails, use Tauri 2 as the installable webview fallback after testing it; if both fail, evaluate platform-native shells with the shared Rust core. A recommendation is not acceptance of this ADR.

## Spike and decision gates

Build the same small recipe list, decision card, local draft and passkey integration on each candidate. Use only synthetic data and mock services. Record exact versions, compiler options, operating system, hardware, screen reader, build commands, sample size and raw results. Measure a cold start, idle and peak resident memory after the same repeated interactions, installed size, download size and responsiveness on representative low-end Android and desktop devices, as well as browser delivery. Include platform webview memory and dependencies, not just the Rust executable. Repeat runs and report variability. Validate keyboard, large text, screen reader, offline restart and recovery.

- Target devices (Hans, 2026-12-20, D-01 option B): an Infinix GT 30 Android phone (model X6876, MediaTek MT6878, arm64, 8 GB RAM of which about 7.3 GiB is visible to Android, Android 16 / API 36, Android System WebView 159, 1224 x 2720 screen, read over adb on 2026-12-20); and a MacBook Pro with an Apple M5 chip and 16 GB RAM. The laptop is far above an entry-level laptop, so its raw results are an upper bound; also run it with capped memory and CPU to approximate an entry-level laptop. No iPhone is available, so iPhone results are marked partial until one is added. The GT 30 is a mid-range phone, not a low-cost one, so its results are also better than an entry-level Android phone would show; low-cost Android results stay partial until such a phone is added.
- Memory ceiling: [AWAITING DATA: measured baseline (T-RD-002) and agreed limits (D-06)].
- Pass mark for idle and peak memory: [AWAITING DATA: measured baseline and agreed numeric ceilings per device].
- Pass mark for installed and download size: [AWAITING DATA: measured baseline and agreed numeric ceilings per platform].
- Pass mark for cold start and interaction delay: [AWAITING DATA: baseline and agreed numeric thresholds].
- Passkey, accessibility, offline recovery and Auditor parity: all must pass their documented acceptance tests; failures block migration.
- Results, licences and maintenance review: [AWAITING DATA: spike evidence]. No candidate passes on an unmeasured threshold.

## Consequences

The spike needs development time and representative devices. Shared core logic still needs platform integration and independent tests. Keep security decisions and approvals on trusted boundaries, not only in the UI. The cost of store distribution and device testing is [AWAITING DATA: actual cost]; no paid service is authorised by this proposal.

## Platform fit and evidence

Dioxus builds Android APK and iOS IPA packages, and desktop packages; web runs in a browser using WebAssembly. Its mobile and desktop UI uses a webview by default. The GPU native renderer is experimental, not a mature replacement. Dioxus describes axum integration in its [official repository](https://github.com/DioxusLabs/dioxus); verify the selected stable release and actual device behaviour. Mobile packaging support is documented, but maturity for Reeve's passkeys, accessibility and low-end devices remains unproven. [AWAITING DATA: phone and laptop RAM and app sizes from the spike].

Tauri 2 creates installable desktop and Android/iOS applications, using the platform webview; the web UI may also run independently in a browser. Its Rust backend can communicate with an axum service over an API; this needs integration testing. Its [mobile documentation](https://v2.tauri.app/start/) describes supported targets; individual plugin maturity varies. [AWAITING DATA: phone and laptop RAM and app sizes from the spike].

Leptos renders a web UI in the browser; a separate shell must package it as a desktop and mobile app, for example Tauri with a system webview. It has no established fully native renderer in this proposal. Its axum integration is described in the [Leptos repository](https://github.com/leptos-rs/leptos). Mobile packaging and device performance depend on the chosen shell. [AWAITING DATA: phone and laptop RAM and app sizes from the spike].

The existing TypeScript UI in a browser is not a PWA requirement; it needs an installable shell to satisfy the desktop and phone requirement. Tauri is a possible webview shell and an API can connect it to axum. Mobile quality and [AWAITING DATA: phone and laptop RAM and app sizes] require measurement. No alternative is presumed to meet the device budget without a spike.
