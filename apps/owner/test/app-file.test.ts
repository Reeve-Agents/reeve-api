import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// A file on the window (T-UX-755), fed with the frozen example data.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = async (name: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}
type Seen = Record<string, any>;

const { file, MAX_FILE } = await load("file.js");
const { WORDS } = await load("words.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
const text = (node: Node | string | number): string => (typeof node === "object" ? node.children.map(text).join(" ") : String(node));
const find = (screen: Node, keep: string) => all(screen).find((n) => n.attrs["data-keep"] === keep);
const buttons = (screen: Node) => all(screen).filter((n) => n.tag === "button").map((n) => n.attrs["data-keep"]);

function context(lang: "en" | "id", now: Seen | null = null, problem: Seen | null = null) {
  const done: unknown[][] = [];
  return {
    done,
    lang,
    w: WORDS[lang],
    locked: false,
    file: now,
    problem,
    pickFile: (chosen: unknown) => done.push(["pick", chosen]),
    keepFile: (card: Seen, orders: string) => done.push(["keep", card.id, card.thing, orders]),
  };
}
const look = (lang: "en" | "id", change: Seen = {}) => ({ name: "pesanan.csv", seen: { ...example("file-look")[lang], ...change } });

describe("a file on the window", () => {
  it("says it is read on this computer, and takes a file by a box that the keyboard reaches", () => {
    for (const lang of ["en", "id"] as const) {
      const c = context(lang);
      const shown = file(c) as Node;
      expect(text(shown)).toContain(WORDS[lang].file.here);
      const box = find(shown, "file-pick")!;
      expect([box.tag, box.attrs.type]).toEqual(["input", "file"]);
      (box.attrs.onchange as (e: unknown) => void)({ target: { files: ["the file"] } });
      expect(c.done).toEqual([["pick", "the file"]]);
      expect(buttons(shown)).toEqual([]);
    }
  });

  it("shows what a card reads, and keeps nothing without the press", async () => {
    for (const lang of ["en", "id"] as const) {
      const c = context(lang, look(lang));
      const shown = file(c) as Node;
      const card = example("file-look")[lang].cards[0];
      expect(text(shown)).toContain(card.words);
      expect(text(shown)).toContain(card.days.words);
      expect(text(shown)).toContain(WORDS[lang].file.lines.replace("{n}", "3"));
      expect(c.done).toEqual([]);
      (find(shown, "file-keep-tiktok-order-file-orders")!.attrs.onclick as () => void)();
      expect(c.done).toEqual([["keep", "tiktok-order-file", "orders", "ask"]]);
    }
  });

  it("offers no way to keep what was read before, or what a card cannot read", () => {
    const already = file(context("en", look("en", { already: "You already read this file, on Saturday 26 December." }))) as Node;
    expect(text(already)).toContain("You already read this file");
    expect(buttons(already)).toEqual([]);
    const card = { ...example("file-look").en.cards[0], why_not: "The column \"Order ID\" is there twice.", lines: 0 };
    const cannot = file(context("en", look("en", { cards: [card] }))) as Node;
    expect(text(cannot)).toContain("is there twice");
    expect(buttons(cannot)).toEqual([]);
  });

  it("asks about order numbers that look like something else, with both answers as presses", () => {
    const card = { ...example("file-look").en.cards[0], orders_question: "These look like phone numbers. Are they order numbers?" };
    const c = context("en", look("en", { cards: [card] }));
    const shown = file(c) as Node;
    expect(buttons(shown)).toEqual(["file-orders-tiktok-order-file-orders", "file-not-orders-tiktok-order-file-orders"]);
    for (const keep of buttons(shown)) (find(shown, String(keep))!.attrs.onclick as () => void)();
    expect(c.done.map((d) => d[3])).toEqual(["yes", "no"]);
  });

  it("names the columns of a file that no card knows", () => {
    for (const lang of ["en", "id"] as const) {
      const shown = file(context(lang, look(lang, { what: "unknown", words: "?", cards: [], headings: ["Tanggal", "Uang Masuk"] }))) as Node;
      expect(text(shown)).toContain("Uang Masuk");
      expect(text(shown)).toContain(WORDS[lang].file.nothingKept);
      expect(buttons(shown)).toEqual([]);
    }
  });

  it("shows the program's own sentence for a file it refuses", () => {
    const shown = file(context("id", null, { id: "file", text: "File ini kosong. Buka file yang benar, atau ekspor lagi." })) as Node;
    expect(text(shown)).toContain("File ini kosong.");
    expect(all(shown).some((n) => n.attrs.role === "alert")).toBe(true);
  });

  it("takes in as much as the program does", () => {
    const core = fs.readFileSync(path.join(ROOT, "crates/reeve-app/src/file_drop.rs"), "utf8");
    expect(core).toContain("pub const MAX_FILE: usize = 50 * 1024 * 1024;");
    expect(MAX_FILE).toBe(50 * 1024 * 1024);
  });
});
