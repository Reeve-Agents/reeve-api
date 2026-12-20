// Counts node types across a folder of n8n workflow JSON files.
// Usage: node scripts/count-n8n-nodes.mjs <folder-with-workflow-json> [--json] [--apps]
// --apps merges the trigger and tool variants of one app (gmail, gmailTrigger, gmailTool) into one row
// and counts each workflow once per app.
// Input data: Zie619/n8n-workflows (MIT). No dependency; reads files only.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

const root = process.argv[2];
if (!root) { console.error("usage: node scripts/count-n8n-nodes.mjs <folder> [--json]"); process.exit(2); }

function* walk(dir) {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    const s = statSync(p);
    if (s.isDirectory()) yield* walk(p);
    else if (name.endsWith(".json")) yield p;
  }
}

let files = 0, parsed = 0, withNodes = 0, nodesTotal = 0;
const apps = process.argv.includes("--apps");
const byType = new Map(); // type (or app with --apps) -> { workflows, uses }
const triggers = new Map();
for (const f of walk(root)) {
  files++;
  let j;
  try { j = JSON.parse(readFileSync(f, "utf8")); } catch { continue; }
  parsed++;
  if (!Array.isArray(j.nodes) || !j.nodes.length) continue;
  withNodes++;
  const seen = new Set();
  for (const n of j.nodes) {
    if (typeof n.type !== "string") continue;
    nodesTotal++;
    let t = n.type.replace(/^@n8n\/n8n-nodes-/, "").replace(/^n8n-nodes-base\./, "");
    if (apps) t = t.replace(/(Trigger|Tool)$/, "");
    const e = byType.get(t) || { workflows: 0, uses: 0 };
    e.uses++;
    if (!seen.has(t)) { e.workflows++; seen.add(t); }
    byType.set(t, e);
  }
}
const rows = [...byType].map(([type, v]) => ({ type, ...v })).sort((a, b) => b.workflows - a.workflows || b.uses - a.uses || a.type.localeCompare(b.type));
if (process.argv.includes("--json")) {
  console.log(JSON.stringify({ files, parsed, withNodes, nodesTotal, types: rows.length, rows }, null, 1));
} else {
  console.log(`files=${files} parsed=${parsed} with_nodes=${withNodes} nodes=${nodesTotal} distinct_types=${rows.length}`);
  console.log("rank\ttype\tworkflows\tuses");
  rows.forEach((r, i) => console.log(`${i + 1}\t${r.type}\t${r.workflows}\t${r.uses}`));
}
