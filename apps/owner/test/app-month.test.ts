import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// The month (T-UX-972), fed with the frozen example data of the program.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = async (name: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}

const { month, monthPath, moved, currentMonth } = await load("month.js");
const { WORDS } = await load("words.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
const text = (node: Node | string | number): string => (typeof node === "object" ? node.children.map(text).join(" ") : String(node));
const find = (screen: Node, keep: string) => all(screen).find((n) => n.attrs["data-keep"] === keep);

const page = example("month");

function context(lang = "en", status = { now: { at: 1_805_162_400 } }) {
  const sent: [string, string, unknown][] = [];
  const box: Record<string, string> = {};
  const c = {
    sent,
    box,
    answer: { message: "Written down as typed, not checked." } as unknown,
    w: WORDS[lang],
    lang,
    status,
    problem: null,
    locked: false,
    rereads: 0,
    value: (name: string) => box[name],
    fill: (name: string, value: string) => void (box[name] = value),
    send: async (id: string, where: string, body: unknown) => (sent.push([id, where, body]), c.answer),
    refuse: (_id: string, word: string) => void sent.push(["refuse", word, null]),
    go: (name: string) => void sent.push(["go", name, null]),
    redraw: () => {},
    reread: async () => void c.rereads++,
  };
  return c;
}
const screen = (c: ReturnType<typeof context>, lang = "en") => month(page[lang], c) as Node;
const press = async (c: ReturnType<typeof context>, keep: string) => {
  const found = find(screen(c), keep);
  expect(found, keep).toBeDefined();
  await (found!.attrs.onclick as () => unknown)();
};

describe("the month", () => {
  it("shows the three figures, what is still open, the count of each part and the words saying what it is not", () => {
    for (const lang of ["en", "id"]) {
      const shown = text(screen(context(lang), lang));
      const p = page[lang];
      for (const words of [p.says, p.came_in.total_text, p.went_out_text, p.left_text, p.left_if_paid_text, p.open_bills.total_text, p.staff_owe.total_text, p.month_text]) {
        expect(shown, `${lang}: ${words}`).toContain(words);
      }
      expect(shown).toContain(WORDS[lang].month.lines.replace("{n}", p.came_in.count));
      // On the screen once, and in the text to copy once.
      expect(shown.split(p.says).length - 1).toBe(2);
      // What the owner typed is said to be typed, not checked.
      expect(shown).toContain(p.came_in.rows[2].words);
    }
  });

  it("writes days in words, as the other screens do", () => {
    // The text to copy keeps the plain dates; the screen itself has words.
    const shown = text(screen(context("id"), "id")).replace(page.id.text, "");
    expect(shown).toContain("30 Maret · Counter sales");
    expect(shown).not.toContain("2027-03-30");
    expect(text(screen(context("en")))).toContain("30 March · Counter sales");
  });

  it("shows the three figures as one block of their own, before the lines", () => {
    const figures = all(screen(context())).find((n) => n.attrs.class === "figures")!;
    expect(figures.children).toHaveLength(3);
    expect(text(figures)).toContain(page.en.came_in.total_text);
    expect(all(figures).filter((n) => n.attrs.class === "big").map(text)).toEqual([page.en.came_in.total_text, page.en.went_out_text, page.en.left_text]);
  });

  it("gives the whole page as plain text to copy", () => {
    const shown = text(screen(context()));
    expect(shown).toContain("Went out, pay: Rp3,706,661");
    expect(shown).toContain(page.en.says);
  });

  it("adds a typed line, empties the boxes, and refuses a missing note or amount in words", async () => {
    const c = context();
    await press(c, "month-add");
    c.box["month-note"] = "Counter sales";
    await press(c, "month-add");
    c.box["month-amount"] = "11.350.000";
    c.box["month-day"] = "2027-03-30";
    await press(c, "month-add");
    expect(c.sent).toEqual([
      ["refuse", "needNote", null],
      ["refuse", "needAmount", null],
      ["month-add", "/month/2027-03/typed", { note: "Counter sales", amount: 11_350_000, day: "2027-03-30" }],
    ]);
    expect([c.box["month-note"], c.box["month-amount"], c.box["month-day"]]).toEqual(["", "", ""]);
    expect(WORDS.en.needNote).toBeTruthy();
    expect(WORDS.id.needAmount).toBeTruthy();
  });

  it("changes and removes only a line the owner typed", async () => {
    const c = context();
    const typed = page.en.came_in.rows.filter((r: any) => r.typed_id !== null);
    expect(typed).toHaveLength(1);
    const id = typed[0].typed_id;
    expect(find(screen(c), `month-remove-${id}`)).toBeDefined();
    // The people who paid are not lines to change.
    expect(all(screen(c)).filter((n) => String(n.attrs["data-keep"] || "").startsWith("month-remove-"))).toHaveLength(1);
    c.box[`month-note-${id}`] = "Counter sales";
    c.box[`month-amount-${id}`] = "12.000.000";
    await press(c, `month-save-${id}`);
    await press(c, `month-remove-${id}`);
    expect(c.sent).toEqual([
      [`month-${id}`, `/month/2027-03/typed/${id}`, { note: "Counter sales", amount: 12_000_000 }],
      [`month-${id}`, `/month/2027-03/typed/${id}`, { remove: true }],
    ]);
  });

  it("moves to the month before and after, and back to this month, in one press each", async () => {
    const c = context();
    expect(currentMonth(c.status)).toBe("2027-03");
    await press(c, "month-before");
    expect(monthPath(c.status)).toBe("/month/2027-02");
    await press(c, "month-after");
    expect(monthPath(c.status)).toBe("/month/2027-04");
    expect(c.rereads).toBe(2);
    expect(moved("2027-01", -1)).toBe("2026-12");
    expect(moved("2026-12", 1)).toBe("2027-01");
    // On another month there is a way back; on this month there is none.
    expect(find(screen(c), "month-now")).toBeUndefined();
    const april = month({ ...page.en, month: "2027-04", month_text: "April 2027" }, c) as Node;
    await (find(april, "month-now")!.attrs.onclick as () => unknown)();
    expect(monthPath(c.status)).toBe("/month/2027-03");
    expect(c.rereads).toBe(3);
  });

  it("has one next step: the open bills first, and a word for nothing at all", async () => {
    const c = context();
    const open = page.en.open_bills.count;
    expect(text(screen(c))).toContain(WORDS.en.month.nextBills.replace("{n}", open));
    await press(c, "month-go-bills");
    expect(c.sent.at(-1)).toEqual(["go", "bills", null]);
    const none = { ...page.en, empty: true, came_in: { ...page.en.came_in, rows: [], count: 0, total: 0 }, open_bills: { ...page.en.open_bills, rows: [], count: 0 } };
    const shown = text(month(none, c) as Node);
    expect(shown).toContain(WORDS.en.month.nothing);
    expect(shown).toContain(WORDS.en.month.nextEmpty);
  });

  it("keeps the minus of a sum below nothing in one piece with the figure", () => {
    const below = { ...page.en, left: -3_375_000, left_text: "-Rp3,375,000", left_if_paid_text: "-Rp3,711,000" };
    const shown = text(month(below, context()) as Node);
    expect(shown).toContain("\u2212Rp3,375,000");
    expect(shown).toContain("\u2212Rp3,711,000");
    expect(shown).not.toContain("-Rp");
  });

  it("shows hostile and long words as text, never as markup", () => {
    const hostile = "<img src=x onerror=alert(1)> " + "x".repeat(300);
    const bad = { ...page.en, came_in: { ...page.en.came_in, rows: [{ ...page.en.came_in.rows[2], what: hostile }] } };
    const shown = month(bad, context()) as Node;
    expect(text(shown)).toContain(hostile);
    expect(all(shown).some((n) => n.tag === "img")).toBe(false);
  });

  it("draws the same in both languages without a word of one in the other", () => {
    expect(Object.keys(WORDS.id.month).sort()).toEqual(Object.keys(WORDS.en.month).sort());
    const shown = text(screen(context("id"), "id"));
    expect(shown).toContain(WORDS.id.month.cameIn);
    expect(shown).not.toContain(WORDS.en.month.cameIn);
  });
});
