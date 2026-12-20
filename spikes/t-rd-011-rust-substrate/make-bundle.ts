// T-RD-011 spike: build the sandbox-runtime side of the comparison from the repo's own pipeline.
// Writes the same sample to scenario.txt (for the Rust graph) and a ready-to-run job bundle (for the Python runtime),
// then runs the full host pipeline once with LocalSandbox so the verdict and the sandbox time are on record.
//
//   tsx spikes/t-rd-011-rust-substrate/make-bundle.ts <runtimeCheckout> <fixtureDir> <outDir>
//
// <runtimeCheckout> is a checkout where runtime/reeve_runtime exists (the submodule); <fixtureDir> holds rulebook.json.
// Synthetic data only. Not part of CI.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { Rulebook } from "@reeve/core";
import { runAttempt } from "../../packages/pipeline/src/pipeline.ts";
import { LocalSandbox } from "../../packages/sandbox/src/index.ts";

const [runtimeRoot, fixtureDir, outDir] = process.argv.slice(2);
if (!runtimeRoot || !fixtureDir || !outDir) throw new Error("usage: make-bundle.ts <runtimeCheckout> <fixtureDir> <outDir>");

const rent = 1_500_000;
const ids = Array.from({ length: 10 }, (_, i) => `K${String(i + 1).padStart(2, "0")}`);
const pays: { tenant_id: string; day: number; amount: number }[] = [];
const pay = (i: number, day: number, amount = rent) => pays.push({ tenant_id: ids[i]!, day, amount });
for (let i = 0; i < 5; i++) pay(i, 0); // K01-K05 on time
pay(5, 1); // K06 before any reminder
pay(6, 4); // K07 after the first reminder
pay(7, 11); // K08 after both reminders
pay(8, 2, 750_000); // K09 partial, never settles
// K10 never pays
pay(0, 26); // K01, K02 pay the next cycle early
pay(1, 26);

const scenario = {
  start_date: "2026-11-01",
  days: 30,
  tenants: ids.map((id, i) => ({ id, name: `Customer ${i + 1}`, room: `Unit ${i + 1}`, rent, move_in: "2026-03-10" })),
  payments: pays,
};

mkdirSync(outDir, { recursive: true });
const txt = [
  "start 2026-11-01",
  "days 30",
  "next_due 30",
  `rent ${rent}`,
  ...ids.map((id) => `customer ${id}`),
  ...pays.map((p) => `pay ${p.tenant_id} ${p.day} ${p.amount}`),
].join("\n");
writeFileSync(join(outDir, "scenario.txt"), txt + "\n");

const rulebook = Rulebook.parse(JSON.parse(readFileSync(join(fixtureDir, "rulebook.json"), "utf8")));
const attempt = await runAttempt({ repoRoot: runtimeRoot, rulebook, scenario, sandbox: new LocalSandbox(), runId: "spike-t-rd-011" });
for (const [rel, content] of Object.entries(attempt.bundleFiles)) {
  const p = join(outDir, "bundle", rel);
  mkdirSync(join(p, ".."), { recursive: true });
  writeFileSync(p, content);
}
const reminders = (attempt.results?.simulation.events ?? []).filter((e) => e.type === "reminder").map((e) => `${e.date}\t${e.tenant_id}\t${e.invoice_id}\t${e.amount}`);
writeFileSync(join(outDir, "python-reminders.tsv"), reminders.join("\n") + "\n");
console.log(JSON.stringify({ verdict: attempt.verdict.status, sandboxMs: attempt.run.durationMs, exit: attempt.run.exitCode, files: Object.keys(attempt.bundleFiles).length, reminders: reminders.length }));
