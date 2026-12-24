import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// How much Reeve asks, saved answers and facts (T-UX-958, T-UX-959), fed with the frozen examples.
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

const { today } = await load("today.js");
const { inbox, decide } = await load("inbox.js");
const { answers } = await load("answers.js");
const { WORDS } = await load("words.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
const text = (node: Node | string | number): string => (typeof node === "object" ? node.children.map(text).join(" ") : String(node));
const buttons = (node: Node) => all(node).filter((n) => n.tag === "button");
const kept = (node: Node, keep: string) => all(node).find((n) => n.attrs["data-keep"] === keep);

function context(lang: "en" | "id" = "en") {
  const sent: [string, unknown][] = [];
  const typed: Record<string, string> = {};
  return {
    sent,
    typed,
    w: WORDS[lang],
    lang,
    status: example("status")[lang],
    problem: null,
    locked: false,
    value: (name: string) => typed[name],
    send: async (_id: string, where: string, body: unknown) => (sent.push([where, body]), true),
    refuse: (_id: string, word: string) => void sent.push(["refuse", word]),
  };
}

const press = async (screen: Node, keep: string) => {
  const found = kept(screen, keep);
  expect(found?.tag, keep).toBe("button");
  await (found!.attrs.onclick as () => unknown)();
};

const view = { chosen: null as string | null, problem: null, writing: null as string | null, locked: false };
const actions = { choose: () => {}, answer: () => {}, write: () => {} };
const card = (lang: "en" | "id", find: (d: any) => boolean, more = {}) => {
  const data = example("decisions")[lang];
  const d = data.open.find(find);
  const screen = inbox(data, { ...view, chosen: d.id, ...more }, WORDS[lang], actions) as Node;
  return { d, screen: all(screen).find((n) => n.tag === "article")! };
};

// Words the owner should never have to know.
const JARGON = /trust level|autonomy|\bclass\b|tingkat kepercayaan|otonomi/i;
const spoken = (words: object): string =>
  Object.values(words)
    .map((value) => (typeof value === "function" ? String(value(["x"])) : typeof value === "object" ? spoken(value) : String(value)))
    .join("\n");

describe("how much Reeve asks (T-UX-958)", () => {
  it("has a quiet line on each automation and no bar, and nothing where there is nothing to ask", () => {
    for (const lang of LANGS) {
      const home = example("home")[lang];
      const screen = today(home, null, context(lang)) as Node;
      for (const a of home.automations) {
        const own = all(screen).find((n) => n.tag === "article" && text(n).includes(a.name))!;
        if (a.trust) expect(text(own)).toContain(a.trust.text);
        else expect(buttons(own)).toHaveLength(1);
      }
      expect(all(screen).some((n) => n.tag === "progress" || n.tag === "meter")).toBe(false);
      expect(spoken(WORDS[lang])).not.toMatch(JARGON);
    }
  });

  it("shows what went by itself today, with one press and no code to be asked again", async () => {
    const c = context();
    const home = example("home").en;
    const screen = today(home, null, c) as Node;
    expect(text(screen)).toContain(WORDS.en.byItself);
    for (const line of home.by_itself) expect(text(screen)).toContain(line.text);
    const back = home.automations.filter((a: any) => a.trust?.can_step_back);
    await press(screen, `today-${back[0].id}`);
    // Said once: with something sent today the press stands there, and not on the card too.
    expect(kept(screen, `back-${back[0].id}`)).toBeUndefined();
    const quiet = context();
    await press(today({ ...home, by_itself: [], leaving_soon: [] }, null, quiet) as Node, `back-${back[0].id}`);
    c.sent.push(...quiet.sent);
    expect(c.sent).toEqual(Array(2).fill([`/automations/${back[0].id}`, { action: "ask_again" }]));
    const asking = home.automations.find((a: any) => a.trust && !a.trust.can_step_back);
    expect(kept(screen, `back-${asking.id}`)).toBeUndefined();
  });

  it("says of a message in its ten minutes that nobody was asked, and keeps the take back", () => {
    const home = structuredClone(example("home").en);
    home.leaving_soon[0].by_itself = true;
    home.by_itself = [];
    const screen = today(home, null, context()) as Node;
    expect(text(screen)).toContain(WORDS.en.notAsked);
    expect(kept(screen, `undo-${home.leaving_soon[0].id}`)).toBeDefined();
    // Nothing has left yet: no heading over an empty list, and the press to be asked again is there.
    expect(text(screen)).not.toContain(WORDS.en.byItself);
    const back = home.automations.find((a: any) => a.trust?.can_step_back);
    expect(kept(screen, `today-${back.id}`)).toBeDefined();
    home.leaving_soon[0].by_itself = false;
    expect(kept(today(home, null, context()) as Node, `today-${back.id}`)).toBeUndefined();
  });

  it("offers it with what changes, what stays and how to take it back, and no costs nothing", () => {
    for (const lang of LANGS) {
      const { d, screen } = card(lang, (one) => one.kind === "more_trust");
      for (const part of d.about) expect(text(screen)).toContain(part.text);
      expect(d.about).toHaveLength(3);
      expect(text(screen)).toContain(WORDS[lang].noCostsNothing);
      expect(text(screen)).toContain(WORDS[lang].codeOnlyForYes);
      expect(text(screen)).toContain(d.if_silent);
      const [keep, yes] = buttons(screen);
      // Keeping it as it is comes first and is the same kind of button: only one carries the mark.
      expect(keep!.attrs["data-keep"]).toBe(`answer-${d.id}-keep_asking`);
      expect(yes!.attrs["data-keep"]).toBe(`answer-${d.id}-approve`);
      expect(String(keep!.attrs.class)).toContain("btn");
      expect(text(yes!)).toContain(WORDS[lang].recommended);
      expect(decide(d, "keep_asking", {}).body).toEqual({ answer: "keep_asking", text: null, leave_out: [], owner_code: null });
      expect(decide(d, "approve", {})).toEqual({ missing: "needCode" });
    }
  });
});

describe("saved answers and facts (T-UX-959)", () => {
  it("lists answers by kind of question with their state in words, and the facts", () => {
    for (const lang of LANGS) {
      const data = example("answers")[lang];
      const screen = answers(data, context(lang)) as Node;
      const shown = text(screen);
      for (const kind of data.classes) {
        expect(shown).toContain(kind.name);
        expect(shown).toContain(kind.trust.text);
        for (const one of kind.answers) for (const part of [one.question, one.answer, one.state_text]) expect(shown).toContain(part);
      }
      for (const fact of data.facts) expect(shown).toContain(fact.value);
    }
  });

  it("changes and removes answers and facts, and asks again for one kind, as frozen", async () => {
    const c = context();
    const screen = answers(example("answers").en, c) as Node;
    const changed = example("answers-change").request;
    c.typed["text-answer-1"] = changed.text;
    await press(screen, "save-answer-1");
    await press(screen, "remove-answer-2");
    await press(screen, "back-hours");
    await press(screen, "add-fact");
    Object.assign(c.typed, { "fact-name": "Jam buka", "fact-value": "08:00 sampai 17:00", "value-fact-1": "09:00 sampai 17:00" });
    await press(screen, "add-fact");
    await press(screen, "save-fact-1");
    await press(screen, "remove-fact-2");
    expect(c.sent).toEqual([
      [route("answers-change"), changed],
      ["/answers/answer-2", { remove: true }],
      [route("answer-class"), example("answer-class").request],
      ["refuse", "needFact"],
      [route("facts-add"), example("facts-add").request],
      [route("facts-change"), example("facts-change").request],
      ["/facts/fact-2", { remove: true }],
    ]);
  });

  it("has words for nothing yet, for a program without this part, and keeps hostile and long text as text", () => {
    const empty = answers({ classes: [], facts: [] }, context()) as Node;
    expect(text(empty)).toContain(WORDS.en.noAnswers);
    expect(text(empty)).toContain(WORDS.en.noFacts);
    expect(text(answers(null, context()) as Node)).toContain(WORDS.en.notYet);
    const data = structuredClone(example("answers").en);
    const hostile = `<img src=x onerror=alert(1)> ${"long".repeat(500)}`;
    Object.assign(data.classes[0].answers[0], { question: hostile, answer: hostile });
    Object.assign(data.facts[0], { name: hostile, value: hostile });
    const screen = answers(data, context()) as Node;
    expect(all(screen).some((n) => n.tag === "img")).toBe(false);
    expect(text(screen)).toContain(hostile);
  });

  it("shows the old and the new words beside each other, one decision each", () => {
    for (const lang of LANGS) {
      const { d, screen } = card(lang, (one) => one.kind === "look_at_answer");
      const pair = all(screen).find((n) => String(n.attrs.class).includes("compare"))!;
      expect(pair.children).toHaveLength(2);
      for (const m of d.messages) expect(text(pair)).toContain(m.text);
      expect(all(screen).some((n) => n.attrs.type === "checkbox")).toBe(false);
      expect(buttons(screen).map((b) => b.attrs["data-keep"])).toEqual(
        d.options.map((o: any) => `answer-${d.id}-${o.answer}`),
      );
      expect(decide(d, "use_new", {}).body.answer).toBe("use_new");
    }
  });

  it("marks the first button of a question when it is what the owner answered before", () => {
    const data = structuredClone(example("decisions").en);
    const d = data.open.find((one: any) => one.customer);
    const first = () => {
      const screen = inbox(data, { ...view, chosen: d.id }, WORDS.en, actions) as Node;
      return text(buttons(screen).find((b) => b.attrs["data-keep"] === `answer-${d.id}-first`)!);
    };
    d.customer.from_before = false;
    expect(first()).not.toContain(WORDS.en.fromBefore);
    d.customer.from_before = true;
    expect(first()).toContain(WORDS.en.fromBefore);
  });
});
