import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// Addresses and permission on the screens (T-UX-962), fed with the frozen example data.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = async (name: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}

const { people, personBody } = await load("people.js");
const { severalPeople } = await load("several.js");
const { inbox, decide } = await load("inbox.js");
const { WORDS } = await load("words.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
const text = (node: Node | string | number): string => (typeof node === "object" ? node.children.map(text).join(" ") : String(node));
const find = (screen: Node, keep: string) => all(screen).find((n) => n.tag === "button" && n.attrs["data-keep"] === keep);
const press = async (screen: Node, keep: string) => {
  const found = find(screen, keep);
  expect(found, keep).toBeDefined();
  await (found!.attrs.onclick as () => unknown)();
};

function context(lang = "en") {
  const sent: [string, unknown][] = [];
  const box: Record<string, string> = {};
  const c = {
    sent,
    box,
    w: WORDS[lang],
    lang,
    check: null as unknown,
    several: null as unknown,
    problem: null,
    locked: false,
    answer: { check: [] } as unknown,
    value: (name: string) => box[name],
    fill: () => {},
    send: async (_id: string, where: string, body: unknown) => (sent.push([where, body]), c.answer),
    refuse: (_id: string, word: string) => void sent.push(["refuse", word]),
    keepCheck: (value: unknown) => void (c.check = value),
    keepSeveral: (value: unknown) => void (c.several = value),
  };
  return c;
}

const list = () => example("people").en;

describe("addresses and permission (T-UX-962)", () => {
  it("says in words who has a permission, and takes one press and one question how", async () => {
    const c = context();
    const data = list();
    const screen = people(data, c) as Node;
    for (const p of data.people) expect(text(screen)).toContain(p.permission_text);
    expect(text(screen)).toContain("0812-0000-0011 · sari@contoh.example");
    const without = data.people.filter((p: { agreed: unknown }) => !p.agreed).map((p: { alias: string }) => p.alias);
    await press(screen, "all-agreed-contract");
    expect(c.sent).toEqual([["/people-agreed", { aliases: without, how: "contract", words: null }]]);
    await press(screen, `unagree-${data.people[0].alias}`);
    expect(c.sent.at(-1)).toEqual([`/people/${data.people[0].alias}`, { not_agreed: true }]);
    await press(screen, `agreed-${without[0]}-own`);
    expect(c.sent.at(-1)).toEqual(["refuse", "needHow"]);
    c.box[`agreed-${without[0]}-words`] = "at the gate";
    await press(people(data, c) as Node, `agreed-${without[0]}-own`);
    expect(c.sent.at(-1)).toEqual([`/people/${without[0]}`, { agreed: { how: "other", words: "at the gate" } }]);
  });

  it("shows the old and the new address before the new one is saved", async () => {
    const c = context();
    const data = list();
    const p = data.people[0];
    c.answer = example("people-change").en;
    Object.assign(c.box, { [`${p.alias}-name`]: p.name, [`${p.alias}-day`]: "1", [`${p.alias}-amount`]: "1500000", [`${p.alias}-phone`]: "0812-0000-0013" });
    await press(people(data, c) as Node, `save-${p.alias}`);
    const body = { name: p.name, due_day: 1, amount: 1500000, phone: "0812-0000-0013", email: "" };
    expect(c.sent).toEqual([[`/people/${p.alias}`, body]]);
    const screen = people(data, c) as Node;
    expect(text(screen)).toContain("0812-0000-0011");
    expect(text(screen)).toContain("0812-0000-0013");
    await press(screen, `seen-${p.alias}`);
    expect(c.sent.at(-1)).toEqual([`/people/${p.alias}`, { ...body, seen: true }]);
    expect(c.check).toBeNull();
  });

  it("sends a phone only when one is written, or one is to be taken off", () => {
    const form = { name: "Sari", day: "1", amount: "5", phone: "", email: "" };
    expect(personBody(form).body).toEqual({ name: "Sari", due_day: 1, amount: 5 });
    expect(personBody(form, { phone: "0812-0000-0011", email: null }).body.phone).toBe("");
  });

  it("asks for own words only for another way, and never saves words that were hidden", async () => {
    const c = context();
    const data = { ...list(), people: [] };
    const boxes = () => all(people(data, c) as Node).filter((n) => n.attrs["data-keep"] === "add-agreed-words");
    for (const how of ["", "said_so", "contract", "wrote_first"]) {
      c.box["add-agreed"] = how;
      expect(boxes(), how).toHaveLength(0);
    }
    c.box["add-agreed"] = "other";
    expect(boxes()).toHaveLength(1);
    // Typed, then another answer chosen: the words go nowhere.
    Object.assign(c.box, { "add-name": "Sari", "add-day": "1", "add-amount": "5", "add-agreed": "said_so", "add-agreed-words": "at the gate" });
    await press(people(data, c) as Node, "add-person");
    expect(c.sent.at(-1)).toEqual(["/people", { name: "Sari", due_day: 1, amount: 5, agreed: { how: "said_so", words: null } }]);
  });

  it("asks once for a whole paste", async () => {
    const c = context();
    const frozen = example("people-lines");
    c.box["several-text"] = frozen.request.text;
    c.several = { text: frozen.request.text, chosen: {}, read: frozen.en };
    expect(all(severalPeople(c) as Node).filter((n) => n.tag === "select")).toHaveLength(1);
    c.box["several-agreed"] = "said_so";
    c.answer = frozen.en;
    await press(severalPeople(c) as Node, "several-add");
    expect(c.sent[0]).toEqual(["/people-lines", { text: frozen.request.text, chosen: {}, add: true, agreed: { how: "said_so", words: null } }]);
  });

  it("names on the card who gets nothing yet and the words a new number also gets", async () => {
    for (const lang of ["en", "id"]) {
      const c = context(lang);
      const data = example("decisions")[lang];
      const card = data.open.find((d: { kind: string }) => d.kind === "approve_automation");
      const screen = inbox({ ...data, open: [card] }, c, c.w, c) as Node;
      for (const one of card.reach) expect(text(screen)).toContain(one.text);
      expect(text(screen)).toContain(card.first_words);
      const without = card.reach.filter((r: { agreed: boolean }) => !r.agreed).map((r: { alias: string }) => r.alias);
      await press(screen, `agree-${card.id}-said_so`);
      expect(c.sent).toEqual([["/people-agreed", { aliases: without, how: "said_so", words: null }]]);
    }
  });

  it("counts and ticks only those a card can reach", () => {
    const c = context();
    const data = example("decisions").en;
    const card = structuredClone(data.open.find((d: { kind: string }) => d.kind === "send_messages"));
    card.messages.length = 2;
    card.reach = card.messages.map((m: { to: { alias: string; name: string } }, i: number) => ({ ...m.to, address: null, agreed: i === 0, gets: i === 0, text: i === 0 ? "No number yet." : "Gets nothing yet" }));
    const screen = inbox({ ...data, open: [card] }, c, c.w, c) as Node;
    const ticks = all(screen).filter((n) => n.attrs["data-leave"]).map((n) => n.attrs["data-leave"]);
    expect(ticks).toEqual([card.messages[0].to.alias]);
    // The one who could get it is left out: that leaves nobody.
    expect(decide(card, "send", { leaveOut: [card.messages[0].to.alias] })).toEqual({ missing: "nobody" });
    const none = { ...card, reach: card.reach.map((r: object) => ({ ...r, agreed: false, gets: false })), options: [{ answer: "dont_send", label: "Not today", recommended: false }] };
    const open = inbox({ ...data, open: [none] }, c, c.w, c) as Node;
    expect(all(open).filter((n) => n.attrs["data-leave"])).toEqual([]);
    expect(all(open).find((n) => n.attrs["data-keep"] === `agree-${card.id}`)?.attrs.open).toBe(true);
    expect(find(open, `answer-${card.id}-send`)).toBeUndefined();
  });
});
