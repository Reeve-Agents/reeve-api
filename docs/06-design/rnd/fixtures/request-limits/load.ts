// Load test for the request-limits spike (T-RD-032). Localhost only: it starts server.ts as a child process
// on 127.0.0.1 and talks to nothing else. Usage: npx tsx load.ts [--quick]. Prints one JSON object and
// writes results.json next to this file.
import { spawn, execSync, type ChildProcess } from "node:child_process";
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const quick = process.argv.includes("--quick");
const N = quick ? 200 : 1500;

type Info = { port: number; token: string; receipt: string; pid: number };
async function start(env: Record<string, string>): Promise<{ info: Info; child: ChildProcess }> {
  const child = spawn("npx", ["tsx", join(here, "server.ts")], { env: { ...process.env, NODE_OPTIONS: "--expose-gc", ...env }, stdio: ["ignore", "pipe", "inherit"] });
  const info = await new Promise<Info>((res, rej) => {
    child.stdout!.on("data", (b: Buffer) => {
      const line = b.toString().split("\n").find((l) => l.startsWith("{"));
      if (line) res(JSON.parse(line));
    });
    child.on("exit", () => rej(new Error("server exited")));
  });
  return { info, child };
}
const stop = async (c: ChildProcess, info: Info) => {
  try { process.kill(info.pid, "SIGTERM"); } catch { /* gone */ }
  c.kill("SIGTERM");
  await new Promise((r) => setTimeout(r, 500));
};
const rss = (pid: number) => Math.round(Number(execSync(`ps -o rss= -p ${pid}`).toString().trim()) / 1024);

type Call = { method: string; path: string; body?: unknown; ip?: string };
const q = (xs: number[], p: number) => xs.length ? +xs.slice().sort((a, b) => a - b)[Math.min(xs.length - 1, Math.floor(p * xs.length))]!.toFixed(1) : 0;

async function fire(base: string, make: (i: number) => Call, n: number, conc: number, paceMs = 0) {
  const lat: number[] = [], codes: Record<string, number> = {};
  let next = 0;
  const t0 = performance.now();
  await Promise.all(Array.from({ length: conc }, async () => {
    while (next < n) {
      const i = next++;
      const c = make(i);
      const s = performance.now();
      try {
        const r = await fetch(base + c.path, { method: c.method, headers: { "content-type": "application/json", ...(c.ip ? { "x-forwarded-for": c.ip } : {}) }, body: c.body === undefined ? undefined : JSON.stringify(c.body) });
        await r.arrayBuffer();
        codes[r.status] = (codes[r.status] ?? 0) + 1;
      } catch { codes.error = (codes.error ?? 0) + 1; }
      lat.push(performance.now() - s);
      if (paceMs) await new Promise((r) => setTimeout(r, paceMs));
    }
  }));
  const sec = (performance.now() - t0) / 1000;
  return { n, seconds: +sec.toFixed(2), rps: Math.round(n / sec), p50: q(lat, 0.5), p95: q(lat, 0.95), p99: q(lat, 0.99), codes };
}
const stats = async (base: string) => (await fetch(`${base}/__stats`)).json() as Promise<Record<string, number>>;

const out: Record<string, unknown> = { date: new Intl.DateTimeFormat("en-CA", { timeZone: "Asia/Jakarta" }).format(new Date()), node: process.version, requests: N };

// A. Nothing limited: how much one address can push through each public route.
{
  const { info, child } = await start({ LIMITS: "off", FAKE_LLM: "1", TRUST_XFF: "1" });
  const base = `http://127.0.0.1:${info.port}`;
  const routes: [string, Call, number][] = [
    ["GET /health", { method: "GET", path: "/api/health" }, N],
    ["GET /meko/public/status", { method: "GET", path: "/api/meko/public/status" }, N],
    ["GET /meko/public/decisions", { method: "GET", path: "/api/meko/public/decisions" }, N],
    ["GET /meko/public/decisions/:receipt", { method: "GET", path: `/api/meko/public/decisions/${info.receipt}` }, N],
    ["GET /meko/public/decisions/:receipt/verify", { method: "GET", path: `/api/meko/public/decisions/${info.receipt}/verify` }, N],
    ["GET /meko/public/report", { method: "GET", path: "/api/meko/public/report" }, N],
    ["GET /meko/public/report.html", { method: "GET", path: "/api/meko/public/report.html" }, N],
    ["GET /meko/public/shared/:token", { method: "GET", path: `/api/meko/public/shared/${info.token}` }, N],
    ["POST /auth/passkey/login/options", { method: "POST", path: "/api/auth/passkey/login/options", body: {} }, N],
    ["POST /auth/passkey/register/options", { method: "POST", path: "/api/auth/passkey/register/options", body: {} }, N],
    ["POST /auth/email/start", { method: "POST", path: "/api/auth/email/start", body: { email: "load@example.com" } }, N],
  ];
  const rows: Record<string, unknown> = {};
  for (const [name, call, n] of routes) rows[name] = await fire(base, () => call, n, 16);
  out.unlimited = rows;
  out.emailSendsAsked = (await stats(base)).stubHits;

  // Ask is different: each call writes one entry to the ledger. Measure the file and the status route as it grows.
  const before = await stats(base);
  const statusAt = async () => (await fire(base, () => ({ method: "GET", path: "/api/meko/public/status" }), 100, 4)).p50;
  const p50Start = await statusAt();
  const ask = await fire(base, (i) => ({ method: "POST", path: "/api/meko/public/ask", body: { question: "Kenapa saya didenda?", role: "tenant", subject: `K${String((i % 12) + 1).padStart(2, "0")}` } }), quick ? 200 : 1000, 8);
  const mid = await stats(base);
  const p50Mid = await statusAt();
  await fire(base, () => ({ method: "POST", path: "/api/meko/public/ask", body: { question: "Kenapa saya didenda?", role: "tenant", subject: "K05" } }), quick ? 200 : 1000, 8);
  const after = await stats(base);
  const p50End = await statusAt();
  const asks = (quick ? 400 : 2000);
  out.askWrites = { ask, ledgerBytesBefore: before.ledgerBytes, ledgerBytesAfter: after.ledgerBytes, bytesPerAsk: Math.round((after.ledgerBytes! - before.ledgerBytes!) / asks), statusP50Ms: { atStart: p50Start, afterHalf: p50Mid, afterAll: p50End }, asks, midBytes: mid.ledgerBytes };

  // Memory: unauthenticated passkey challenges are kept in memory until used.
  const memCalls = quick ? 20000 : 300000;
  const h0 = await stats(base);
  await fire(base, () => ({ method: "POST", path: "/api/auth/passkey/login/options", body: {} }), memCalls, 32);
  const h1 = await stats(base);
  out.challengeMemory = { calls: memCalls, heapMiBBefore: h0.heapMiB, heapMiBAfter: h1.heapMiB, bytesPerCall: Math.round(((h1.heapMiB! - h0.heapMiB!) * 1048576) / memCalls) };
  await stop(child, info);
}

// B. One address uses up the shared daily model budget (existing cap: 50 calls a day for the whole public route).
{
  const { info, child } = await start({ LIMITS: "off", FAKE_LLM: "1", TRUST_XFF: "1" });
  const base = `http://127.0.0.1:${info.port}`;
  const open = (ip: string) => ({ method: "POST", path: "/api/meko/public/ask", ip, body: { question: "Berapa banyak catatan yang ada?", role: "owner" } });
  const ask1 = async (ip: string) => ((await (await fetch(`${base}/api/meko/public/ask`, { method: "POST", headers: { "content-type": "application/json", "x-forwarded-for": ip }, body: JSON.stringify(open(ip).body) })).json()) as { kind: string }).kind;
  const firstAnswerKind = await ask1("198.51.100.99");
  const abuser = await fire(base, () => open("203.0.113.9"), 60, 4);
  const s = await stats(base);
  const kinds: Record<string, number> = {};
  for (const ip of ["198.51.100.1", "198.51.100.2", "198.51.100.3"]) {
    const k = await ask1(ip);
    kinds[k] = (kinds[k] ?? 0) + 1;
  }
  out.sharedBudget = { answerKindBeforeAbuse: firstAnswerKind, abuserCalls: 60, secondsToExhaust: abuser.seconds, modelCallsMade: s.llmCalls, dailyCap: 50, answersForOtherPeopleAfterwards: kinds };
  await stop(child, info);
}

// C. The proposed limits, switched on. Addresses are played with x-forwarded-for (harness only).
{
  const { info, child } = await start({ LIMITS: "on", FAKE_LLM: "0", TRUST_XFF: "1" });
  const base = `http://127.0.0.1:${info.port}`;
  const ab = "203.0.113.50";
  const shared = await fire(base, () => ({ method: "GET", path: `/api/meko/public/shared/${info.token}`, ip: ab }), 100, 1, 100);
  const ask = await fire(base, () => ({ method: "POST", path: "/api/meko/public/ask", ip: "203.0.113.51", body: { question: "Kenapa saya didenda?", role: "tenant", subject: "K05" } }), 100, 1, 100);
  const verify = await fire(base, () => ({ method: "GET", path: `/api/meko/public/decisions/${info.receipt}/verify`, ip: "203.0.113.52" }), 100, 1, 100);
  const email = await fire(base, () => ({ method: "POST", path: "/api/auth/email/start", ip: "203.0.113.53", body: { email: "load@example.com" } }), 100, 1, 100);
  const passkey = await fire(base, () => ({ method: "POST", path: "/api/auth/passkey/login/options", ip: "203.0.113.54", body: {} }), 100, 1, 100);
  const s1 = await stats(base);
  out.capTest100In10s = { sharedLink: shared, ask, verify, emailStart: email, passkeyOptions: passkey, emailSendsReachedService: s1.stubHits, ledgerBytesGrowth: s1.ledgerBytes };
  // A flood from one address does not touch another address.
  const flood = await fire(base, () => ({ method: "GET", path: "/api/meko/public/report", ip: "203.0.113.60" }), 500, 16);
  const neighbour = await fire(base, () => ({ method: "GET", path: "/api/meko/public/report", ip: "198.51.100.77" }), 5, 1, 300);
  out.isolation = { flood: flood.codes, floodRps: flood.rps, neighbour: neighbour.codes };
  // An ordinary visitor: opens a shared report, checks 2 decisions, asks 2 questions, over 60 seconds.
  const normal: Record<string, number> = {};
  const seq: Call[] = [
    { method: "GET", path: `/api/meko/public/shared/${info.token}` }, { method: "GET", path: "/api/meko/public/status" }, { method: "GET", path: "/api/meko/public/decisions" },
    { method: "GET", path: `/api/meko/public/decisions/${info.receipt}` }, { method: "GET", path: `/api/meko/public/decisions/${info.receipt}/verify` },
    { method: "POST", path: "/api/meko/public/ask", body: { question: "Kenapa saya didenda?", role: "tenant", subject: "K05" } },
    { method: "POST", path: "/api/meko/public/ask", body: { question: "Kenapa kamar 3 tidak didenda?", role: "tenant", subject: "K03" } },
  ];
  for (const c of seq) { const r = await fire(base, () => ({ ...c, ip: "198.51.100.80" }), 1, 1); for (const [k, v] of Object.entries(r.codes)) normal[k] = (normal[k] ?? 0) + v; }
  out.ordinaryVisitor = { calls: seq.length, codes: normal };
  // Many people behind one address (an office or a mobile carrier): 30 people, each opens a report and asks once.
  const crowd: Record<string, number> = {};
  for (let i = 0; i < 30; i++) {
    for (const c of [seq[0]!, seq[5]!]) { const r = await fire(base, () => ({ ...c, ip: "192.0.2.200" }), 1, 1); for (const [k, v] of Object.entries(r.codes)) crowd[`${c.path.includes("ask") ? "ask" : "shared"} ${k}`] = (crowd[`${c.path.includes("ask") ? "ask" : "shared"} ${k}`] ?? 0) + v; }
  }
  out.thirtyPeopleOneAddress = crowd;
  // Spoofing check: without trusting the forwarded header, rotating it must not help.
  await stop(child, info);
}
{
  const { info, child } = await start({ LIMITS: "on", FAKE_LLM: "0", TRUST_XFF: "0" });
  const base = `http://127.0.0.1:${info.port}`;
  const r = await fire(base, (i) => ({ method: "POST", path: "/api/meko/public/ask", ip: `203.0.113.${i % 250}`, body: { question: "Kenapa saya didenda?", role: "tenant", subject: "K05" } }), 40, 1);
  out.rotatingHeaderNotTrusted = r.codes;
  await stop(child, info);
}

writeFileSync(join(here, "results.json"), JSON.stringify(out, null, 2) + "\n");
console.log(JSON.stringify(out));
