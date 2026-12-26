import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// The pay of a month (T-UX-971), fed with the frozen example data.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = async (name: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}

const { pay, halves, monthAfter, today } = await load("pay.js");
const { WORDS } = await load("words.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
const text = (node: Node | string | number): string => (typeof node === "object" ? node.children.map(text).join(" ") : String(node));
const buttons = (screen: Node) => all(screen).filter((n) => n.tag === "button");
const keeps = (screen: Node) => buttons(screen).map((n) => n.attrs["data-keep"]);
const main = (screen: Node) => buttons(screen).filter((n) => String(n.attrs.class).includes("btn-main")).map((n) => n.attrs["data-keep"]);

const month = example("pay");
const later = example("pay-suggested");
const slip = example("pay-slip");
const NOON_28_MARCH = Date.UTC(2027, 2, 28, 5) / 1000;

function context(boxes: Record<string, string> = {}, lang = "en") {
  const done: unknown[][] = [];
  const c = {
    done,
    boxes,
    lang,
    w: WORDS[lang],
    answer: {} as unknown,
    status: { now: { at: NOON_28_MARCH } },
    slip: null as Record<string, any> | null,
    problem: null,
    locked: false,
    go: (name: string) => void done.push(["go", name]),
    value: (name: string) => boxes[name],
    fill: (name: string, value: string) => void (boxes[name] = value),
    redraw: () => {},
    refuse: (_id: string, word: string, field: string) => void done.push(["refused", word, field]),
    payMonth: (value: string) => void done.push(["month", value]),
    keepSlip: (value: Record<string, any> | null) => void (c.slip = value),
    copy: (words: string) => void done.push(["copy", words]),
    send: async (_id: string, where: string, body: unknown) => (done.push([where, body]), c.answer),
  };
  return c;
}

type Context = ReturnType<typeof context>;
const screen = (c: Context, data = month.en) => pay(data, c) as Node;
const press = async (c: Context, keep: string, data = month.en) => {
  const found = buttons(screen(c, data)).find((n) => n.attrs["data-keep"] === keep);
  expect(found, keep).toBeDefined();
  await (found!.attrs.onclick as () => unknown)();
};
const approved = { ...month.en, state: "approved" };

describe("the pay of a month", () => {
  it("shows each person's figures and reasons, that Reeve pays and checks nothing, and the two sums", () => {
    for (const lang of ["en", "id"]) {
      const c = context({}, lang);
      const seen = text(screen(c, month[lang]));
      expect(seen).toContain(month[lang].says);
      expect(seen).toContain(WORDS[lang].pay.agree);
      for (const p of month[lang].people) {
        for (const words of [p.name, p.base_text, p.pay_text, ...p.lines.map((line: { reason: string }) => line.reason)]) expect(seen).toContain(words);
      }
      expect(seen).toContain(month[lang].totals.pay_text);
      // Of an advance bigger than the pay: what was taken off, and what was typed beside it.
      expect(seen).toContain({ en: "Advance taken off: Rp400,000 (of Rp600,000)", id: "Kasbon dipotong: Rp400.000 (dari Rp600.000)" }[lang]);
      expect(seen).toContain(WORDS[lang].pay.clipped);
      expect(main(screen(c, month[lang]))).toEqual(["pay-yes"]);
    }
  });

  it("sends the yes for exactly these figures, and only with the code", async () => {
    const c = context();
    await press(c, "pay-yes");
    c.boxes["pay-code"] = "482915";
    await press(c, "pay-yes");
    expect(c.done).toEqual([["refused", "needCode", "pay-code"], ["/pay/2027-03/approve", { hash: month.en.hash, owner_code: "482915" }]]);
  });

  it("offers no yes while the two sums differ or somebody cannot be worked out", () => {
    const c = context();
    for (const data of [{ ...month.en, check: { agrees: false, second_total: 1 } }, { ...month.en, ready: false }]) expect(keeps(screen(c, data))).not.toContain("pay-yes");
    expect(text(screen(c, { ...month.en, check: { agrees: false, second_total: 1 } }))).toContain(WORDS.en.pay.differ);
  });

  it("writes down who was paid only after the yes, one person at a time", async () => {
    const c = context();
    expect(keeps(screen(c)).filter((keep) => String(keep).startsWith("pay-paid-"))).toEqual([]);
    expect(main(screen(c, approved))).toEqual(["pay-paid-pay-1"]);
    await press(c, "pay-paid-pay-2", approved);
    expect(c.done).toEqual([["/pay/2027-03/paid/pay-2", { paid: true }]]);
    const paid = { ...approved, people: approved.people.map((p: object, i: number) => (i === 0 ? { ...p, paid_on: "2027-03-28" } : p)) };
    await press(c, "pay-unpaid-pay-1", paid);
    expect(c.done.at(-1)).toEqual(["/pay/2027-03/paid/pay-1", { paid: false }]);
    expect(main(screen(c, paid))).toEqual(["pay-paid-pay-2"]);
  });

  it("adds a line only with an amount and a reason, and saves days in halves", async () => {
    const c = context();
    const at = "pay-2027-03-pay-2";
    await press(c, `${at}-line-add`);
    c.boxes[`${at}-line-amount`] = "50.000";
    await press(c, `${at}-line-add`);
    Object.assign(c.boxes, { [`${at}-line-reason`]: "Overtime", [`${at}-line-kind`]: "bonus" });
    await press(c, `${at}-line-add`);
    Object.assign(c.boxes, { [`${at}-rate`]: "90000", [`${at}-days`]: "18,5" });
    await press(c, `${at}-save`);
    c.boxes[`${at}-days`] = "18,25";
    await press(c, `${at}-save`);
    expect(c.done).toEqual([
      ["refused", "needAmount", `${at}-line-amount`],
      ["refused", "needReason", `${at}-line-reason`],
      ["/pay/2027-03/person/pay-2", { add_line: { kind: "bonus", amount: 50000, reason: "Overtime" } }],
      ["/pay/2027-03/person/pay-2", { mode: { kind: "daily", rate: 90000, halves: 37 } }],
      ["refused", "needDays", `${at}-days`],
    ]);
  });

  it("keeps what was said yes to until it is opened again with the code, and not after a payment", async () => {
    const c = context();
    const kept = keeps(screen(c, approved));
    for (const keep of ["pay-2027-03-pay-1-save", "pay-2027-03-pay-1-line-add", "pay-2027-03-pay-1-remove-0", "pay-yes"]) expect(kept).not.toContain(keep);
    await press(c, "pay-reopen", approved);
    c.boxes["pay-reopen-code"] = "482915";
    await press(c, "pay-reopen", approved);
    expect(c.done).toEqual([["refused", "needCode", "pay-reopen-code"], ["/pay/2027-03/reopen", { owner_code: "482915" }]]);
    const paid = { ...approved, people: approved.people.map((p: object, i: number) => (i === 0 ? { ...p, paid_on: "2027-03-28" } : p)) };
    expect(keeps(screen(c, paid))).not.toContain("pay-reopen");
    expect(text(screen(c, paid))).toContain(WORDS.en.pay.somePaid);
  });

  it("offers no yes before the month has begun", () => {
    const c = context();
    const next = { ...month.en, month: "2027-04" };
    expect(keeps(screen(c, next))).not.toContain("pay-yes");
    expect(text(screen(c, next))).toContain(WORDS.en.pay.early);
  });

  it("writes down money given before pay", async () => {
    const c = context({ "pay-advance-person": "pay-3", "pay-advance-amount": "100000", "pay-advance-reason": "Medicine" });
    await press(c, "pay-advance-add");
    await press(c, "pay-advance-remove-1");
    expect(c.done).toEqual([
      ["/pay/advances", { person: "pay-3", amount: 100000, reason: "Medicine", date: null }],
      ["/pay/advances/1", { remove: true }],
    ]);
  });

  it("fixes a pay that was said yes to in a later month, and only by the owner's press", async () => {
    const c = context({ "pay-2027-03-pay-1-fix-amount": "25000", "pay-2027-03-pay-1-fix-reason": "One hour missed", "pay-2027-03-pay-1-fix-way": "less" });
    expect(keeps(screen(c))).not.toContain("pay-2027-03-pay-1-fix-save");
    await press(c, "pay-2027-03-pay-1-fix-save", approved);
    await press(c, "pay-use-1", later.en);
    await press(c, "pay-drop-1", later.en);
    expect(c.done).toEqual([
      ["/pay/corrections", { person: "pay-1", for_month: "2027-03", adds: false, amount: 25000, reason: "One hour missed" }],
      [`/pay/${later.en.month}/person/pay-1`, { use_correction: 1 }],
      ["/pay/corrections/1", { remove: true }],
    ]);
  });

  it("shows a slip on the press, to copy and to close", async () => {
    const c = context();
    c.answer = slip.en;
    await press(c, "pay-slip-pay-1");
    expect(c.done[0]).toEqual(["/pay/2027-03/slip/pay-1", undefined]);
    expect(text(screen(c))).toContain(slip.en.text);
    await press(c, "pay-slip-copy");
    expect(c.done.at(-1)).toEqual(["copy", slip.en.text]);
    await press(c, "pay-slip-close");
    expect(text(screen(c))).not.toContain(slip.en.text);
  });

  it("asks for the pay list when there is none, and moves between months", async () => {
    const c = context();
    const empty = { ...month.en, people: [] };
    await press(c, "pay-to-lists", empty);
    await press(c, "pay-before", empty);
    await press(c, "pay-after", empty);
    expect(c.done).toEqual([["go", "lists"], ["month", "2027-02"], ["month", "2027-04"]]);
  });

  it("reads days in halves and names the month and the day of the business", () => {
    expect([halves("18,5"), halves("18.5"), halves("26"), halves("0"), halves("18,25"), halves("a day")]).toEqual([37, 37, 52, 0, null, null]);
    expect([monthAfter("2027-01", -1), monthAfter("2027-12", 1)]).toEqual(["2026-12", "2028-01"]);
    // 23:00 UTC of the last day of March is already April in Jakarta.
    expect(today(Date.UTC(2027, 2, 31, 23) / 1000)).toBe("2027-04-01");
  });
});

describe("who is missing or new since the last yes", () => {
  it("stands above the people, and only when there is something to say", () => {
    const words = "Last month Budi was there too. They are not in this draft.";
    const shown = text(screen(context(), { ...month.en, state: "draft", who_changed: words }));
    expect(shown.split(words).length - 1).toBe(1);
    expect(shown.indexOf(words)).toBeLessThan(shown.indexOf(month.en.people[0].name));
    expect(text(screen(context()))).not.toContain("was there too");
  });
});

describe("a month of an older program", () => {
  it("says once that the open advances were not kept, and shows no figure for them", () => {
    const note = "What was open of the advances at that time was not kept.";
    const people = month.en.people.map((p: object) => ({ ...p, advance_open_text: "not kept", advance_open_after_text: "not kept" }));
    const shown = text(screen(context(), { ...month.en, people, advances_note: note }));
    expect(shown.split(note).length - 1).toBe(1);
    expect(shown.split("not kept").length - 1).toBe(1);
  });
});
