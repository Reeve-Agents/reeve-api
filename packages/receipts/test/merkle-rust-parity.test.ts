import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { merkleRoot, sha256 } from "../src/index";

const path = join(__dirname, "../../../docs/06-design/rnd/fixtures/merkle-vectors.json");
const vectors = JSON.parse(readFileSync(path, "utf8")) as { count: number; root: string }[];

describe("Merkle roots shared with Rust", () => {
  it("contains empty, single, odd, even and thousand-leaf vectors", () => {
    expect(vectors.map((v) => v.count)).toEqual([0, 1, 9, 10, 1000]);
  });
  for (const { count, root } of vectors) {
    it(`matches the shared root for ${count} synthetic receipts`, () => {
      const leaves = Array.from({ length: count }, (_, i) => sha256(`synthetic receipt ${i}`));
      expect(merkleRoot(leaves)).toBe(root);
    });
  }
});
