// Self-check of merge-pr.sh. Run with: npm run check:merge:test
// A repository of its own in a temporary folder; `gh`, the Rust queue and vitest are small stand-ins that
// write down how they were called. Nothing leaves this computer and nothing of the real project is used.
import { describe, test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readlinkSync, realpathSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const script = join(dirname(fileURLToPath(import.meta.url)), "merge-pr.sh");

// `gh` answers from files in $STUB. A merge is really made, so that main moves.
const GH = `#!/bin/sh
echo "gh $*" >> "$STUB/calls"
case "$*" in
  *statusCheckRollup*) n=$(($(cat "$STUB/looks" 2>/dev/null || echo 0) + 1)); echo $n > "$STUB/looks"
    c=$(sed -n "$n"p "$STUB/check"); echo "$(cat "$STUB/state") $(git -C "$ORIGIN" rev-parse refs/pull/7/head) \${c:-$(tail -1 "$STUB/check")}" ;;
  "pr view"*title*) echo "feat: seven" ;;
  "pr merge"*) want=$(echo "$*" | sed 's/.*--match-head-commit \\([0-9a-f]*\\).*/\\1/')
    [ "$want" = "$(git -C "$ORIGIN" rev-parse refs/pull/7/head)" ] || exit 1
    t=$(git -C "$ORIGIN" merge-tree --write-tree main "$want") || exit 1
    c=$(git -C "$ORIGIN" commit-tree "$t" -p main -m squashed) && git -C "$ORIGIN" update-ref refs/heads/main "$c" ;;
  "pr view"*mergeCommit*) git -C "$ORIGIN" rev-parse main ;;
  "run list"*) echo 99 ;;
  "run view"*) cat "$STUB/run" ;;
esac
`;
// "compiles" when a.rs and b.rs agree. $STUB/during runs once while it does.
const QUEUE = `#!/bin/sh
echo "queue $*" >> "$STUB/calls"
[ -f "$STUB/during" ] && { sh "$STUB/during"; rm "$STUB/during"; }
cmp -s crates/a.rs crates/b.rs || { echo "error[E0063]: missing field"; exit 101; }
`;
const VITEST = `#!/bin/sh
echo "vitest $*" >> "$STUB/calls"
grep -q broken apps/owner/app/x.js && { echo " FAIL x.test"; exit 1; }
exit 0
`;

const LOCK = (version) => `${JSON.stringify({ packages: {
  "": { name: "x" }, "node_modules/vitest": { version }, "node_modules/@reeve/a": { resolved: "packages/a", link: true },
  "node_modules/only-linux": { version: "1.0.0", optional: true } } })}\n`;

function setUp({ state = "OPEN false main MERGEABLE", check = "SUCCESS", run = "success|success|" } = {}) {
  const at = realpathSync(mkdtempSync(join(tmpdir(), "merge-pr-")));
  const origin = join(at, "origin.git");
  const repo = join(at, "repo");
  const stub = join(at, "stub");
  const env = { ...process.env, PATH: `${join(at, "bin")}:${process.env.PATH}`, HOME: at, STUB: stub, ORIGIN: origin, REEVE_MERGE_POLL: "0",
    GIT_CONFIG_GLOBAL: "/dev/null", GIT_AUTHOR_NAME: "t", GIT_AUTHOR_EMAIL: "t@localhost", GIT_COMMITTER_NAME: "t", GIT_COMMITTER_EMAIL: "t@localhost" };
  for (const d of ["bin", "stub", ".cargo", "repo/scripts/dev", "repo/crates", "repo/apps/owner/app", "repo/node_modules/.bin"]) mkdirSync(join(at, d), { recursive: true });
  const git = (...a) => execFileSync("git", ["-C", repo, ...a], { env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  const put = (file, text) => { writeFileSync(join(repo, file), text); };
  const program = (file, text) => { writeFileSync(file, text); chmodSync(file, 0o755); };
  program(join(at, "bin/gh"), GH);
  program(join(repo, "scripts/dev/rust-queue.sh"), QUEUE);
  program(join(repo, "node_modules/.bin/vitest"), VITEST);
  program(join(repo, "scripts/dev/merge-pr.sh"), readFileSync(script, "utf8"));
  put(".gitignore", "node_modules/\n"); put("package-lock.json", LOCK("4.1.0")); put("node_modules/.package-lock.json", LOCK("4.1.0"));
  put("crates/a.rs", "one\n"); put("crates/b.rs", "one\n"); put("apps/owner/app/x.js", "fine\n"); put("note.md", "a\n");
  execFileSync("git", ["init", "-q", "--bare", "-b", "main", origin], { env });
  git("init", "-q", "-b", "main"); git("remote", "add", "origin", origin);
  const commit = (files, say = "x") => { for (const [f, t] of Object.entries(files)) put(f, t); git("add", "-A"); git("commit", "-qm", say); };
  commit({}, "first"); git("push", "-q", "origin", "main");
  const w = (name, text) => writeFileSync(join(stub, name), text);
  w("state", state); w("check", `${check}\n`); w("run", `${run}\n`); w("calls", "");
  return {
    at, w, git,
    /** The PR: a commit on top of the first main. */
    pr(files) { git("checkout", "-qB", "pr", "main"); commit(files); git("push", "-qf", "origin", "pr:refs/pull/7/head"); git("checkout", "-q", "main"); },
    /** Somebody else's work lands on main. */
    main(files) { git("checkout", "-q", "main"); commit(files); git("push", "-q", "origin", "main"); },
    start() {
      const p = spawn("sh", [join(repo, "scripts/dev/merge-pr.sh"), "7"], { env, cwd: repo });
      let said = ""; p.stdout.on("data", (d) => (said += d)); p.stderr.on("data", (d) => (said += d));
      return new Promise((done) => p.on("close", (code) => done({ code, said })));
    },
    calls: () => readFileSync(join(stub, "calls"), "utf8"),
    onMain: (file) => execFileSync("git", ["-C", origin, "show", `main:${file}`], { env, encoding: "utf8" }),
    end: () => rmSync(at, { recursive: true, force: true }),
  };
}

const count = (text, what) => text.split(what).length - 1;
const cases = (name, body) => test(name, async (t) => body((o) => { const r = setUp(o); t.after(r.end); return r; }));

// Each case has a folder of its own, so they can go side by side.
describe("merge-pr.sh", { concurrency: 4 }, () => {
cases("waits for green, and merges at once when main has not moved", async (make) => {
  const r = make({ check: "none\nrunning\nSUCCESS" });
  r.pr({ "crates/a.rs": "two\n", "crates/b.rs": "two\n" });
  const { code, said } = await r.start();
  assert.equal(code, 0, said);
  assert.match(said, /waiting for "check"/);
  assert.match(said, /main is fine/);
  assert.equal(r.onMain("crates/a.rs"), "two\n");
  assert.equal(count(r.calls(), "queue"), 0, "GitHub compiled exactly this");
});

cases("green alone and red together is not merged, and the line says why", async (make) => {
  const r = make();
  r.pr({ "crates/a.rs": "two\n", "crates/b.rs": "two\n" });
  r.main({ "crates/c.rs": "new\n" });
  assert.equal((await r.start()).code, 0, "main moved and it still fits");
  const s = make();
  // The PR changes the type, main got something that uses the old one.
  s.pr({ "crates/a.rs": "two\n" });
  s.main({ "crates/c.rs": "new\n" });
  const { code, said } = await s.start();
  assert.equal(code, 1);
  assert.match(said, /#7: not merged: does not compile with main [0-9a-f]+: error\[E0063\]: missing field/);
  assert.equal(count(s.calls(), "gh pr merge"), 0);
  assert.equal(s.onMain("crates/a.rs"), "one\n");
});

cases("main moves while it compiles: once more, with the new main", async (make) => {
  const r = make();
  r.pr({ "crates/a.rs": "two\n", "crates/b.rs": "two\n" });
  r.main({ "crates/c.rs": "new\n" });
  // Meanwhile one more thing lands.
  r.git("checkout", "-qb", "late"); writeFileSync(join(r.at, "repo/crates/d.rs"), "d\n"); r.git("add", "-A"); r.git("commit", "-qm", "late");
  r.git("checkout", "-q", "main");
  r.w("during", `git -C "${r.at}/repo" push -q origin late:main\n`);
  const { code, said } = await r.start();
  assert.equal(code, 0, said);
  assert.equal(count(r.calls(), "queue"), 2, said);
  assert.equal(r.onMain("crates/d.rs"), "d\n");
  assert.equal(r.onMain("crates/a.rs"), "two\n");
});

cases("a new commit while it compiles is not merged on the green of the one before", async (make) => {
  const r = make({ check: "SUCCESS\nSUCCESS\nrunning" });
  r.pr({ "crates/a.rs": "two\n", "crates/b.rs": "two\n" });
  r.main({ "crates/c.rs": "new\n" });
  const { code, said } = await r.start();
  assert.equal(code, 1);
  assert.match(said, /newer commit without a green/);
  assert.equal(count(r.calls(), "gh pr merge"), 0);
});

cases("the screens are tested when they changed, and a red one stops it", async (make) => {
  const r = make();
  r.pr({ "apps/owner/app/x.js": "better\n" });
  r.main({ "note.md": "b\n" });
  assert.equal((await r.start()).code, 0);
  assert.equal(count(r.calls(), "vitest run apps/owner"), 1);
  assert.equal(count(r.calls(), "queue"), 0, "no Rust was touched");
  const s = make();
  s.pr({ "note.md": "c\n" });
  s.main({ "apps/owner/app/x.js": "broken\n" });
  const { code, said } = await s.start();
  assert.equal(code, 1);
  assert.match(said, /not merged: the screens fail with main .*FAIL x\.test/);
});

cases("the packages come from any worktree that has those of the lock, and from no other", async (make) => {
  const screens = (r) => { r.pr({ "apps/owner/app/x.js": "better\n" }); r.main({ "note.md": "b\n" }); };
  // Mine has none: the one of somebody else is taken, and stays as it is.
  const r = make();
  screens(r);
  r.git("worktree", "add", "-q", "--detach", join(r.at, "other"));
  renameSync(join(r.at, "repo/node_modules"), join(r.at, "other/node_modules"));
  const took = await r.start();
  assert.equal(took.code, 0, took.said);
  assert.equal(count(r.calls(), "vitest run apps/owner"), 1);
  assert.equal(readlinkSync(join(r.at, "wt-merge/node_modules")), join(r.at, "other/node_modules"));
  // An older package than the lock says is not taken, and neither is a missing one.
  for (const installed of [LOCK("4.0.9"), JSON.stringify({ packages: {} })]) {
    const s = make();
    screens(s);
    writeFileSync(join(s.at, "repo/node_modules/.package-lock.json"), installed);
    const { code, said } = await s.start();
    assert.equal(code, 1);
    assert.match(said, /no worktree has the packages of its package-lock\.json/);
    assert.equal(count(s.calls(), "gh pr merge"), 0);
  }
});

cases("only words changed: nothing is compiled", async (make) => {
  const r = make();
  r.pr({ "pr.md": "p\n" });
  r.main({ "note.md": "b\n" });
  assert.equal((await r.start()).code, 0);
  assert.equal(count(r.calls(), "queue") + count(r.calls(), "vitest"), 0);
  assert.ok(!existsSync(join(r.at, "wt-merge")));
});

cases("what cannot be merged is refused in one line and never waits", async (make) => {
  for (const [with_, why] of [
    [{ check: "FAILURE" }, /ended with FAILURE/],
    [{ state: "MERGED false main MERGEABLE" }, /it is MERGED/],
    [{ state: "OPEN true main MERGEABLE" }, /a draft/],
    [{ state: "OPEN false other MERGEABLE" }, /goes to other/],
    [{ state: "OPEN false main CONFLICTING", check: "none" }, /conflict with main/],
  ]) {
    const r = make(with_);
    r.pr({ "note.md": "p\n" });
    const { code, said } = await r.start();
    assert.equal(code, 1);
    assert.match(said, why);
    assert.equal(said.trim().split("\n").length, 1, said);
    assert.equal(count(r.calls(), "gh pr merge"), 0);
  }
  // GitHub does not know of the conflict yet.
  const r = make();
  r.pr({ "note.md": "p\n" });
  r.main({ "note.md": "q\n" });
  const { code, said } = await r.start();
  assert.equal(code, 1);
  assert.match(said, /conflict with main/);
});

cases("a red main after the merge is said", async (make) => {
  const r = make({ run: "failure||Run npm run check" });
  r.pr({ "note.md": "p\n" });
  const { code, said } = await r.start();
  assert.equal(code, 3);
  assert.match(said, /MAIN IS RED since this merge: "Run npm run check" failed, run 99/);
});

cases("two merges at the same moment go one after the other", async (make) => {
  if (process.platform !== "darwin") return;
  const r = make();
  r.pr({ "crates/a.rs": "two\n", "crates/b.rs": "two\n" });
  r.main({ "crates/c.rs": "new\n" });
  const order = join(r.at, "order");
  r.w("during", `echo in >> ${order}; sleep 1; echo out >> ${order}\n`);
  const first = r.start();
  for (let n = 0; !existsSync(order); n += 1) {
    assert.ok(n < 500, "the first one never compiled");
    await new Promise((go) => setTimeout(go, 20));
  }
  const second = await r.start();
  await first;
  assert.match(second.said, /another merge is on its way/);
  assert.equal(readFileSync(order, "utf8"), "in\nout\n");
});
});
