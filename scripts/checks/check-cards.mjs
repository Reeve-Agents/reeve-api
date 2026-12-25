// The cards of the places (T-CN-755): every card is good and is as it was accepted in
// `crates/reeve-connectors/cards/accepted.json`. This file has no rules of its own: the Rust code
// decides (`crates/reeve-connectors/src/cards/`), and this only builds and runs it. The age of the
// terms is a line of information here and never a failure: Reeve judges it by its own clock.
import { spawnSync } from "node:child_process";
import { isAbsolute, join } from "node:path";
import { root, report } from "./lib.mjs";

const CARDS = "crates/reeve-connectors/cards";

export function run() {
  const errors = [];
  const warnings = [];
  // Through the queue of this Mac: one Rust build at a time. On other computers it is plain cargo.
  const build = spawnSync(
    "sh",
    ["scripts/dev/rust-queue.sh", "build", "--locked", "-q", "-p", "reeve-connectors", "--example", "check_cards"],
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
