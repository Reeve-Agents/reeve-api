// Design coverage report: how much of the design pack already has build tasks.
// Reads docs/06-design/ and writes docs/06-design/delivery/coverage.md.
//
//   npm run design:coverage            write the report
//   npm run design:coverage -- --check exit 1 if the written report is out of date (not part of `npm run check` yet)
//
// Report only: a low number never fails anything. Plain Node, no dependencies.
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { repoFiles, read, withoutFences, root, exists } from "../checks/lib.mjs";

const DIR = "docs/06-design/";
export const OUT = `${DIR}delivery/coverage.md`;

// ID shapes match scripts/checks/check-design.mjs.
const ANY_ID = /(?<![\w-])(?:F-[A-Z]{2}-\d{2}|SEQ-[A-Z]{2}-\d{2}|T-[A-Z]{2}-\d{3}|BP-\d{1,2}(?:\.\d{1,2}){0,3}|DFD-(?:0|1|2\.\d{1,2}))(?![\w-])/g;
const ELEMENT_ID = /^(?:F-[A-Z]{2}-\d{2}|SEQ-[A-Z]{2}-\d{2}|BP-\d{1,2}(?:\.\d{1,2}){0,3}|DFD-(?:0|1|2\.\d{1,2}))$/;
const TASK_ID = /^T-[A-Z]{2}-\d{3}$/;
const INC_ID = /^INC-\d+$/;
const RQ_ID = /^RQ-\d{3}$/;
const MARKER = /\[AWAITING (DATA|DECISION):/;

// Same table reading as check-design: one row is the cells between the pipes.
const cells = (line) => line.trim().replace(/^\||\|$/g, "").split("|").map((c) => c.trim());
const isRule = (line) => /^\s*\|[\s:|-]+\|\s*$/.test(line);

/** Element kind of an ID, or null. BP levels count the dot-separated parts (BP-11 is level 1). */
export function kindOf(id) {
  if (id.startsWith("F-")) return "F";
  if (id.startsWith("SEQ-")) return "SEQ";
  if (id.startsWith("DFD-")) return "DFD";
  if (id.startsWith("BP-")) return `BP${id.slice(3).split(".").length}`;
  return null;
}
export const KINDS = [
  ["F", "Features"],
  ["SEQ", "Sequences"],
  ["DFD", "DFD processes"],
  ["BP1", "Business processes, level 1"],
  ["BP2", "Business processes, level 2"],
  ["BP3", "Business processes, level 3"],
  ["BP4", "Business processes, level 4"],
];

const natural = (a, b) => {
  const pa = a.split(/[-.]/), pb = b.split(/[-.]/);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const x = pa[i] ?? "", y = pb[i] ?? "";
    const nx = Number(x), ny = Number(y);
    const d = Number.isNaN(nx) || Number.isNaN(ny) ? x.localeCompare(y) : nx - ny;
    if (d) return d;
  }
  return 0;
};

/** IDs named in free text; "F-WF-01 to F-WF-04" and "T-PL-700..T-PL-702" expand to every number between. */
export function idsIn(text) {
  const out = new Set();
  const flat = text.replace(/`/g, "");
  for (const m of flat.matchAll(/(?<![\w-])((?:F|SEQ|T)-[A-Z]{2}-)(\d+)\s*(?:to|\.\.|-)\s*\1(\d+)(?![\w-])/g)) {
    const [, prefix, a, b] = m;
    const width = a.length;
    for (let n = Number(a); n <= Number(b) && n - Number(a) < 200; n++) out.add(prefix + String(n).padStart(width, "0"));
  }
  for (const m of flat.matchAll(ANY_ID)) out.add(m[0]);
  return [...out];
}

/**
 * Reads the pack. `files` is [{ path, text }] for every markdown file under docs/06-design/.
 * Returns plain data; nothing is written.
 */
export function parseDesign(files) {
  const declared = new Map(); // element id -> { path, name }
  const tasks = new Map(); // task id -> { status, elements: Set, path }
  const increments = []; // { id, name, scope, path }
  const markers = { data: 0, decision: 0, any: 0, byFile: new Map() };
  const rq = { present: false, rows: 0, answered: 0 };

  for (const { path, text } of files) {
    const isBacklog = path.endsWith("-backlog.md");
    const isRegister = path === `${DIR}rnd/README.md`;
    if (isRegister) rq.present = true;
    const lines = withoutFences(text);
    let header = null;
    let heading = null; // increment named by the last "## INC-n: Name" heading
    lines.forEach((raw) => {
      // Later increments are written as a heading plus a "- **Scope:** ..." bullet, not as table rows.
      const h = /^#{2,3}\s+(INC-\d+)\s*[:.-]\s*(.*)$/.exec(raw);
      if (h) heading = { id: h[1], name: h[2].trim() };
      else if (/^#{1,6}\s/.test(raw)) heading = null;
      const sc = heading && /^\s*[-*]\s+\*\*Scope:?\*\*:?\s*(.*)$/.exec(raw);
      if (sc && !increments.some((i) => i.id === heading.id)) increments.push({ ...heading, scope: sc[1], path });
      const noCode = raw.replace(/`[^`]*`/g, "");
      if (path !== OUT && MARKER.test(noCode)) {
        const d = /\[AWAITING DATA:/.test(noCode), q = /\[AWAITING DECISION:/.test(noCode);
        if (d) markers.data++;
        if (q) markers.decision++;
        markers.any++;
        markers.byFile.set(path, (markers.byFile.get(path) || 0) + 1);
      }
      if (!/^\s*\|/.test(raw)) { header = null; return; }
      if (isRule(raw)) return;
      const row = cells(raw);
      if (!header) { header = row.map((c) => c.toLowerCase()); return; }
      const first = row[0].replace(/`/g, "");
      if (ELEMENT_ID.test(cells(noCode)[0]) && !declared.has(first)) declared.set(first, { path, name: row[1] || "" });
      if (isBacklog && TASK_ID.test(first)) {
        const s = header.indexOf("status");
        if (s < 0) return;
        const at = (name) => { const i = header.indexOf(name); return i < 0 ? "" : row[i] || ""; };
        tasks.set(first, { status: row[s], elements: new Set([...idsIn(at("element")), ...idsIn(at("ref"))].filter((i) => ELEMENT_ID.test(i))), path });
      }
      if (INC_ID.test(first) && header.includes("scope")) {
        const at = (name) => row[header.indexOf(name)] || "";
        if (!increments.some((i) => i.id === first)) increments.push({ id: first, name: at("name"), scope: at("scope"), path });
      }
      if (isRegister && RQ_ID.test(first)) {
        rq.rows++;
        const f = header.indexOf("finding");
        const finding = f < 0 ? "" : row[f] || "";
        if (finding && !/AWAITING|^(-|none|open|pending|n\/a)$/i.test(finding)) rq.answered++;
      }
    });
  }
  increments.sort((a, b) => natural(a.id, b.id));
  return { declared, tasks, increments, markers, rq };
}

/** Which tasks name which element, for the elements the pack declares. */
export function taskIndex(data) {
  const byElement = new Map(); // element id -> [task id]
  for (const [tid, t] of data.tasks) {
    for (const el of t.elements) {
      if (!data.declared.has(el)) continue;
      if (!byElement.has(el)) byElement.set(el, []);
      byElement.get(el).push(tid);
    }
  }
  return byElement;
}

/**
 * A process is covered when a task names it, or when it has sub-processes and every one of them is covered.
 * Other kinds are covered only when a task names them.
 */
export function isCovered(data, byElement, id, memo = new Map()) {
  if (memo.has(id)) return memo.get(id);
  let ok = (byElement.get(id) || []).length > 0;
  if (!ok && id.startsWith("BP-")) {
    const depth = id.split(".").length;
    const kids = [...data.declared.keys()].filter((d) => d.startsWith(`${id}.`) && d.split(".").length === depth + 1);
    ok = kids.length > 0 && kids.every((k) => isCovered(data, byElement, k, memo));
  }
  memo.set(id, ok);
  return ok;
}

/** Counts for a set of element ids, per kind. */
export function countKinds(data, byElement, ids) {
  const memo = new Map();
  const rows = KINDS.map(([kind, label]) => ({ kind, label, declared: 0, covered: 0, tasks: new Set(), done: new Set() }));
  const rowOf = Object.fromEntries(rows.map((r) => [r.kind, r]));
  for (const id of ids) {
    const r = rowOf[kindOf(id)];
    if (!r) continue;
    r.declared++;
    const tl = byElement.get(id) || [];
    if (isCovered(data, byElement, id, memo)) r.covered++;
    for (const t of tl) { r.tasks.add(t); if (data.tasks.get(t).status === "DONE") r.done.add(t); }
  }
  return rows.map((r) => ({ ...r, tasks: r.tasks.size, done: r.done.size }));
}

/** What an increment contains: the listed IDs, their processes below them, and the sequence of each listed feature. */
export function incrementScope(data, inc) {
  const listed = idsIn(inc.scope);
  const elements = new Set();
  const unknown = [];
  const listedTasks = [];
  for (const id of listed) {
    if (TASK_ID.test(id)) { (data.tasks.has(id) ? listedTasks : unknown).push(id); continue; }
    if (!data.declared.has(id)) { unknown.push(id); continue; }
    elements.add(id);
    if (id.startsWith("BP-")) for (const d of data.declared.keys()) if (d.startsWith(`${id}.`)) elements.add(d);
    if (id.startsWith("F-")) { const seq = `SEQ-${id.slice(2)}`; if (data.declared.has(seq)) elements.add(seq); }
  }
  return { elements: [...elements].sort(natural), unknown, listedTasks };
}

const pct = (a, b) => (b ? `${(100 * a / b).toFixed(1)}%` : "n/a");
const table = (head, rows) => [`| ${head.join(" | ")} |`, `|${head.map(() => "---").join("|")}|`, ...rows.map((r) => `| ${r.join(" | ")} |`)].join("\n");

export function render(data, date) {
  const byElement = taskIndex(data);
  const all = [...data.declared.keys()];
  const kinds = countKinds(data, byElement, all);
  const out = [];
  const total = kinds.reduce((s, r) => s + r.declared, 0), covered = kinds.reduce((s, r) => s + r.covered, 0);

  out.push("# Coverage report", "");
  out.push("How much of Reeve's design already has build tasks. An element counts as covered when at least one task names it in the Element or Ref column of a `*-backlog.md` file. A task is finished when its status is DONE. Use this report to plan the next increment and to see the gap shrink ([delivery method](../delivery-method.md#coverage)).", "");
  out.push(`Generated on ${date} by \`npm run design:coverage\`. This file is generated: do not edit it by hand; change the design pack or the backlogs and run the command again. \`npm run design:coverage -- --check\` tells you if it is out of date.`, "");

  out.push("## Coverage by kind", "");
  out.push(table(["Kind", "Declared", "With a task", "Without a task", "Coverage", "Tasks naming them", "Of those DONE"],
    [...kinds.map((r) => [r.label, r.declared, r.covered, r.declared - r.covered, pct(r.covered, r.declared), r.tasks, r.done]),
      ["**All**", total, covered, total - covered, pct(covered, total), data.tasks.size, [...data.tasks.values()].filter((t) => t.status === "DONE").length]]));
  out.push("", "A task that names several kinds is counted once per kind, so the \"Tasks naming them\" column does not add up; the last row shows all tasks in the pack. A process counts when a task names it, or when every process directly below it is covered. A task on a level 1 or level 2 process does not cover the level 3 and 4 rows below it.", "");

  const statuses = new Map();
  for (const t of data.tasks.values()) statuses.set(t.status, (statuses.get(t.status) || 0) + 1);
  const order = ["TODO", "IN PROGRESS", "AUDIT", "DONE", "FAILED AUDIT", "ON HOLD"];
  out.push("## Tasks by status", "");
  out.push(table(["Status", "Tasks"], [...order.filter((s) => statuses.has(s)), ...[...statuses.keys()].filter((s) => !order.includes(s))].map((s) => [s, statuses.get(s)]).concat([["**All**", data.tasks.size]])), "");

  out.push("## Business processes by area", "");
  out.push("Each cell is processes with a task / processes declared.", "");
  const l1s = all.filter((i) => kindOf(i) === "BP1").sort(natural);
  const cellFor = (l1, level) => {
    const ids = all.filter((i) => kindOf(i) === `BP${level}` && (i === l1 || i.startsWith(`${l1}.`)));
    return `${ids.filter((i) => byElement.has(i)).length}/${ids.length}`;
  };
  out.push(table(["Name", "Area", "L2", "L3", "L4"], l1s.map((l1) => [data.declared.get(l1).name.replace(/\|/g, "/"), l1, cellFor(l1, 2), cellFor(l1, 3), cellFor(l1, 4)])), "");

  out.push("## Increments", "");
  if (!data.increments.length) {
    out.push("No increment is declared yet.", "");
  } else {
    const info = data.increments.map((inc) => {
      const sc = incrementScope(data, inc);
      const ks = countKinds(data, byElement, sc.elements);
      const taskSet = new Set(sc.listedTasks);
      for (const el of sc.elements) for (const t of byElement.get(el) || []) taskSet.add(t);
      const done = [...taskSet].filter((t) => data.tasks.get(t).status === "DONE").length;
      return { inc, sc, ks, tasks: taskSet.size, done };
    });
    out.push(table(["Increment", "Name", "Elements in scope", "With a task", "Without a task", "Coverage", "Tasks", "DONE"],
      info.map(({ inc, ks, tasks, done }) => {
        const n = ks.reduce((s, r) => s + r.declared, 0), c = ks.reduce((s, r) => s + r.covered, 0);
        return [inc.id, inc.name, n, c, n - c, pct(c, n), tasks, done];
      })), "");
    out.push("Scope is read from the increment tables in the [delivery method](../delivery-method.md#increments) and the [increment plan](increments.md). A listed process brings the level 3 and 4 rows below it; a listed feature brings its sequence. Tasks are those naming an element in scope, plus tasks the scope lists itself.", "");
    for (const { inc, sc, ks, tasks, done } of info) {
      out.push(`### ${inc.id}${inc.name ? `: ${inc.name}` : ""}`, "");
      const used = ks.filter((r) => r.declared);
      if (used.length) out.push(table(["Kind", "In scope", "With a task", "Without a task", "Coverage", "Tasks naming them", "Of those DONE"], used.map((r) => [r.label, r.declared, r.covered, r.declared - r.covered, pct(r.covered, r.declared), r.tasks, r.done])), "");
      else out.push("No design element is listed in this scope.", "");
      if (sc.listedTasks.length) out.push(`Tasks the scope lists: ${sc.listedTasks.map((t) => `${t} (${data.tasks.get(t).status})`).join(", ")}.`, "");
      if (sc.unknown.length) out.push(`Scope IDs that are not in the pack: ${sc.unknown.join(", ")}.`, "");
      out.push(`All tasks for this increment: ${tasks}, of which DONE: ${done}.`, "");
    }
  }

  out.push("## Open markers and research questions", "");
  out.push(table(["Item", "Count"], [
    ["Lines with an open data marker", data.markers.data],
    ["Lines with an open decision marker", data.markers.decision],
    ["Lines with any open marker", data.markers.any],
    ["Research questions in the R&D register", data.rq.present ? data.rq.rows : "register not found"],
    ["Research questions with a written finding", data.rq.present ? data.rq.answered : "register not found"],
  ]), "");
  const files = [...data.markers.byFile].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).slice(0, 10);
  if (files.length) {
    out.push("Files with the most open markers:", "");
    out.push(table(["File", "Lines"], files.map(([p, n]) => [`\`${p.replace(DIR, "")}\``, n])), "");
  }
  out.push(data.rq.present && data.rq.rows === 0 ? "The R&D register has no questions yet, so none of these markers is tracked as a research question." : "Each open marker should become a research question in the [R&D register](../rnd/README.md).", "");
  return out.join("\n");
}

/** Today in the business timezone (WIB), as YYYY-MM-DD. */
export const today = () => new Intl.DateTimeFormat("en-CA", { timeZone: "Asia/Jakarta" }).format(new Date());

/** The generated-on line is the only part that changes without the pack changing. */
export const stripDate = (text) => text.replace(/^Generated on \d{4}-\d{2}-\d{2}/m, "Generated on DATE");

export function loadFiles() {
  return repoFiles().filter((f) => f.startsWith(DIR) && f.endsWith(".md")).map((path) => ({ path, text: read(path) }));
}

function main(argv) {
  const check = argv.includes("--check");
  const dateArg = argv.find((a) => a.startsWith("--date="));
  const date = dateArg ? dateArg.slice(7) : today();
  const data = parseDesign(loadFiles());
  const text = render(data, date);
  if (check) {
    const current = exists(OUT) ? read(OUT) : "";
    if (stripDate(current) === stripDate(text)) { console.log(`ok    ${OUT} is up to date`); return 0; }
    console.log(`STALE ${OUT} is out of date: run \`npm run design:coverage\` and commit the result`);
    return 1;
  }
  writeFileSync(join(root, OUT), text);
  const byElement = taskIndex(data);
  for (const r of countKinds(data, byElement, [...data.declared.keys()])) console.log(`${r.label.padEnd(30)} ${String(r.covered).padStart(4)}/${String(r.declared).padEnd(4)} with a task, ${r.done} of ${r.tasks} tasks DONE`);
  console.log(`wrote ${OUT}`);
  return 0;
}

if (import.meta.url === `file://${process.argv[1]}`) process.exit(main(process.argv.slice(2)));
