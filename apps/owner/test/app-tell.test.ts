import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// "Tell Reeve what you want" and the people list (T-UX-951), fed with the frozen example data.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = async (name: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));
const route = (name: string) => example(name).path.replace("/api/v1", "");

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}

const { tell } = await load("tell.js");
const { today } = await load("today.js");
const { people, personBody } = await load("people.js");
const { WORDS } = await load("words.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
const text = (node: Node | string | number): string => (typeof node === "object" ? node.children.map(text).join(" ") : String(node));

function context(lang = "en") {
  const sent: [string, unknown][] = [];
  const typed: Record<string, string> = {};
  return {
    sent,
    typed,
    w: WORDS[lang],
    status: example("status")[lang],
    problem: null,
    locked: false,
    value: (name: string) => typed[name],
    send: async (_id: string, where: string, body: unknown) => (sent.push([where, body]), true),
    refuse: (_id: string, word: string) => void sent.push(["refuse", word]),
    go: () => {},
    open: () => {},
  };
}

const press = async (screen: Node, keep: string) => {
  const found = all(screen).find((n) => n.tag === "button" && n.attrs["data-keep"] === keep);
  expect(found, keep).toBeDefined();
  await (found!.attrs.onclick as () => unknown)();
};

describe("tell Reeve (T-UX-951)", () => {
  it("starts an empty day with one box and sends the owner's words as frozen", async () => {
    const c = context();
    const empty = { ...example("home").en, automations: [], attention: [], activity: [], leaving_soon: [] };
    const screen = today(empty, null, c) as Node;
    expect(text(screen)).toContain("What should Reeve do for you?");
    await press(screen, "tell-send");
    c.typed["tell-words"] = example("tell").request.words;
    await press(screen, "tell-send");
    expect(c.sent).toEqual([["refuse", "needWords"], [route("tell"), example("tell").request]]);
  });

  it("asks one question with its recommended answer", async () => {
    const c = context();
    const asked = example("tell-question").en;
    const screen = tell(asked, [], c) as Node;
    expect(text(screen)).toContain(asked.question.question);
    const main = all(screen).filter((n) => n.attrs.class === "btn btn-main");
    expect(main.map(text).join()).toContain("The rent");
    await press(screen, "tell-invoice");
    expect(c.sent).toEqual([["/tell/tell-1", { answer: "invoice" }]]);
  });

  it("asks who it is for and goes on only once somebody is there", async () => {
    const c = context();
    const busy = example("tell-now").en.current;
    expect(all(tell(busy, [], c) as Node).some((n) => n.attrs["data-keep"] === "tell-go-on")).toBe(false);
    await press(tell(busy, example("people").en.people, c) as Node, "tell-go-on");
    expect(c.sent).toEqual([["/tell/tell-1", { go_on: true }]]);
  });

  it("shows the whole proposal, and saying yes approves nothing (EN and ID)", async () => {
    for (const lang of ["en", "id"]) {
      const c = context(lang);
      const made = example("tell")[lang];
      const screen = tell(made, [], c) as Node;
      const p = made.proposal;
      for (const part of [p.name, p.goal, ...p.does_alone, ...p.asks_first, ...p.never_does, p.message_example, p.cost, p.first_run.text]) {
        expect(text(screen)).toContain(part);
      }
      expect(all(screen).some((n) => n.attrs.type === "password")).toBe(false);
      await press(screen, "tell-yes");
      expect(c.sent).toEqual([[route("tell-answer"), example("tell-answer").request]]);
    }
    const waiting = tell(example("tell-answer").en, [], context()) as Node;
    expect(all(waiting).some((n) => n.tag === "a" && n.attrs.href === "#decisions")).toBe(true);
    expect(all(waiting).some((n) => n.attrs["data-keep"] === "tell-yes")).toBe(false);
  });
});

describe("people (T-UX-951)", () => {
  it("reads rupiah with separators and refuses the rest", () => {
    // The screen does not send an address or a permission yet (T-UX-962).
    const { phone, email, agreed, ...request } = example("people-add").request;
    expect(personBody({ name: request.name, day: "1", amount: "1.400.000" })).toEqual({ body: request });
    expect(personBody({ name: "Rina Umpama", day: "1", amount: "1,400,000" })).toEqual({ body: request });
    for (const amount of ["", "1.5", "-5", "12abc", "0"]) {
      expect(personBody({ name: "Rina Umpama", day: "1", amount })).toEqual({ missing: "needAmount", field: "amount" });
    }
    expect(personBody({ name: "Rina Umpama", day: "32", amount: "5" })).toEqual({ missing: "needDayNumber", field: "due_day" });
    expect(personBody({ name: " ", day: "1", amount: "5" })).toEqual({ missing: "needPersonName", field: "name" });
  });

  it("lists everyone, says who wrote STOP, and marks as paid with the frozen call", async () => {
    const c = context();
    const data = example("people").en;
    const screen = people(data, c) as Node;
    for (const p of data.people) for (const part of [p.name, p.amount_text, p.next_due.text]) expect(text(screen)).toContain(part);
    expect(text(screen)).toContain("They wrote STOP.");
    await press(screen, "paid-K01");
    await press(screen, "remove-K02");
    expect(c.sent).toEqual([["/people/K01", { paid: true }], ["/people/K02", { remove: true }]]);
  });
});

describe("changing a proposal (T-UX-951)", () => {
  it("says why a change was refused right at its button, and names the line about AI", () => {
    for (const lang of ["en", "id"]) {
      const c = { ...context(lang), problem: { id: "change", text: "NOT-LIKE-THIS" } };
      const screen = tell(example("tell")[lang], [], c) as Node;
      const fold = all(screen).find((n) => n.tag === "details" && n.attrs["data-keep"] === "change")!;
      expect(text(fold)).toContain("NOT-LIKE-THIS");
      expect(text(fold)).toContain("AI");
    }
  });
});
