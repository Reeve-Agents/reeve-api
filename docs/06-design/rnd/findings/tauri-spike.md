# RQ-003: Tauri 2 laptop spike (T-RD-004)

Measured on 2026-12-20 on a MacBook Pro (Apple M5, 16 GB RAM, macOS, `aarch64-apple-darwin`). Status: **partial (laptop done; phone cold start, memory and size done on 2026-12-21; phone tap delay, passkey, keyboard and screen reader still open)** (see Phone run). Spike source lives in `spikes/t-rd-004-tauri/` outside npm workspaces.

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
| Infinix GT 30 (Android 16) | Android (.apk, signed with a throwaway key) | 143.3 PSS (142.2-150.5); 278.8 RSS (278.2-283.5); signed-out screen | 148.1 PSS (146.6-155.7); 286.0 RSS (285.1-291.0); taps hit no control | n/a (sideloaded over the USB cable; apk is 12,638.2 KiB) | 12.34 (12,941,566 B) | 267 (244-430) | [AWAITING DATA: the Tauri screen has no bottom tab bar, so the 80-tap script hit no control and drew only 2 frames; needs a Tauri-specific tap script] | [AWAITING HANS: needs Hans on the phone (real fingerprint or screen lock, phone accessibility settings)] | [AWAITING HANS: needs Hans on the phone (real fingerprint or screen lock, phone accessibility settings)] | [AWAITING HANS: needs Hans on the phone (real fingerprint or screen lock, phone accessibility settings)] | `cargo tauri android build --apk --target aarch64`, then `spikes/phone-android/measure.sh` |
| iPhone (none available) | iOS (.ipa) | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] |

## Phone run (2026-12-21)

- **Build:** `cargo tauri android init --ci` then `cargo tauri android build --apk --target aarch64` in `spikes/t-rd-004-tauri/src-tauri` (needs `JAVA_HOME` of `openjdk@17`, `ANDROID_HOME`, `NDK_HOME` at NDK `27.2.12479018`, and the 4 Android Rust targets). The generated `src-tauri/gen/` folder is not committed. Gradle fetched Android build tools 36 (a free SDK part). The result is an unsigned universal apk; it was aligned and signed with a throwaway debug key made for this test (not committed) so the phone accepts it. Package: 12,941,566 B (12.34 MiB), `lib/arm64-v8a` only, package id `app.reeve.spike.tauri`.
- **Install:** worked after Hans changed the phone's developer options. The test app was removed after the run (0 Reeve packages left).
- **Method:** the same script and the same definitions as `dioxus-spike.md` (`spikes/phone-android/measure.sh`, 5 runs: cold start from `am start -W`, `dumpsys meminfo` PSS and RSS of the app process, `dumpsys gfxinfo` frame times, package size from the installed file).
- **Numbers (median, min-max over 5 runs):** cold start 267 ms (244-430); idle 143.3 MiB PSS (142.2-150.5) and 278.8 MiB RSS (278.2-283.5); highest memory during the taps 148.1 MiB PSS (146.6-155.7) and 286.0 MiB RSS (285.1-291.0).
- **Not comparable with Dioxus (limit of this run):** the script taps the 4 bottom tab positions. The Dioxus spike screen has a bottom tab bar; the Tauri spike screen starts signed out (one "Sign in with passkey" card) and has no tab bar, so the 80 taps hit no control and `gfxinfo` saw only 2 frames. The Tauri "peak" is therefore close to its idle number, and its tap delay is `[AWAITING DATA: needs a Tauri-specific tap script that signs in with the mock flow and then uses the decision buttons]`. Idle numbers and package size are measured on a different screen (a short signed-out card against a full screen with 4 tabs), so a small share of the idle gap can come from the screen and not the framework. Cold start is the time to the first activity screen for both and does not include web content painting.
- **Still waiting for Hans:** passkey on the phone (a real fingerprint or screen lock is needed), soft keyboard check and screen reader (a phone setting that stays unchanged). The iPhone row stays `[AWAITING DATA: no iPhone available]`.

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
3. **Android build preparation:** `~/Library/Android/sdk` had `platforms;android-35` and `build-tools;34.0.0`/`35.0.0`, but no Android NDK and no Android Rust targets. On 2026-12-21 NDK `27.2.12479018`, `JAVA_HOME` (Homebrew `openjdk@17`) and the 4 Android Rust targets were added, and the first Gradle build fetched build tools 36. The build gives an unsigned apk; the phone accepts it only after it is signed (a throwaway key was used for the test).
4. **Local port collisions:** Port `4173` was occupied by another local test server and IPv4/IPv6 `localhost` collided on `4184` during an early check, so web benchmarks ran isolated on port `4183` and AX verification ran on `4195`.
5. **Phone install check:** the phone's USB install check refused test apps (`INSTALL_FAILED_VERIFICATION_FAILURE`) until Hans changed the developer options; installs need `--user 0` on this phone.
