// T-RD-011 spike: measure start time, peak memory and size of both ways, and compare the reminders they send.
//
//   node spikes/t-rd-011-rust-substrate/measure.mjs <outDir> [--runs=30]
//
// <outDir> is the folder make-bundle.ts wrote (scenario.txt, bundle/, python-reminders.tsv). Build the Rust binary first:
//   cargo build --release --offline --manifest-path spikes/t-rd-011-rust-substrate/Cargo.toml
// The laptop is shared and often busy, so min_ms is the cleanest number; median and p95 show the noise.
// Not part of CI. macOS only (uses /usr/bin/time -l for peak memory).
import { spawnSync } from "node:child_process";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const out = resolve(process.argv[2] ?? "");
const runs = Number((process.argv.find((a) => a.startsWith("--runs=")) ?? "--runs=30").split("=")[1]);
const bin = join(here, "target/release/reeve-substrate-spike");
const bundle = join(out, "bundle");

const pct = (xs, p) => [...xs].sort((a, b) => a - b)[Math.min(xs.length - 1, Math.floor((p / 100) * xs.length))];
const dirSize = (d) => readdirSync(d, { withFileTypes: true }).reduce((n, e) => n + (e.isDirectory() ? dirSize(join(d, e.name)) : statSync(join(d, e.name)).size), 0);

/** Run once under /usr/bin/time -l; return wall ms and peak resident memory in KB. */
function once(cmd, args, cwd) {
  const t0 = process.hrtime.bigint();
  const r = spawnSync("/usr/bin/time", ["-l", cmd, ...args], { cwd, env: { PATH: process.env.PATH, PYTHONDONTWRITEBYTECODE: "1" }, encoding: "utf8" });
  const ms = Number(process.hrtime.bigint() - t0) / 1e6;
  const m = /(\d+)\s+maximum resident set size/.exec(r.stderr);
  return { ms, kb: m ? Number(m[1]) / 1024 : NaN, status: r.status, stdout: r.stdout };
}
function bench(label, cmd, args, cwd) {
  once(cmd, args, cwd); // warm the file cache, as a laptop would have it
  const rs = Array.from({ length: runs }, () => once(cmd, args, cwd));
  const ms = rs.map((r) => r.ms), kb = rs.map((r) => r.kb);
  return { label, minMs: Math.min(...ms), medianMs: pct(ms, 50), p95Ms: pct(ms, 95), peakMemMB: pct(kb, 50) / 1024, status: rs[0].status };
}

const rows = [
  bench("Rust graph: run (sample, 30 days)", bin, ["run", join(out, "scenario.txt")], out),
  bench("Rust graph: all 4 check suites", bin, ["audit"], out),
  bench("Python runtime: job (all 4 suites + sim)", "python3", ["-E", "-s", "-m", "reeve_runtime.job", "job"], bundle),
  bench("Python interpreter alone (python3 -c pass)", "python3", ["-E", "-s", "-c", "pass"], bundle),
];
console.log("way\tmin_ms\tmedian_ms\tp95_ms\tpeak_mem_MB\texit");
for (const r of rows) console.log([r.label, r.minMs.toFixed(1), r.medianMs.toFixed(1), r.p95Ms.toFixed(1), r.peakMemMB.toFixed(1), r.status].join("\t"));

// Same sample, same rule: do both ways send the same after-due reminders (date, customer, invoice)?
// The Python engine also adds the late fee to the balance it quotes; the Rust spike has no late-fee node, so amounts can differ.
const rust = once(bin, ["run", join(out, "scenario.txt")], out).stdout.trim().split("\n").map((l) => l.split("\t"));
const dayDate = (d) => new Date(Date.UTC(2026, 10, 1 + Number(d))).toISOString().slice(0, 10);
const rustAfter = rust.filter((r) => r[2].endsWith("cycle1")).map((r) => [dayDate(r[0]), r[1], r[2].replace("cycle1", "2026-11"), r[3]]);
const py = readFileSync(join(out, "python-reminders.tsv"), "utf8").trim().split("\n").map((l) => l.split("\t"));
const key = (r) => r.slice(0, 3).join("|");
const same = JSON.stringify(rustAfter.map(key).sort()) === JSON.stringify(py.map(key).sort());
const pyAmount = new Map(py.map((r) => [key(r), r[3]]));
const amountDiffs = rustAfter.filter((r) => pyAmount.get(key(r)) !== r[3]).length;
console.log(`after-due reminders: rust=${rustAfter.length} python=${py.length} same date+customer+invoice=${same}; amount differs on ${amountDiffs} (python quotes balance incl. late fee)`);
console.log(`before-due reminders (rust only): ${rust.filter((r) => r[2].endsWith("cycle2")).length}`);

const res = JSON.parse(readFileSync(join(bundle, "job/results.json"), "utf8"));
console.log(`python suites: builder_tests ran=${res.builder_tests.ran} failed=${res.builder_tests.failed}; audit_spec ran=${res.audit_spec.ran ?? res.audit_spec.total} failed=${res.audit_spec.failed}; mutation total=${res.mutation.total} killed=${res.mutation.killed}; constraint violations=${res.constraints.violations.length}`);
console.log(`size: rust binary=${(statSync(bin).size / 1024).toFixed(0)} KB; python bundle (runtime + job)=${(dirSize(bundle) / 1024).toFixed(0)} KB (plus the interpreter)`);
console.log(`python: ${spawnSync("python3", ["--version"], { encoding: "utf8" }).stdout.trim()}`);
