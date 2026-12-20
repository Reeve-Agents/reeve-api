# RQ-002: Baseline of today's TypeScript web app (T-RD-002)

Measured on 2026-12-20 and 2026-12-21 on an Apple M5 laptop (16 GB RAM, macOS 26.5.1). Status: **done (laptop and phone)**. The phone was measured on 2026-12-21 after Hans allowed phone runs. These numbers are what the Dioxus and Tauri 2 spikes (T-RD-003, T-RD-004) and the pass marks (RQ-004, T-RD-006) compare against.

Plain words: on this laptop, today's owner screens appear in about 0.08 seconds, download about 152 KiB, and one browser tab holds about 43 MiB at rest and 87 MiB after 80 taps. A tap reaches the screen in about 5 ms. With the processor slowed 4 times (an entry-level approximation) the screens appear in about 0.23 seconds. On the phone (Infinix GT 30, Android 16) the same screens appear in about 0.27 seconds, the tab holds about 50 MiB at rest and 75 MiB after 80 taps, and a tap reaches the screen in about 53 ms. The phone is the number the pass marks use.

## What was measured

- **App:** `reeve-web` (Vite 8.3.4, React 19.3.1, TypeScript 7.0.2) built from `main` at commit `1369892` with `npm ci` and `npm run build`. Owner screens at `/?view=owner&sample=minimarket`, the same screens on every device (wide screens would otherwise open the studio view). Bundled minimarket fixtures (a recipe, a decision, a ledger) and a small mock `/api` (one test owner, empty ledger). No backend, no real data, no model calls.
- **Browser:** Google Chrome `155.0.8059.40`, a separate instance with its own profile, headed window of 1440 by 900. Node `v26.13.0` runs the harness.
- **Cold start:** a fresh tab and renderer for every run, HTTP cache off, service worker bypassed, Google Fonts blocked (the app's one outside dependency, so the number does not depend on the internet). The timer starts at navigation and stops when the bottom tab bar and the "What Reeve did" card exist and one frame is painted. First paint is reported next to it. The browser itself was already running.
- **Download size:** the sum of wire bytes (headers and compressed body) of all 11 requests of one cold load. The mock server compresses text with gzip level 9, like production hosting. The lazy PDF and spreadsheet chunks are not loaded on this screen.
- **Idle and peak memory:** idle is taken 3 seconds after the screen is ready with no input. Peak is the highest of samples taken every 5 rounds and at the end of 20 rounds over the 4 bottom tabs (80 taps, each a real press and release). Unit is MiB of physical footprint (`footprint -p <pid> --noCategories`, macOS `phys_footprint`).
  - **Tab** is the renderer process of the test tab (the renderer that used the most CPU time since navigation). This is the stable number.
  - **Browser total** is the sum of every process of the dedicated Chrome instance (browser, GPU, network, renderers). An empty tab costs about 469 MiB, so this total is noisy and is given for completeness only.
  - JS heap comes from Chrome `Performance.getMetrics` (`JSHeapUsedSize`).
- **Tap delay:** from the `pointerup` event timestamp to the next painted frame after the click handler runs. Input is injected by Chrome DevTools (`Input.dispatchMouseEvent`, 40 ms press, 120 ms gap), so it leaves out the hardware touch delay of a real phone.
- **Entry-level laptop approximation:** Chrome DevTools `Emulation.setCPUThrottlingRate` with rate 4 (the page runs 4 times slower). Memory is **not** capped: macOS has no per-process memory limit without a virtual machine. `[AWAITING DATA: memory-capped entry-level laptop run, needs a virtual machine or a real low-memory laptop]`.
- **Sample size:** 7 valid runs for each laptop row, median with the lowest and highest in brackets. A run was redone when fewer than 80 taps registered (page frames stalled while the window was in the background): 1 redo for the plain row and 12 redos for the throttled row. Redone runs are not in the numbers.

## Measurements (7 runs each, median and min to max)

| Device | Build | Idle MiB | Peak MiB | Download | Cold start ms | Tap delay ms | Command |
|---|---|---|---|---|---|---|---|
| Apple M5 laptop, 16 GB (plain) | Web (Chrome 155, `reeve-web` 1369892) | tab 43.0 (41.0 to 46.0); browser total 448.6 (415.9 to 540.1); JS heap 2.0 | tab 87.0 (85.0 to 87.0); browser total 575.6 (565.9 to 615.0); JS heap 3.2 | 152.0 KiB (155,646 B on the wire, 11 requests, no spread) | 83.8 (64.6 to 108.5); first paint 84.0 (68.0 to 100.0) | median 5.0 (4.3 to 5.3); 95th percentile 9.0 (8.8 to 157.0, one run stalled) | `node measure.mjs --os mac --input mouse --cpu 1 --runs 7 --url "http://127.0.0.1:4173/?view=owner&sample=minimarket" --out raw/laptop-plain.json` |
| Apple M5 laptop, 16 GB (CPU 4x slower) | Web (Chrome 155, `reeve-web` 1369892) | tab 44.0 (44.0 to 44.0); browser total 447.9 (443.9 to 536.6); JS heap 2.0 | tab 87.0 (87.0 to 88.0); browser total 574.9 (569.6 to 577.7); JS heap 3.2 | 152.0 KiB (same bytes, 11 requests) | 230.2 (193.8 to 575.5); first paint 188.0 (156.0 to 420.0) | median 8.3 (7.1 to 9.0); 95th percentile 12.2 (11.2 to 13.7) | same command with `--cpu 4` and `--out raw/laptop-cpu4.json` |
| Infinix GT 30 (Android 16, 1224x2720) | Web in Chrome (Chrome 158, touch input, `reeve-web` as the laptop rows) | tab 50.0 (49.3 to 50.2); browser total 552.1 (550.6 to 562.9); JS heap 1.9 | tab 74.6 (63.2 to 75.3); browser total 587.0 (574.1 to 589.3); JS heap 2.9 (2.4 to 2.9) | 167.9 KiB (171,971 B on the wire, 11 requests) | 271.2 (240.0 to 293.7); first paint 256.0 (228.0 to 292.0) | median 52.5 (48.2 to 54.1); 95th percentile 62.4 (61.0 to 64.6); slowest tap 264.2 (252.3 to 279.9) | same harness with `--os android --input touch --cpu 1 --runs 7` over a USB debugging bridge to the phone Chrome, page served from the laptop |

Installed size is not applicable: today's app is a web page (installable as a PWA), so its size is the download size above. The build output on disk is 2.6 MiB because it also holds the lazy PDF worker (1.2 MiB) that this screen never loads.

## Reading the numbers

- **Memory is steady and small for the tab.** The tab grows from about 43 MiB to 87 MiB over 80 taps, and JS heap from 2.0 to 3.2 MiB. The browser around it costs about 440 to 470 MiB with an empty tab, so a web app on a laptop is judged by the tab number, not the total. The total varies by up to 120 MiB between runs and is not used for pass marks.
- **Throttling changes speed, not memory.** Cold start goes from 83.8 to 230.2 ms (2.7 times) and tap delay from 5.0 to 8.3 ms. Memory and download do not change.
- **The first load is the slow part, taps are not.** Apart from one stalled run, the 95th percentile of the tap delay stays under 14 ms in both rows. That plain run had a stalled frame (669 ms longest); the medians are not affected.

## Limits and what is not measured

- The phone row is one phone (Infinix GT 30) in Chrome with a USB debugging bridge. It does not stand for every entry-level phone. The page came from the laptop over the bridge (local network, no mobile data), so download time is not a real-network figure.
- Physical footprint (macOS) and proportional set size (Android) are close but not the same measure. Phone and laptop memory must be compared with care.
- Tap delay leaves out the touch screen hardware delay (input is injected by DevTools).
- The 4 times CPU slowdown approximates an entry-level laptop CPU only. It does not model slower disk, memory limits or thermal limits.
- The browser app was already running. Starting the browser from nothing is not measured.
- Run to run variation: browser total memory (up to 120 MiB), and cold start on the throttled row (one run at 575.5 ms). Tab memory, download size and tap medians are stable.

## Reproduce

```bash
cd reeve-web && npm ci && npm run build
cd ../reeve-api/docs/06-design/rnd/findings/baseline-harness
node mock-server.mjs ../../../../../../reeve-web/dist 4173 &
"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --user-data-dir=/tmp/rv-baseline-profile --remote-debugging-port=9333 --no-first-run --no-default-browser-check --window-size=1440,900 about:blank &
node measure.mjs --os mac --input mouse --cpu 1 --runs 7 --url "http://127.0.0.1:4173/?view=owner&sample=minimarket" --out raw/laptop-plain.json
node measure.mjs --os mac --input mouse --cpu 4 --runs 7 --url "http://127.0.0.1:4173/?view=owner&sample=minimarket" --out raw/laptop-cpu4.json
```

The harness is in `docs/06-design/rnd/findings/baseline-harness/` (see its `README.md`); raw runs are in its `raw/` folder.
