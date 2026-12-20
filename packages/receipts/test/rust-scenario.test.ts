// T-VF-850 / T-VF-851: the INC-1 scenario run written by Rust (crates/reeve-receipts/tests/scenario.rs).
// Here the TypeScript verifier checks the same file, every step is present, and the raw text holds no
// real name, phone or email. The strings below are invented ("Contoh" means "example").
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { Ledger, type LedgerBackend, type LedgerEntry } from "../src/index";

const file = join(__dirname, "../../../docs/06-design/rnd/fixtures/receipt-scenario-inc1.jsonl");
const raw = readFileSync(file, "utf8");
const entries = raw.split("\n").filter(Boolean).map((l) => JSON.parse(l) as Record<string, unknown>);
const ledger = (list: Record<string, unknown>[]) => {
  const backend: LedgerBackend = { entries: () => list as unknown as LedgerEntry[], write: () => undefined };
  return new Ledger(backend);
};

const realValues = [
  ...["Sari", "Budi", "Dewi", "Rina", "Agus"].flatMap((n) => [`${n} Contoh`, `${n.toLowerCase()}.contoh@example.test`]),
  ...[1, 2, 3, 4, 5].flatMap((n) => [`+62 812-0000-000${n}`, `+628120000000${n}`, `0812-0000-000${n}`]),
];

describe("INC-1 scenario chain built by Rust", () => {
  it("passes the TypeScript verifier", () => {
    expect(entries.length).toBeGreaterThanOrEqual(18);
    expect(ledger(entries).verify()).toBeNull();
  });

  it("has a receipt for every step", () => {
    const events = new Set(entries.map((e) => `${String(e.kind)}:${String(e.event ?? "")}`));
    for (const wanted of [
      "lifecycle:schedule_started",
      "lifecycle:schedule_skipped",
      "lifecycle:validator_passed",
      "lifecycle:validator_failed",
      "lifecycle:outbox_staged",
      "lifecycle:outbox_undone",
      "operation:send_started",
      "operation:message_sent",
      "operation:reply_received",
      "operation:blocked",
      "operation:exception_raised",
      "approval:",
      "decision:",
      "receipt:",
    ]) {
      expect(events.has(wanted), wanted).toBe(true);
    }
  });

  it("writes a send_started receipt before every message_sent for the same operation", () => {
    const seen = new Set<string>();
    for (const e of entries) {
      if (e.event === "send_started") seen.add(String(e.operation_id));
      if (e.event === "message_sent") expect(seen.has(String(e.operation_id))).toBe(true);
    }
  });

  it("holds no real name, phone or email, in any case", () => {
    const text = raw.toLowerCase();
    for (const v of realValues) expect(text.includes(v.toLowerCase()), v).toBe(false);
    // Only aliases name a person.
    const aliases = new Set(entries.map((e) => e.tenant).filter((t): t is string => typeof t === "string"));
    expect([...aliases].sort()).toEqual(["K01", "K03", "K05"]);
  });

  it("is found broken at the changed entry when a field is edited", () => {
    for (let i = 0; i < entries.length; i++) {
      const edited = entries.map((e) => ({ ...e }));
      edited[i]!.at = `${String(edited[i]!.at)}x`;
      expect(ledger(edited).verify()).toBe(i);
    }
  });
});
