# RQ-003: Tauri 2 laptop spike (T-RD-004)

Measured on 2026-12-20 on a MacBook Pro (Apple M5, 16 GB RAM, macOS, `aarch64-apple-darwin`). Status: **partial (laptop done, phone blocked)** because the phone refused the test install on 2026-12-21 (see Phone run). Spike source lives in `spikes/t-rd-004-tauri/` outside npm workspaces.

## Pinned versions and owner screen

- Toolchain: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1`, `tauri-cli 2.13.1`, Google Chrome `155.0.8059.40`.
- Crates pinned in `spikes/t-rd-004-tauri/src-tauri/Cargo.toml`: `tauri = "=2.13.1"`, `tauri-build = "=2.8.1"`, `axum = "=0.8.9"`, `tokio = "=1.54.2"`, plus `wry 0.58.2` and `tao 0.38.0` in `Cargo.lock`.
- Screen built: mock passkey sign-in on localhost, 3 synthetic plain-words recipes (example: boarding-house rent due in 3 days, daily summary, late follow-up), and 1 P2 decision message (`"Send 3 due-date reminders to customers now?"`) with 3 options (`Send reminders now` recommended, `Wait until Monday`, `Explain first`), impact, risk, free cost (`Rp0`), default, and 10-minute undo.

## Measurements (5 runs each, median and min-max spread)

| Device | Build | Idle MB | Peak MB | Download KB | Package MB | Cold start ms | Tap delay ms | Passkey | Keyboard | Screen reader | Command |
|---|---|---|---|---|---|---|---|---|---|---|---|
| MacBook Pro M5 16 GB | Web (Chrome 155, axum) | 1159.8 (1049.4-1160.9) | 1310.6 (1261.4-1471.0) | 10.0 (3.2 gzip) | n/a (web) | 979 (500-1188) | 17.6 (17.1-20.5) | Pass (CDP virtual CTAP2 on localhost) | Pass (Tab, Enter/Space) | Partial (Chrome AX 11 nodes; VoiceOver audio not toggled) | `reeve-tauri-spike --web 4183` + Chrome headless |
| MacBook Pro M5 16 GB (CPU 4x) | Web (Chrome 155, axum) | 1156.7 (1156.5-1161.5) | 1448.4 (1445.8-1452.5) | 10.0 (3.2 gzip) | n/a (web) | 483 (462-513) | 18.0 (17.6-23.9) | Pass (CDP virtual CTAP2 on localhost) | Pass (Tab, Enter/Space) | Partial (Chrome AX 11 nodes; VoiceOver audio not toggled) | `Emulation.setCPUThrottlingRate(4)` |
| MacBook Pro M5 16 GB | macOS desktop (.app / .dmg) | 173.4 (173.0-174.3) | 185.1 (185.0-185.5) | 3025 (.dmg) | 10.95 (.app) / 2.95 (.dmg) | 782 (753-1399) | 8.0 (1.0-11.0) | Partial (WKWebView NotAllowedError on tauri://localhost; mock fallback used) | Pass (Tab + Space verified) | Partial (macOS AX 33 nodes; VoiceOver audio not toggled) | `cargo tauri build --bundles app,dmg` |
| MacBook Pro M5 16 GB (throttled) | macOS desktop (.app / .dmg) | 173.0 (172.6-173.3) | 184.3 (183.5-184.6) | 3025 (.dmg) | 10.95 (.app) / 2.95 (.dmg) | 854 (816-900) | 105.0 (96.0-133.0) | Partial (WKWebView NotAllowedError on tauri://localhost; mock fallback used) | Pass (Tab + Space verified) | Partial (macOS AX 33 nodes; VoiceOver audio not toggled) | `taskpolicy -b .../reeve-tauri-spike` |
| Infinix GT 30 (Android 16) | Android (.apk) | [AWAITING HANS: phone refused the test install, see Phone run below] | [AWAITING HANS: phone refused the test install, see Phone run below] | [AWAITING HANS: phone refused the test install, see Phone run below] | [AWAITING HANS: phone refused the test install, see Phone run below] | [AWAITING HANS: phone refused the test install, see Phone run below] | [AWAITING HANS: phone refused the test install, see Phone run below] | [AWAITING HANS: phone refused the test install, see Phone run below] | [AWAITING HANS: phone refused the test install, see Phone run below] | [AWAITING HANS: phone refused the test install, see Phone run below] | [AWAITING HANS: phone refused the test install, see Phone run below] |
| iPhone (none available) | iOS (.ipa) | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] |

## Phone run (2026-12-21)

- **Not run.** Tauri 2 Android needs `cargo tauri android init` and an `.apk` build, and the result could not be installed: the phone refused the Dioxus test install with `INSTALL_FAILED_VERIFICATION_FAILURE` (see `dioxus-spike.md`, Phone run), so building a second app first would add no number. To keep both frameworks on the same footing, the Tauri build and the measurement use the same script (`spikes/phone-android/measure.sh`) and the same method once Hans allows installs.
- **Needs Hans:** the same one action as in `dioxus-spike.md`. Tauri package id is `app.reeve.spike.tauri`.

## Method and breakdown

- **Memory:** Web RSS sums `reeve-tauri-spike --web` (`11.2 MB`) plus the fresh `--user-data-dir` Chrome process tree (`9` processes, `1148.6 MB` idle). Desktop RSS sums `reeve-tauri-spike` (`96.5 MB` median) plus its `3` newly spawned `com.apple.WebKit.*` helpers (`WebContent`, `Networking`, `GPU`, `76.9 MB` median).
- **Repeated interactions:** Each run signed in, then repeated `Explain first` -> `Back to decision` -> `Wait until Monday` 5 times and ended with `Send reminders now`.
- **Throttled laptop method:** Web used Chrome CDP `Emulation.setCPUThrottlingRate({ rate: 4 })`. Desktop used macOS `taskpolicy -b` (efficiency-core and background QoS throttling, since macOS has no fixed 4x CPU clock cap without root); tap-to-paint latency rose from `8.0 ms` to `105.0 ms`.
- **Accessibility:** Keyboard `Tab` + `Space`/`Enter` navigation passed on both builds. Chrome `Accessibility.getFullAXTree` exposed all 11 semantic nodes and macOS `System Events` exposed 33 `AXWebArea`/`AXHeading`/`AXStaticText`/`AXButton` nodes; live VoiceOver audio was not toggled on.

## Build commands

```bash
cd spikes/t-rd-004-tauri/src-tauri
cargo build --release
./target/release/reeve-tauri-spike --web 4183

cd ..
cargo tauri build --bundles app,dmg
```

## Problems hit

1. **WebAuthn rejects IP literals:** Chrome threw `SecurityError: This is an invalid domain.` on `http://127.0.0.1:4183/`; using `http://localhost:4183/` with CDP `WebAuthn.addVirtualAuthenticator` (CTAP2) passed.
2. **Desktop `WKWebView` passkeys:** `navigator.credentials.create` on `tauri://localhost` threw `NotAllowedError` because `tauri://` is a custom scheme and `WKWebView` lacks a CDP virtual authenticator, so the desktop spike used its localhost mock fallback. Real Tauri mobile/desktop passkeys require native platform plugins or an `https://` associated-domain origin (confirming the flag in [licences.md](licences.md)).
3. **Android build preparation:** `~/Library/Android/sdk` has `platforms;android-35` and `build-tools;34.0.0`/`35.0.0` (with Homebrew `openjdk@17` and `gradle`), but lacks Android NDK and `aarch64-linux-android` Rust targets; skipped downloading NDK (~700+ MB) because phone runs were postponed. The NDK, `JAVA_HOME` and the `aarch64-linux-android` target were installed on 2026-12-21, but the Tauri Android build was not made because the phone refused the Dioxus test install (see Phone run).
4. **Local port collisions:** Port `4173` was occupied by another local test server and IPv4/IPv6 `localhost` collided on `4184` during an early check, so web benchmarks ran isolated on port `4183` and AX verification ran on `4195`.
