// Every env name the code reads is listed (without a value) in .env.example.
import { read, repoFiles, report } from "./lib.mjs";

const IGNORE = new Set(["HOME", "PATH", "NODE_ENV", "CI", "TZ", "TELEGRAM_SEND_MESSAGE"]);
const isTest = (f) => /\.(test|spec)\.[cm]?[jt]s$|(^|\/)(test|tests|__tests__)\//.test(f);

export function run() {
  const errors = [];
  const listed = new Set([...read(".env.example").matchAll(/^#?\s*([A-Z][A-Z0-9_]+)=/gm)].map((m) => m[1]));
  const used = new Map();
  for (const f of repoFiles()) {
    if (isTest(f) || !/^(apps|packages|runtime)\//.test(f)) continue;
    let re;
    if (/\.[cm]?[jt]s$/.test(f)) re = /\b(?:process\.env|env)(?:\.([A-Z][A-Z0-9_]+)|\[["']([A-Z][A-Z0-9_]+)["']\])/g;
    else if (f.endsWith(".py")) re = /os\.environ(?:\.get\(|\[)["']([A-Z][A-Z0-9_]+)["']|()os\.getenv\(["']([A-Z][A-Z0-9_]+)["']/g;
    else continue;
    for (const m of read(f).matchAll(re)) {
      const name = m[1] ?? m[2] ?? m[3];
      if (name && !IGNORE.has(name) && !used.has(name)) used.set(name, f);
    }
  }
  for (const [name, f] of used) if (!listed.has(name)) errors.push(`${name} (read in ${f}) is missing from .env.example`);
  return report("check-env", errors);
}

if (import.meta.url === `file://${process.argv[1]}`) process.exit(run() ? 0 : 1);
