// T-RD-008 spike: should a send wait for its receipt (write-ahead) or may the receipt follow?
// Synthetic data, a mock sender and a local SQLite file only. Nothing here touches a hosted database.
//
//   node spikes/t-rd-008-write-ahead/run.mjs timing [--n=1000] [--send-ms=5] [--rtt-ms=0]
//   node spikes/t-rd-008-write-ahead/run.mjs outage
//
// Not part of CI. It reuses the real Ledger class (hash chain) from packages/receipts and swaps in a SQLite store.
import { DatabaseSync } from "node:sqlite";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Ledger, sha256 } from "../../packages/receipts/src/index.ts";

const arg = (name, fallback) => {
  const hit = process.argv.find((a) => a.startsWith(`--${name}=`));
  return hit ? Number(hit.split("=")[1]) : fallback;
};
const sleep = (ms) => (ms > 0 ? new Promise((r) => setTimeout(r, ms)) : Promise.resolve());
const ms = (t0) => Number(process.hrtime.bigint() - t0) / 1e6;

/** A ledger store on a local SQLite file. Chain entries survive a "crash" because every write is committed (synchronous=FULL). */
class SqliteBackend {
  constructor(file) {
    this.db = new DatabaseSync(file);
    this.db.exec("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; create table if not exists ledger (seq integer primary key, entry text not null)");
    this.down = false; // flip to simulate "ledger unavailable"
    this.insert = this.db.prepare("insert into ledger (seq, entry) values (?, ?)");
    this.cache = this.db.prepare("select entry from ledger order by seq").all().map((r) => JSON.parse(r.entry));
  }
  entries() { return this.cache; }
  write(entry) {
    if (this.down) throw new Error("ledger unavailable");
    this.insert.run(entry.seq, JSON.stringify(entry));
    this.cache.push(entry);
  }
  close() { this.db.close(); }
}

/** Receipt writer: one operation entry per call, idempotent by (operation id, event) so a replay does not add a twin. */
function makeRecorder(backend, rttMs = 0) {
  const ledger = new Ledger(backend);
  return async (key, event) => {
    if (backend.down) throw new Error("ledger unavailable");
    await sleep(rttMs); // simulated round trip to a hosted database; 0 means purely local
    if (backend.entries().some((e) => e.kind === "operation" && e.operation_id === key && e.event === event)) return; // already there
    ledger.append({ kind: "operation", at: new Date().toISOString(), operation_id: key, rail: "mock", event, receipt_hash: sha256(key) });
  };
}

/** Mock sender. Keyed means it ignores a second send with the same key (like an idempotency key). */
function makeSender({ latencyMs = 0, keyed = true } = {}) {
  const outbox = [];
  const seen = new Set();
  const send = async (key) => {
    await sleep(latencyMs);
    if (keyed && seen.has(key)) return;
    seen.add(key);
    outbox.push(key);
  };
  return { send, outbox };
}

const pct = (sorted, p) => sorted[Math.min(sorted.length - 1, Math.ceil((p / 100) * sorted.length) - 1)];
const stats = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return { median: pct(s, 50), p95: pct(s, 95), max: s[s.length - 1] };
};
const f = (x) => x.toFixed(2);

// ---------- timing ----------
const ORDERS = {
  none: { label: "No receipt (baseline)", run: async ({ send }, key, mark) => { mark(); await send(key); } },
  before: { label: "(a) Receipt before send", run: async ({ send, record }, key, mark) => { await record(key, "message_logged"); mark(); await send(key); } },
  before_confirm: { label: "(a2) Intent before send, confirm after", run: async ({ send, record }, key, mark) => { await record(key, "message_logged"); mark(); await send(key); await record(key, "message_sent"); } },
  after: { label: "(b) Receipt just after send", run: async ({ send, record }, key, mark) => { mark(); await send(key); await record(key, "message_sent"); } },
};

async function timing() {
  const n = arg("n", 1000), sendMs = arg("send-ms", 5), rttMs = arg("rtt-ms", 0);
  const rows = [];
  for (const [id, order] of Object.entries(ORDERS)) {
    const dir = mkdtempSync(join(tmpdir(), "t-rd-008-"));
    const backend = new SqliteBackend(join(dir, "ledger.db"));
    const ctx = { ...makeSender({ latencyMs: sendMs }), record: makeRecorder(backend, rttMs) };
    const toSend = [], toDone = [];
    for (let i = 0; i < n; i++) {
      const key = `act-${id}-${i}`;
      const t0 = process.hrtime.bigint();
      let sentAt = 0;
      await order.run(ctx, key, () => { sentAt = ms(t0); });
      toSend.push(sentAt);
      toDone.push(ms(t0));
    }
    const intact = new Ledger(backend).verify() === null;
    rows.push({ id, label: order.label, entries: backend.entries().length, intact, toSend: stats(toSend), toDone: stats(toDone) });
    backend.close();
    rmSync(dir, { recursive: true, force: true });
  }
  const base = rows[0];
  console.log(`n=${n} send=${sendMs}ms simulated, ledger round trip=${rttMs}ms simulated, node ${process.version} ${process.arch}`);
  console.log("| Order | Delay before the send leaves, median / p95 (ms) | Added by the receipt, median (ms) | Whole action, median / p95 (ms) | Added over baseline, median (ms) | Ledger entries | Chain intact |");
  console.log("|---|---|---|---|---|---|---|");
  for (const r of rows) {
    console.log(`| ${r.label} | ${f(r.toSend.median)} / ${f(r.toSend.p95)} | ${f(r.toSend.median - base.toSend.median)} | ${f(r.toDone.median)} / ${f(r.toDone.p95)} | ${f(r.toDone.median - base.toDone.median)} | ${r.entries} | ${r.intact ? "yes" : "NO"} |`);
  }
}

// ---------- outage ----------
const N = 100, DOWN_FROM = 40, DOWN_TO = 60; // the ledger is unavailable for actions 40 to 59

function truth(file, outbox) {
  const db = new DatabaseSync(file);
  const rows = db.prepare("select entry from ledger order by seq").all().map((r) => JSON.parse(r.entry));
  db.close();
  const recorded = new Set(rows.map((r) => r.operation_id));
  const sent = new Set(outbox);
  const per = new Map();
  for (const r of rows) per.set(`${r.operation_id}/${r.event}`, (per.get(`${r.operation_id}/${r.event}`) || 0) + 1);
  return {
    sentNotRecorded: [...sent].filter((k) => !recorded.has(k)).length,
    recordedNotSent: [...recorded].filter((k) => !sent.has(k)).length,
    duplicateSends: outbox.length - sent.size,
    duplicateReceipts: [...per.values()].filter((c) => c > 1).length,
    chainIntact: true,
  };
}

/** Ledger goes down at action 40 and returns after the run has waited 20 retry ticks. mode: a | b_stop | b_continue. */
async function outageAlive(mode) {
  const dir = mkdtempSync(join(tmpdir(), "t-rd-008-"));
  const file = join(dir, "ledger.db");
  const backend = new SqliteBackend(file);
  const record = makeRecorder(backend);
  const { send, outbox } = makeSender();
  const buffer = []; // receipts a best-effort sender could not write yet (memory only)
  let peak = 0, waiting = 0;
  const unrecordedNow = () => { const rec = new Set(backend.entries().map((e) => e.operation_id)); return outbox.filter((k) => !rec.has(k)).length; };
  let tick = 0;
  const outage = () => tick < 20 && backend.down;
  for (let i = 0; i < N; i++) {
    const key = `act-${i}`;
    if (i === DOWN_FROM) backend.down = true;
    const tryRecord = async (event) => { try { await record(key, event); return true; } catch { return false; } };
    if (mode === "a") {
      while (!(await tryRecord("message_logged"))) { waiting++; tick++; if (tick >= 20) backend.down = false; }
      await send(key);
    } else if (mode === "b_stop") {
      await send(key);
      peak = Math.max(peak, unrecordedNow());
      while (!(await tryRecord("message_sent"))) { waiting++; tick++; peak = Math.max(peak, unrecordedNow()); if (tick >= 20) backend.down = false; }
    } else {
      await send(key);
      if (!(await tryRecord("message_sent"))) buffer.push(key);
      peak = Math.max(peak, unrecordedNow());
      if (backend.down && ++tick >= 20) backend.down = false;
      if (!backend.down) while (buffer.length) await record(buffer.shift(), "message_sent");
    }
    if (i === DOWN_TO - 1 && backend.down && mode === "b_continue") { backend.down = false; while (buffer.length) await record(buffer.shift(), "message_sent"); }
    peak = Math.max(peak, unrecordedNow());
  }
  const lost = buffer.length;
  backend.close();
  const t = truth(file, outbox);
  rmSync(dir, { recursive: true, force: true });
  return { peakUnrecorded: peak, waitTicks: waiting, finalUnrecorded: t.sentNotRecorded + lost - lost, ...t };
}

/** Ledger goes down at action 40 and the process dies before it returns: whatever was only in memory is gone. */
async function outageCrash(mode) {
  const dir = mkdtempSync(join(tmpdir(), "t-rd-008-"));
  const file = join(dir, "ledger.db");
  const backend = new SqliteBackend(file);
  const record = makeRecorder(backend);
  const { send, outbox } = makeSender();
  let stoppedAt = N;
  for (let i = 0; i < N; i++) {
    const key = `act-${i}`;
    if (i === DOWN_FROM) backend.down = true;
    try {
      if (mode === "a") { await record(key, "message_logged"); await send(key); }
      else if (mode === "b_stop") { await send(key); await record(key, "message_sent"); }
      else { await send(key); try { await record(key, "message_sent"); } catch { /* buffered in memory, lost on crash */ } if (i === DOWN_TO - 1) { stoppedAt = i + 1; break; } }
    } catch { stoppedAt = i; break; }
  }
  backend.close();
  const t = truth(file, outbox);
  rmSync(dir, { recursive: true, force: true });
  return { stoppedAt, sent: outbox.length, ...t };
}

/** One action, crash at a step boundary, the job queue replays the unfinished job after restart. */
async function crashReplay(mode, point, keyed) {
  const dir = mkdtempSync(join(tmpdir(), "t-rd-008-"));
  const file = join(dir, "ledger.db");
  const key = "act-0";
  const { send, outbox } = makeSender({ keyed });
  const steps = mode === "a"
    ? [["record", "message_logged"], ["send"]]
    : [["send"], ["record", "message_sent"]];
  const run = async (backend, until) => {
    const record = makeRecorder(backend);
    for (let s = 0; s < steps.length; s++) {
      if (s === until) return;
      if (steps[s][0] === "send") await send(key); else await record(key, steps[s][1]);
    }
  };
  // point 1: crash after the first step; point 2: crash after the second step but before the job is marked done.
  let b = new SqliteBackend(file);
  await run(b, point === 1 ? 1 : 2);
  b.close();
  const midway = truth(file, outbox);
  b = new SqliteBackend(file); // restart, replay the whole job
  await run(b, 99);
  b.close();
  const end = truth(file, outbox);
  rmSync(dir, { recursive: true, force: true });
  return { midway, end };
}

const row = (cells) => `| ${cells.join(" | ")} |`;

async function outage() {
  console.log(`Ledger unavailable for actions ${DOWN_FROM} to ${DOWN_TO - 1} of ${N}; local SQLite; mock sender.\n`);
  const modes = [["a", "(a) Receipt before send"], ["b_stop", "(b) After send, run stops at first failed receipt"], ["b_continue", "(b) After send, keep sending and keep receipts in memory"]];
  console.log("Process stays up and the ledger comes back:");
  console.log(row(["Order", "Most sends without a receipt at one moment", "Sent, no receipt at the end", "Receipt, not sent at the end", "Duplicate sends", "Ticks the run waited"]));
  console.log(row(Array(6).fill("---")));
  for (const [id, label] of modes) { const r = await outageAlive(id); console.log(row([label, r.peakUnrecorded, r.sentNotRecorded, r.recordedNotSent, r.duplicateSends, r.waitTicks])); }
  console.log("\nProcess dies while the ledger is down (memory is lost):");
  console.log(row(["Order", "Actions sent", "Sent, no receipt (permanent hole)", "Receipt, not sent", "Duplicate sends"]));
  console.log(row(Array(5).fill("---")));
  for (const [id, label] of modes) { const r = await outageCrash(id); console.log(row([label, r.sent, r.sentNotRecorded, r.recordedNotSent, r.duplicateSends])); }
  console.log("\nOne action, crash at a step boundary, unfinished job replayed after restart (receipts are written once per action and event):");
  console.log(row(["Order", "Crash after", "Sender ignores repeats", "Before replay", "After replay"]));
  console.log(row(Array(5).fill("---")));
  for (const [id, label] of [["a", "(a) Receipt before send"], ["b", "(b) Receipt after send"]]) {
    for (const point of [1, 2]) for (const keyed of [true, false]) {
      const r = await crashReplay(id, point, keyed);
      const after = point === 1 ? (id === "a" ? "the receipt" : "the send") : "both steps";
      const show = (t) => `no receipt for a send: ${t.sentNotRecorded}, receipt without a send: ${t.recordedNotSent}, duplicate sends: ${t.duplicateSends}`;
      console.log(row([label, after, keyed ? "yes" : "no", show(r.midway), show(r.end)]));
    }
  }
}

const cmd = process.argv[2];
if (cmd === "timing") await timing();
else if (cmd === "outage") await outage();
else { console.error("usage: run.mjs timing|outage"); process.exit(2); }
