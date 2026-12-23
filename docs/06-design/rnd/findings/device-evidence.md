# Remaining device evidence (T-RD-921)

Checked 2026-12-21, desk research and existing repo measurements only (`BP-10`, `F-UX-02`, `F-UX-08`, `F-UX-09`, `RQ-003`, `RQ-004`). Phone tests were postponed by Hans on that date, so the desk research used no phone. **Update 2026-12-23:** a first phone run has since been done; see [Phone run](#phone-run-2026-12-23). The open items stay explicit until measured or decided by Hans. Never record device serial numbers, hardware IDs, accounts or personal data in any log or finding.

## 1. Manual accessibility checks on the test phone (`RQ-003`)

Status: partial. The checks that need no hands were run on 2026-12-23 ([Phone run](#phone-run-2026-12-23)); TalkBack, contrast, keyboard and passkey stay `[AWAITING DATA: phone accessibility checks]` (`RQ-003`, `T-RD-012`, `F-UX-08`, `F-UX-09`).

### What is already checked vs what stays open

| Check | Status | Evidence or gap |
|---|---|---|
| Plain labels and bilingual state text in code | Checked (`T-UX-904`) | `crates/reeve-control/src/accessible_view.rs` checks plain labels, 9 state names/descriptions in English and Indonesian, non-colour cues, length limits and duplicate labels. |
| Browser and macOS desktop accessibility tree | Partial (`T-RD-004`) | `tauri-spike.md` passed keyboard (`Tab`, `Space`/`Enter`) and exposed 11 Chrome AX nodes and 33 macOS AX nodes; live VoiceOver audio was not toggled on. |
| Phone manual accessibility checks | Partial (2026-12-23) | Run: touch target sizes, largest font size, accessibility tree names, rotation, EN/ID. Open: TalkBack, soft keyboard, Switch Access/keyboard, display size, contrast. |
| iPhone / iOS checks | `[AWAITING DATA: no iPhone available]` | No iPhone is in the test set (`RQ-001`, `D-01`). |

### Manual check protocol to run later on the test phone

Run only on a synthetic test build (`reeve-web` owner screens in Tauri 2) using invented business data and a synthetic account. Never store `adb` serial numbers, account names or screenshots containing personal notifications.

**Phone rule (2026-12-23), for every run.** Before any test that can touch the network (offline start, airplane mode, losing the signal), find out whether the computer running the test is online through that phone (hotspot or USB tethering). Never change airplane mode, Wi-Fi, mobile data or hotspot on the phone, and never reboot it, unless Hans says yes to that one step. `Offline start` stays `not run` until then. Why: on 2026-12-23 an offline check switched on airplane mode, which turned off the hotspot the computer was online through, for about two hours.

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
| Accessibility Scanner (`48dp` targets, contrast) | Targets: fail (2 controls). Contrast: not run | Targets: fail (same 2). Contrast: not run | Sizes from the accessibility tree, not from Scanner |
| Maximum font and display scaling | Font 2.0: fail (header). Display size: not run | Font 2.0: fail (header). Display size: not run | See the phone run |
| Soft keyboard and draft preservation | `[AWAITING DATA: phone accessibility checks]` | `[AWAITING DATA: phone accessibility checks]` | Linked to `RQ-003` |
| Switch Access / external keyboard order | `[AWAITING DATA: phone accessibility checks]` | `[AWAITING DATA: phone accessibility checks]` | Linked to `RQ-003` |

### Phone run (2026-12-23)

One phone only: Infinix GT 30, Android 16. Every phone number here comes from this one phone, with invented data, at the owner's usual font setting (0.85) unless said otherwise. App: `apps/owner` built from `main` at `f825ac4`, release build, signed with a throwaway test key. The keyboard and draft checks did not run: neither the owner app nor a spike app has a text field.

**Speed and memory** (same script as `T-RD-003` and `T-RD-004`, `spikes/phone-android/measure.sh`, 5 runs, median and range):

| Measure | Owner app | Tauri spike on the same phone (2026-12-21) |
|---|---|---|
| Cold start (`am start -W` `TotalTime`) | 260 ms (204-310) | 267 ms (244-430) |
| Idle memory, app process PSS / RSS | 147.5 MiB (138.2-153.6) / 283.8 MiB | 143.3 MiB / 278.8 MiB |
| Highest memory during 80 taps, PSS / RSS | 152.6 MiB (143.8-160.6) / 291.9 MiB | 148.1 MiB / 286.0 MiB |
| Installed package | 12,142,852 B (11.58 MiB) | 12,941,566 B (12.34 MiB) |

- The 80 taps of that script sit where a tab bar would be; this screen has none, so only 2 frames were drawn per run. The peak is therefore close to idle.
- Frame times come from a second run: 40 taps on the language button, 0.3 s apart, 5 runs (each tap redraws the whole screen). Median frame 18 ms (16-21), 95th percentile 28 ms (25-28), 29 to 40 janky frames out of 134 to 156, PSS after the taps 170.7 MiB (169.8-179.2). The spike's tap run gave 18-20 ms median; its taps did something else, so compare loosely.
- Cold start and idle memory are under the candidate ceilings of section 2 (1,000 ms and 220 MiB). The ceilings are still not decided.

**Checks**

| Check | Result | What was seen |
|---|---|---|
| Install, open, daily view loads | pass | |
| English / Indonesian switch | pass | All headings, buttons and lines changed |
| Language is kept | fail | Opening again, or tapping a proof link, returns to English |
| "Proof" link | fail | Tapping it reloads the daily view; no receipt is shown |
| Hostile text stays text | pass | Temporary uncommitted build replaced business name, summary, question, button and attention texts with HTML and script: all shown as written, nothing ran, a `javascript:` address did not become a link |
| Long text without spaces | fail | The same test text pushed the cards past the right edge |
| Touch targets of 48 dp or more | fail | Language button 44 dp high, proof links 16 dp high; the other buttons 52 to 53 dp |
| Names in the accessibility tree | pass, with a note | Every button and link has a name in both languages; all proof links are just "Proof" / "Bukti", so they cannot be told apart. This is not a TalkBack test |
| Font size 2.0 (top two screens) | fail | Header overflows: business name cut to "Mawar B...", language button text clipped, top line pushed under the status bar, second line lies over the content. Buttons wrap but stay usable |
| Rotation to landscape | pass | Layout holds |
| Back and open again | pass | Back on the first screen closes the app; opening again is a cold start, 212 ms (168-374, 5 runs) |
| Memory after opening again | pass | 151.2 MiB PSS (149.8-158.6) against 151.3 MiB at the first open just before, 5 runs: no growth |
| Offline start | not run | The app was started once without a network, but the screen content was not read, so nothing is claimed. Stays `not run` under the phone rule above |
| Soft keyboard, drafts, Switch Access | not run | No text field; Switch Access needs hands |
| Display size, contrast, 3D (`T-RD-017`) | not run | |
| TalkBack, passkey (`T-RD-012`) | not run | Need the owner. The owner app's approve button is a preview and starts no passkey |

### Fixes after the phone run (2026-12-23, code only)

The table above stays as measured on the phone. The five failures are changed in `apps/owner` and checked on the computer only.

| Fault on the phone | Change | Phone |
|---|---|---|
| Header overflows at font size 2.0 | The bar grows with its text, the business name wraps, the language button moves to its own line when there is no room | fixed in code, not yet repeated on the phone |
| Language button 44 dp, proof links 16 dp | Both are at least 48 dp high and wide | fixed in code, not yet repeated on the phone |
| "Proof" only reloads the screen | It opens what happened, when and whether it was checked, with a way back, in EN and ID. Each control has its own name, such as "Proof for Monday 08:00". The receipts here are example data, so all say "Not checked" | fixed in code, not yet repeated on the phone |
| Language returns to English | The chosen language is kept on the device | fixed in code, not yet repeated on the phone |
| Long text without spaces leaves the cards | It breaks inside the card | fixed in code, not yet repeated on the phone |

The page these five were found and fixed in was removed on 2026-12-24 (`T-PL-961`): the app now shows the program's own screens (`apps/owner/app`). The repeat on the phone has to be done on those screens; a release build for the phone does not show them yet. The steps below name parts of the old page (such as the proof links): write new steps before the next phone run.

**Checked on the computer (2026-12-24):** the app served on `127.0.0.1` in a browser frame 408 px wide (the phone's width in dp), at normal text and with every font size doubled to stand in for the phone's 2.0 setting, in English and Indonesian. Nothing passed the right edge, no word was split except a 90-letter test word, the header did not cover the content, the language button and proof controls were at least 48 px high and wide, browser back closed the proof panel, and the language was kept after reopening. With doubled text the pinned header takes 217 of 900 px in English. Not checked, because only the phone has them: the status bar space, Android's own text scaling and its back button.

**Steps to repeat on the phone** (only when Hans connects it and says to start):

1. Build the release app from `main`, sign it with the throwaway test key and install it over the old one (`adb install -r`).
2. Note the font size (`adb shell settings get system font_scale`), set it to `2.0`, open Reeve. Pass: business name and language button are whole, nothing sits under the status bar or on top of "Your day". Scroll to the end: every card is reachable.
3. Set the font size back to the noted value.
4. Read the accessibility tree. Pass: the language button and each proof control are at least 48 dp high and wide, and the proof controls have different names.
5. Tap the first "Proof". Pass: the three rows show inside the app. Tap "Back". Open it again and use the phone's back button. Pass: the day shows again and the app stays open.
6. Tap "Bahasa ID", then "Bukti", then "Kembali". Pass: still Indonesian. Close the app from recent apps and open it again. Pass: still Indonesian. Tap "English" to leave it as it was.
7. Long text: make a temporary, uncommitted build whose business name, summary, question and attention texts hold one long word without spaces. Pass: nothing passes the right edge. Remove the change, then install the normal build again.

**For Hans, by hand** (about five minutes):

1. Open **Reeve** on the phone.
2. Settings, Accessibility, TalkBack: turn it on. It may ask you to confirm.
3. In Reeve, swipe right through the whole screen. Note anything not spoken, unclear or out of order.
4. Tap "Bahasa ID" (double tap with TalkBack) and swipe through once more.
5. Turn TalkBack off again.

The passkey check is not ready for you yet: it needs the spike test app with its test server, which is not installed.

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

1. `[AWAITING DATA: phone accessibility checks]` stays open for TalkBack, contrast, keyboard and passkey (`RQ-003`, `T-RD-012`, `F-UX-08`, `F-UX-09`); iPhone checks remain `[AWAITING DATA: no iPhone available]` (`RQ-001`).
2. `[AWAITING DECISION: Hans, numeric ceilings]` stays open and linked to `RQ-004` (`T-RD-006`, `D-06`, `T-PL-004`) until Hans confirms the numeric ceilings and low-RAM Android (`2-4 GB`) measurement plan.
3. The phone run of 2026-12-23 stored no device identifier and changed no production UI code or deployment.
