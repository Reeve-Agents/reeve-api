import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// Many people in one paste (T-UX-961), fed with the frozen example data.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = async (name: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}

const { severalPeople } = await load("several.js");
const { people } = await load("people.js");
const { tell } = await load("tell.js");
const { WORDS } = await load("words.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
const text = (node: Node | string | number): string => (typeof node === "object" ? node.children.map(text).join(" ") : String(node));
const find = (screen: Node, keep: string) => all(screen).find((n) => n.tag === "button" && n.attrs["data-keep"] === keep);

const frozen = example("people-lines");
const PASTED: string = frozen.request.text;

function context(lang = "en") {
  const sent: [string, unknown][] = [];
  const box: Record<string, string> = {};
  const c = {
    sent,
    box,
    w: WORDS[lang],
    several: null as unknown,
    problem: null,
    locked: false,
    answer: frozen[lang] as unknown,
    value: (name: string) => box[name],
    fill: (name: string, value: string) => void (box[name] = value),
    send: async (_id: string, where: string, body: unknown) => (sent.push([where, body]), c.answer),
    refuse: (_id: string, word: string) => void sent.push(["refuse", word]),
    keepSeveral: (value: unknown) => void (c.several = value),
  };
  return c;
}

const press = async (c: ReturnType<typeof context>, keep: string) => {
  const found = find(severalPeople(c) as Node, keep);
  expect(found, keep).toBeDefined();
  await (found!.attrs.onclick as () => unknown)();
};

const shown = async (lang = "en") => {
  const c = context(lang);
  c.box["several-text"] = PASTED;
  await press(c, "several-show");
  return c;
};

describe("many people in one paste (T-UX-961)", () => {
  it("shows every line before anything can be added", async () => {
    const empty = context();
    await press(empty, "several-show");
    expect(empty.sent).toEqual([["refuse", "needLines"]]);
    expect(find(severalPeople(empty) as Node, "several-add")).toBeUndefined();

    for (const lang of ["en", "id"]) {
      const c = await shown(lang);
      // The screen does not ask about permission yet (T-UX-962).
      const { agreed, ...request } = frozen.request;
      expect(c.sent).toEqual([["/people-lines", request]]);
      const screen = severalPeople(c) as Node;
      for (const line of frozen[lang].lines) {
        expect(text(screen)).toContain(line.state === "good" ? line.name : line.problem);
      }
      // What was not read is named by its place and shown as written.
      expect(text(screen)).toContain(`${WORDS[lang].lineNo} 5: send this to everyone`);
      expect(text(find(screen, "several-add")!)).toBe(WORDS[lang].addGood.replace("{n}", "2"));
    }
  });

  it("asks which amount was meant and reads the lines again with the answer", async () => {
    const c = await shown();
    await press(c, "several-4-1500000");
    expect(c.sent.at(-1)).toEqual(["/people-lines", { text: PASTED, chosen: { 4: 1500000 }, add: false }]);
  });

  it("adds what was shown, and keeps in the box only what is still to be put right", async () => {
    const c = await shown();
    await press(c, "several-add");
    expect(c.sent.at(-1)).toEqual(["/people-lines", { text: PASTED, chosen: {}, add: true }]);
    expect(c.box["several-text"]).toBe("Dewi Contoh, 20, 1.500\nsend this to everyone");
    expect(c.several).toEqual({ done: frozen.en.message, left: true });
    const after = text(severalPeople(c) as Node);
    expect(after).toContain(frozen.en.message);
    expect(after).toContain(WORDS.en.leftInBox);
  });

  it("shows the lines again instead of adding when the box was changed since", async () => {
    const c = await shown();
    const screen = severalPeople(c) as Node;
    c.box["several-text"] = `${PASTED}Tono Contoh, 3, 900rb\n`;
    await (find(screen, "several-add")!.attrs.onclick as () => unknown)();
    expect(c.sent.at(-1)).toEqual(["/people-lines", { text: c.box["several-text"], chosen: {}, add: false }]);
  });

  it("keeps the box and the preview when the program refuses", async () => {
    const c = await shown();
    const before = c.several;
    c.answer = false;
    await press(c, "several-add");
    expect(c.several).toBe(before);
    expect(c.box["several-text"]).toBe(PASTED);
  });

  it("is on People and where Reeve asks who it is for, and shows pasted markup as text", async () => {
    const c = context();
    expect(text(people(example("people").en, c) as Node)).toContain(WORDS.en.addSeveral);
    const telling = { ...example("tell").en, step: "needs_people" };
    expect(text(tell(telling, [], c) as Node)).toContain(WORDS.en.addSeveral);
    const read = { ...frozen.en, lines: [{ ...frozen.en.lines[4], text: "<img src=x onerror=1>" }], good: 0 };
    c.several = { text: "x", chosen: {}, read };
    const screen = severalPeople(c) as Node;
    expect(all(screen).some((n) => n.tag === "img")).toBe(false);
    expect(text(screen)).toContain("<img src=x onerror=1>");
    expect(find(screen, "several-add")).toBeUndefined();
  });
});
