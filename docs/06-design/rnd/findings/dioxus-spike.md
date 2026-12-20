# RQ-003: Dioxus 0.7 laptop spike (T-RD-003)

Measured on 2026-12-20 on a MacBook Pro (Apple M5, 16 GB RAM, macOS, `aarch64-apple-darwin`). Status: **partial (laptop done, phone blocked)** because the phone refused the test install on 2026-12-21 (see Phone run). Spike source lives in `spikes/t-rd-003-dioxus/` outside npm workspaces.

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
| Infinix GT 30 (Android 16) | Android (.apk) | [AWAITING HANS: phone refused the test install, see Phone run below] | [AWAITING HANS: phone refused the test install, see Phone run below] | [AWAITING HANS: phone refused the test install, see Phone run below] | 8.63 (9,047,740 B, debug-signed build, see Phone run) | [AWAITING HANS: phone refused the test install, see Phone run below] | [AWAITING HANS: phone refused the test install, see Phone run below] | [AWAITING HANS: phone refused the test install, see Phone run below] | [AWAITING HANS: phone refused the test install, see Phone run below] | [AWAITING HANS: phone refused the test install, see Phone run below] | [AWAITING HANS: phone refused the test install, see Phone run below] |
| iPhone (none available) | iOS (.ipa) | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] | [AWAITING DATA: no iPhone available] |

## Phone run (2026-12-21)

- **Build:** `dx build --release --platform android --target aarch64-linux-android --features mobile` (about 3 minutes on the M5). Output is the Gradle debug variant: 9,047,740 B (8.63 MiB) with `lib/arm64-v8a/libmain.so` at 8,515,136 B, minimum Android 7 (API 24). The Rust library is built with the release profile, the package is debug-signed, so a store build would be a little smaller. `dx bundle` makes only an app bundle (`.aab`), which cannot be installed directly.
- **Result:** the phone refused every fresh install from the laptop with `INSTALL_FAILED_VERIFICATION_FAILURE` (more than 5 tries across 2 sessions, with and without the main user flag). One earlier install did succeed and started (`am start -W` cold start 2026 ms in a single uncontrolled try, **not** a data point), so the block is intermittent and comes from the phone's own install check. No prompt was visible on the screen. By the phone rules, settings on the phone are not changed, so the run stopped there.
- **What Hans can do:** allow installs from the USB cable on the phone (the developer option for installing over USB and, if shown, the phone's app check), or tap the allow prompt once when it appears. Then run `spikes/phone-android/measure.sh <apk> id.reeve.spike.dioxus dev.dioxus.main.MainActivity out.json` (5 runs). The script installs, measures and removes the test app.
- **Planned method (same for Dioxus and Tauri):** cold start from `am start -W` (`TotalTime`), idle and peak memory as proportional set size and resident size from `dumpsys meminfo` (idle after 3 s, peak as the highest of 4 samples taken during 80 taps across the 4 bottom tabs), tap cost from `dumpsys gfxinfo` frame times (50th, 90th, 95th percentile and janky frames), package size from the installed file. Tap delay from tap to paint is not measured natively (no on-device instrumentation), so the column holds frame time, not the web harness definition. Proportional set size and macOS `footprint` are close but not the same, so laptop and phone memory are compared with care.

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
6. **Port collision:** Port `4183` was already occupied by the Tauri spike server (`T-RD-004`), so `mock-api` ran on `localhost:4184`.
