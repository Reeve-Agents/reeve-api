// T-VF-852: the Rust receipt ledger (crates/reeve-receipts) and this package must agree byte for byte.
// The 20-entry chain was built by Rust and committed as a fixture. Here it is checked by the TypeScript
// verifier, rebuilt from its bodies with the TypeScript ledger, and broken in the same ways as the Rust
// test (crates/reeve-receipts/tests/parity.rs). Synthetic data only.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { canonicalJson, Ledger, type LedgerBackend, type LedgerBody, type LedgerEntry } from "../src/index";

const fixtures = join(__dirname, "../../../docs/06-design/rnd/fixtures");

type Loose = Record<string, unknown>;

const chain = (): Loose[] =>
  readFileSync(join(fixtures, "receipt-chain-20.jsonl"), "utf8")
    .split("\n")
    .filter(Boolean)
    .map((l) => JSON.parse(l) as Loose);

function ledgerOf(entries: Loose[]): Ledger {
  const backend: LedgerBackend = { entries: () => entries as unknown as LedgerEntry[], write: () => undefined };
  return new Ledger(backend);
}

/** Same change as the Rust test: keep the type, change the value. */
const changed = (v: unknown): unknown => (typeof v === "string" ? `${v}x` : (v as number) + 1);

describe("canonical JSON matches Rust", () => {
  const vectors = JSON.parse(readFileSync(join(fixtures, "canonical-vectors.json"), "utf8")) as { name: string; input: unknown; canonical: string }[];
  it("has the shared vectors", () => expect(vectors.length).toBeGreaterThanOrEqual(10));
  for (const v of vectors) {
    it(`vector: ${v.name}`, () => expect(canonicalJson(v.input)).toBe(v.canonical));
  }
});

describe("20-entry chain built by Rust", () => {
  it("has 20 entries and passes the TypeScript verifier", () => {
    const entries = chain();
    expect(entries).toHaveLength(20);
    expect(ledgerOf(entries).verify()).toBeNull();
  });

  it("is rebuilt hash for hash by the TypeScript ledger", () => {
    const rebuilt: Loose[] = [];
    const backend: LedgerBackend = { entries: () => rebuilt as unknown as LedgerEntry[], write: (e) => void rebuilt.push(e as unknown as Loose) };
    const ledger = new Ledger(backend);
    for (const original of chain()) {
      const { seq, prev, entry_hash, ...body } = original;
      const made = ledger.append(body as unknown as LedgerBody);
      expect({ seq: made.seq, prev: made.prev, entry_hash: made.entry_hash }).toEqual({ seq, prev, entry_hash });
    }
  });

  it("is found broken at the changed entry, whatever field is changed, removed or added", () => {
    const original = chain();
    let cases = 0;
    original.forEach((entry, i) => {
      for (const key of Object.keys(entry)) {
        const edited = chain();
        edited[i]![key] = changed(entry[key]);
        // The check reports the seq the entry claims, so a changed seq is reported as changed.
        expect(ledgerOf(edited).verify(), `changed ${key} of entry ${i}`).toBe(key === "seq" ? i + 1 : i);

        const removed = chain();
        delete removed[i]![key];
        expect(ledgerOf(removed).verify() ?? "none", `removed ${key} of entry ${i}`).toBe(key === "seq" ? "none" : i);
        cases += 2;
      }
      const added = chain();
      added[i]!.extra = true;
      expect(ledgerOf(added).verify(), `added a field to entry ${i}`).toBe(i);
      cases += 1;
    });
    expect(cases).toBeGreaterThan(300);
  });

  it("is found broken at the first of any two entries that are swapped", () => {
    for (let i = 0; i < 20; i++) {
      for (let j = i + 1; j < 20; j++) {
        const swapped = chain();
        [swapped[i], swapped[j]] = [swapped[j]!, swapped[i]!];
        expect(ledgerOf(swapped).verify(), `swapped ${i} and ${j}`).toBe(j);
      }
    }
  });

  it("finds a removed middle entry, and (like Rust) cannot see a cut-off tail", () => {
    const missing = chain();
    missing.splice(7, 1);
    expect(ledgerOf(missing).verify()).toBe(8);
    expect(ledgerOf(chain().slice(0, 19)).verify()).toBeNull();
  });
});
