import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// Money that has not come in yet (T-UX-750), fed with the frozen example data.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = async (name: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}
type Row = Record<string, any>;

const { promises, groups, rupiah, textsToDo } = await load("promises.js");
const { WORDS } = await load("words.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
const text = (node: Node | string | number): string => (typeof node === "object" ? node.children.map(text).join(" ") : String(node));
const keeps = (screen: Node) => all(screen).filter((n) => n.tag === "button").map((n) => n.attrs["data-keep"]);
const main = (screen: Node) => all(screen).filter((n) => String(n.attrs.class).includes("btn-main")).map((n) => n.attrs["data-keep"]);
const find = (screen: Node, keep: string) => all(screen).find((n) => n.attrs["data-keep"] === keep);
const copy = <T>(value: T): T => structuredClone(value);

const list = example("promises");
const made = example("promise-text");
const after = example("came-after");
const lines = example("promise-lines");
const people = example("people");
/** Saturday 6 March 2027, 09:00 in Jakarta: the day of the example. */
const NOW = 1_804_298_400;

/** One text that is ready for Rina, on a day that has its answer. */
const ready = { ...copy(example("hand").en.messages[0]), id: "hand-9", person: "K01", name: "Rina Contoh", about: "Reminder: Rp1,000,000", text: "Hello Rina, Rp1,000,000 is open.", state: "ready", can_open: true, why_not: null, warns: null, question: null, asks_came_in: null };

function answered(lang = "en", message: Row | null = ready) {
  const data = copy(list[lang]);
  Object.assign(data, { ask: null, texts: { people: ["K01", "K03"], why_not: null, left_out: [] } });
  for (const row of data.rows) row.text = null;
  if (message) data.rows[0].text = { id: message.id, state: message.state, words: "Text is ready" };
  return data;
}

function context(lang = "en") {
  const c = {
    lang,
    done: [] as unknown[][],
    box: {} as Record<string, any>,
    w: WORDS[lang],
    status: { now: { at: NOW }, open_decisions: 0 },
    promises: null as Row | null,
    hand: null,
    problem: null as Row | null,
    locked: false,
    answer: { message: "" } as unknown,
    data: list[lang] as Row,
    messages: [] as Row[],
    value: (name: string) => c.box[name],
    checked: (name: string) => c.box[name] === true,
    fill: (name: string, value: string) => void (c.box[name] = value),
    go: (name: string) => void c.done.push(["go", name]),
    copy: (words: string) => void c.done.push(["copied", words]),
    redraw: () => {},
    keepHand: () => {},
    keepPromises: (value: Row) => void (c.promises = { ...c.promises, ...value }),
    refuse: (id: string, word: string) => void c.done.push(["refuse", id, word]),
    send: async (_id: string, where: string, body: unknown) => (c.done.push([where, body]), c.answer),
  };
  return c;
}
type Context = ReturnType<typeof context>;
const screen = (c: Context) => promises(c.data, { messages: c.messages }, after[c.lang], people[c.lang], c) as Node;
const press = async (c: Context, keep: string) => {
  const found = find(screen(c), keep);
  expect(found, keep).toBeDefined();
  await (found!.attrs.onclick as () => unknown)();
};

describe("who owes what", () => {
  it("shows the total, one entry for each person with the latest first, and what is not due apart", () => {
    for (const lang of ["en", "id"]) {
      const c = context(lang);
      c.data = copy(list[lang]);
      c.data.rows.push({ ...copy(c.data.rows[0]), id: "promise-9", what: "album", due: "2027-03-05", open: 400000, parts: [], text: null });
      c.data.rows.push({ ...copy(c.data.rows[3]), id: "promise-8", what: "kaos", due: "2027-04-01" });
      const shown = screen(c);
      const seen = text(shown);
      expect(seen).toContain(c.data.open_text);
      expect(seen).toContain(c.data.says);
      const cards = all(shown).filter((n) => n.tag === "h2" && n.attrs.class === "name").map(text);
      expect(cards.slice(0, 4)).toEqual(["Rina Contoh", "Budi Contoh", "Kopi Tiga", "Andi Contoh"]);
      expect(seen).toContain(lang === "id" ? "Totalnya Rp1.400.000" : "Together Rp1,400,000");
      expect(text(find(shown, "ahead-box")!)).toContain("kaos");
      expect(seen).toContain(c.data.rows[1].promised_words);
      expect(seen).toContain(c.data.rows[0].due_words);
    }
  });

  it("keeps what is disputed, let go and paid apart, each in words", () => {
    const c = context();
    c.data = copy(list.en);
    Object.assign(c.data.rows[2], { state: "disputed" });
    c.data.closed.push({ ...copy(c.data.closed[0]), id: "promise-7", state: "given_up", name: "Tia Umpama", what: "kamera" });
    const shown = screen(c);
    expect(text(find(shown, "disputed-box")!)).toContain("Kopi Tiga");
    expect(text(find(shown, "disputed-box")!)).toContain(WORDS.en.promises.disputedWhy);
    expect(keeps(shown)).toContain("promise-3-right");
    expect(text(find(shown, "gone-box")!)).toContain("Tia Umpama");
    expect(text(find(shown, "paid-box")!)).toContain("Dewi Contoh");
    expect(groups(c.data.rows, "2027-03-06").due.map((p: Row) => p.person)).toEqual(["K01", "K02", "K05"]);
  });

  it("with nothing on the list says so and shows no figure", () => {
    const c = context("id");
    Object.assign(c, { data: { ...copy(list.id), rows: [], closed: [], ask: null, open: 0, late: 0, texts: { people: [], why_not: null, left_out: [] } } });
    const seen = text(screen(c));
    expect(seen).toContain("Tidak ada yang belum masuk.");
    expect(seen).not.toContain("Rp0");
    expect(seen).not.toContain(after.id.after_text);
  });

  it("shows a long list in parts and says how many more there are", async () => {
    const c = context();
    c.data = copy(list.en);
    c.data.rows = Array.from({ length: 30 }, (_, n) => ({ ...copy(list.en.rows[0]), id: `promise-${n + 10}`, person: `P${n}`, name: `Person ${n}`, parts: [] }));
    expect(text(screen(c))).toContain("Show more (25)");
    await press(c, "show-more");
    expect(text(screen(c))).toContain("Show more (5)");
  });

  it("a name that looks like markup stays words", () => {
    const c = context();
    c.data = copy(list.en);
    c.data.rows[0].name = "<img src=x onerror=alert(1)>";
    const shown = screen(c);
    expect(text(shown)).toContain("<img src=x onerror=alert(1)>");
    expect(all(shown).some((n) => n.tag === "img")).toBe(false);
  });

  it("writes one thing down at a time: all, a part on a day, a promised day, wrong, let go, a correction", async () => {
    const c = context();
    Object.assign(c.box, { "promise-1-came": "250.000", "promise-1-came-on": "2027-03-05", "promise-1-named": "2027-03-12", "promise-1-fix-what": "foto nikah", "promise-1-fix-amount": "1.400.000", "promise-1-fix-due": "2027-03-01" });
    for (const keep of ["all", "part", "name-day", "wrong", "let-go", "fix-save"]) await press(c, `promise-1-${keep}`);
    expect(c.done.map(([, body]) => body)).toEqual([{ came: 1000000 }, { came: 250000, came_on: "2027-03-05" }, { promised: "2027-03-12" }, { disputed: true }, { given_up: true }, { amount: 1400000 }]);
    c.box["promise-1-came"] = "banyak";
    await press(c, "promise-1-part");
    expect(c.done.at(-1)).toEqual(["refuse", "promise-1", "needAmount"]);
  });

  it("changes the person and the kind of what was written, and sends only what is different", async () => {
    const c = context();
    const row = list.en.rows.find((r: Row) => r.id === "promise-1");
    const shown = screen(c);
    for (const [keep, value] of [["who", row.person], ["kind", row.kind]]) {
      const chosen = all(find(shown, `promise-1-fix-${keep}`)!).filter((n) => n.tag === "option" && n.attrs.selected);
      expect(chosen.map((n) => n.attrs.value), keep).toEqual([value]);
    }
    const other = people.en.people.find((p: Row) => p.alias !== row.person).alias;
    Object.assign(c.box, { "promise-1-fix-who": row.person, "promise-1-fix-kind": row.kind, "promise-1-fix-what": row.what, "promise-1-fix-amount": String(row.amount), "promise-1-fix-due": row.due });
    await press(c, "promise-1-fix-save");
    expect(c.done.at(-1)).toEqual(["refuse", "promise-1", "nothingChanged"]);
    Object.assign(c.box, { "promise-1-fix-who": other, "promise-1-fix-kind": "rent" });
    await press(c, "promise-1-fix-save");
    expect(c.done.at(-1)).toEqual(["/promises/promise-1", { kind: "rent", person: other }]);
  });
});

describe("has any of this come in?", () => {
  it("takes the answer for those who are ticked or for nobody, never by silence", async () => {
    const c = context();
    expect(main(screen(c))).toEqual(["came-in-save"]);
    await press(c, "came-in-save");
    expect(c.done.at(-1)).toEqual(["refuse", "came-in", "needTick"]);
    await press(c, "came-in-none");
    expect(c.done.at(-1)).toEqual(["/came-in", { day: "2027-03-06", came: [] }]);
    c.box["in-K03"] = true;
    await press(c, "came-in-none");
    expect(c.done.at(-1)).toEqual(["refuse", "came-in", "needNoTick"]);
    await press(c, "came-in-save");
    expect(c.done.at(-1)).toEqual(["/came-in", { day: "2027-03-06", came: ["K03"] }]);
  });

  it("writes a part down for one thing, and takes a part back while the core allows it", async () => {
    const c = context();
    Object.assign(c.box, { "part-of": "promise-3", "part-came": "100.000" });
    await press(c, "part-save");
    expect(c.done.at(-1)).toEqual(["/promises/promise-3", { came: 100000 }]);
    // The one that is paid in full can be taken back too.
    expect(keeps(screen(c)).filter((k) => String(k).startsWith("back-"))).toEqual(["back-promise-1-1", "back-promise-4-1"]);
    await press(c, "back-promise-4-1");
    expect(c.done.at(-1)).toEqual(["/promises/promise-4", { take_back: 1 }]);
    for (const row of [...(c.data = copy(list.en)).rows, ...c.data.closed]) for (const p of row.parts) p.can_take_back = false;
    expect(text(screen(c))).not.toContain(WORDS.en.promises.justIn);
  });

  it("shows no text before the answer, with the core's reason", () => {
    const c = context();
    expect(text(screen(c))).toContain(list.en.texts.why_not);
    expect(keeps(screen(c)).some((k) => String(k).startsWith("text-"))).toBe(false);
  });
});

describe("one text for one person", () => {
  it("prepares it on a press, shows one, and says how many come after it", async () => {
    const c = context();
    c.data = answered("en", null);
    expect(text(screen(c))).toContain(`${WORDS.en.promises.others.replace("{n}", "1")}`);
    c.answer = made.en;
    await press(c, "text-write");
    expect(c.done.at(-1)).toEqual(["/promise-text", { person: "K01", text: null }]);
    expect(c.promises!.front).toBe("K01");
    await press(c, "text-skip");
    expect(textsToDo(c.data, [], c.promises).map((t: Row) => t.person)).toEqual(["K03"]);
  });

  it("shows the exact text with what it leaves out before the button; it can be changed, copied and opened", async () => {
    const c = context();
    c.data = answered();
    c.messages = [ready];
    const words = "Rina Contoh says this is wrong: album. The text leaves it out.";
    c.data.texts.left_out = [{ person: "K01", words }];
    const shown = screen(c);
    const seen = text(shown);
    expect(seen.indexOf(words)).toBeGreaterThan(0);
    expect(seen.indexOf(words)).toBeLessThan(seen.indexOf(WORDS.en.hand.open));
    expect(main(shown)).toEqual(["hand-9-open"]);
    // Nobody may read that a machine wrote it: plain code did, or the owner.
    expect(seen).not.toMatch(/\bAI\b/);
    await press(c, "hand-9-copy");
    expect(c.done).toEqual([["/hand/hand-9/open", { again: false }], ["copied", ready.text]]);
    c.box[`hand-9-own-${ready.text.length}`] = "Halo Rina, Rp1.000.000 ya";
    await press(c, "hand-9-use");
    expect(c.done.at(-1)).toEqual(["/promise-text", { person: "K01", text: "Halo Rina, Rp1.000.000 ya" }]);
  });

  it("asks once if a bare number is money, and sends the answer with the same words", async () => {
    const c = context();
    c.data = answered();
    c.messages = [ready];
    const box = `hand-9-own-${ready.text.length}`;
    c.box[box] = "Halo Rina, 1jt ke rekening 1234567890";
    c.answer = false;
    await press(c, "hand-9-use");
    expect(c.done.at(-1)).toEqual(["/promise-text", { person: "K01", text: c.box[box] }]);
    c.problem = { id: "text", text: "Is 1234567890 an amount of money?", ask: "1234567890" };
    expect(text(screen(c))).toContain(c.problem.text);
    await press(c, "number-no");
    expect(c.done.at(-1)).toEqual(["/promise-text", { person: "K01", text: c.box[box], numbers: { 1234567890: false } }]);
    // A second number keeps the first answer. Other words are asked about afresh.
    c.problem = { id: "text", text: "Is 4455 an amount of money?", ask: "4455" };
    await press(c, "number-yes");
    expect((c.done.at(-1)![1] as Row).numbers).toEqual({ 1234567890: false, 4455: true });
    c.problem = null;
    expect(find(screen(c), "number-no")).toBeUndefined();
    c.box[box] = "Halo Rina, 1jt ya";
    await press(c, "hand-9-use");
    expect(c.done.at(-1)).toEqual(["/promise-text", { person: "K01", text: "Halo Rina, 1jt ya" }]);
  });

  it("copies nothing when the core says no", async () => {
    const c = context();
    c.data = answered();
    Object.assign(c, { messages: [ready], answer: false });
    await press(c, "hand-9-copy");
    expect(c.done).toEqual([["/hand/hand-9/open", { again: false }]]);
  });

  it("asks what happened to one that was opened before anybody else's text", async () => {
    const opened = { ...ready, id: "hand-8", person: "K03", name: "Kopi Tiga", state: "opened", question: "Did you send it?", warns: "You opened this on 4 March. It may be out already." };
    const c = context();
    c.data = answered("en", null);
    c.data.rows[2].text = { id: "hand-8", state: "opened", words: "Opened on Thursday 4 March, not known if sent" };
    c.messages = [opened];
    expect(main(screen(c))).toEqual(["hand-8-sent"]);
    expect(keeps(screen(c))).not.toContain("hand-8-copy");
    await press(c, "hand-8-not-sent");
    expect(c.done.at(-1)).toEqual(["/hand/hand-8/answer", { answer: "not_sent" }]);
  });

  it("shows a refusal in the core's own words, beside the button that was pressed", async () => {
    const c = context();
    c.data = answered("en", null);
    c.problem = { id: "text-of-K02", text: "A text to this person was opened less than three days ago." };
    const shown = screen(c);
    const card = all(shown).filter((n) => n.tag === "li").find((n) => find(n, "text-of-K02"))!;
    expect(text(card)).toContain(c.problem.text);
    c.problem = { id: "text", text: "Rina Contoh has no written permission to get messages." };
    await press(c, "text-people");
    expect(c.done.at(-1)).toEqual(["go", "people"]);
  });
});

describe("adding", () => {
  it("adds one for a new or a known person, and asks for what is missing", async () => {
    const c = context();
    Object.assign(c.box, { "add-name": "Andi Contoh", "add-what": "dua kotak kue", "add-kind": "preorder", "add-amount": "170.000" });
    await press(c, "add-save");
    expect(c.done.at(-1)).toEqual(["refuse", "add", "needDay"]);
    c.box["add-due"] = "2027-03-10";
    await press(c, "add-save");
    expect(c.done.at(-1)).toEqual(["/promises", example("promise-add").request]);
    // After a "no" the owner can say that it is somebody else.
    Object.assign(c.box, { "add-name": "Andi Contoh", "add-what": "kue", "add-amount": "170.000", "add-due": "2027-03-10" });
    c.answer = false;
    await press(c, "add-save");
    expect(find(screen(c), "add-else")).toBeDefined();
    Object.assign(c.box, { "add-who": "K02", "add-second": true });
    await press(c, "add-save");
    expect(c.done.at(-1)![1]).toMatchObject({ person: "K02", again: true });
  });

  it("reads a paste, asks about every line that is not sure, and adds only on the press", async () => {
    const c = context();
    Object.assign(c, { answer: lines.en });
    Object.assign(c.box, { "paste-text": lines.request.text, "paste-kind": "service" });
    await press(c, "paste-show");
    expect(c.done.at(-1)).toEqual(["/promise-lines", { text: lines.request.text, kind: "service", add: false }]);
    const shown = screen(c);
    const seen = text(shown);
    for (const l of lines.en.lines) expect(seen).toContain(l.problem ?? l.what);
    expect(seen).toContain(lines.en.says);
    c.box["line-6-due"] = "2027-03-15";
    for (const keep of ["line-4-150000", "line-5-K03", "line-6-due-use", "line-7-name-0", "line-3-second", "line-9-450000", "line-10-owed"]) await press(c, keep);
    expect(c.done.at(-1)![1]).toEqual({ text: lines.request.text, kind: "service", amounts: { 4: 150000, 9: 450000 }, owed: [10], who: { 5: "K03" }, dues: { 6: "2027-03-15" }, names: { 7: "kak Lulu" }, again: [3], add: false });
    await press(c, "paste-add");
    expect(c.done.at(-1)![1]).toMatchObject({ add: true, amounts: { 4: 150000, 9: 450000 } });
    // What was not added stays in the box.
    expect(c.box["paste-text"].split("\n")).toHaveLength(8);
  });

  it("shows the lines again instead of adding what was changed in the box", async () => {
    const c = context();
    Object.assign(c, { answer: lines.en });
    c.box["paste-text"] = lines.request.text;
    c.box["paste-kind"] = "service";
    await press(c, "paste-show");
    c.box["paste-text"] = "Rina, album, 400rb, 9";
    await press(c, "paste-add");
    expect(c.done.at(-1)![1]).toMatchObject({ add: false, text: "Rina, album, 400rb, 9" });
  });
});

describe("what came in after a text", () => {
  it("says after and never because, with what it does not prove beside it", () => {
    for (const lang of ["en", "id"]) {
      const seen = text(screen(context(lang)));
      expect(seen).toContain(after[lang].after_text);
      expect(seen).toContain(after[lang].says);
    }
    expect(JSON.stringify([WORDS.en.promises, WORDS.id.promises])).not.toMatch(/because of|karena/i);
  });

  it("writes a sum as the core does, and both languages have the same words", () => {
    expect([rupiah(1400000, "en"), rupiah(1400000, "id")]).toEqual(["Rp1,400,000", "Rp1.400.000"]);
    expect(Object.keys(WORDS.id.promises)).toEqual(Object.keys(WORDS.en.promises));
    expect(JSON.stringify([WORDS.en.promises, WORDS.id.promises])).not.toMatch(/\b(API|webhook|sync|token|SKU|margin|AI)\b/i);
  });

  it("while something is being saved no button can be pressed", () => {
    const c = context();
    c.locked = true;
    expect(all(screen(c)).filter((n) => n.tag === "button").every((n) => n.attrs.disabled === true)).toBe(true);
  });
});

describe("money that may have come in and is on no list (T-VF-975)", () => {
  it("stands in front of the row with the one press that ends it", async () => {
    for (const lang of ["en", "id"]) {
      const c = context(lang);
      c.data = answered(lang, null);
      const words = "look first";
      const row = c.data.rows[0];
      Object.assign(row, { look: true, waits: words });
      const shown = screen(c);
      expect(text(shown).split(words).length - 1).toBe(1);
      expect(keeps(shown).filter((keep) => String(keep).endsWith("-looked"))).toEqual([`${row.id}-looked`]);
      await (find(shown, `${row.id}-looked`)!.attrs.onclick as () => unknown)();
      expect(c.done.at(-1)).toEqual([`/promises/${row.id}`, { looked: true }]);
    }
  });
});
