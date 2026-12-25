import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// The messages the owner sends by hand (T-UX-980), fed with the frozen example data.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = async (name: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}

const { hand, handLine, day } = await load("hand.js");
const { WORDS } = await load("words.js");
const { today } = await load("today.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
const text = (node: Node | string | number): string => (typeof node === "object" ? node.children.map(text).join(" ") : String(node));
const buttons = (screen: Node) => all(screen).filter((n) => n.tag === "button");
const keeps = (screen: Node) => buttons(screen).map((n) => n.attrs["data-keep"]);
const main = (screen: Node) => buttons(screen).filter((n) => String(n.attrs.class).includes("btn-main")).map((n) => n.attrs["data-keep"]);

const list = example("hand");
const practice = example("hand-open");
const link = example("hand-open-link");

function context(answer: unknown = {}, lang = "en") {
  const done: unknown[][] = [];
  const c = {
    done,
    answer,
    lang,
    w: WORDS[lang],
    status: { open_decisions: 0 },
    hand: null as Record<string, any> | null,
    problem: null,
    locked: false,
    go: (name: string) => void done.push(["go", name]),
    keepHand: (value: Record<string, any> | null) => void (c.hand = value),
    outside: () => {
      done.push(["tab asked for"]);
      return { go: (to: string) => void done.push(["tab goes", to]), drop: () => void done.push(["tab dropped"]) };
    },
    send: async (_id: string, where: string, body: unknown) => (done.push([where, body]), c.answer),
  };
  return c;
}

type Context = ReturnType<typeof context>;
const screen = (c: Context, data = list.en) => hand(data, c) as Node;
const press = async (c: Context, keep: string) => {
  const found = buttons(screen(c)).find((n) => n.attrs["data-keep"] === keep);
  expect(found, keep).toBeDefined();
  await (found!.attrs.onclick as () => unknown)();
};

describe("the messages to send by hand", () => {
  it("shows each exact text with one button, or the reason there is none", () => {
    for (const lang of ["en", "id"]) {
      const c = context({}, lang);
      const shown = screen(c, list[lang]);
      const seen = text(shown);
      expect(seen).toContain(list[lang].says);
      for (const m of list[lang].messages) expect(seen).toContain(m.text);
      expect(seen).toContain(list[lang].messages[3].why_not);
      expect(seen).toContain(list[lang].follow.still_open_text);
      expect(seen).toContain(list[lang].follow.came_in_text);
      expect(keeps(shown)).not.toContain("hand-4-open");
      expect(keeps(shown)).toContain("hand-1-open");
      // One next step: the answer that is owed.
      expect(main(shown)).toEqual(["hand-2-sent"]);
    }
  });

  it("opens with one press: the tab first, then the question to the program, and keeps no link", async () => {
    const c = context(link.en);
    await press(c, "hand-1-open");
    expect(c.done).toEqual([["tab asked for"], ["/hand/hand-1/open", { again: false }], ["tab goes", link.en.link]]);
    expect(c.hand).toBeNull();
    expect(JSON.stringify(screen(c))).not.toContain("wa.me");
  });

  it("shows the practice page in practice, and opens nothing", async () => {
    const c = context(practice.en);
    await press(c, "hand-1-open");
    expect(c.done.at(-1)).toEqual(["tab dropped"]);
    const seen = text(screen(c));
    expect(seen).toContain(practice.en.practice.says);
    expect(seen).toContain("To Sari Contoh.");
  });

  it("drops the tab when the program says no", async () => {
    const c = context(false);
    await press(c, "hand-1-open");
    expect(c.done.at(-1)).toEqual(["tab dropped"]);
    expect(c.hand).toBeNull();
  });

  it("asks for a second yes before it opens a message that may be out already", async () => {
    const c = context(link.en);
    await press(c, "hand-2-open");
    expect(c.done).toEqual([]);
    expect(text(screen(c))).toContain(list.en.messages[1].warns);
    await press(c, "hand-2-leave");
    expect(keeps(screen(c))).toContain("hand-2-open");
    await press(c, "hand-2-open");
    await press(c, "hand-2-yes-again");
    expect(c.done[1]).toEqual(["/hand/hand-2/open", { again: true }]);
  });

  it("writes down what the owner says: sent, not sent, later, and whether the money came in", async () => {
    const c = context({ message: "" });
    for (const keep of ["hand-2-sent", "hand-2-not-sent", "hand-2-later", "hand-3-came-in", "hand-3-not-in"]) await press(c, keep);
    expect(c.done).toEqual([
      ["/hand/hand-2/answer", { answer: "sent" }],
      ["/hand/hand-2/answer", { answer: "not_sent" }],
      ["/hand/hand-2/answer", { answer: "later" }],
      ["/hand/hand-3/came-in", { paid: true }],
      ["/hand/hand-3/came-in", { paid: false }],
    ]);
  });

  it("folds away what is answered, and says when there is nothing to send", () => {
    const sent = { ...list.en.messages[2], asks_came_in: null };
    const shown = screen(context(), { ...list.en, messages: [sent] });
    const fold = all(shown).find((n) => n.tag === "details")!;
    expect(text(fold)).toContain(sent.text);
    expect(text(shown)).toContain(WORDS.en.hand.none);
    expect(text(shown)).toContain("Already answered (1)");
  });

  it("names a day without moving it", () => {
    expect(day("2027-04-05", "en")).toBe("5 April");
    expect(day("2027-03-01", "id")).toBe("1 Maret");
  });

  it("puts one line on Today while something waits, and none when nothing does", async () => {
    const c = context();
    const line = handLine(list.en, c) as Node;
    expect(text(line)).toContain("3 messages wait for you to send them.");
    expect(text(line)).toContain(list.en.follow.still_open_text);
    expect(main(line)).toEqual(["to-hand"]);
    (buttons(line)[0]!.attrs.onclick as () => unknown)();
    expect(c.done).toEqual([["go", "hand"]]);
    // A decision waits: that is the next step, not this one.
    expect(main(handLine(list.en, { ...c, status: { open_decisions: 1 } }) as Node)).toEqual([]);
    const quiet = { ...list.en, open: 0, messages: [], follow: { ...list.en.follow, still_open: [] } };
    expect(handLine(quiet, c)).toBeNull();
    expect(handLine(undefined, c)).toBeNull();
  });

  it("says on the day that messages get ready, never that they leave", () => {
    const home = example("home").en;
    const leaving = { id: "x", to: { alias: "K01", name: "Sari Contoh" }, text: "Halo", leaves: { at: 2, text: "Friday 29 January, 08:10" }, by_itself: false };
    for (const lang of ["en", "id"]) {
      const w = WORDS[lang];
      const c = { ...context({}, lang), status: { mode: "running", open_decisions: 0, now: { at: 1 } }, chosen: null, value: () => "" };
      const seen = (byHand: boolean) => text(today({ ...home, by_hand: byHand, leaving_soon: [leaving] }, null, c) as Node);
      expect(seen(true)).toContain(w.hand.soon);
      expect(seen(true)).toContain(`${w.hand.readyAt} Friday 29 January, 08:10`);
      for (const words of [w.aboutToLeave, w.leavesAt]) {
        expect(seen(true)).not.toContain(words);
        expect(seen(false)).toContain(words);
      }
    }
  });
});
