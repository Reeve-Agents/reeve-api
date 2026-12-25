import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// The card of a restored Reeve (T-UX-964), fed with the frozen example data.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = async (name: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}

const { restored, restoreLine } = await load("restore.js");
const { WORDS } = await load("words.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
const text = (node: Node | string | number): string => (typeof node === "object" ? node.children.map(text).join(" ") : String(node));
const find = (screen: Node, keep: string) => all(screen).find((n) => n.tag === "button" && n.attrs["data-keep"] === keep);

function context(lang = "en") {
  const sent: [string, unknown][] = [];
  const box: Record<string, string> = {};
  const c = {
    sent,
    box,
    w: WORDS[lang],
    restore: null as unknown,
    problem: null,
    locked: false,
    value: (name: string) => box[name],
    send: async (_id: string, where: string, body: unknown) => (sent.push([where, body]), true),
    refuse: (_id: string, word: string) => void sent.push(["refuse", word]),
    keepRestore: (value: unknown) => void (c.restore = value),
    go: (name: string) => void sent.push(["go", name]),
  };
  return c;
}

const press = async (c: ReturnType<typeof context>, view: unknown, keep: string) => {
  const found = find(restored(view, c) as Node, keep);
  expect(found, keep).toBeDefined();
  await (found!.attrs.onclick as () => unknown)();
};

const card = example("restore").en;

describe("the card of a restored Reeve", () => {
  it("stands on the day only while something is held", async () => {
    const c = context();
    expect(restoreLine({ ...card, mode: "none" }, c)).toBeNull();
    expect(restoreLine({ ...card, mode: "done" }, c)).toBeNull();
    const line = restoreLine(card, c) as Node;
    await (find(line, "to-restored")!.attrs.onclick as () => unknown)();
    expect(c.sent).toEqual([["go", "restored"]]);
    expect(text(restoreLine({ ...card, mode: "people" }, c) as Node)).toContain(WORDS.en.restore.somePeople);
  });

  it("sends once what the owner pressed, with the owner code, and nothing for what was left open", async () => {
    const c = context();
    for (const words of [card.message, card.lines[0].what, card.removed_again, card.cannot_know[0]]) expect(text(restored(card, c) as Node)).toContain(words);
    await press(c, card, "restore-due-1-did-not");
    await press(c, card, "restore-K01-stopped");
    await press(c, card, "restore-go");
    c.box["restore-code"] = "482915";
    await press(c, card, "restore-go");
    expect(c.sent).toEqual([
      ["refuse", "needCode"],
      ["/restore", { lines: [{ id: "due-1", answer: "did_not" }], people: [{ alias: "K01", stopped: true }], nobody_stopped: false, owner_code: "482915" }],
    ]);
  });

  it("asks later only about the people who are still open, in both languages", () => {
    for (const lang of ["en", "id"]) {
      const view = example("restore-people")[lang];
      const screen = restored(view, context(lang)) as Node;
      expect(find(screen, "restore-K02-not")).toBeDefined();
      expect(find(screen, "restore-K01-not")).toBeUndefined();
      expect(find(screen, "restore-due-1-left")).toBeUndefined();
    }
    expect(Object.keys(WORDS.id.restore)).toEqual(Object.keys(WORDS.en.restore));
  });
});
