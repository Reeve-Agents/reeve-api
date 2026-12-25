// Design pack: IDs in docs/06-design follow one scheme, are declared once, and backlog rows use known statuses.
import { repoFiles, read, withoutFences, report } from "./lib.mjs";

const DIR = "docs/06-design/";
const GENERATED = `${DIR}delivery/coverage.md`;
const AREAS = new Set(["WF", "AG", "VF", "CT", "CN", "DP", "TP", "UX", "PL", "AS", "DC", "RD"]);
const STATUSES = new Set(["TODO", "IN PROGRESS", "AUDIT", "DONE", "FAILED AUDIT", "ON HOLD"]);

// Valid IDs: F-WF-01, BP-1 to BP-1.2.3.4, DFD-0, DFD-1, DFD-2.3, SEQ-WF-01, T-WF-001, RQ-001, INC-1, D-01.
const VALID = /^(F-[A-Z]{2}-\d{2}|BP-\d{1,2}(\.\d{1,2}){0,3}|DFD-(0|1|2\.\d{1,2})|SEQ-[A-Z]{2}-\d{2}|T-[A-Z]{2}-\d{3}|RQ-\d{3}|INC-\d+|D-\d{2})$/;
// Anything that looks like one of our IDs, valid or not.
const LOOKS = /(?<![\w-])(?:F|SEQ|T)-[A-Za-z]+-\w+|(?<![\w-])BP-[\d.]*\d|(?<![\w-])DFD-[\d.]*\d|(?<![\w-])RQ-\w+|(?<![\w-])D-\d+\w*|(?<![\w-])INC-\w+/g;
const STRICT_REF = /^(RQ-\d{3}|INC-\d+|D-\d{2})$/;
const DECISION_HEADING = /^\s*#{2,6}\s+(D-\d{2})\b/;
// Requirements of one-person-business.md: each needs a task, and a task may only name one that exists.
const REQUIREMENT = /(?<![\w-])REQ-\d{2}(?![\w-])/g;
const SLICE_LABEL = /^INC-(1[ab]|4R)$/;

const area = (id) => (/^(F|SEQ|T)-([A-Z]{2})-/.exec(id) || [])[2];
const cells = (line) => line.trim().replace(/^\||\|$/g, "").split("|").map((c) => c.trim());
const isRule = (line) => /^\s*\|[\s:|-]+\|\s*$/.test(line);

export function checkDesign(files) {
  const errors = [];
  const warnings = [];
  const declared = new Map(); // id -> "file:line"
  const refs = []; // [id, where] from backlog Ref column (F-, BP-, DFD-, SEQ-, T-)
  const strictRefs = []; // [id, where] for RQ-, INC-, D-NN anywhere in docs
  const trdRqRefs = []; // [taskId, rqId, where] from T-RD rows' RQ or Ref column
  const coveredRqs = new Set();
  const requirements = new Map(); // REQ-NN -> where it is declared
  const requirementRefs = []; // [REQ-NN, where] from the Ref column of backlogs

  const declare = (id, where) => {
    if (declared.has(id)) errors.push(`${where} "${id}" already declared at ${declared.get(id)}`);
    else declared.set(id, where);
  };

  for (const { path: file, text } of files) {
    const lines = withoutFences(text).map((l) => l.replace(/`[^`]*`/g, ""));
    const backlog = file.endsWith("-backlog.md");
    const generated = file === GENERATED;
    let header = null;

    lines.forEach((line, i) => {
      const where = `${file}:${i + 1}`;

      for (const m of line.matchAll(LOOKS)) {
        const id = m[0].replace(/\.$/, "");
        if (SLICE_LABEL.test(id)) continue;
        if (!VALID.test(id)) errors.push(`${where} malformed ID "${id}"`);
        else if (area(id) && !AREAS.has(area(id))) errors.push(`${where} unknown area in "${id}"`);
        else if (STRICT_REF.test(id)) strictRefs.push([id, where]);
      }

      const dh = !generated && DECISION_HEADING.exec(line);
      if (dh) declare(dh[1], where);

      if (!/^\s*\|/.test(line)) { header = null; return; }
      if (isRule(line)) return;
      const row = cells(line);
      if (!header) { header = row.map((c) => c.toLowerCase()); return; }

      const first = row[0];
      if (!generated && VALID.test(first)) declare(first, where);
      if (/^REQ-\d{2}$/.test(first)) {
        if (requirements.has(first)) errors.push(`${where} "${first}" already declared at ${requirements.get(first)}`);
        else requirements.set(first, where);
      }

      if (!backlog) return;
      const s = header.indexOf("status");
      if (s < 0) return;
      if (!/^T-[A-Z]{2}-\d{3}$/.test(first)) errors.push(`${where} backlog row must start with a task ID (T-AREA-NNN)`);
      if (!STATUSES.has(row[s])) errors.push(`${where} status "${row[s]}" is not one of ${[...STATUSES].join(", ")}`);

      const r = header.indexOf("ref");
      if (r >= 0) {
        for (const m of (row[r] || "").matchAll(LOOKS)) {
          const id = m[0].replace(/\.$/, "");
          if (!SLICE_LABEL.test(id) && !STRICT_REF.test(id)) refs.push([id, where]);
        }
        for (const m of (row[r] || "").matchAll(REQUIREMENT)) requirementRefs.push([m[0], where]);
      }

      if (/^T-RD-\d{3}$/.test(first)) {
        const rqCol = header.indexOf("rq");
        const col = rqCol >= 0 ? rqCol : r;
        if (col >= 0) {
          for (const m of (row[col] || "").matchAll(/\bRQ-\d{3}\b/g)) {
            coveredRqs.add(m[0]);
            trdRqRefs.push([first, m[0], where]);
          }
        }
      }
    });
  }

  const trdMissing = new Set(trdRqRefs.filter(([, rq]) => !declared.has(rq)).map(([, rq, where]) => `${where}:${rq}`));
  for (const [taskId, rq, where] of trdRqRefs) {
    if (!declared.has(rq)) errors.push(`${where} ${taskId} references missing RQ "${rq}"`);
  }
  for (const [id, where] of strictRefs) {
    if (!declared.has(id) && !trdMissing.has(`${where}:${id}`)) {
      errors.push(`${where} reference to undefined ID "${id}"`);
    }
  }
  for (const [id, where] of refs) if (VALID.test(id) && !declared.has(id)) warnings.push(`${where} ref "${id}" is not declared yet`);
  for (const [id, where] of declared) {
    if (/^RQ-\d{3}$/.test(id) && !coveredRqs.has(id)) warnings.push(`${where} "${id}" has no T-RD task pointing to it`);
  }

  const asked = new Set(requirementRefs.map(([id]) => id));
  for (const [id, where] of requirementRefs) if (!requirements.has(id)) errors.push(`${where} names requirement "${id}", which does not exist`);
  for (const [id, where] of requirements) if (!asked.has(id)) errors.push(`${where} requirement "${id}" has no task`);

  return { declaredCount: declared.size, errors, warnings };
}

export function run() {
  const files = repoFiles()
    .filter((f) => f.startsWith(DIR) && f.endsWith(".md"))
    .map((path) => ({ path, text: read(path) }));
  if (!files.length) return report("check-design (no docs/06-design yet)", []);
  const { declaredCount, errors, warnings } = checkDesign(files);
  return report(`check-design (${declaredCount} IDs in ${files.length} files)`, errors, warnings);
}

if (import.meta.url === `file://${process.argv[1]}`) process.exit(run() ? 0 : 1);
