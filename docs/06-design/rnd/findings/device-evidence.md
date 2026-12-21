# Remaining device evidence (T-RD-921)

Checked 2026-12-21, desk research and existing repo measurements only (`BP-10`, `F-UX-02`, `F-UX-08`, `F-UX-09`, `RQ-003`, `RQ-004`). Phone tests were postponed by Hans, so no phone was connected, no command was run on any phone, and no test result was assumed. Never record device serial numbers, hardware IDs, accounts or personal data in any log or finding. Both open items stay explicit and blocked until measured or decided by Hans.

## 1. Manual accessibility checks on the test phone (`RQ-003`)

Status: `[AWAITING DATA: phone accessibility checks]` (linked to `RQ-003`, `T-RD-012`, `F-UX-08`, `F-UX-09`).

### What is already checked vs what stays open

| Check | Status | Evidence or gap |
|---|---|---|
| Plain labels and bilingual state text in code | Checked (`T-UX-904`) | `crates/reeve-control/src/accessible_view.rs` checks plain labels, 9 state names/descriptions in English and Indonesian, non-colour cues, length limits and duplicate labels. |
| Browser and macOS desktop accessibility tree | Partial (`T-RD-004`) | `tauri-spike.md` passed keyboard (`Tab`, `Space`/`Enter`) and exposed 11 Chrome AX nodes and 33 macOS AX nodes; live VoiceOver audio was not toggled on. |
| Phone manual accessibility checks | `[AWAITING DATA: phone accessibility checks]` | TalkBack navigation, soft keyboard, Switch Access/keyboard, maximum font/display scaling, 48dp touch targets and real-screen contrast on the test phone (Infinix GT 30, Android 16, see `ADR-0006`) remain postponed by Hans. |
| iPhone / iOS checks | `[AWAITING DATA: no iPhone available]` | No iPhone is in the test set (`RQ-001`, `D-01`). |

### Manual check protocol to run later on the test phone

Run only on a synthetic test build (`reeve-web` owner screens in Tauri 2) using invented business data and a synthetic account. Never store `adb` serial numbers, account names or screenshots containing personal notifications.

1. **Preparation (no identifiers stored):**
   - Confirm only synthetic data is loaded and test both English and Indonesian (`F-UX-07`).
   - Record only generic model/OS version (`Infinix GT 30`, Android version, Android System WebView version from Developer options), date, pass/fail, and plain failure notes. Never log `adb` serials or device IDs.
2. **TalkBack linear swipe and explore-by-touch (`F-UX-02`, `F-UX-08`, `F-UX-09`):**
   - Enable TalkBack (`Settings > Accessibility > TalkBack`, per [Android accessibility testing](https://developer.android.com/training/accessibility/testing)); optionally enable TalkBack developer `Display speech output` for visual verification.
   - Swipe right/left across every screen (`Home`, `Decisions`, `Recipes` draft editor, `Guided setup` step, `Activity`, `Settings`) and test explore-by-touch.
   - Verify: (a) every button, input, tab and card announces a clear purpose in the active language without raw IDs or technical jargon; (b) focus order matches visual top-to-bottom reading order; (c) no unreachable control or focus trap exists (including inside P2 cards and `Explain first` overlays); (d) temporary notices and disabled/blocked states (`Paused`, `Held`, `Offline`, `Expired`) are spoken aloud with reason, never conveyed by colour or icon alone.
3. **Android Accessibility Scanner audit (`48dp` targets and contrast):**
   - Run Google Accessibility Scanner on the same synthetic screens ([Make apps more accessible](https://developer.android.com/guide/topics/ui/accessibility/apps)).
   - Verify zero interactive controls smaller than `48dp x 48dp` (note: [daily-view-style.md](../../ux/daily-view-style.md) currently lists `44px` round header buttons in `reeve-web`, so check physical `dp` size and Scanner warnings on Android).
   - Verify contrast meets at least `4.5:1` for normal text (under `18sp`, or bold under `14sp`) and `3:1` for large text.
4. **Maximum font size and display size scaling:**
   - Set Android `Settings > Display > Font size and display size` to maximum ([Android accessibility testing](https://developer.android.com/training/accessibility/testing)).
   - Re-open every screen in both English and Indonesian (Indonesian labels are often longer) and verify: no clipped text, no overlapping controls, all P2 decision buttons (`Recommend`, `Explain first`, `Decline`) remain reachable by scrolling, and no fixed-width bar hides the active action.
5. **Soft keyboard and Switch Access / external keyboard:**
   - Open the guided setup (`F-UX-09`) and plain-words recipe editor (`F-UX-02`) inputs; confirm the on-screen keyboard does not hide the focused field or primary submit button, and pressing back/dismiss preserves the draft.
   - Enable Switch Access (`Settings > Accessibility > Switch Access`, or connect an external keyboard `Tab`/`Enter`) and verify all and only actionable controls highlight in sequence ([Android accessibility testing](https://developer.android.com/training/accessibility/testing)).

### Result template (stays open until measured)

| Check | English result | Indonesian result | Notes |
|---|---|---|---|
| TalkBack linear swipe and labels | `[AWAITING DATA: phone accessibility checks]` | `[AWAITING DATA: phone accessibility checks]` | Linked to `RQ-003` |
| Accessibility Scanner (`48dp` targets, contrast) | `[AWAITING DATA: phone accessibility checks]` | `[AWAITING DATA: phone accessibility checks]` | Linked to `RQ-003` |
| Maximum font and display scaling | `[AWAITING DATA: phone accessibility checks]` | `[AWAITING DATA: phone accessibility checks]` | Linked to `RQ-003` |
| Soft keyboard and draft preservation | `[AWAITING DATA: phone accessibility checks]` | `[AWAITING DATA: phone accessibility checks]` | Linked to `RQ-003` |
| Switch Access / external keyboard order | `[AWAITING DATA: phone accessibility checks]` | `[AWAITING DATA: phone accessibility checks]` | Linked to `RQ-003` |

## 2. Numeric RAM and cold-start ceilings for Tauri 2 builds (`RQ-004`)

Status: `[AWAITING DECISION: Hans, numeric ceilings]` (linked to `RQ-004`, `T-RD-006`, `D-06`, `T-PL-004`).

### Official and public reference numbers

| Source | Metric or guidance | Official number or rule | Date / URL |
|---|---|---|---|
| Tauri v2 docs (`What is Tauri?`, `App Size`) | Minimal desktop binary size and build flags | States a minimal Tauri app can be under `600 KB` (no bundled browser engine); recommends `opt-level = "s"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`, and `build.removeUnusedCommands: true`. Publishes **no universal numeric RAM or cold-start ceilings**. | Checked 2026-12-21: [Tauri start](https://v2.tauri.app/start/), [App Size](https://v2.tauri.app/concept/size/) |
| Tauri v2 docs (`Webview Versions`) | Runtime dependency on OS WebView | Android uses the device's `Android System WebView` (Chromium-based, updated by OS/provider); macOS/iOS use `WKWebView`; Windows uses `WebView2`. Memory and startup therefore vary by OS WebView version and device RAM. | Checked 2026-12-21: [Webview Versions](https://v2.tauri.app/reference/webview-versions/) |
| Google Play Android Vitals (`App startup time`) | Excessive startup bad-behavior threshold (TTID: first frame displayed) | Cold startup `5 seconds or longer` (`>= 5,000 ms`); warm startup `>= 2,000 ms`; hot startup `>= 1,500 ms`. Docs advise optimizing for cold start and tracking both TTID and TTFD (fully interactive). | Checked 2026-12-21: [Android Vitals launch time](https://developer.android.com/google/play/vitals/launch-time), [App startup time](https://developer.android.com/topic/performance/vitals/launch-time) |
| Google Play Android Vitals (`Memory usage`) | Bad-behavior P90 threshold (Anonymous RSS + Swap, Android 13+) | `0 - 4 GB (0 - 3200 MB)` usable RAM tier: no Play threshold published (`-`). `4 GB (3200 - 4800 MB)` usable RAM tier: `2.00 GB` Foreground, `1.00 GB` User-Perceived Services / Background. `8 GB (6800 - 9216 MB)` tier: `2.25 GB` Foreground, `1.50 GB` Services / Background. Bitmap threshold (Android 16+): `200 MB` Services/Background, `400 MB` Cached. | Checked 2026-12-21: [Android Vitals thresholds](https://developer.android.com/topic/performance/vitals), [Memory usage](https://developer.android.com/google/play/vitals/memory-usage) |
| Android Memory Overview & Low-RAM API | Per-process RAM metric and low-RAM devices | Recommends **PSS** (Proportional Set Size = private memory + proportional share of shared memory) via `adb shell dumpsys meminfo` as the fair per-app footprint, and `ActivityManager.isLowRamDevice()` (for `ro.config.low_ram=true` / Android Go devices) to scale back caches and avoid the Low Memory Killer (`lmkd`). | Checked 2026-12-21: [Memory overview](https://developer.android.com/topic/performance/memory-overview), [ActivityManager](https://developer.android.com/reference/android/app/ActivityManager#isLowRamDevice()), [LMKs](https://developer.android.com/google/play/vitals/lmk) |
| Android Vitals (`Slow rendering`) | Frame timing budget | Target `16 ms` frame rendering for smooth 60 fps scrolling/taps; `0` frames should exceed `700 ms` (frozen frame). | Checked 2026-12-21: [Slow rendering](https://developer.android.com/google/play/vitals/render) |

**Why Play's 2.00 GB threshold is not enough for Reeve:** Google Play's `2.00 GB` foreground ceiling is a store-wide bad-behavior floor for 4 GB+ devices, whereas Indonesian entry-level phones (2 to 4 GB physical RAM, where Android Go or tight `lmkd` pressure leaves far less headroom) terminate backgrounded or heavy WebView apps well below 2.00 GB. Reeve's pass marks therefore use measured **PSS** (including WebView helper/renderer processes) and sub-second **cold-start TTID** rather than Play's 5-second / 2 GB ceilings.

### Measured Reeve reference points (already collected)

- **Browser baseline (`baseline.md`, `T-RD-002`, `reeve-web`):**
  - Apple M5 laptop (`CPU 1x`): `43.0 MiB` tab idle / `87.0 MiB` tab peak, `152.0 KiB` wire download, `83.8 ms` cold start (`230.2 ms` at `4x` CPU throttle), `5.0 ms` tap delay (`8.3 ms` throttled).
  - Infinix GT 30 Android Chrome: `50.0 MiB` tab idle / `74.6 MiB` tab peak, `167.9 KiB` wire download, `271.2 ms` cold start, `52.5 ms` tap delay.
- **Tauri 2.13.1 spike (`tauri-spike.md`, `T-RD-004`):**
  - Apple M5 macOS desktop: `173.4 MB` idle / `185.1 MB` peak (app + 3 WebKit helpers), `10.95 MB` `.app` / `2.95 MB` `.dmg`, `782 ms` cold start (`854 ms` throttled), `8.0 ms` tap delay (`105.0 ms` throttled).
  - Infinix GT 30 Android `.apk`: `143.3 MiB` PSS idle (`278.8 MiB` RSS) on signed-out card (`176.8 MiB` PSS median on full signed-in screen after 200 taps), `12.34 MiB` APK, `267 ms` cold start (`am start -W` `TotalTime` to first activity), `8.1 ms` handler-to-frame / `23.0 ms` event-to-frame tap delay.
- **Measurement caveats recorded in `tauri-spike.md`:** (1) `Infinix GT 30` has 8 GB RAM (~7.3 GiB usable), so it is stronger than a 2 to 4 GB entry-level Indonesian phone; (2) `dumpsys meminfo` on the app package can miss a separate WebView sandboxed renderer process; (3) `am start -W` `TotalTime` measures first activity draw (TTID), not full interactive screen render (TTFD).

### Candidate numeric ceilings for Hans to confirm (`D-06` / `T-RD-006`)

All proposed limits below are **candidate targets** derived from the Tauri 2 spike measurements plus headroom for real `reeve-web` screens and slower devices. Final ceilings remain `[AWAITING DECISION: Hans, numeric ceilings]`.

| Platform | Metric | Measured Tauri 2 / web baseline | Candidate ceiling (proposed) | Status |
|---|---|---|---|---|
| Android `.apk` (entry-level target) | Idle memory (total PSS, app + WebView renderer) | `143.3` to `176.8 MiB` (app PSS only, GT 30) | `<= 220 MiB` PSS | `[AWAITING DECISION: Hans, numeric ceilings]` |
| Android `.apk` (entry-level target) | Peak memory after 80 taps (total PSS) | `176.8 MiB` median after 200 taps (GT 30) | `<= 280 MiB` PSS | `[AWAITING DECISION: Hans, numeric ceilings]` |
| Android `.apk` (entry-level target) | Cold start (TTID `TotalTime` / TTFD interactive) | `267 ms` TTID (GT 30); Play ceiling `5,000 ms` | `<= 1,000 ms` TTID / `<= 2,000 ms` TTFD | `[AWAITING DECISION: Hans, numeric ceilings]` |
| Android `.apk` (arm64 release) | Package size (with Cargo size flags) | `12.34 MiB` (unoptimized spike `.apk`) | `<= 15 MiB` (`.apk` / `.aab` download) | `[AWAITING DECISION: Hans, numeric ceilings]` |
| Android `.apk` | Frame time and frozen frames | `18-21 ms` p50 during rapid taps | `<= 16.7 ms` p50 (normal scroll), `0` frames `> 700 ms` | `[AWAITING DECISION: Hans, numeric ceilings]` |
| Desktop (macOS / Windows / Linux) | Idle and peak memory (app + WebView helpers) | `173.4 MB` idle / `185.1 MB` peak (macOS) | `<= 250 MiB` idle / `<= 350 MiB` peak | `[AWAITING DECISION: Hans, numeric ceilings]` |
| Desktop (macOS / Windows / Linux) | Cold start to interactive window | `782 ms` (`854 ms` throttled, macOS) | `<= 1,500 ms` (normal) / `<= 2,500 ms` (throttled) | `[AWAITING DECISION: Hans, numeric ceilings]` |
| Desktop installer | Compressed installer (`.dmg` / `.msi` / `.AppImage`) | `2.95 MB` `.dmg` (`10.95 MB` `.app`) | `<= 15 MiB` installer | `[AWAITING DECISION: Hans, numeric ceilings]` |
| Browser web (`reeve-web`, non-PWA) | Initial wire download and phone Chrome cold start | `152.0-167.9 KiB` wire; `271.2 ms` phone Chrome | `<= 250 KiB` gzipped wire; `<= 1,000 ms` phone Chrome | `[AWAITING DECISION: Hans, numeric ceilings]` |

## 3. What stays blocked and linked questions

1. `[AWAITING DATA: phone accessibility checks]` stays open and linked to `RQ-003` (`T-RD-012`, `F-UX-08`, `F-UX-09`) until Hans runs or approves the manual protocol on the test phone; iPhone checks remain `[AWAITING DATA: no iPhone available]` (`RQ-001`).
2. `[AWAITING DECISION: Hans, numeric ceilings]` stays open and linked to `RQ-004` (`T-RD-006`, `D-06`, `T-PL-004`) until Hans confirms the numeric ceilings and low-RAM Android (`2-4 GB`) measurement plan.
3. No device was connected, no phone command was run, no device identifier was stored, and no production UI code or deployment changed.
