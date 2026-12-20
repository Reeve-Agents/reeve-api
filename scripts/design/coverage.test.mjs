// Self-check for the coverage report on a tiny in-memory design pack.
// Run with: npm run design:coverage:test
import test from "node:test";
import assert from "node:assert/strict";
import { idsIn, kindOf, parseDesign, taskIndex, countKinds, incrementScope, render, stripDate } from "./coverage.mjs";

const D = "docs/06-design/";
const files = [
  {
    path: `${D}features/XX.md`,
    text: [
      "| ID | Name |", "|---|---|",
      "| F-AA-01 | First |", "| F-AA-02 | Second |",
      "| SEQ-AA-01 | Flow one |", "| SEQ-AA-02 | Flow two |",
    ].join("\n"),
  },
  {
    path: `${D}processes/processes.md`,
    text: [
      "| ID | Name |", "|---|---|",
      "| BP-1 | Top |", "| BP-1.1 | Second level |", "| BP-1.1.1 | Third level |", "| BP-1.1.1.1 | Fourth level |", "| BP-1.1.1.2 | Fourth level b |",
      "| DFD-0 | Context |",
    ].join("\n"),
  },
  {
    path: `${D}features/AA-backlog.md`,
    text: [
      "| ID | Element | Task | Done when | Ref | Owner | Status |", "|---|---|---|---|---|---|---|",
      "| T-AA-001 | F-AA-01 | Build | ok | SEQ-AA-01 | w | DONE |",
      "| T-AA-002 | BP-1.1.1.1 | Build | ok | | w | TODO |",
      "| T-AA-003 | F-AA-01 | More | ok | | w | TODO |",
    ].join("\n"),
  },
  {
    path: `${D}delivery-method.md`,
    text: [
      "| ID | Name | Goal for the owner | Scope | Exit criteria |", "|---|---|---|---|---|",
      "| INC-0 | Spikes | g | T-AA-003, F-ZZ-09 | e |",
      "| INC-1 | First | g | BP-1.1, F-AA-01 | e |",
    ].join("\n"),
  },
  {
    path: `${D}delivery/increments.md`,
    text: ["# Plan", "", "## INC-2: Later", "", "- **Owner example:** x", "- **Scope:** F-AA-02; BP-1.", "- **Size:** L"].join("\n"),
  },
  { path: `${D}notes.md`, text: "Open: [AWAITING DATA: x]\nAnd [AWAITING DECISION: y]\n`[AWAITING DATA: in code]`\n" },
  { path: `${D}rnd/README.md`, text: ["| ID | Question | Finding |", "|---|---|---|", "| RQ-001 | Why? | Because |", "| RQ-002 | How? | |"].join("\n") },
];

test("kindOf reads the level from the number of dot parts", () => {
  assert.equal(kindOf("BP-11"), "BP1");
  assert.equal(kindOf("BP-11.1"), "BP2");
  assert.equal(kindOf("BP-11.1.1"), "BP3");
  assert.equal(kindOf("BP-11.1.1.1"), "BP4");
  assert.equal(kindOf("F-WF-01"), "F");
  assert.equal(kindOf("DFD-2.3"), "DFD");
});

test("idsIn expands ranges and ignores look-alikes", () => {
  assert.deepEqual(idsIn("F-WF-01 to F-WF-03").sort(), ["F-WF-01", "F-WF-02", "F-WF-03"]);
  assert.deepEqual(idsIn("`BP-1.2`, XBP-3"), ["BP-1.2"]);
});

test("parseDesign counts declared elements, tasks and markers", () => {
  const data = parseDesign(files);
  assert.equal(data.declared.size, 10);
  assert.equal(data.tasks.size, 3);
  assert.equal(data.markers.data, 1, "inline code is ignored");
  assert.equal(data.markers.decision, 1);
  assert.equal(data.rq.rows, 2);
  assert.equal(data.rq.answered, 1);
  assert.deepEqual(data.increments.map((i) => i.id), ["INC-0", "INC-1", "INC-2"]);
});

test("coverage counts named IDs and counts DONE tasks", () => {
  const data = parseDesign(files);
  const rows = Object.fromEntries(countKinds(data, taskIndex(data), [...data.declared.keys()]).map((r) => [r.label, r]));
  assert.equal(rows["Features"].covered, 1);
  assert.equal(rows["Features"].declared, 2);
  assert.equal(rows["Features"].done, 1);
  assert.equal(rows["Business processes, level 4"].covered, 1);
  assert.equal(rows["Business processes, level 3"].covered, 0, "a task on level 4 does not cover level 3");
});

test("an increment brings the processes below a listed one and the sequence of a feature", () => {
  const data = parseDesign(files);
  const [inc0, inc1] = data.increments;
  const s1 = incrementScope(data, inc1);
  assert.deepEqual(s1.elements, ["BP-1.1", "BP-1.1.1", "BP-1.1.1.1", "BP-1.1.1.2", "F-AA-01", "SEQ-AA-01"]);
  const s0 = incrementScope(data, inc0);
  assert.deepEqual(s0.listedTasks, ["T-AA-003"]);
  assert.deepEqual(s0.unknown, ["F-ZZ-09"]);
});

test("a later increment is read from its heading and Scope bullet", () => {
  const data = parseDesign(files);
  const inc2 = data.increments.find((i) => i.id === "INC-2");
  assert.equal(inc2.name, "Later");
  assert.deepEqual(incrementScope(data, inc2).elements, ["BP-1", "BP-1.1", "BP-1.1.1", "BP-1.1.1.1", "BP-1.1.1.2", "F-AA-02", "SEQ-AA-02"]);
});

test("render is stable, has no em dash, and only the date line changes", () => {
  const data = parseDesign(files);
  const a = render(data, "2026-01-01");
  const b = render(data, "2026-02-02");
  assert.notEqual(a, b);
  assert.equal(stripDate(a), stripDate(b));
  assert.ok(!a.includes("\u2014"));
  assert.match(a, /Generated on 2026-01-01/);
});

test("a stub pack still renders", () => {
  const data = parseDesign([{ path: `${D}delivery/increments.md`, text: "# Stub\n" }]);
  assert.ok(render(data, "2026-01-01").includes("Coverage by kind"));
});

test("the report never declares an element itself (check-design would see a duplicate)", () => {
  const data = parseDesign(files);
  const again = parseDesign([{ path: `${D}delivery/coverage.md`, text: render(data, "2026-01-01") }]);
  assert.equal(again.declared.size, 0);
});

test("a process is covered when every process directly below it is covered", () => {
  const more = files.map((f) => f.path.endsWith("AA-backlog.md")
    ? { ...f, text: `${f.text}\n| T-AA-004 | BP-1.1.1.2 | Build | ok | | w | TODO |` }
    : f);
  const data = parseDesign(more);
  const rows = Object.fromEntries(countKinds(data, taskIndex(data), [...data.declared.keys()]).map((r) => [r.label, r]));
  assert.equal(rows["Business processes, level 4"].covered, 2);
  assert.equal(rows["Business processes, level 3"].covered, 1);
  assert.equal(rows["Business processes, level 2"].covered, 1);
  assert.equal(rows["Business processes, level 1"].covered, 1);
});
