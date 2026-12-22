# RQ-003: Dioxus 0.7 laptop spike (T-RD-003)

Measured on 2026-12-20 on a MacBook Pro (Apple M5, 16 GB RAM, macOS, `aarch64-apple-darwin`). Status: **partial (laptop done; phone speed, memory and size done on 2026-12-21; phone passkey, keyboard and screen reader wait for Hans)** (see Phone run). Spike source lives in `spikes/t-rd-003-dioxus/` outside npm workspaces.

## Audit (2026-12-23, T-RD-003 and T-RD-004)

Checked against the raw phone runs and the two methods sections, not re-measured. The spikes were not built by the auditor.

- **Phone rows:** cold start, idle and peak memory and package size of both shells match the raw 5-run data. One figure was wrong and is corrected: the Dioxus frame time is `14` ms at the median, not `13.5`. The Tauri tap timings per run fit the reported values; the pooled figures over all 200 taps were not recomputed (raw taps not kept).
- **Laptop memory is not comparable between the two files:** Dioxus was measured with macOS `footprint` (physical memory), Tauri with a sum of `ps` RSS (counts shared pages). Do not read the laptop memory columns line by line. Laptop cold start, download size and tap delay were not re-checked (no raw data kept).
- **Still open:** passkey on the phone (`T-RD-012`), and keyboard and screen reader on the phone (`T-RD-921`).
- **Effect on `D-07`:** none. It is decided (Tauri 2, `KEP-19`, ADR-0008).

## Pinned versions and owner screen

- Toolchain: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1`, `dx 0.7.10 (57d6794)`, Google Chrome `155.0.8059.40`.
- Crates pinned in `spikes/t-rd-003-dioxus/Cargo.toml`: `dioxus = "=0.7.10"`, `axum = "=0.8.9"`, `tokio = "=1.54.2"`, `tower-http = "=0.6.8"`, `serde = "=1.0.230"`, `serde_json = "=1.0.157"` (with `wasm-bindgen 0.2.130`, `wry`, and `tao` resolved in `Cargo.lock`).
- Screen built: mock passkey sign-in on localhost, 4 synthetic plain-words recipes (example: due-date rent reminder, unpaid invoice follow-up, weekly marketing post, daily cash summary), and 1 P2 decision message (`"Reeve wants to remind 3 tenants whose rent is due in 3 days. Send now?"`) with 4 options (`Send reminders now` recommended, `Wait until Monday`, `Let me edit the message`, `Explain first`), impact, risk, free cost (`Rp0`), default, and 10-minute undo.

## Measurements (5 runs each, median and min-max spread)

| Device | Build | Idle MB | Peak MB | Download KB | Package MB | Cold start ms | Tap delay ms | Passkey | Keyboard | Screen reader | Command |
|---|---|---|---|---|---|---|---|---|---|---|---|
| MacBook Pro M5 16 GB | Web (Chrome 155, WASM + axum) | 386.0 (357.0-550.0; tab 42.0) | 455.0 (432.0-632.0; tab 52.0) | 776.9 (271.3 gzip) | n/a (web) | 43.7 (37.1-63.0) | 2.4 (1.6-2.7) | Pass (CDP virtual CTAP2 on localhost) | Pass (Tab, Enter, Space) | Partial (Chrome AX 12 role groups, 9 buttons; VoiceOver audio not toggled) | `dx build --release --platform web --features web` + `mock-api` |
| MacBook Pro M5 16 GB (CPU 4x) | Web (Chrome 155, WASM + axum) | 401.0 (380.0-528.0; tab 42.0) | 467.0 (450.0-630.0; tab 51.0) | 776.9 (271.3 gzip) | n/a (web) | 132.9 (121.3-137.0) | 5.1 (4.45-6.10) | Pass (CDP virtual CTAP2 on localhost) | Pass (Tab, Enter, Space) | Partial (Chrome AX 12 role groups, 9 buttons; VoiceOver audio not toggled) | `Emulation.setCPUThrottlingRate(4)` |
| MacBook Pro M5 16 GB | macOS desktop (.app / .dmg) | 68.7 (68.4-73.1) | 170.1 (162.7-174.1) | 1954 (.dmg) | 4.88 (.app) / 1.95 (.dmg) | 343.9 (324.9-668.6) | 5.46 (5.28-7.25) | Fail (WKWebView NotAllowedError on dioxus://) | Partial (9 native buttons; AXPress verified, foreground Tab not run) | Partial (macOS AXWebArea 9 AXButton, 2 AXHeading, 12 AXStaticText; VoiceOver audio not toggled) | `dx bundle --release --platform desktop --features desktop` |
| MacBook Pro M5 16 GB (throttled) | macOS desktop (.app / .dmg) | 69.6 (68.6-74.7) | 147.5 (138.6-155.2) | 1954 (.dmg) | 4.88 (.app) / 1.95 (.dmg) | 948.4 (622.9-1781.0) | 6.65 (5.77-7.39) | Fail (WKWebView NotAllowedError on dioxus://) | Partial (9 native buttons; AXPress verified, foreground Tab not run) | Partial (macOS AXWebArea 9 AXButton, 2 AXHeading, 12 AXStaticText; VoiceOver audio not toggled) | `taskpolicy -b .../reeve-dioxus-spike` |
| Infinix GT 30 (Android 16) | Android (.apk, debug-signed) | 189.6 PSS (179.8-191.6); 324.5 RSS | 227.1 PSS (225.8-232.1); 364.1 RSS | n/a (sideloaded over the USB cable; apk is 8,835.7 KiB) | 8.63 (9,047,740 B) | 723 (648-1214; run 1 was a cold-cache outlier) | 14 p50 frame time (13-14), p95 21 (20-22), 1 janky frame in about 410 (frame time, not tap-to-paint) | [AWAITING HANS: needs Hans on the phone (real fingerprint or screen lock, phone accessibility settings)] | [AWAITING HANS: needs Hans on the phone (real fingerprint or screen lock, phone accessibility settings)] | [AWAITING HANS: needs Hans on the phone (real fingerprint or screen lock, phone accessibility settings)] | `dx build --release --platform android --target aarch64-linux-android --features mobile`, then `spikes/phone-android/measure.sh` |
| iPhone (none available) | iOS (.ipa) | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] |

## Phone run (2026-12-21)

- **Build:** `dx build --release --platform android --target aarch64-linux-android --features mobile` (about 3 minutes on the M5). Output is the Gradle debug variant: 9,047,740 B (8.63 MiB) with `lib/arm64-v8a/libmain.so` at 8,515,136 B, minimum Android 7 (API 24). The Rust library is built with the release profile, the package is debug-signed, so a store build would be a little smaller. `dx bundle` makes only an app bundle (`.aab`), which cannot be installed directly.
- **Install:** the phone refused earlier installs with `INSTALL_FAILED_VERIFICATION_FAILURE`. After Hans changed the phone's developer options the install worked, and the test app was removed again after the run (0 Reeve packages left).
- **Method (same script as Tauri, `spikes/phone-android/measure.sh`, 5 runs):** cold start from `am start -W` (`TotalTime`, the time until the first screen of the app is up, not until the web content is painted), idle memory 3 s after launch and peak memory as the highest of 4 samples during 80 taps across the 4 bottom tabs, both from `dumpsys meminfo` of the app process (PSS = proportional set size, the fair share of memory the app owns; RSS = resident size, which counts shared pages and is larger), frame times from `dumpsys gfxinfo`, package size from the installed file. The cells hold PSS and RSS in MiB (kB / 1024); laptop rows use macOS `footprint`, so laptop and phone memory numbers are not the same unit and are not compared line by line. The system WebView may run its page renderer in a separate process that `meminfo` of the app does not include; this holds for Dioxus and Tauri alike.
- **Numbers (median, min-max over 5 runs):** cold start 723 ms (648-1214); idle 189.6 MiB PSS (179.8-191.6) and 324.5 MiB RSS (run 1 was 238.2); peak 227.1 MiB PSS (225.8-232.1) and 364.1 MiB RSS (317.6-364.8); about 410 frames drawn during the taps (388-416), 1 janky frame per run, frame time 13-14 ms at p50, 19 ms at p90, 20-22 ms at p95.
- **Tap delay column:** holds frame time during taps. Tap-to-paint is not measured natively (no on-device instrumentation), so it is not the web harness definition.
- **Still waiting for Hans:** passkey on the phone (a real fingerprint or screen lock is needed), soft keyboard check and screen reader (TalkBack is a phone setting that stays unchanged). The iPhone row stays `[AWAITING DATA: no iPhone available]`.

## Method and breakdown

- **Memory (`footprint`):** Measured with macOS `footprint` (physical memory, matching `baseline-harness/measure.mjs`), not `ps` RSS. Web totals sum the isolated Chrome `--user-data-dir` process tree; the `tab` number is the single renderer process (`42.0 MiB` idle, `51.0-52.0 MiB` peak), and `mock-api` adds `1.4 MiB`. Desktop totals sum `reeve-dioxus-spike` (`22.0-24.0 MiB`) plus its `3` newly spawned `com.apple.WebKit.*` helpers (`46.5 MiB` idle, rising to `~148 MiB` peak after tab switches). Package sizes are binary MiB (`5,121,023 B` `.app`, `2,049,270 B` `.dmg`); download KB is KiB (`795,572 B` raw, `277,846 B` gzipped across 4 requests).
- **Repeated interactions:** Each run performed `20` rounds across all `4` bottom tabs (`80` switches).
- **Throttled laptop method:** Web used Chrome CDP `Emulation.setCPUThrottlingRate({ rate: 4 })`. Desktop used macOS `taskpolicy -b` (efficiency cores and background QoS); cold start rose from `343.9 ms` to `948.4 ms`.
- **Accessibility:** Web passed `Tab`, `Enter` (with CR), and `Space` checks; Chrome `Accessibility.getFullAXTree` exposed all semantic roles (`banner`, `main`, `navigation`, `heading`, `region`, `button`). Desktop exposed `AXWebArea` (`Dioxus app`) with `AXHeading`, `AXStaticText`, and `AXButton` nodes to macOS Accessibility; live VoiceOver audio was not toggled on.

## Build commands

```bash
cd spikes/t-rd-003-dioxus
cargo build --release --bin mock-api --features server
dx build --release --platform web --features web
./target/release/mock-api target/dx/reeve-dioxus-spike/release/web/public
dx bundle --release --platform desktop --features desktop
```

## Problems hit

1. **`dx` metadata fails when `dioxus` is optional:** Marking `dioxus` as `optional = true` in `Cargo.toml` caused `dx build` to fail with `failed to detect wasm-bindgen version` because `dx` inspects `cargo metadata` without `--features web`. Making `dioxus` a direct dependency resolved this.
2. **CLI patch mismatch:** `dx 0.7.12` logged `dx and dioxus versions are incompatible` against `dioxus 0.7.10`; installing `dx 0.7.10` matched cleanly.
3. **`strip = true` breaks `wasm-bindgen`:** Setting `strip = true` in `[profile.release]` removed the `__wasm_bindgen_unstable` custom section before `wasm-bindgen` ran; removing `strip = true` lets `dx` run `wasm-opt` after `wasm-bindgen`.
4. **Desktop `WKWebView` passkeys:** `navigator.credentials.create` threw `NotAllowedError` under `dioxus://index.html` (`WKWebView` has no CDP virtual authenticator and rejects custom schemes); real Apple desktop/mobile passkeys need a native `ASAuthorization` bridge or an `https://` associated domain (`RQ-044`).
5. **Android build readiness (`dx doctor`):** `~/Library/Android/sdk` has `platforms/android-35` and `build-tools/34.0.0`, `35.0.0` (with Homebrew `openjdk@17`), but lacks Android NDK, `JAVA_HOME` in default path, and the `aarch64-linux-android` Rust target; NDK `27.2.12479018`, `JAVA_HOME` and the `aarch64-linux-android` target were installed on 2026-12-21 for the phone run (see Phone run).
7. **Phone install check:** the phone's USB install check refused the test app (`INSTALL_FAILED_VERIFICATION_FAILURE`) until Hans changed the developer options; installs need `--user 0` on this phone because it has a second user space.
6. **Port collision:** Port `4183` was already occupied by the Tauri spike server (`T-RD-004`), so `mock-api` ran on `localhost:4184`.
