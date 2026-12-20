// Measures the built reeve-web on one browser that listens for DevTools commands.
// Usage: node measure.mjs --cdp http://127.0.0.1:9333 --os mac|android --input mouse|touch
//        [--cpu 1] [--runs 5] [--url http://localhost:4173/?view=owner&sample=minimarket] [--out file.json]
// Prints one JSON object with every raw run, so the finding can quote medians and spreads.
import { execFileSync } from "node:child_process";
import { writeFileSync } from "node:fs";
import { connect } from "./cdp.mjs";

const arg = (name, def) => {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : def;
};
const cdp = arg("cdp", "http://127.0.0.1:9333");
const os = arg("os", "mac");
const input = arg("input", "mouse");
const cpu = Number(arg("cpu", "1"));
const runs = Number(arg("runs", "5"));
const url = arg("url", "http://localhost:4173/?view=owner&sample=minimarket");
const profile = arg("profile", "/tmp/rv-baseline-profile");
const control = arg("control", "no") === "yes"; // yes: measure an empty page instead of the app
const adb = "/opt/homebrew/bin/adb";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// ---- memory, in MiB ------------------------------------------------------------------
// "total" sums every process of the browser under test (browser, GPU, network, all renderers).
// "tab" sums only the renderer processes that did not exist before the test tab was opened.
function listMac() {
  const out = execFileSync("ps", ["-ax", "-o", "pid=,command="], { encoding: "utf8" });
  return out.split("\n").filter((l) => l.includes(`user-data-dir=${profile}`)).map((l) => ({ pid: l.trim().split(/\s+/)[0], renderer: l.includes("--type=renderer") }));
}
function listAndroid() {
  const out = execFileSync(adb, ["shell", "ps -A -o PID,NAME"], { encoding: "utf8" });
  return out.split("\n").map((l) => l.trim().split(/\s+/)).filter((c) => c[1]?.startsWith("com.android.chrome")).map((c) => ({ pid: c[0], renderer: c[1].includes("sandboxed_process") }));
}
const list = () => (os === "mac" ? listMac() : listAndroid());
function mibMac(pid) {
  try {
    const t = execFileSync("footprint", ["-p", pid, "--noCategories"], { encoding: "utf8" });
    const m = t.match(/Footprint:\s+([\d.]+)\s*(KB|MB|GB)/i);
    return m ? Number(m[1]) * { KB: 1 / 1024, MB: 1, GB: 1024 }[m[2].toUpperCase()] : 0;
  } catch { return 0; }
}
function mibAndroid(pid) {
  try {
    const t = execFileSync(adb, ["shell", `dumpsys meminfo ${pid}`], { encoding: "utf8" });
    const m = t.match(/TOTAL PSS:\s+(\d+)/) ?? t.match(/^\s*TOTAL\s+(\d+)/m);
    return m ? Number(m[1]) / 1024 : 0;
  } catch { return 0; }
}
let tabPid = null; // the renderer that serves the test tab, found from its CPU use (see below)
function memory() {
  let total = 0, tab = 0;
  for (const p of list()) {
    const mib = os === "mac" ? mibMac(p.pid) : mibAndroid(p.pid);
    total += mib;
    if (String(p.pid) === String(tabPid)) tab = mib;
  }
  return { total, tab };
}
const cpuByPid = async () => new Map((await b.send("SystemInfo.getProcessInfo")).processInfo.filter((p) => p.type === "renderer").map((p) => [String(p.id), p.cpuTime]));

// ---- page script: records cold start and tap delay inside the page ----------------------
const pageScript = `
window.__rv = { ready: null, fcp: null, taps: [], t0: 0 };
new PerformanceObserver((l) => { for (const e of l.getEntries()) if (e.name === 'first-contentful-paint') __rv.fcp = e.startTime; }).observe({ type: 'paint', buffered: true });
// Cold start ends when the first usable screen (tab bar and the "What Reeve did" card) is painted.
const mo = new MutationObserver(() => {
  if (document.querySelector('nav.tabbar') && document.querySelector('section[aria-label="What Reeve did"]')) {
    mo.disconnect();
    requestAnimationFrame(() => setTimeout(() => { __rv.ready = performance.now(); }, 0));
  }
});
mo.observe(document, { childList: true, subtree: true });
addEventListener('pointerup', (e) => { __rv.t0 = e.timeStamp; }, true);
addEventListener('click', () => { const t0 = __rv.t0; requestAnimationFrame(() => setTimeout(() => __rv.taps.push(performance.now() - t0), 0)); }, true);
`;

const median = (a) => { const s = [...a].sort((x, y) => x - y); const n = s.length; return n ? (n % 2 ? s[(n - 1) / 2] : (s[n / 2 - 1] + s[n / 2]) / 2) : null; };

const b = await connect(cdp);
const results = [];
let failed = 0;
for (let run = 1; run <= runs; run++) {
  const { targetId } = await b.send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await b.send("Target.attachToTarget", { targetId, flatten: true });
  const s = (m, p) => b.send(m, p, sessionId);
  let bytes = 0, requests = 0;
  b.on((msg) => {
    if (msg.sessionId !== sessionId) return;
    if (msg.method === "Network.loadingFinished") { bytes += msg.params.encodedDataLength; requests++; }
  });
  await s("Page.enable"); await s("Network.enable"); await s("Performance.enable"); await s("Runtime.enable");
  await s("Network.setCacheDisabled", { cacheDisabled: true }); // cold: nothing from the HTTP cache
  await s("Network.setBypassServiceWorker", { bypass: true }); // cold: no service worker shell
  await s("Network.setBlockedURLs", { urls: ["*fonts.googleapis.com*", "*fonts.gstatic.com*"] }); // the one external dependency
  if (cpu > 1) await s("Emulation.setCPUThrottlingRate", { rate: cpu });
  await s("Page.addScriptToEvaluateOnNewDocument", { source: pageScript });
  await b.send("Target.activateTarget", { targetId });
  await s("Page.bringToFront");
  await sleep(800);
  tabPid = null;
  const idleBefore = memory().total; // browser with an empty tab
  if (control) { await sleep(3000); results.push({ run, control: true, memMiB: memory().total }); await b.send("Target.closeTarget", { targetId }); continue; }
  const cpuBefore = await cpuByPid();
  await s("Page.navigate", { url });
  let ready = null;
  for (let i = 0; i < 200 && ready === null; i++) {
    await sleep(50);
    ready = (await s("Runtime.evaluate", { expression: "window.__rv && window.__rv.ready", returnByValue: true })).result.value;
  }
  if (ready === null) { console.error(`run ${run}: app never showed its tab bar, retrying`); await b.send("Target.closeTarget", { targetId }); if (++failed > 5) throw new Error("app never showed its tab bar"); run--; await sleep(1500); continue; }
  await sleep(300);
  const fcp = (await s("Runtime.evaluate", { expression: "window.__rv.fcp", returnByValue: true })).result.value;
  await sleep(3000); // settle, no input
  { // the test tab's renderer is the one that spent the most CPU time since the navigation began
    const after = await cpuByPid();
    let best = -1;
    for (const [pid, t] of after) { const d = t - (cpuBefore.get(pid) ?? 0); if (d > best) { best = d; tabPid = pid; } }
  }
  const idle = memory();
  const heap = async () => (await s("Performance.getMetrics")).metrics.find((m) => m.name === "JSHeapUsedSize").value / 1048576;
  const idleHeap = await heap();
  const download = { bytes, requests };

  // The same repeated interactions every run: 20 rounds over the four bottom tabs, a real press and release each.
  const tabs = await s("Runtime.evaluate", {
    expression: "JSON.stringify([...document.querySelectorAll('nav.tabbar button')].map(b => { const r = b.getBoundingClientRect(); return [Math.round(r.x + r.width / 2), Math.round(r.y + r.height / 2)]; }))",
    returnByValue: true,
  });
  const pts = JSON.parse(tabs.result.value);
  if (pts.length < 4) throw new Error(`expected 4 tabs, found ${pts.length}`);
  const tap = async ([x, y]) => {
    if (input === "touch") {
      await s("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] });
      await sleep(40);
      await s("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    } else {
      await s("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 });
      await sleep(40);
      await s("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", clickCount: 1 });
    }
    await sleep(input === "touch" ? 400 : 120); // a touch gap under about 300 ms can read as a double tap
  };
  let peak = { ...idle }, peakHeap = idleHeap;
  for (let round = 1; round <= 20; round++) {
    for (const p of pts) await tap(p);
    if (round % 5 === 0) { { const m = memory(); peak = { total: Math.max(peak.total, m.total), tab: Math.max(peak.tab, m.tab) }; peakHeap = Math.max(peakHeap, await heap()); } }
  }
  await sleep(500);
  { const m = memory(); peak = { total: Math.max(peak.total, m.total), tab: Math.max(peak.tab, m.tab) }; peakHeap = Math.max(peakHeap, await heap()); }
  const taps = JSON.parse((await s("Runtime.evaluate", { expression: "JSON.stringify(window.__rv.taps)", returnByValue: true })).result.value);
  if (taps.length < 80) { console.error(`run ${run}: only ${taps.length} of 80 taps registered (page hidden or frames stalled), redoing`); await b.send("Target.closeTarget", { targetId }); if (++failed > 20) throw new Error("taps never registered"); run--; await sleep(1500); continue; }
  results.push({ run, emptyTabMiB: idleBefore, coldStartMs: ready, fcpMs: fcp, idleTabMiB: idle.tab, peakTabMiB: peak.tab, idleTotalMiB: idle.total, peakTotalMiB: peak.total, idleHeapMiB: idleHeap, peakHeapMiB: peakHeap, downloadBytes: download.bytes, requests: download.requests, tapCount: taps.length, tapMedianMs: median(taps), tapP95Ms: [...taps].sort((x, y) => x - y)[Math.floor(taps.length * 0.95)], tapMaxMs: Math.max(...taps) });
  await b.send("Target.closeTarget", { targetId });
  await sleep(1500);
}
const out = { browser: b.version, os, input, cpuThrottle: cpu, url, runs: results };
console.error(`${results.length} runs ok, ${failed} retried`);
if (arg("out")) writeFileSync(arg("out"), JSON.stringify(out, null, 2));
console.log(JSON.stringify(out, null, 2));
b.close();
