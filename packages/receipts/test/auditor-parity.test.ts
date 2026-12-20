// T-VF-852: the Auditor parity suite. Ten fixture chains, five written by Rust and five by TypeScript,
// from the bodies in auditor-parity/bodies.json. Each side verifies all ten, rebuilds each one from its
// bodies to the same bytes, and finds every mutation or swap. The Rust twin is
// crates/reeve-receipts/tests/auditor_parity.rs. Synthetic data only. To rewrite the TypeScript-built
// files after a deliberate change: REEVE_UPDATE_FIXTURES=1 npx vitest run packages/receipts/test/auditor-parity.test.ts
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { Ledger, type LedgerBackend, type LedgerBody, type LedgerEntry } from "../src/index";

const dir = join(__dirname, "../../../docs/06-design/rnd/fixtures/auditor-parity");

type Loose = Record<string, unknown>;
type Chain = { name: string; builder: "rust" | "ts"; bodies: LedgerBody[] };

const chains = (JSON.parse(readFileSync(join(dir, "bodies.json"), "utf8")) as { chains: Chain[] }).chains;
const fileOf = (c: Chain) => join(dir, `${c.name}.jsonl`);
const readFileEntries = (c: Chain): Loose[] =>
  readFileSync(fileOf(c), "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l) as Loose);

function ledgerOf(entries: Loose[]): Ledger {
  const backend: LedgerBackend = { entries: () => entries as unknown as LedgerEntry[], write: () => undefined };
  return new Ledger(backend);
}

function rebuild(c: Chain): Loose[] {
  const built: Loose[] = [];
  const backend: LedgerBackend = { entries: () => built as unknown as LedgerEntry[], write: (e) => void built.push(e as unknown as Loose) };
  const ledger = new Ledger(backend);
  for (const body of c.bodies) ledger.append(body);
  return built;
}

/** One line per entry. Key order is the one the ledger wrote, so it is compared as text. */
const asText = (entries: Loose[]) => entries.map((e) => `${JSON.stringify(sorted(e))}\n`).join("");
const sorted = (v: unknown): unknown =>
  Array.isArray(v)
    ? v.map(sorted)
    : v !== null && typeof v === "object"
      ? Object.fromEntries(Object.entries(v as Loose).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)).map(([k, x]) => [k, sorted(x)]))
      : v;

/** Same change as the Rust test: keep the type, change the value. */
const changed = (v: unknown): unknown => (typeof v === "string" ? `${v}x` : (v as number) >= Number.MAX_SAFE_INTEGER ? (v as number) - 1 : (v as number) + 1);
const copy = (e: Loose[]): Loose[] => JSON.parse(JSON.stringify(e)) as Loose[];

describe("the ten Auditor parity chains", () => {
  it("come from both builders", () => {
    expect(chains).toHaveLength(10);
    expect(chains.filter((c) => c.builder === "rust")).toHaveLength(5);
    expect(chains.filter((c) => c.builder === "ts")).toHaveLength(5);
  });

  it("are rebuilt hash for hash from their bodies and pass the verifier", () => {
    for (const c of chains) {
      const built = rebuild(c);
      expect(built, c.name).toHaveLength(c.bodies.length);
      expect(ledgerOf(built).verify(), c.name).toBeNull();
      if (c.builder === "ts" && process.env.REEVE_UPDATE_FIXTURES) writeFileSync(fileOf(c), asText(built));
      const onDisk = readFileEntries(c);
      expect(ledgerOf(onDisk).verify(), `${c.name} (file by ${c.builder})`).toBeNull();
      expect(onDisk.map((e) => [e.seq, e.prev, e.entry_hash]), c.name).toEqual(built.map((e) => [e.seq, e.prev, e.entry_hash]));
      expect(readFileSync(fileOf(c), "utf8"), `${c.name}: bytes differ (file by ${c.builder})`).toBe(asText(built));
    }
  });

  it("find any change, removal or addition at the changed entry", () => {
    let cases = 0;
    for (const c of chains) {
      const good = readFileEntries(c);
      good.forEach((entry, i) => {
        for (const key of Object.keys(entry)) {
          const edited = copy(good);
          edited[i]![key] = changed(entry[key]);
          // The check reports the seq the entry claims, so a changed seq is reported as changed.
          expect(ledgerOf(edited).verify(), `${c.name}: changed ${key} of ${i}`).toBe(key === "seq" ? i + 1 : i);
          const removed = copy(good);
          delete removed[i]![key];
          expect(ledgerOf(removed).verify() ?? "none", `${c.name}: removed ${key} of ${i}`).toBe(key === "seq" ? "none" : i);
          cases += 2;
        }
        const added = copy(good);
        added[i]!.extra = true;
        expect(ledgerOf(added).verify(), `${c.name}: added a field to ${i}`).toBe(i);
        cases += 1;
      });
    }
    expect(cases).toBeGreaterThan(2000);
  });

  it("find the first of any two swapped entries", () => {
    for (const c of chains) {
      const good = readFileEntries(c);
      for (let i = 0; i < good.length; i++) {
        for (let j = i + 1; j < good.length; j++) {
          const swapped = copy(good);
          [swapped[i], swapped[j]] = [swapped[j]!, swapped[i]!];
          expect(ledgerOf(swapped).verify(), `${c.name}: swapped ${i} and ${j}`).toBe(j);
        }
      }
    }
  });

  it("between them use every kind and event", () => {
    const kinds = new Set<string>();
    const operations = new Set<string>();
    const lifecycle = new Set<string>();
    for (const c of chains) {
      for (const e of readFileEntries(c)) {
        kinds.add(e.kind as string);
        if (e.kind === "operation") operations.add(e.event as string);
        if (e.kind === "lifecycle") lifecycle.add(e.event as string);
      }
    }
    expect([...kinds].sort()).toEqual(["anchor", "approval", "decision", "lifecycle", "operation", "receipt"]);
    expect(operations.size).toBe(14);
    expect(lifecycle.size).toBe(6);
  });
});
