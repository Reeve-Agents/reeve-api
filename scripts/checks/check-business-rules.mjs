// Business rules: unique IDs, required parts, and every rule traceable to a test (or an honest marker).
//
// Convention: a test is named after the rules it proves, at the start of its title:
//   it("BR-001, BR-003: climbs only on clean receipts ...", ...)
// The **Tests:** line of each rule lists those test files in backticks. Instead of a file, it may carry:
//   [UNCOVERED: reason]   no test yet, said out loud (an error if a test does name the rule)
//   [NOT BUILT: reason]   the rule describes something that is not in the code yet
//   [OTHER REPO: name]    the proof lives in another repo, which this check cannot read
import { exists, read, repoFiles, report } from "./lib.mjs";

const RULES = "docs/01-business/business-rules.md";
const TEST_FILE = /\.(test|spec)\.[cm]?[jt]s$|(^|\/)tests?\/.*\.py$/;
const PY_TEST = /(^|\/)tests?\/.*\.py$/;
// A title string that starts with one or more rule IDs followed by a colon.
const TITLE = /["'`]((?:BR-\d{3})(?:,\s*BR-\d{3})*):/g;
const MARKER = /\[(UNCOVERED|NOT BUILT|OTHER REPO)\s*:\s*([^\]]+)\]/g;

export function run() {
  const errors = [];
  const warnings = [];
  const info = [];
  const text = read(RULES);
  const sections = text.split(/^(?=### )/m).filter((s) => s.startsWith("### BR-"));
  const rules = new Map();
  for (const s of sections) {
    const head = s.split("\n")[0];
    const m = head.match(/^### (BR-\d{3}): \S/);
    if (!m) { errors.push(`${RULES}: bad heading "${head}" (want "### BR-NNN: title")`); continue; }
    if (rules.has(m[1])) errors.push(`${RULES}: ${m[1]} used twice`);
    rules.set(m[1], s);
    for (const part of ["Rule", "Example", "Decided", "Tests"]) {
      if (!new RegExp(`\\*\\*${part}:\\*\\*`).test(s)) errors.push(`${RULES}: ${m[1]} has no **${part}:**`);
    }
  }
  if (!rules.size) errors.push(`${RULES}: no rules found`);

  // Which test files name which rule at the start of a test title.
  const named = new Map([...rules.keys()].map((id) => [id, new Set()]));
  for (const f of repoFiles().filter((f) => TEST_FILE.test(f))) {
    const body = read(f);
    for (const m of body.matchAll(/\b(BR-\d{3})\b/g)) {
      if (!rules.has(m[1])) errors.push(`${f}: names ${m[1]}, which is not in ${RULES}`);
    }
    const ids = PY_TEST.test(f)
      ? [...body.matchAll(/\b(BR-\d{3})\b/g)].map((m) => m[1])
      : [...body.matchAll(TITLE)].flatMap((m) => m[1].split(/,\s*/));
    for (const id of ids) named.get(id)?.add(f);
  }

  const counts = { covered: 0, uncovered: 0, notBuilt: 0, otherRepo: 0 };
  for (const [id, s] of rules) {
    const line = (s.match(/\*\*Tests:\*\*([\s\S]*?)(?=\n\*\*[A-Z][A-Za-z ]*:\*\*|\n### |$)/) ?? [])[1] ?? "";
    const markers = [...line.matchAll(MARKER)].map((m) => ({ kind: m[1], why: m[2].trim() }));
    const listed = [...line.matchAll(/`([^`\s]+\/[^`\s]+)`/g)].map((m) => m[1]);
    const files = named.get(id) ?? new Set();
    const has = (kind) => markers.some((m) => m.kind === kind);

    for (const p of listed) {
      if (!exists(p)) errors.push(`${RULES}: ${id} lists ${p}, which does not exist`);
      else if (!files.has(p)) errors.push(`${RULES}: ${id} lists ${p}, but no test title there starts with ${id}`);
    }
    for (const f of files) if (!listed.includes(f)) errors.push(`${RULES}: ${id} is proved in ${f}, which its **Tests:** line does not list`);

    if (files.size) {
      counts.covered++;
      if (has("UNCOVERED")) errors.push(`${RULES}: ${id} is marked [UNCOVERED] but ${[...files][0]} has a test named after it`);
      if (has("NOT BUILT")) errors.push(`${RULES}: ${id} is marked [NOT BUILT] but ${[...files][0]} has a test named after it`);
    } else if (has("UNCOVERED")) {
      counts.uncovered++;
      info.push(`${id} uncovered: ${markers.find((m) => m.kind === "UNCOVERED").why}`);
    } else if (has("NOT BUILT")) {
      counts.notBuilt++;
      info.push(`${id} not built: ${markers.find((m) => m.kind === "NOT BUILT").why}`);
    } else if (!has("OTHER REPO")) {
      errors.push(`${RULES}: ${id} has no test named after it and no [UNCOVERED]/[NOT BUILT]/[OTHER REPO] marker`);
    }
    if (!files.size && has("OTHER REPO")) {
      counts.otherRepo++;
      info.push(`${id} proved in another repo: ${markers.find((m) => m.kind === "OTHER REPO").why}`);
    } else if (files.size && has("OTHER REPO")) {
      info.push(`${id} also proved in another repo: ${markers.find((m) => m.kind === "OTHER REPO").why}`);
    }
  }
  for (const i of info) console.log(`  info  ${i}`);
  if (rules.size) console.log(`  info  ${rules.size} rules: ${counts.covered} with a test here, ${counts.otherRepo} proved in another repo, ${counts.uncovered} uncovered, ${counts.notBuilt} not built`);
  return report("check-business-rules", errors, warnings);
}

if (import.meta.url === `file://${process.argv[1]}`) process.exit(run() ? 0 : 1);
