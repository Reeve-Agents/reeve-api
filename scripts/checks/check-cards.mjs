// The cards of the places (T-CN-755): every card is good and is as it was accepted in
// `crates/reeve-connectors/cards/accepted.json`. This file has no rules of its own: the Rust code
// decides (`crates/reeve-connectors/src/cards/`), and this only builds and runs it. The age of the
// terms is a line of information here and never a failure: Reeve judges it by its own clock.
import { execFileSync, spawnSync } from "node:child_process";
import { isAbsolute, join } from "node:path";
import { root, report } from "./lib.mjs";

const CARDS = "crates/reeve-connectors/cards";
/** What the check of the cards is made of: a change here is the only reason to build it again. */
export const WATCHED = ["crates/reeve-connectors", "crates/reeve-receipts", "crates/reeve-control/src/book", "crates/reeve-control/examples"];

/**
 * Whether the program has to be built now. On GitHub (and on a computer that is not a Mac) always. On a
 * Mac only when something under the watched folders differs from `origin/main`, committed or not, new
 * files too; `changed` is that list, or `null` when it could not be found out, which builds.
 */
export function mustBuild({ platform, env, changed }) {
  if (env.CI || env.GITHUB_ACTIONS) return true;
  if (platform !== "darwin") return true;
  return changed === null || changed.length > 0;
}

/** The files under the watched folders that differ from where this branch left `origin/main`. */
export function changedFiles() {
  const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
  try {
    const base = git("merge-base", "origin/main", "HEAD").trim();
    const differ = git("diff", "--name-only", base, "--", ...WATCHED);
    const fresh = git("ls-files", "-o", "--exclude-standard", "--", ...WATCHED);
    return `${differ}\n${fresh}`.split("\n").filter(Boolean);
  } catch {
    return null;
  }
}

export function run(now = { platform: process.platform, env: process.env, changed: undefined }) {
  const errors = [];
  const warnings = [];
  const changed = now.changed === undefined && now.platform === "darwin" && !now.env.CI ? changedFiles() : now.changed ?? null;
  if (!mustBuild({ ...now, changed })) return report("check-cards (nothing changed, GitHub checks it)", errors, warnings);
  // Through the queue of this Mac: one Rust build at a time. On other computers it is plain cargo.
  const build = spawnSync(
    "sh",
    ["scripts/dev/rust-queue.sh", "build", "--locked", "-q", "-p", "reeve-control", "--example", "check_cards"],
    { cwd: root, encoding: "utf8" },
  );
  if (build.status !== 0) {
    const why = `${build.stderr ?? ""}${build.error ?? ""}`.trim().split("\n").slice(-6).join("\n    ");
    errors.push(`the check of the cards did not build:\n    ${why}`);
    return report("check-cards", errors, warnings);
  }
  const target = process.env.CARGO_TARGET_DIR ?? "target";
  const program = join(isAbsolute(target) ? target : join(root, target), "debug", "examples", "check_cards");
  const out = spawnSync(program, ["check", join(root, CARDS)], { cwd: root, encoding: "utf8" });
  if (out.error) {
    errors.push(`the check of the cards did not run: ${out.error.message}`);
    return report("check-cards", errors, warnings);
  }
  for (const line of (out.stdout ?? "").split("\n")) {
    if (line.startsWith("FAIL")) errors.push(line.slice(4).trim());
    else if (line.startsWith("info")) warnings.push(line.slice(4).trim());
  }
  if (out.status !== 0 && errors.length === 0) {
    errors.push(`the check of the cards stopped with ${out.status}: ${(out.stderr ?? "").trim()}`);
  }
  return report("check-cards", errors, warnings);
}

if (import.meta.url === `file://${process.argv[1]}`) process.exit(run() ? 0 : 1);
