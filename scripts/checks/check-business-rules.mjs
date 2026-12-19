// Business rules: unique IDs, required parts, and test names that point at real rules.
import { read, repoFiles, report } from "./lib.mjs";

const RULES = "docs/01-business/business-rules.md";

export function run() {
  const errors = [];
  const warnings = [];
  const text = read(RULES);
  const sections = text.split(/^(?=### )/m).filter((s) => s.startsWith("### BR-"));
  const ids = new Set();
  for (const s of sections) {
    const head = s.split("\n")[0];
    const m = head.match(/^### (BR-\d{3}): \S/);
    if (!m) { errors.push(`${RULES}: bad heading "${head}" (want "### BR-NNN: title")`); continue; }
    if (ids.has(m[1])) errors.push(`${RULES}: ${m[1]} used twice`);
    ids.add(m[1]);
    for (const part of ["Rule", "Example", "Decided"]) {
      if (!new RegExp(`\\*\\*${part}:\\*\\*`).test(s)) errors.push(`${RULES}: ${m[1]} has no **${part}:**`);
    }
  }
  if (!ids.size) errors.push(`${RULES}: no rules found`);

  const tested = new Set();
  for (const f of repoFiles().filter((f) => /\.(test|spec)\.[cm]?[jt]s$|(^|\/)tests?\/.*\.py$/.test(f))) {
    for (const m of read(f).matchAll(/\b(BR-\d{3})\b/g)) {
      tested.add(m[1]);
      if (!ids.has(m[1])) errors.push(`${f}: names ${m[1]}, which is not in ${RULES}`);
    }
  }
  const untested = [...ids].filter((id) => !tested.has(id));
  if (untested.length) warnings.push(`${untested.length} of ${ids.size} rules have no test named after them yet (name a test "BR-001: ...")`);
  return report("check-business-rules", errors, warnings);
}

if (import.meta.url === `file://${process.argv[1]}`) process.exit(run() ? 0 : 1);
