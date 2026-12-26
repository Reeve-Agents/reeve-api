import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// The new kinds of automation (T-UX-955 to T-UX-957), fed with the frozen example data.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = async (name: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));
const route = (name: string) => example(name).path.replace("/api/v1", "");
const LANGS = ["en", "id"] as const;

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}

const { tell } = await load("tell.js");
const { lists, rowBody } = await load("lists.js");
const { page } = await load("page.js");
const { inbox, decide } = await load("inbox.js");
const { people } = await load("people.js");
const { WORDS } = await load("words.js");
const { today } = await load("today.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
const text = (node: Node | string | number): string => (typeof node === "object" ? node.children.map(text).join(" ") : String(node));
const buttons = (node: Node) => all(node).filter((n) => n.tag === "button");
const boxes = (node: Node) => all(node).filter((n) => n.attrs.type === "checkbox");
const kept = (node: Node, keep: string) => all(node).find((n) => n.attrs["data-keep"] === keep);

function context(lang: "en" | "id" = "en") {
  const sent: [string, unknown][] = [];
  const typed: Record<string, string> = {};
  const ticked = new Set<string>();
  return {
    sent,
    typed,
    ticked,
    w: WORDS[lang],
    lang,
    problem: null,
    locked: false,
    value: (name: string) => typed[name],
    checked: (name: string) => ticked.has(name),
    send: async (_id: string, where: string, body: unknown) => (sent.push([where, body]), true),
    refuse: (_id: string, word: string) => void sent.push(["refuse", word]),
    open: () => {},
  };
}

const press = async (screen: Node, keep: string) => {
  const found = kept(screen, keep);
  expect(found?.tag, keep).toBe("button");
  await (found!.attrs.onclick as () => unknown)();
};

const telling = (name: string, lang: "en" | "id") => example(name)[lang];
const draw = (current: unknown, c: ReturnType<typeof context>, rows: unknown[] = []) => tell(current, [], c, rows) as Node;

describe("a proposal of any kind (T-UX-955)", () => {
  it("shows when, where and the text with its line breaks, in both languages", () => {
    for (const name of ["tell", "tell-post", "tell-draft"]) {
      for (const lang of LANGS) {
        const p = telling(name, lang).proposal;
        const screen = draw(telling(name, lang), context(lang));
        const shown = text(screen);
        for (const part of [p.name, p.goal, p.schedule.text, WORDS[lang].place[p.place], p.message_example]) expect(shown).toContain(part);
        const example = all(screen).find((n) => String(n.attrs.class).includes("bubble"))!;
        expect(example.attrs.class).toContain("kept-lines");
        // Nobody is named where nobody gets it.
        expect(shown.includes(`${WORDS[lang].people}: `)).toBe(p.people.length > 0);
      }
    }
  });

  it("offers to change only what belongs to the kind, and sends it by its frozen name", async () => {
    const ids = (screen: Node) => all(screen).filter((n) => String(n.attrs.id).startsWith("change-")).map((n) => n.attrs.id);
    const c = context();
    Object.assign(c.typed, { "change-time": "09:00", "change-message": "New text", "change-month-day": "1", "change-days": "2" });

    const post = draw(telling("tell-post", "en"), c);
    expect(ids(post)).toEqual(["change-time", "change-message"]);
    expect(boxes(post).filter((b) => b.attrs.checked).map((b) => b.attrs["data-keep"])).toEqual(["change-mon"]);
    c.ticked.add("change-fri").add("change-tue");
    await press(post, "tell-change");

    const draft = draw(telling("tell-draft", "en"), c);
    expect(ids(draft)).toEqual(["change-month-day", "change-time", "change-message"]);
    expect(text(draft)).toContain("{rows}, {total}, {date}");
    await press(draft, "tell-change");

    const rent = draw(telling("tell", "en"), c);
    expect(ids(rent)).toEqual(["change-days", "change-time", "change-message"]);
    await press(rent, "tell-change");

    const same = { time: "09:00", message: "New text" };
    expect(c.sent.map(([, body]) => body)).toEqual([
      { change: { ...same, weekdays: ["tue", "fri"] } },
      { change: { ...same, month_day: 1 } },
      { change: { ...same, days_before: 2 } },
    ]);
  });

  it("gives a box for own words only to a question that takes them", async () => {
    const c = context();
    const asked = telling("tell-post-question", "en");
    const screen = draw(asked, c);
    await press(screen, "tell-own-send");
    c.typed["tell-own"] = "  Cake day!  ";
    await press(screen, "tell-own-send");
    expect(c.sent).toEqual([["refuse", "needText"], [`/tell/${asked.id}`, { text: "Cake day!" }]]);
    expect(kept(draw(telling("tell-question", "en"), c), "tell-own")).toBeUndefined();
  });

  it("shows the list it needs, and goes on only once something is on it", async () => {
    const c = context();
    const asked = telling("tell-stock", "en");
    const [stock] = example("lists").en.lists;
    const empty = draw(asked, c, [{ ...stock, rows: [] }]);
    expect(text(empty)).toContain(asked.message);
    expect(kept(empty, "add-stock")).toBeDefined();
    expect(kept(empty, "tell-go-on")).toBeUndefined();
    await press(draw(asked, c, [stock]), "tell-go-on");
    expect(c.sent).toEqual([[`/tell/${asked.id}`, { go_on: true }]]);
  });
});

describe("after words Reeve cannot do", () => {
  it("still has the box on the day, also while nothing runs", () => {
    const c = { ...context(), status: example("status").en };
    const empty = { ...example("home").en, automations: [], attention: [], activity: [], leaving_soon: [] };
    for (const step of ["not_possible", "dropped"]) {
      expect(kept(today(empty, { step, words: "x" }, c) as Node, "tell-send")).toBeDefined();
    }
    const busy = today(empty, { step: "question", words: "x" }, c) as Node;
    expect(kept(busy, "tell-send")).toBeUndefined();
    expect(kept(busy, "to-tell")).toBeDefined();
  });
});

describe("the lists with numbers (T-UX-956)", () => {
  it("shows both, says in words what is low, and adds and changes rows as frozen", async () => {
    for (const lang of LANGS) {
      const c = context(lang);
      const data = example("lists")[lang];
      const screen = lists(data, c) as Node;
      const shown = text(screen);
      for (const list of data.lists) {
        expect(shown).toContain(list.name);
        for (const row of list.rows) expect(shown).toContain(row.number_text);
      }
      expect(shown.split(WORDS[lang].low).length - 1).toBe(1);
      expect(shown).toContain(data.lists[1].total_text);
    }
    const c = context();
    const screen = lists(example("lists").en, c) as Node;
    const added = example("lists-add").request;
    Object.assign(c.typed, { "add-stock-name": added.name, "add-stock-number": "8", "add-stock-unit": "kg", "add-stock-limit": "10" });
    await press(screen, "add-stock");
    Object.assign(c.typed, { "row-stock-1-name": "Flour", "row-stock-1-number": "40", "row-stock-1-unit": "kg", "row-stock-1-limit": "10" });
    await press(screen, "save-stock-1");
    await press(screen, "remove-stock-1");
    expect(c.sent).toEqual([
      [route("lists-add"), added],
      [route("lists-change"), { name: "Flour", number: 40, unit: "kg", limit: 10 }],
      [route("lists-change"), { remove: true }],
    ]);
  });

  it("takes whole numbers only", () => {
    const form = (number: string, limit = "") => rowBody({ name: "Flour", number, unit: "kg", limit }, true);
    expect(form("0").body.number).toBe(0);
    expect(form("2.500.000").body.number).toBe(2500000);
    for (const number of ["", "eight", "1,5", "-3", "8kg"]) expect(form(number)).toEqual({ missing: "needNumber", field: "number" });
    expect(form("8", "a few")).toEqual({ missing: "needLimit", field: "limit" });
    expect(rowBody({ name: " ", number: "1" }, false)).toEqual({ missing: "needRowName", field: "name" });
  });

  it("keeps hostile words in a name and a unit as text", () => {
    const data = structuredClone(example("lists").en);
    const hostile = `<img src=x onerror=alert(1)>`;
    Object.assign(data.lists[0].rows[0], { name: hostile, number_text: `8 ${hostile}` });
    const screen = lists(data, context()) as Node;
    expect(all(screen).some((n) => n.tag === "img")).toBe(false);
    expect(text(screen)).toContain(hostile);
  });
});

describe("the practice page and what is for the owner only (T-UX-957)", () => {
  const view = { chosen: null as string | null, problem: null, locked: false };
  const actions = { choose: () => {}, answer: () => {}, write: () => {} };
  const card = (lang: "en" | "id", id: string) =>
    all(inbox(example("decisions")[lang], { ...view, chosen: id }, WORDS[lang], actions) as Node).find((n) => n.tag === "article")!;

  it("shows the posts under a clear sign that it is practice, markup as words", () => {
    for (const lang of LANGS) {
      const data = structuredClone(example("page")[lang]);
      data.posts[0].text = `<script>alert(1)</script>\nsecond line`;
      const screen = page(data, context(lang)) as Node;
      expect(text(screen)).toContain(data.notice);
      expect(text(screen)).toContain(data.posts[0].text);
      expect(all(screen).some((n) => n.tag === "script")).toBe(false);
    }
  });

  it("says that everyone can read a post, in sight, and has no people to tick", () => {
    for (const lang of LANGS) {
      const d = example("decisions")[lang].open.find((one: { id: string }) => one.id.startsWith("run-friday-post"));
      const shown = card(lang, d.id);
      expect(boxes(shown)).toHaveLength(0);
      expect(text(shown)).toContain(WORDS[lang].onPage);
      const beforeTheFold = all(shown).filter((n) => n.tag !== "details" && n !== shown);
      expect(beforeTheFold.some((n) => n.attrs.class === "label" && text(n) === WORDS[lang].onPage)).toBe(true);
      expect(decide(d, "send", { leaveOut: [] }).body.answer).toBe("send");
    }
  });

  it("gives a note for the owner no send button, next to a card for customers that has one", () => {
    for (const lang of LANGS) {
      const open = example("decisions")[lang].open;
      const note = open.find((one: { kind: string }) => one.kind === "for_you");
      const reminders = open.find((one: { id: string }) => one.id.startsWith("run-rent"));
      const mine = card(lang, note.id);
      expect(boxes(mine)).toHaveLength(0);
      expect(buttons(mine).map((b) => b.attrs["data-keep"])).toEqual([`answer-${note.id}-done`, `answer-${note.id}-tomorrow`]);
      expect(text(mine)).toContain(note.messages[0].text);
      expect(boxes(card(lang, reminders.id))).toHaveLength(2);
    }
  });
});

describe("paid for the date that passed", () => {
  it("is marked by its own name", async () => {
    const c = context();
    const data = example("people").en;
    const screen = people(data, c) as Node;
    expect(text(screen)).toContain(data.people[0].last_due.text);
    expect(kept(screen, "last-K02")).toBeUndefined();
    await press(screen, "last-K01");
    expect(c.sent).toEqual([["/people/K01", { last_paid: false }]]);
  });
});

describe("both languages", () => {
  it("have the same words", () => {
    const keys = (words: object, at = ""): string[] =>
      Object.entries(words).flatMap(([key, value]) => (typeof value === "object" ? keys(value, `${at}${key}.`) : [`${at}${key}`]));
    expect(keys(WORDS.id).sort()).toEqual(keys(WORDS.en).sort());
  });
});
