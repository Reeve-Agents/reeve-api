// Local server for the request-limits spike (T-RD-032): the real accounts app and the real public Meko app,
// over a fake Meko, a temp folder and a loopback stub that stands in for the email service. It binds to
// 127.0.0.1 only. First stdout line is JSON with the port; GET /__stats (harness only) reports counters.
import { createServer } from "node:http";
import { mkdtempSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { serve } from "@hono/node-server";
import { FakeMeko, MekoWorkspace } from "@reeve/meko";
import { rentTick, shareRapor } from "@reeve/crew";
import { Ledger } from "@reeve/receipts";
import { createAccountsApp } from "../../../../../apps/api/src/accounts";
import { askLlmFrom, type AskLlm } from "../../../../../apps/api/src/ask-llm";
import { createMekoApp, mekoOpener } from "../../../../../apps/api/src/meko";
import { filePersistence } from "../../../../../apps/api/src/persistence";
import { classOf, Limiter, PROPOSED } from "./limiter";

const limitsOn = process.env.LIMITS === "on";
const fakeLlm = process.env.FAKE_LLM === "1";
const trustForwarded = process.env.TRUST_XFF === "1"; // harness only: lets one machine play many addresses
const dir = mkdtempSync(join(tmpdir(), "reeve-limits-"));

// Loopback stand-in for the email service: counts how many sends the app would have asked for.
let stubHits = 0;
const stub = createServer((_req, res) => {
  stubHits++;
  res.writeHead(200, { "content-type": "application/json" }).end("{}");
});
await new Promise<void>((r) => stub.listen(0, "127.0.0.1", r));
const stubPort = (stub.address() as { port: number }).port;

const meko = new FakeMeko();
const ledgerPath = join(dir, "ledger.jsonl");
const ledger = new Ledger(ledgerPath);
const ws0 = await MekoWorkspace.open(meko, { workspace: "limits-spike", ledger });
const run = ws0.run("run_seed");
await (await run.agent("owner", "Izin")).remember("Kamar 3 boleh telat sampai 10 hari, izin pemilik.", { kind: "owner_exception" }, { promote: true });
const bills = Array.from({ length: 12 }, (_, i) => ({ id: `K${String(i + 1).padStart(2, "0")}`, room: String(i + 1), due: "2026-12-01", paid: false, tenure_months: 4 }));
let receipt = "";
for (const day of ["2026-12-08", "2026-12-09", "2026-12-10", "2026-12-11", "2026-12-12"]) {
  const out = await rentTick(run, bills, day, { execute: async () => ({ ok: true, via: "log" }) });
  receipt ||= out.find((o) => o.receipt)?.receipt ?? "";
}

// A stand-in model that costs nothing: every call is counted by the same daily cap the product uses.
let llmCalls = 0;
const askLlm: AskLlm | undefined = fakeLlm ? askLlmFrom({ name: "fake", completeText: async () => (llmCalls++, "Ada catatan keputusan untuk ini. [R1]") } as never, { dailyCap: 50 }) : undefined;
const mekoDeps = { workspace: "limits-spike", ledger, connect: async () => meko, endpoint: { url: "fake", cloud: false }, allowAsk: true, askLlm };
const open = mekoOpener(mekoDeps);
const mekoApp = createMekoApp(mekoDeps, open);
const token = (await shareRapor(await open(), { label: "spike", by: "harness" })).token;

const { app } = await createAccountsApp({
  persistence: filePersistence(join(dir, "home")),
  publicApps: [{ prefix: "/api/meko/public/", fetch: (req) => mekoApp.fetch(req) }],
  rp: { id: "localhost", name: "Reeve", origin: "http://localhost:5173" },
  sessionSecret: "spike-only-not-a-secret",
  supabase: { url: `http://127.0.0.1:${stubPort}`, key: "stub" },
  publicHealth: () => ({ llm: "none", sandbox: "none" }),
  workspaceApp: () => async () => new Response("{}"),
});

const limiter = new Limiter(PROPOSED);
setInterval(() => limiter.sweep(), 60_000).unref();
const addressOf = (req: Request, env: { incoming?: { socket?: { remoteAddress?: string } } }) =>
  (trustForwarded ? req.headers.get("x-forwarded-for")?.split(",")[0]?.trim() : undefined) ?? env.incoming?.socket?.remoteAddress ?? "unknown";

const server = serve({ hostname: "127.0.0.1", port: 0, fetch: async (req, env: never) => {
  const path = new URL(req.url).pathname;
  if (path === "/__stats") return (globalThis as { gc?: () => void }).gc?.(), Response.json({ stubHits, llmCalls, ledgerBytes: statSync(ledgerPath).size, heapMiB: Math.round(process.memoryUsage().heapUsed / 1048576), rssMiB: Math.round(process.memoryUsage().rss / 1048576), allowed: limiter.allowed, refused: limiter.refused, tracked: limiter.size() });
  if (limitsOn) {
    const cls = classOf(req.method, path);
    const wait = cls ? limiter.check(addressOf(req, env), cls) : 0;
    if (wait) return Response.json({ error: "Terlalu sering. Tunggu sebentar lalu coba lagi." }, { status: 429, headers: { "retry-after": String(wait) } });
  }
  return app.fetch(req);
} }, (info) => console.log(JSON.stringify({ port: info.port, token, receipt, pid: process.pid, dir })));
process.on("SIGTERM", () => (server.close(), stub.close(), process.exit(0)));
