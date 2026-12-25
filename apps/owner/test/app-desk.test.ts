import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// The desk (T-UX-751), fed with the frozen example data.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = async (name: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}

const { desk } = await load("desk.js");
const { WORDS } = await load("words.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
const text = (node: Node | string | number): string => (typeof node === "object" ? node.children.map(text).join(" ") : String(node));
const buttons = (screen: Node) => all(screen).filter((n) => n.tag === "button");
const keeps = (screen: Node) => buttons(screen).map((n) => n.attrs["data-keep"]);
const main = (screen: Node) => buttons(screen).filter((n) => String(n.attrs.class).includes("btn-main")).map((n) => n.attrs["data-keep"]);

const data = example("desk");
const home = example("home");

const thing = (id: string, kind: string) => ({ id, kind, title: `Title ${id}`, line: `Line ${id}` });

function context(lang = "en", screens = ["decisions", "hand", "bills"]) {
  const done: unknown[][] = [];
  return {
    done,
    lang,
    w: WORDS[lang],
    status: { mode: "running", open_decisions: 0 },
    problem: null,
    locked: false,
    has: (name: string) => screens.includes(name),
    go: (name: string) => void done.push(["go", name]),
    beginWith: (id: string) => void done.push(["begin", id]),
    open: (id: string) => void done.push(["open", id]),
    value: () => "",
    send: async () => ({}),
    refuse: () => {},
  };
}

type Context = ReturnType<typeof context>;
const extra = (more: object = {}) => ({ home: home.en, telling: null, ...more });
const screen = (c: Context, view: object = data.en, more: object = {}) => desk(view, c, extra(more)) as Node;
const press = async (c: Context, keep: string, view: object = data.en) => {
  const found = buttons(screen(c, view)).find((n) => n.attrs["data-keep"] === keep);
  expect(found, keep).toBeDefined();
  await (found!.attrs.onclick as () => unknown)();
};

describe("the desk", () => {
  it("shows the things in the program's order, when Reeve looked, and what came in after texts", () => {
    for (const lang of ["en", "id"]) {
      const c = context(lang);
      const seen = text(screen(c, data[lang]));
      expect(seen).toContain(data[lang].looked.text);
      expect(seen).toContain(data[lang].after_text);
      const titles = data[lang].things.map((t: { title: string }) => seen.indexOf(t.title));
      expect(titles.every((at: number) => at >= 0)).toBe(true);
      expect(titles).toEqual([...titles].sort((a, b) => a - b));
    }
  });

  it("never sorts: whatever order the program says stands on the screen", () => {
    const things = [thing("d9", "decision"), thing("bills", "bills"), thing("hand-1", "hand")];
    const seen = text(screen(context(), { ...data.en, things }));
    expect(["Title d9", "Title bills", "Title hand-1"].map((t) => seen.indexOf(t))).toEqual([...["Title d9", "Title bills", "Title hand-1"].map((t) => seen.indexOf(t))].sort((a, b) => a - b));
  });

  it("opens the screen where each thing is decided, the first one standing out", async () => {
    const c = context();
    const view = { ...data.en, things: [thing("d9", "decision"), thing("bills", "bills"), thing("hand-1", "hand")] };
    expect(main(screen(c, view))).toEqual(["desk-d9"]);
    for (const keep of ["desk-d9", "desk-bills", "desk-hand-1"]) await press(c, keep, view);
    expect(c.done).toEqual([["open", "d9"], ["go", "decisions"], ["go", "bills"], ["go", "hand"]]);
    // The figure after texts and its weeks are on "Not in yet".
    const owed = context("en", ["promises"]);
    await press(owed, "desk-after");
    expect(owed.done).toEqual([["go", "promises"]]);
  });

  it("gives no button to a screen that is not there yet, and one when it is", () => {
    expect(keeps(screen(context()))).not.toContain("desk-promises");
    expect(keeps(screen(context("en", ["promises"])))).toContain("desk-promises");
  });

  it("says the rest is there to see, the first line after days off, and one calm line when nothing waits", () => {
    const c = context();
    const more = screen(c, { ...data.en, more: 4, more_text: "4 more can wait", away: "Not checked since Tuesday." });
    expect(all(more).find((n) => n.attrs["data-keep"] === "desk-more")!.attrs.href).toBe("#today");
    expect(text(more)).toContain("Not checked since Tuesday.");
    const calm = screen(c, { ...data.en, things: [], nothing: "There is nothing to decide. Checked 09:00.", after_text: null });
    expect(text(calm)).toContain("There is nothing to decide.");
    expect(text(calm)).not.toContain("Last checked");
    expect(keeps(calm).filter((keep) => !String(keep).startsWith("start-"))).toEqual(["pause"]);
    expect(keeps(screen(c)).at(-1)).toBe("pause");
  });

  it("is where to start while nothing is written down, in the program's words, and fills nothing", async () => {
    for (const lang of ["en", "id"]) {
      const c = context(lang);
      const first = screen(c, { ...data[lang], first: true, things: [] });
      const seen = text(first);
      for (const start of data[lang].starts) for (const words of [start.title, start.line]) expect(seen).toContain(words);
      expect(keeps(first)).toEqual(["start-owed", "start-bill", "start-remind", "start-own"]);
      expect(all(first).some((n) => n.tag === "textarea" || n.tag === "input")).toBe(false);
      await press(c, "start-bill", { ...data[lang], first: true });
      expect(c.done).toEqual([["begin", "bill"]]);
    }
    // In practice it says what practice is.
    const c = context();
    c.status = { ...c.status, practice_clock: true } as Context["status"];
    expect(text(screen(c, { ...data.en, first: true }))).toContain(WORDS.en.desk.practice);
  });

  it("keeps the starts behind one link once something is written down", () => {
    const shown = screen(context());
    const fold = all(shown).find((n) => n.attrs["data-keep"] === "desk-starts")!;
    expect(fold.tag).toBe("details");
    expect(text(fold)).toContain(WORDS.en.desk.whatElse);
    expect(all(fold).filter((n) => String(n.attrs["data-keep"]).startsWith("start-")).length).toBe(data.en.starts.length);
  });

  it("gives a new owner the one box to begin with, under the things when something waits", () => {
    const nothingRuns = { home: { ...home.en, automations: [] } };
    const fresh = screen(context(), { ...data.en, things: [], nothing: "Nothing yet." }, nothingRuns);
    expect(all(fresh).some((n) => n.attrs["data-keep"] === "tell-words")).toBe(true);
    const kept = all(screen(context(), data.en, nothingRuns)).map((n) => n.attrs["data-keep"]);
    expect(kept.indexOf("desk-hand-2")).toBeGreaterThan(-1);
    expect(kept.indexOf("tell-words")).toBeGreaterThan(kept.indexOf("desk-hand-2"));
    expect(all(screen(context())).some((n) => n.attrs["data-keep"] === "tell-words")).toBe(false);
  });
});
