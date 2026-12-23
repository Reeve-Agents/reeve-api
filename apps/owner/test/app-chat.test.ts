import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// The practice chat (T-UX-952) and the receipts (T-UX-953), fed with the frozen example data.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = async (name: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}

const { chat, messageId, sent } = await load("chat.js");
const { receipts } = await load("receipts.js");
const { WORDS } = await load("words.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
const text = (node: Node | string | number): string => (typeof node === "object" ? node.children.map(text).join(" ") : String(node));

function context(lang = "en", chosen: string | null = null) {
  const calls: unknown[][] = [];
  const typed: Record<string, string> = {};
  let works = true;
  return {
    calls,
    typed,
    chosen,
    w: WORDS[lang],
    problem: null,
    locked: false,
    fail: () => (works = false),
    value: (name: string) => typed[name],
    choose: (alias: string) => void calls.push(["choose", alias]),
    refuse: (_id: string, word: string) => void calls.push(["refuse", word]),
    send: async (_id: string, where: string, body: unknown) => (calls.push([where, body]), works),
  };
}

const press = async (screen: Node, keep: string) => {
  const found = all(screen).find((n) => n.tag === "button" && n.attrs["data-keep"] === keep);
  expect(found, keep).toBeDefined();
  await (found!.attrs.onclick as () => unknown)();
};

describe("practice chat (T-UX-952)", () => {
  const data = example("chat");

  it("shows both sides, says it is practice and says who wrote STOP (EN and ID)", () => {
    for (const lang of ["en", "id"]) {
      for (const thread of data[lang].threads) {
        const screen = chat(data[lang], context(lang, thread.person.alias)) as Node;
        expect(text(screen)).toContain(data[lang].notice);
        for (const m of thread.messages) expect(text(screen)).toContain(m.text);
        expect(text(screen).includes(WORDS[lang].saidStop)).toBe(thread.stopped);
      }
    }
  });

  it("sends what the customer writes once, with the same id on a second try", async () => {
    const c = context();
    await press(chat(data.en, c) as Node, "send-K01");
    expect(c.calls).toEqual([["refuse", "needMessage"]]);
    c.typed["say-K01"] = " Can I pay on the 5th? ";
    c.fail();
    await press(chat(data.en, c) as Node, "send-K01");
    await press(chat(data.en, c) as Node, "send-K01");
    const [first, second] = c.calls.slice(1) as [string, { text: string; message_id: string }][];
    expect(first![0]).toBe(example("chat-say").path.replace("/api/v1", ""));
    expect(first![1].text).toBe(example("chat-say").request.text);
    expect(second![1].message_id).toBe(first![1].message_id);
    // Once it got through, the same words again are a new message.
    sent("K01", "Can I pay on the 5th?");
    expect(messageId("K01", "Can I pay on the 5th?")).not.toBe(first![1].message_id);
  });
});

describe("receipts (T-UX-953)", () => {
  const data = example("receipts");

  it("lists every step with its time and number, and says if the chain adds up (EN and ID)", () => {
    for (const lang of ["en", "id"]) {
      const shown = text(receipts(data[lang], context(lang)) as Node);
      expect(shown).toContain(data[lang].message);
      expect(shown).toContain(WORDS[lang].addsUp);
      for (const r of data[lang].receipts) for (const part of [r.text, r.when.text, r.fingerprint, String(r.number)]) expect(shown).toContain(part);
    }
  });

  it("raises it when the chain does not add up", () => {
    const screen = receipts({ ...data.en, adds_up: false }, context()) as Node;
    expect(text(screen)).toContain("The receipts do not add up");
    expect(all(screen).some((n) => n.attrs.role === "alert")).toBe(true);
  });
});
