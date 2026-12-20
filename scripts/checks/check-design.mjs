// Design pack: IDs in docs/06-design follow one scheme, are declared once, and backlog rows use known statuses.
import { repoFiles, read, withoutFences, report } from "./lib.mjs";

const DIR = "docs/06-design/";
const AREAS = new Set(["WF", "AG", "VF", "CT", "CN", "DP", "TP", "UX", "PL", "AS", "DC", "RD"]);
const STATUSES = new Set(["TODO", "IN PROGRESS", "AUDIT", "DONE", "FAILED AUDIT", "ON HOLD"]);

// Valid IDs: F-WF-01, BP-1 to BP-1.2.3.4, DFD-0, DFD-1, DFD-2.3, SEQ-WF-01, T-WF-001.
const VALID = /^(F-[A-Z]{2}-\d{2}|BP-\d{1,2}(\.\d{1,2}){0,3}|DFD-(0|1|2\.\d{1,2})|SEQ-[A-Z]{2}-\d{2}|T-[A-Z]{2}-\d{3})$/;
// Anything that looks like one of our IDs, valid or not.
const LOOKS = /(?<![\w-])(?:F|SEQ|T)-[A-Za-z]+-\w+|(?<![\w-])BP-[\d.]*\d|(?<![\w-])DFD-[\d.]*\d/g;

const area = (id) => (/^(F|SEQ|T)-([A-Z]{2})-/.exec(id) || [])[2];
const cells = (line) => line.trim().replace(/^\||\|$/g, "").split("|").map((c) => c.trim());
const isRule = (line) => /^\s*\|[\s:|-]+\|\s*$/.test(line);

export function run() {
  const files = repoFiles().filter((f) => f.startsWith(DIR) && f.endsWith(".md"));
  if (!files.length) return report("check-design (no docs/06-design yet)", []);
  const errors = [];
  const warnings = [];
  const declared = new Map(); // id -> "file:line"
  const refs = []; // [id, where]

  for (const file of files) {
    const lines = withoutFences(read(file)).map((l) => l.replace(/`[^`]*`/g, ""));
    const backlog = file.endsWith("-backlog.md");
    let header = null;
    lines.forEach((line, i) => {
      const where = `${file}:${i + 1}`;
      for (const m of line.matchAll(LOOKS)) {
        const id = m[0].replace(/\.$/, "");
        if (!VALID.test(id)) errors.push(`${where} malformed ID "${id}"`);
        else if (area(id) && !AREAS.has(area(id))) errors.push(`${where} unknown area in "${id}"`);
      }
      if (!/^\s*\|/.test(line)) { header = null; return; }
      if (isRule(line)) return;
      const row = cells(line);
      if (!header) { header = row.map((c) => c.toLowerCase()); return; }
      const first = row[0];
      if (VALID.test(first)) {
        if (declared.has(first)) errors.push(`${where} "${first}" already declared at ${declared.get(first)}`);
        else declared.set(first, where);
      }
      if (!backlog) return;
      const s = header.indexOf("status");
      if (s < 0) return;
      if (!/^T-[A-Z]{2}-\d{3}$/.test(first)) errors.push(`${where} backlog row must start with a task ID (T-AREA-NNN)`);
      if (!STATUSES.has(row[s])) errors.push(`${where} status "${row[s]}" is not one of ${[...STATUSES].join(", ")}`);
      const r = header.indexOf("ref");
      if (r >= 0) for (const m of (row[r] || "").matchAll(LOOKS)) refs.push([m[0], where]);
    });
  }
  for (const [id, where] of refs) if (VALID.test(id) && !declared.has(id)) warnings.push(`${where} ref "${id}" is not declared yet`);
  return report(`check-design (${declared.size} IDs in ${files.length} files)`, errors, warnings);
}

if (import.meta.url === `file://${process.argv[1]}`) process.exit(run() ? 0 : 1);
