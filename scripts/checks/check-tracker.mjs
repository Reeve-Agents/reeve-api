// Tracker: done items carry evidence, decisions carry a recommendation and a default.
import { read, report } from "./lib.mjs";

const TRACKER = "docs/status/tracker.md";

export function run() {
  const errors = [];
  const text = read(TRACKER);
  text.split("\n").forEach((line, i) => {
    if (/^\s*- \[x\]/i.test(line) && !/Evidence:/.test(line)) errors.push(`${TRACKER}:${i + 1} done item without "Evidence:"`);
  });
  const blocks = text.split(/(?=^DECISION #)/m).filter((b) => b.startsWith("DECISION #"));
  for (const b of blocks) {
    const name = b.split("\n")[0];
    const body = b.split(/^```/m)[0];
    if (!/^Recommendation:/m.test(body)) errors.push(`${TRACKER}: "${name}" has no Recommendation`);
    if (!/^If unanswered by \d{4}-\d{2}-\d{2}:/m.test(body)) errors.push(`${TRACKER}: "${name}" has no "If unanswered by <date>:" default`);
  }
  return report("check-tracker", errors);
}

if (import.meta.url === `file://${process.argv[1]}`) process.exit(run() ? 0 : 1);
