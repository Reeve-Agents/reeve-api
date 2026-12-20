// T-VF-811 / T-VF-814: audit receipts and owner decisions written by Rust (crates/reeve-verify/tests/ledger_bridge.rs).
// The TypeScript verifier checks the same file, and rebuilding every entry from its body gives the same bytes.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import {
  Ledger,
  type LedgerBackend,
  type LedgerBody,
  type LedgerEntry,
} from "../src/index";

const file = join(
  __dirname,
  "../../../docs/06-design/rnd/fixtures/receipt-owner-decisions.jsonl",
);
const raw = readFileSync(file, "utf8");
const entries = raw
  .split("\n")
  .filter(Boolean)
  .map((l) => JSON.parse(l) as LedgerEntry);

const memory = (list: LedgerEntry[]): Ledger => {
  const backend: LedgerBackend = {
    entries: () => list,
    write: (e) => void list.push(e),
  };
  return new Ledger(backend);
};

describe("audit receipts and owner decisions built by Rust", () => {
  it("passes the TypeScript verifier", () => {
    expect(entries).toHaveLength(6);
    expect(memory([...entries]).verify()).toBeNull();
  });

  it("holds an Auditor receipt with a score and all three owner outcomes", () => {
    const audits = entries.flatMap((e) => (e.kind === "receipt" ? [e] : []));
    expect(audits.map((e) => [e.verdict, e.score, e.position])).toEqual([
      ["pass", 91, "Auditor"],
      ["pass", 97, "Auditor"],
      ["fail", 40, "Auditor"],
    ]);
    const outcomes = entries.flatMap((e) =>
      e.kind === "approval" ? [e.outcome ?? "approved"] : [],
    );
    expect(outcomes).toEqual(["change_requested", "approved", "declined"]);
  });

  it("links each owner decision to the audited version and to the entry before it", () => {
    const rows = entries as unknown as Record<string, unknown>[];
    for (const i of [1, 3, 5]) {
      const decision = rows[i];
      const audit = rows[i - 1];
      expect(decision?.kind).toBe("approval");
      expect(audit?.kind).toBe("receipt");
      expect(decision?.prev).toBe(audit?.entry_hash);
      expect(decision?.receipt_hash).toBe(audit?.receipt_hash);
      expect(decision?.credential_id).toBe("cred-demo-01");
    }
  });

  it("rebuilds to the same hashes from the bodies, so both languages write the same bytes", () => {
    const rebuilt = memory([]);
    for (const e of entries) {
      const { seq: _seq, prev: _prev, entry_hash: _hash, ...body } = e;
      const made = rebuilt.append(body as LedgerBody);
      expect(made.entry_hash).toBe(e.entry_hash);
    }
    expect(rebuilt.verify()).toBeNull();
  });

  it("finds one changed byte at the changed entry", () => {
    const copy = () =>
      entries.map(
        (e) => ({ ...e }) as Record<string, unknown>,
      ) as unknown as LedgerEntry[];
    const scoreChanged = copy();
    (scoreChanged[0] as Record<string, unknown>).score = 92;
    expect(memory(scoreChanged).verify()).toBe(0);
    const outcomeChanged = copy();
    (outcomeChanged[5] as Record<string, unknown>).outcome = "change_requested";
    expect(memory(outcomeChanged).verify()).toBe(5);
  });

  it("leaves old bodies as they were: no score, position or outcome means the same hash as before", () => {
    const plain = memory([]);
    const a = plain.append({
      kind: "approval",
      at: "2026-12-01T09:00:00.000Z",
      rulebook_id: "r",
      receipt_hash: "h",
      credential_id: "c",
    });
    const other = memory([]);
    const b = other.append({
      kind: "approval",
      at: "2026-12-01T09:00:00.000Z",
      rulebook_id: "r",
      receipt_hash: "h",
      credential_id: "c",
      outcome: undefined,
    });
    expect(b.entry_hash).toBe(a.entry_hash);
    expect("outcome" in JSON.parse(JSON.stringify(a))).toBe(false);
  });
});
