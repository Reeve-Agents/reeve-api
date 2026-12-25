// Self-check for when check-cards builds the program. Run with: npm run check:cards:test
import test from "node:test";
import assert from "node:assert/strict";
import { mustBuild, run } from "./check-cards.mjs";

const mac = { platform: "darwin", env: {} };

test("on a Mac nothing changed under the crates: no build", () => {
  assert.equal(mustBuild({ ...mac, changed: [] }), false);
});

test("on a Mac a changed file under the crates, committed or not: build", () => {
  assert.equal(mustBuild({ ...mac, changed: ["crates/reeve-connectors/src/cards/check.rs"] }), true);
  assert.equal(mustBuild({ ...mac, changed: ["crates/reeve-receipts/src/canonical.rs"] }), true);
});

test("on a Mac, when the change cannot be found out: build", () => {
  assert.equal(mustBuild({ ...mac, changed: null }), true);
});

test("on GitHub it always builds, also when nothing changed", () => {
  assert.equal(mustBuild({ platform: "linux", env: { GITHUB_ACTIONS: "true" }, changed: [] }), true);
  assert.equal(mustBuild({ platform: "darwin", env: { CI: "true" }, changed: [] }), true);
  assert.equal(mustBuild({ platform: "linux", env: {}, changed: [] }), true);
});

test("run: a Mac with nothing changed says so and passes without building", () => {
  const lines = [];
  const log = console.log;
  console.log = (...a) => lines.push(a.join(" "));
  try {
    assert.equal(run({ ...mac, changed: [] }), true);
  } finally {
    console.log = log;
  }
  assert.match(lines.join("\n"), /ok\s+check-cards \(nothing changed, GitHub checks it\)/);
});

test("run: a Mac with a change under the crates builds and judges the cards", () => {
  assert.equal(run({ ...mac, changed: ["crates/reeve-connectors/src/lib.rs"] }), true);
});

test("run: on GitHub it builds also when nothing changed", () => {
  assert.equal(run({ platform: "linux", env: { GITHUB_ACTIONS: "true" }, changed: [] }), true);
});
