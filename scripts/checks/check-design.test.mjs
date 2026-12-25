// Self-check for check-design validation of RQ-, INC-, and D-NN IDs on tiny in-memory packs.
// Run with: npm run check:design:test
import test from "node:test";
import assert from "node:assert/strict";
import { checkDesign } from "./check-design.mjs";

const D = "docs/06-design/";

function baseFiles() {
  return [
    {
      path: `${D}delivery-method.md`,
      text: [
        "| ID | Name | Goal | Scope | Exit |",
        "|---|---|---|---|---|",
        "| INC-0 | Spikes | g | T-RD-001 | e |",
        "| INC-1 | First | g | | e |",
      ].join("\n"),
    },
    {
      path: `${D}delivery/coverage.md`,
      text: [
        "| Increment | Name |",
        "|---|---|",
        "| INC-0 | Spikes |",
        "| INC-1 | First |",
      ].join("\n"),
    },
    {
      path: `${D}rnd/README.md`,
      text: [
        "| ID | Question | Unblocks | Method | Spike task | Finding | Source |",
        "|---|---|---|---|---|---|---|",
        "| RQ-001 | Which device? | INC-0 | decision | T-RD-001 | | docs |",
      ].join("\n"),
    },
    {
      path: `${D}rnd/rnd-backlog.md`,
      text: [
        "| ID | Element | Task | Done when | Ref | Owner | Status |",
        "|---|---|---|---|---|---|---|",
        "| T-RD-001 | Devices | Ask Hans (D-01) | D-01 answered | RQ-001 | Hans | DONE |",
        "",
        "### D-01 (T-RD-001): Which device?",
        "- A: phone and laptop",
        "- See INC-1a backlog for details.",
        "- See INC-4R backlog for details.",
      ].join("\n"),
    },
  ];
}

test("valid RQ, INC, D-NN definitions and coverage summary pass cleanly", () => {
  const res = checkDesign(baseFiles());
  assert.deepEqual(res.errors, []);
  assert.deepEqual(res.warnings, []);
});

test("reports duplicate RQ, INC, and D-NN definitions", () => {
  const files = baseFiles();
  files[0].text += "\n| INC-1 | Duplicate | g | | e |";
  files[2].text += "\n| RQ-001 | Duplicate | INC-0 | spike | T-RD-001 | | docs |";
  files[3].text += "\n### D-01 (T-RD-001): Duplicate heading";
  const res = checkDesign(files);
  assert.equal(res.errors.length, 3);
  assert.match(res.errors[0], /"INC-1" already declared/);
  assert.match(res.errors[1], /"RQ-001" already declared/);
  assert.match(res.errors[2], /"D-01" already declared/);
});

test("reports undefined RQ, INC, and D-NN references", () => {
  const files = baseFiles();
  files.push({
    path: `${D}notes.md`,
    text: "Waiting on RQ-999, INC-99, and D-99.\n",
  });
  const res = checkDesign(files);
  assert.equal(res.errors.length, 3);
  assert.match(res.errors[0], /undefined ID "RQ-999"/);
  assert.match(res.errors[1], /undefined ID "INC-99"/);
  assert.match(res.errors[2], /undefined ID "D-99"/);
});

test("reports a T-RD row whose Ref or RQ column names a missing RQ", () => {
  const files = baseFiles();
  files[3].text = files[3].text.replace(
    "| T-RD-001 | Devices | Ask Hans (D-01) | D-01 answered | RQ-001 | Hans | DONE |",
    "| T-RD-001 | Devices | Ask Hans (D-01) | D-01 answered | RQ-001 | Hans | DONE |\n| T-RD-002 | Broken | Check | ok | RQ-404 | Worker 2 | TODO |"
  );
  files.push({
    path: `${D}rnd/alt-backlog.md`,
    text: [
      "| ID | RQ | Status |",
      "|---|---|---|",
      "| T-RD-003 | RQ-405 | TODO |",
    ].join("\n"),
  });
  const res = checkDesign(files);
  assert.equal(res.errors.length, 2);
  assert.match(res.errors[0], /T-RD-002 references missing RQ "RQ-404"/);
  assert.match(res.errors[1], /T-RD-003 references missing RQ "RQ-405"/);
});

test("warns when a declared RQ has no T-RD task pointing to it", () => {
  const files = baseFiles();
  files[2].text += "\n| RQ-002 | Orphan question? | INC-1 | spike | | | docs |";
  const res = checkDesign(files);
  assert.deepEqual(res.errors, []);
  assert.equal(res.warnings.length, 1);
  assert.match(res.warnings[0], /"RQ-002" has no T-RD task pointing to it/);
});

test("reports malformed RQ, INC, and D-NN IDs and checks references inside coverage.md", () => {
  const files = baseFiles();
  files[1].text += "\n| INC-9 | Ghost |";
  files.push({
    path: `${D}bad.md`,
    text: "Bad shapes: RQ-12, D-9, INC-foo.\n",
  });
  const res = checkDesign(files);
  assert.equal(res.errors.length, 4);
  assert.match(res.errors[0], /malformed ID "RQ-12"/);
  assert.match(res.errors[1], /malformed ID "D-9"/);
  assert.match(res.errors[2], /malformed ID "INC-foo"/);
  assert.match(res.errors[3], /undefined ID "INC-9"/);
});

test("every requirement needs a task, and a task names only requirements that exist", () => {
  const pack = (refs) => {
    const files = baseFiles();
    files.push({
      path: `${D}one-person-business.md`,
      text: "| ID | The owner gets |\n|---|---|\n| REQ-01 | A list |\n| REQ-02 | A text |\n",
    });
    files.push({
      path: `${D}delivery/INC-1-backlog.md`,
      text: `| ID | Element | Ref | Status |\n|---|---|---|---|\n| T-DP-001 | F-DP-01 | ${refs} | TODO |\n`,
    });
    return checkDesign(files).errors;
  };
  assert.deepEqual(pack("REQ-01, REQ-02"), []);
  assert.deepEqual(pack("REQ-01").map((e) => e.replace(/^\S+ /, "")), ['requirement "REQ-02" has no task']);
  assert.deepEqual(pack("REQ-01, REQ-02, REQ-03").map((e) => e.replace(/^\S+ /, "")), ['names requirement "REQ-03", which does not exist']);
});
