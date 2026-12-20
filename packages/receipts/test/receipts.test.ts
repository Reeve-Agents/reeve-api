import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { anchorLeaves, buildReceipt, canonicalJson, Ledger, merkleProof, merkleRoot, sha256, verifyProof } from "../src/index";

describe("canonicalJson", () => {
  it("is independent of key order", () => {
    expect(canonicalJson({ b: 1, a: { d: 2, c: 3 } })).toBe(canonicalJson({ a: { c: 3, d: 2 }, b: 1 }));
  });
});

describe("merkle", () => {
  const leaves = ["a", "b", "c", "d", "e"].map((x) => sha256(x));

  it("BR-016: produces a proof that verifies for every leaf", () => {
    const root = merkleRoot(leaves);
    leaves.forEach((leaf, i) => expect(verifyProof(leaf, merkleProof(leaves, i), root)).toBe(true));
  });

  it("BR-016: rejects a tampered leaf", () => {
    const root = merkleRoot(leaves);
    expect(verifyProof(sha256("x"), merkleProof(leaves, 0), root)).toBe(false);
  });
});

describe("receipt", () => {
  it("changes when the code changes", () => {
    const base = { runId: "r1", rulebook: { a: 1 }, data: {}, results: {}, verdict: "pass" as const, now: new Date(0) };
    const r1 = buildReceipt({ ...base, code: { "rules.py": "X = 1" } });
    const r2 = buildReceipt({ ...base, code: { "rules.py": "X = 2" } });
    expect(r1.code_hash).not.toBe(r2.code_hash);
    expect(r1.receipt_hash).not.toBe(r2.receipt_hash);
  });
});

describe("ledger", () => {
  it("BR-016: detects a rewritten entry", () => {
    const path = join(mkdtempSync(join(tmpdir(), "reeve-ledger-")), "ledger.jsonl");
    const ledger = new Ledger(path);
    ledger.append({ kind: "receipt", at: "t0", receipt_hash: "aa", run_id: "r1", verdict: "pass" });
    ledger.append({ kind: "receipt", at: "t1", receipt_hash: "bb", run_id: "r2", verdict: "fail" });
    expect(ledger.verify()).toBeNull();

    const lines = readFileSync(path, "utf8").trim().split("\n");
    const first = JSON.parse(lines[0]!);
    first.verdict = "pass-but-edited";
    lines[0] = JSON.stringify(first);
    writeFileSync(path, lines.join("\n") + "\n");
    expect(ledger.verify()).toBe(0);
  });

  it("records every lifecycle event, verifies, and keeps lifecycle entries out of the anchor leaves", () => {
    const path = join(mkdtempSync(join(tmpdir(), "reeve-ledger-")), "ledger.jsonl");
    const ledger = new Ledger(path);
    const at = "2026-12-01T09:00:00.000Z";
    ledger.append({ kind: "lifecycle", at, run_id: "r1", event: "schedule_started" });
    ledger.append({ kind: "lifecycle", at, run_id: "r1", event: "schedule_skipped", operation_id: "op-1", reason: "quiet_hours" });
    ledger.append({ kind: "lifecycle", at, run_id: "r1", event: "validator_passed", operation_id: "op-2", receipt_hash: "aa" });
    ledger.append({ kind: "lifecycle", at, run_id: "r1", event: "validator_failed", operation_id: "op-3", reason: "amount_mismatch" });
    ledger.append({ kind: "lifecycle", at, run_id: "r1", event: "outbox_staged", operation_id: "op-2", receipt_hash: "aa" });
    ledger.append({ kind: "lifecycle", at, run_id: "r1", event: "outbox_undone", operation_id: "op-2", reason: "duplicate" });
    ledger.append({ kind: "receipt", at, receipt_hash: "bb", run_id: "r1", verdict: "pass" });
    expect(ledger.entries().map((e) => (e.kind === "lifecycle" ? e.event : e.kind))).toEqual([
      "schedule_started",
      "schedule_skipped",
      "validator_passed",
      "validator_failed",
      "outbox_staged",
      "outbox_undone",
      "receipt",
    ]);
    expect(ledger.verify()).toBeNull();
    expect(anchorLeaves(ledger.entries())).toEqual(["bb"]);
  });

  it("detects an edited lifecycle entry", () => {
    const path = join(mkdtempSync(join(tmpdir(), "reeve-ledger-")), "ledger.jsonl");
    const ledger = new Ledger(path);
    ledger.append({ kind: "lifecycle", at: "t0", run_id: "r1", event: "schedule_started" });
    ledger.append({ kind: "lifecycle", at: "t1", run_id: "r1", event: "validator_failed", reason: "amount_mismatch" });
    const lines = readFileSync(path, "utf8").trim().split("\n");
    const second = JSON.parse(lines[1]!);
    second.event = "validator_passed";
    lines[1] = JSON.stringify(second);
    writeFileSync(path, lines.join("\n") + "\n");
    expect(ledger.verify()).toBe(1);
  });
});
