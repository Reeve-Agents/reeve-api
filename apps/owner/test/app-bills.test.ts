import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// The supplier bills (T-UX-970), fed with the frozen example data.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = async (name: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}

const { bills, addBody, withDue } = await load("bills.js");
const { WORDS } = await load("words.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
const text = (node: Node | string | number): string => (typeof node === "object" ? node.children.map(text).join(" ") : String(node));
const find = (screen: Node, keep: string) => all(screen).find((n) => n.tag === "button" && n.attrs["data-keep"] === keep);

const list = example("bills");
const signed = example("bill-read-signed");
const free = example("bill-read-free");

function context(answer: unknown, lang = "en") {
  const sent: [string, unknown][] = [];
  const box: Record<string, string> = {};
  const c = {
    sent,
    box,
    answer,
    lang,
    w: WORDS[lang],
    bill: null as Record<string, any> | null,
    problem: null,
    locked: false,
    value: (name: string) => box[name],
    fill: (name: string, value: string) => void (box[name] = value),
    send: async (_id: string, where: string, body: unknown) => (sent.push([where, body]), c.answer),
    refuse: (_id: string, word: string) => void sent.push(["refuse", word]),
    keepBill: (value: Record<string, any>) => void (c.bill = value),
  };
  return c;
}

type Context = ReturnType<typeof context>;
const screen = (c: Context) => bills(list.en, null, c) as Node;
const press = async (c: Context, keep: string) => {
  const found = find(screen(c), keep);
  expect(found, keep).toBeDefined();
  await (found!.attrs.onclick as () => unknown)();
};
const paste = async (c: Context, written: string) => {
  c.box["bill-text"] = written;
  await press(c, "bill-read");
};

describe("the supplier bills", () => {
  it("says that Reeve pays nothing, lists the bills, and reads a pasted bill without adding it", async () => {
    const c = context(signed.en);
    expect(text(screen(c))).toContain(list.en.says);
    expect(text(screen(c))).toContain(list.en.bills[0].supplier);
    await press(c, "bill-read");
    await paste(c, signed.request.text);
    expect(c.sent).toEqual([["refuse", "needBill"], ["/bills/read", { text: signed.request.text }]]);
    const seen = text(screen(c));
    for (const words of ["Diskon: Taken off Rp50,000", "ongkir: Added Rp15,000", "tepung: 4 sak x Rp350,000 = Rp1,400,000", "Rp1,365,000"]) expect(seen).toContain(words);
  });

  it("adds only what was shown, with the checks the owner read, and empties the box", async () => {
    const c = context(free.en);
    await paste(c, free.request.text);
    expect(text(screen(c))).toContain(free.en.unread[0].words);
    expect(text(screen(c))).toContain(free.en.notes[0]);
    c.answer = { id: "B009", message: "The bill is on the list." };
    await press(c, "bill-add");
    expect(c.sent.at(-1)).toEqual(["/bills", { text: free.request.text, accept: ["unread"] }]);
    expect(c.box["bill-text"]).toBe("");
    expect(text(screen(c))).toContain("The bill is on the list.");
  });

  it("reads again when the box or a field changed, and keeps the lines it could not read in sight", async () => {
    const c = context(free.en);
    await paste(c, free.request.text);
    c.box["bill-1-supplier"] = "Toko Makmur Jaya";
    await press(c, "bill-add");
    const [where, body] = c.sent.at(-1) as [string, any];
    expect(where).toBe("/bills/read");
    expect(body.words.supplier).toBe("Toko Makmur Jaya");
    expect(c.bill!.unread).toEqual(free.en.unread);
    // Read again: the boxes have new names, so nothing of the reading before is taken for a change.
    c.answer = { id: "B009", message: "The bill is on the list." };
    expect(all(screen(c)).some((n) => n.attrs["data-keep"] === "bill-2-supplier")).toBe(true);
    c.answer = free.en;
    c.box["bill-text"] = "something else";
    await press(c, "bill-add");
    expect(c.sent.at(-1)).toEqual(["/bills/read", { text: "something else" }]);
  });

  it("sends back the answers to what Reeve asks", async () => {
    const asked = {
      ...signed.en,
      due_question: "When do you pay this?",
      maybe_same: "Toko Makmur Sejahtera",
      asks: [{ field: "row:1", smaller_text: "The price of one", larger_text: "The total of the line", words: "Line 2?" }],
    };
    const c = context(asked);
    await paste(c, "nota");
    expect(find(screen(c), "bill-add")).toBeUndefined();
    await press(c, "bill-row:1-larger");
    await press(c, "bill-same");
    await press(c, "bill-paid-already");
    expect(c.sent.slice(1).map(([, body]) => body)).toEqual([
      { text: "nota", answers: [{ field: "row:1", larger: true }] },
      { text: "nota", answers: [{ field: "row:1", larger: true }], same_as: "Toko Makmur Sejahtera" },
      { text: "nota\nDue: already paid", answers: [{ field: "row:1", larger: true }], same_as: "Toko Makmur Sejahtera" },
    ]);
    expect(withDue({ words: { due: "" } }, "today")).toEqual({ words: { due: "today" } });
    expect(addBody({ request: { text: "x" }, read: { checks: [{ code: "twice", holds: true }, { code: "price_up", holds: false }] } }, "agreed")).toEqual({ text: "x", accept: ["twice"], keep_written: "agreed" });
  });

  it("says yes to exactly the week that was shown, with the owner code, and marks a bill paid", async () => {
    const week = example("bills-week").en;
    const c = context({ message: "ok" });
    const open = { ...list.en.bills[0], payments: [{ id: 1, date: "2027-03-16", amount_text: "Rp1", taken_back: false, can_take_back: true, outside_list: true }] };
    const drawn = () => bills({ ...list.en, bills: [open] }, week, c) as Node;
    const tap = async (keep: string) => {
      const found = find(drawn(), keep);
      expect(found, keep).toBeDefined();
      await (found!.attrs.onclick as () => unknown)();
    };
    expect(text(drawn())).toContain(week.over_limit_text);
    expect(text(drawn())).toContain(week.says);
    await tap("bill-week-yes");
    c.box["bill-week-code"] = "482915";
    await tap("bill-week-yes");
    c.box["bill-pay-B001"] = "200.000";
    await tap("bill-pay-B001-some");
    await tap("bill-pay-B001-all");
    await tap("bill-pay-B001-back-1");
    c.box["bill-limit"] = "2,500,000";
    await tap("bill-limit-set");
    await tap("bill-limit-none");
    expect(c.sent).toEqual([
      ["refuse", "needCode"],
      ["/bills/week/approve", { list_hash: week.list_hash, owner_code: "482915" }],
      ["/bills/B001", { pay: 200000 }],
      ["/bills/B001", { pay: open.open }],
      ["/bills/B001", { take_back: 1 }],
      ["/bills/week/limit", { limit: 2500000 }],
      ["/bills/week/limit", { limit: null }],
    ]);
    // A bill that has a payment is not taken off the list.
    expect(find(drawn(), "bill-remove-B001")).toBeUndefined();
    expect(find(bills(list.en, { ...week, approved: true }, c) as Node, "bill-week-yes")).toBeUndefined();
    expect(find(bills(list.en, week, c) as Node, "bill-remove-B001")).toBeDefined();
  });

  it("puts what is paid away behind a line, and writes every day in words", () => {
    const [first, second] = list.id.bills;
    const payment = { id: 1, date: "2027-03-17", amount_text: "Rp1.240.000", taken_back: false, can_take_back: false, outside_list: false };
    const drawn = (can_take_back: boolean) =>
      bills({ ...list.id, bills: [{ ...first, state: "paid", payments: [{ ...payment, can_take_back }] }, second] }, null, context(signed.id, "id")) as Node;
    const fold = (shown: Node) => all(shown).find((n) => n.attrs["data-keep"] === "bills-paid");
    expect(text(fold(drawn(false))!)).toContain("17 Maret 2027 · Rp1.240.000");
    expect(text(fold(drawn(false))!)).not.toContain(second.number);
    // It stays in sight as long as the owner can take the payment back.
    expect(fold(drawn(true))).toBeUndefined();
    expect(text(drawn(false))).not.toMatch(/\d{4}-\d{2}-\d{2}/);
  });

  it("shows a name with markup as words, and has both languages", async () => {
    const hostile = { ...list.id, bills: [{ ...list.id.bills[0], supplier: "<img src=x onerror=alert(1)>" }] };
    const c = context(signed.id, "id");
    const shown = bills(hostile, null, c) as Node;
    expect(all(shown).some((n) => n.tag === "img")).toBe(false);
    expect(text(shown)).toContain("<img src=x onerror=alert(1)>");
    expect(Object.keys(WORDS.id.bills)).toEqual(Object.keys(WORDS.en.bills));
  });
});
