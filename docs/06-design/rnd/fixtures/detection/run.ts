// Detection rate (T-RD-031). Plants defects in the Builder's code for 20 non-rent workflows and counts how many the real Auditor catches.
//   npx tsx docs/06-design/rnd/fixtures/detection/run.ts            replay the recorded answers (instant, no Python)
//   npx tsx docs/06-design/rnd/fixtures/detection/run.ts --record   run the Auditor again on this laptop (python3, free) and rewrite recorded.json
// The Auditor has no model in it, so nothing here costs money. Lines of output are data for the finding, nothing else.
import { readFileSync, writeFileSync } from "node:fs";
import { decide, prepareAudit } from "@reeve/auditor";
import { compile } from "@reeve/builder";
import type { Rulebook } from "@reeve/core";
import { repoRoot, runtimeFiles } from "@reeve/pipeline";
import { LocalSandbox } from "@reeve/sandbox";
import { RECORDS, SEED, SPECS, build, scenario } from "./workflows";

type Defect = { op: string; cls: string; py?: (s: string) => string | null; bug?: "ignore_never_rules" };
const sub = (re: RegExp, to: string | ((m: RegExpMatchArray) => string)) => (s: string) => { const m = s.match(re); return m ? s.replace(re, typeof to === "string" ? to : () => to(m)) : null; };
const subLast = (re: RegExp, to: (m: RegExpMatchArray) => string) => (s: string) => { const all = [...s.matchAll(new RegExp(re.source, "gm"))]; const m = all[all.length - 1]; return m ? s.slice(0, m.index) + to(m) + s.slice(m.index! + m[0].length) : null; };
const NUM = /^(R\d+_C\d+) = (-?\d+)  # (\w+) (lt|lte|gt|gte|days_until_lte|days_since_gte)$/m;
const FLIP: Record<string, string> = { "<": "<=", "<=": "<", ">": ">=", ">=": ">" };
// Each defect is a small, realistic Builder slip. Some resemble the Auditor's own planted defects, some do not (wording, wiring).
export const DEFECTS: Defect[] = [
  { op: "threshold_up", cls: "boundary", py: sub(NUM, (m) => `${m[1]} = ${Number(m[2]) + 1}  # ${m[3]} ${m[4]}`) },
  { op: "threshold_down", cls: "boundary", py: subLast(NUM, (m) => `${m[1]} = ${Number(m[2]) - 1}  # ${m[3]} ${m[4]}`) },
  { op: "compare_flip", cls: "boundary", py: sub(/\) (<=|>=|<|>) (R\d+_C\d+)\)/, (m) => `) ${FLIP[m[1]!]} ${m[2]})`) },
  { op: "text_negate", cls: "logic", py: sub(/^(\s+\(_text\(rec\.get\("\w+"\)\)) (==|!=) (_text\(R\d+_C\d+\)\))/m, (m) => `${m[1]} ${m[2] === "==" ? "!=" : "=="} ${m[3]}`) },
  { op: "match_swap", cls: "logic", py: sub(/(def _R\d+_applies\(rec, today\):\n    return \(\n[^\n]+\n        )and /, (m) => `${m[1]}or `) },
  { op: "missing_as_zero", cls: "logic", py: sub(/\(_num\(rec\.get\(("\w+")\)\) is not None and _num\(rec\.get\(\1\)\) (<=|>=|<|>) (R\d+_C\d+)\)/, (m) => `((_num(rec.get(${m[1]})) or 0) ${m[2]} ${m[3]})`) },
  { op: "once_flip", cls: "policy", py: sub(/^(R\d+_ONCE) = (True|False)$/m, (m) => `${m[1]} = ${m[2] === "True" ? "False" : "True"}`) },
  { op: "limit_loosen", cls: "policy", py: sub(/^LIMIT_(\d+) = (\d+)$/m, (m) => `LIMIT_${m[1]} = ${Number(m[2]) * 2}`) },
  { op: "approval_off", cls: "policy", py: sub(/^    if LIMIT_\d+_TOOL in .*\n        return True$/m, "    pass") },
  { op: "never_off", cls: "policy", bug: "ignore_never_rules" },
  { op: "never_wrong_tool", cls: "wiring", py: sub(/^(NEVER_1_TOOL) = "[^"]*"/m, '$1 = "NO_SUCH_TOOL"') },
  { op: "tool_wrong", cls: "wiring", py: sub(/^(R\d+_TOOL) = "([^"]+)"$/m, (m) => `${m[1]} = "${m[2]}_V2"`) },
  { op: "amount_dropped", cls: "wiring", py: sub(/^(R\d+_AMOUNT_FIELD) = "[^"]+"$/m, "$1 = None") },
  { op: "connector_wrong", cls: "wiring", py: sub(/^(R\d+_CONNECTOR) = "[^"]+"$/m, '$1 = "log"') },
  { op: "message_field_swapped", cls: "wording", py: sub(/^(R\d+_ARGS = \{"text":"[^{"]*)\{(?!id\})(\w+)\}/m, "$1{id}") },
  { op: "schedule_shift", cls: "schedule", py: (s) => sub(/^(R\d+_WEEKDAY) = (\d+)$/m, (m) => `${m[1]} = ${(Number(m[2]) + 1) % 7}`)(s) ?? sub(/^(R\d+_DAY) = (\d+)$/m, (m) => `${m[1]} = ${Number(m[2]) + 1}`)(s) },
  { op: "weekend_skipped", cls: "schedule", py: sub(/(def _R\d+_fires\(today\):\n    return )True/, "$1today.weekday() < 5") },
  { op: "rule_dead", cls: "missing", py: subLast(/(def _R\d+_fires\(today\):\n    return )[^\n]+/, (m) => `${m[1]}False`) },
  { op: "kpi_threshold_up", cls: "boundary", py: sub(/^(R\d+_THRESHOLD) = (\d+)$/m, (m) => `${m[1]} = ${Number(m[2]) + 1}`) },
  { op: "kpi_aggregate_swapped", cls: "formula", py: sub(/(def _R\d+_value\(records, today\):\n    chosen = [^\n]+\n    return )sum\([^\n]+/, "$1len(chosen)") },
  { op: "kpi_direction_flipped", cls: "logic", py: sub(/return value (<|>) (R\d+_THRESHOLD)/, (m) => `return value ${m[1] === "<" ? ">" : "<"} ${m[2]}`) },
];

type Row = { op: string; cls: string; out: "caught" | "missed" | "invisible"; by: string };
type Rec = { w: string; type: string; control: string; events: number; alerts: number; survivors: number; rows: Row[] };
const FILE = new URL("./recorded.json", import.meta.url);

async function audit(rb: Rulebook, sc: ReturnType<typeof scenario>, bug: boolean, edit: ((s: string) => string | null) | undefined) {
  const c = compile(rb, { bugs: bug ? ["ignore_never_rules"] : [] });
  const rules = edit ? edit(c.files["rules.py"]) : c.files["rules.py"];
  if (rules === null || rules === c.files["rules.py"] && edit) return null;
  const plan = prepareAudit(rb, rules);
  const files: Record<string, string> = { ...runtimeFiles(repoRoot), "job/rules.py": rules, "job/test_builder.py": c.files["test_builder.py"], "job/scenario.json": JSON.stringify(sc) };
  for (const [k, v] of Object.entries(plan.files)) files[`job/${k}`] = v;
  const run = await new LocalSandbox().runJob({ files, command: ["python3", "-E", "-s", "-m", "reeve_runtime.job", "job"], resultPath: "job/results.json" });
  const results = run.result ? JSON.parse(run.result) : null;
  return { verdict: decide(rb, plan, results), events: JSON.stringify(results?.simulation?.events ?? null), results };
}

async function record(): Promise<Rec[]> {
  const out: Rec[] = [];
  for (const [i, s] of SPECS.entries()) {
    if (process.env.ONLY && !process.env.ONLY.split(",").includes(s.id)) continue;
    const rb = build(s), sc = scenario(s, rb, i);
    const base = (await audit(rb, sc, false, undefined))!;
    const ev = base.results?.simulation;
    const rec: Rec = { w: s.id, type: s.type, control: base.verdict.status, events: ev?.events?.length ?? 0, alerts: ev?.summary?.kpi_alerts ?? 0, survivors: base.results?.mutation?.survivors?.length ?? 0, rows: [] };
    for (const d of DEFECTS) {
      const a = await audit(rb, sc, !!d.bug, d.py);
      if (!a) continue; // this defect has nothing to attach to in this workflow
      const blockers = [...new Set(a.verdict.findings.filter((f) => f.severity === "blocker").map((f) => f.code))];
      const out1 = a.verdict.status === "fail" ? "caught" : a.events === base.events ? "invisible" : "missed";
      rec.rows.push({ op: d.op, cls: d.cls, out: out1, by: blockers.join("+") });
    }
    console.error(`${s.id} control=${rec.control} planted=${rec.rows.length} caught=${rec.rows.filter((r) => r.out === "caught").length}`);
    out.push(rec);
  }
  return out;
}

const pct = (a: number, b: number) => (b ? `${((100 * a) / b).toFixed(1)}%` : "n/a");
function report(recs: Rec[]) {
  const group = (key: (r: Rec, x: Row) => string) => {
    const m = new Map<string, { planted: number; caught: number; missed: number; invisible: number }>();
    for (const r of recs) for (const x of r.rows) { const k = key(r, x), g = m.get(k) ?? { planted: 0, caught: 0, missed: 0, invisible: 0 }; g.planted++; g[x.out]++; m.set(k, g); }
    return [...m].map(([k, g]) => `| ${k} | ${g.planted} | ${g.caught} | ${g.missed} | ${g.invisible} | ${pct(g.caught, g.planted)} |`).join("\n");
  };
  const head = (n: string) => `| ${n} | Planted | Caught | Missed (changes behaviour) | Missed (no visible change) | Caught rate |\n|---|---|---|---|---|---|`;
  console.log(`seed ${SEED}, ${RECORDS} records and 30 days per workflow, ${recs.length} workflows`);
  console.log(`control runs passing: ${recs.filter((r) => r.control === "pass").length}/${recs.length}\n`);
  console.log(head("Workflow type") + "\n" + group((r) => r.type) + "\n");
  console.log(head("Defect class") + "\n" + group((_, x) => x.cls) + "\n");
  console.log(head("Workflow") + "\n" + group((r) => r.w) + "\n");
  console.log(head("Defect") + "\n" + group((_, x) => x.op));
  const all = recs.flatMap((r) => r.rows);
  console.log(`\nTOTAL planted ${all.length}, caught ${all.filter((x) => x.out === "caught").length} (${pct(all.filter((x) => x.out === "caught").length, all.length)})`);
  console.log("caught by:", JSON.stringify(Object.fromEntries([...new Set(all.map((x) => x.by))].map((b) => [b || "none", all.filter((x) => x.by === b).length]))));
  console.log("missed:", all.length ? recs.flatMap((r) => r.rows.filter((x) => x.out !== "caught").map((x) => `${r.w}/${x.op}:${x.out}`)).join(" ") : "");
}

if (process.argv.includes("--record")) {
  const recs = await record();
  writeFileSync(FILE, `[\n${recs.map((r) => JSON.stringify(r)).join(",\n")}\n]\n`);
  report(recs);
} else {
  report(JSON.parse(readFileSync(FILE, "utf8")) as Rec[]);
}
