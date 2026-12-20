// Measures the 3D web preview on the phone's Chrome through DevTools (Node 22 or newer).
// Needs: adb forward tcp:9333 localabstract:chrome_devtools_remote, a page server on the laptop,
// and adb reverse for its port. Opens its own tab (never touches other tabs) and closes it again.
// Usage: node measure-3d-web.mjs --url "http://localhost:4183/?backend=auto" [--runs 5] [--out file.json]
import { execFileSync } from "node:child_process";
import { writeFileSync } from "node:fs";
import { connect } from "../../docs/06-design/rnd/findings/baseline-harness/cdp.mjs";

const arg = (n, d) => { const i = process.argv.indexOf(`--${n}`); return i > 0 ? process.argv[i + 1] : d; };
const url = arg("url");
const runs = Number(arg("runs", "5"));
const out = arg("out", "");
const adb = "/opt/homebrew/bin/adb";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const median = (a) => { const s = [...a].sort((x, y) => x - y); const n = s.length; return n ? (n % 2 ? s[(n - 1) / 2] : (s[n / 2 - 1] + s[n / 2]) / 2) : null; };

const chromeProcs = () => execFileSync(adb, ["shell", "ps -A -o PID,NAME"], { encoding: "utf8" })
  .split("\n").map((l) => l.trim().split(/\s+/)).filter((c) => c[1]?.startsWith("com.android.chrome:") || c[1] === "com.android.chrome")
  .map((c) => ({ pid: c[0], name: c[1], renderer: c[1].includes("sandboxed_process") }));
const pssMiB = (pid) => {
  try {
    const t = execFileSync(adb, ["shell", `dumpsys meminfo ${pid}`], { encoding: "utf8" });
    const m = t.match(/TOTAL PSS:\s+(\d+)/) ?? t.match(/^\s*TOTAL\s+(\d+)/m);
    return m ? Number(m[1]) / 1024 : 0;
  } catch { return 0; }
};
const memory = (tabPid) => {
  let total = 0, tab = 0, gpu = 0;
  for (const p of chromeProcs()) {
    const m = pssMiB(p.pid);
    total += m;
    if (String(p.pid) === String(tabPid)) tab = m;
    if (p.name.includes("privileged_process")) gpu += m;
  }
  return { total, tab, gpu };
};

const pageScript = `
window.__f = { last: 0, dts: [] };
(function loop(t) { if (window.__f.last) window.__f.dts.push(t - window.__f.last); window.__f.last = t; requestAnimationFrame(loop); })(0);
window.__f.reset = () => { window.__f.dts = []; };
`;

const b = await connect("http://127.0.0.1:9333");
const cpuByPid = async () => new Map((await b.send("SystemInfo.getProcessInfo")).processInfo.filter((p) => p.type === "renderer").map((p) => [String(p.id), p.cpuTime]));
const results = [];
for (let run = 1; run <= runs; run++) {
  const { targetId } = await b.send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await b.send("Target.attachToTarget", { targetId, flatten: true });
  const s = (m, p) => b.send(m, p, sessionId);
  let bytes = 0;
  b.on((msg) => { if (msg.sessionId === sessionId && msg.method === "Network.loadingFinished") bytes += msg.params.encodedDataLength; });
  await s("Page.enable"); await s("Network.enable"); await s("Runtime.enable"); await s("Performance.enable");
  await s("Network.setCacheDisabled", { cacheDisabled: true });
  await s("Page.addScriptToEvaluateOnNewDocument", { source: pageScript });
  await b.send("Target.activateTarget", { targetId });
  await sleep(800);
  const cpuBefore = await cpuByPid();
  await s("Page.navigate", { url });
  let ready = null, backend = null;
  for (let i = 0; i < 400 && ready === null; i++) {
    await sleep(100);
    const r = await s("Runtime.evaluate", { expression: "(() => { const e = document.getElementById('status'); return e && e.getAttribute('data-ready-ms') ? [e.getAttribute('data-ready-ms'), e.getAttribute('data-backend')] : null; })()", returnByValue: true });
    if (r.result.value) { ready = Number(r.result.value[0]); backend = r.result.value[1]; }
  }
  if (ready === null) { results.push({ run, failed: true }); await b.send("Target.closeTarget", { targetId }); continue; }
  await sleep(3000);
  let tabPid = null;
  { const after = await cpuByPid(); let best = -1; for (const [pid, t] of after) { const d = t - (cpuBefore.get(pid) ?? 0); if (d > best) { best = d; tabPid = pid; } } }
  const idle = memory(tabPid);
  const idleFps = (await s("Runtime.evaluate", { expression: "document.getElementById('status').getAttribute('data-fps')", returnByValue: true })).result.value;
  // 20 touch drags on the canvas, then read frame times seen by the page
  const box = JSON.parse((await s("Runtime.evaluate", { expression: "JSON.stringify((() => { const r = document.getElementById('canvas').getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; })())", returnByValue: true })).result.value);
  const cx = box[0] + box[2] / 2, cy = box[1] + box[3] / 2;
  await s("Runtime.evaluate", { expression: "window.__f.reset()" });
  let peak = idle;
  for (let i = 0; i < 20; i++) {
    await s("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: cx - 60, y: cy }] });
    for (let k = 1; k <= 8; k++) { await s("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: cx - 60 + k * 15, y: cy + k }] }); await sleep(16); }
    await s("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    await sleep(60);
    if (i % 5 === 4) { const m = memory(tabPid); if (m.tab > peak.tab) peak = m; }
  }
  const dts = JSON.parse((await s("Runtime.evaluate", { expression: "JSON.stringify(window.__f.dts)", returnByValue: true })).result.value);
  const dragFps = (await s("Runtime.evaluate", { expression: "document.getElementById('status').getAttribute('data-fps')", returnByValue: true })).result.value;
  const drags = (await s("Runtime.evaluate", { expression: "document.getElementById('status').getAttribute('data-drags')", returnByValue: true })).result.value;
  const sorted = [...dts].sort((x, y) => x - y);
  const pct = (p) => sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))];
  const res = { run, backend, readyMs: ready, downloadKiB: bytes / 1024, idle, peak, idleFps: Number(idleFps), dragFps: Number(dragFps), drags: Number(drags),
    pageFrames: dts.length, frameMsP50: pct(0.5), frameMsP95: pct(0.95), frameMsMax: sorted[sorted.length - 1], over33ms: dts.filter((d) => d > 33.4).length };
  console.error(JSON.stringify(res));
  results.push(res);
  await b.send("Target.closeTarget", { targetId });
  await sleep(1500);
}
const ok = results.filter((r) => !r.failed);
const summary = {
  runs: results.length, ok: ok.length,
  readyMs: median(ok.map((r) => r.readyMs)), readyRange: [Math.min(...ok.map((r) => r.readyMs)), Math.max(...ok.map((r) => r.readyMs))],
  idleTabMiB: median(ok.map((r) => r.idle.tab)), peakTabMiB: median(ok.map((r) => r.peak.tab)),
  idleGpuMiB: median(ok.map((r) => r.idle.gpu)), idleTotalMiB: median(ok.map((r) => r.idle.total)), peakTotalMiB: median(ok.map((r) => r.peak.total)),
  idleFps: median(ok.map((r) => r.idleFps)), dragFps: median(ok.map((r) => r.dragFps)),
  frameMsP50: median(ok.map((r) => r.frameMsP50)), frameMsP95: median(ok.map((r) => r.frameMsP95)), downloadKiB: median(ok.map((r) => r.downloadKiB)),
};
if (out) writeFileSync(out, JSON.stringify({ summary, results }, null, 1));
console.log(JSON.stringify(summary, null, 1));
b.close();
