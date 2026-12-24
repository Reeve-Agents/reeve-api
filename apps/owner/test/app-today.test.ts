import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// The first start and the day (T-UX-950), fed with the frozen example data.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = async (name: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}

const { today } = await load("today.js");
const { setup, setupBody } = await load("setup.js");
const { WORDS } = await load("words.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
const text = (node: Node | string | number): string => (typeof node === "object" ? node.children.map(text).join(" ") : String(node));

/** The screen's way to the core, with what it asked for written down. */
function context(lang: string, over: Record<string, unknown> = {}) {
  const sent: unknown[][] = [];
  const typed: Record<string, string> = {};
  return {
    sent,
    typed,
    w: WORDS[lang],
    lang,
    status: example("status")[lang],
    problem: null as null | { id: string; text: string },
    locked: false,
    value: (name: string) => typed[name],
    send: (...args: unknown[]) => void sent.push(args),
    refuse: (...args: unknown[]) => void sent.push(["refuse", ...args]),
    start: () => {},
    ...over,
  };
}

const press = (screen: Node, keep: string) => {
  const found = all(screen).find((n) => n.tag === "button" && n.attrs["data-keep"] === keep);
  expect(found, keep).toBeDefined();
  (found!.attrs.onclick as () => void)();
};

describe("first start (T-UX-950)", () => {
  it("asks for a name, a code twice, and says the code is not a passkey", () => {
    for (const lang of ["en", "id"]) {
      const c = context(lang);
      const screen = setup(c) as Node;
      expect(all(screen).filter((n) => n.tag === "input")).toHaveLength(3);
      expect(text(screen)).toContain(WORDS[lang].notPasskey);
    }
    expect(text(setup(context("en")))).toContain("It is not a passkey");
  });

  it("sends the frozen request, or says what is missing", () => {
    const { request } = example("setup");
    const form = { name: request.business_name, code: request.owner_code, again: request.owner_code };
    expect(setupBody("en", form)).toEqual({ body: request });
    expect(setupBody("en", { ...form, name: " " })).toEqual({ missing: "needName" });
    expect(setupBody("en", { ...form, code: "12345", again: "12345" })).toEqual({ missing: "needDigits" });
    expect(setupBody("en", { ...form, code: "abcdef", again: "abcdef" })).toEqual({ missing: "needDigits" });
    expect(setupBody("en", { ...form, again: "000000" })).toEqual({ missing: "codesDiffer" });
  });
});

describe("the day (T-UX-950)", () => {
  const home = example("home");

  it("shows what leaves soon, what runs, what went wrong and what happened (EN and ID)", () => {
    for (const lang of ["en", "id"]) {
      const data = home[lang];
      const screen = today(data, null, context(lang)) as Node;
      const shown = text(screen);
      for (const l of data.leaving_soon) for (const part of [l.text, l.to.name, l.leaves.text]) expect(shown).toContain(part);
      for (const a of data.automations) for (const part of [a.name, a.state_text, a.next_run.text, ...a.does]) expect(shown).toContain(part);
      for (const line of [...data.attention, ...data.activity]) expect(shown).toContain(line.text);
      expect(shown).toContain(data.summary);
      // What is about to leave stands above everything that already runs.
      expect(shown.indexOf(data.leaving_soon[0].text)).toBeLessThan(shown.indexOf(data.automations[0].name));
    }
  });

  it("takes back, stops, includes and pauses with the frozen calls", () => {
    const c = context("en");
    const screen = today(home.en, null, c) as Node;
    press(screen, `undo-${home.en.leaving_soon[0].id}`);
    press(screen, "stop-rent-reminders");
    press(screen, "include-rent-reminders");
    press(screen, "pause");
    expect(c.sent.map((call) => [call[1], call[2]])).toEqual([
      [example("undo").path.replace("/api/v1", ""), {}],
      [example("automation-change").path.replace("/api/v1", ""), example("automation-change").request],
      ["/automations/rent-reminders", { action: "include_everyone" }],
      ["/pause", example("pause").request],
    ]);
  });

  it("switches on again only with the owner code, which is emptied after", () => {
    const paused = { ...example("status").en, mode: "paused" };
    const c = context("en", { status: paused });
    // Said before anything else of the day.
    const shown = text(today(home.en, null, c));
    expect(shown.indexOf(WORDS.en.paused)).toBeGreaterThan(-1);
    expect(shown.indexOf(WORDS.en.paused)).toBeLessThan(shown.indexOf(WORDS.en.running));
    press(today(home.en, null, c) as Node, "resume");
    expect(c.sent).toEqual([["refuse", "pause", "needCode", "resume-code"]]);
    c.typed["resume-code"] = "482915";
    press(today(home.en, null, c) as Node, "resume");
    expect(c.sent[1]).toEqual(["pause", "/pause", { on: false, owner_code: "482915" }, ["resume-code"]]);
  });

  it("promises no time for a message a pause holds past its ten minutes", () => {
    const status = example("status").en;
    const [first] = home.en.leaving_soon;
    const late = { ...status, mode: "paused", now: { ...status.now, at: first.leaves.at + 60 } };
    const shown = text(today(home.en, null, context("en", { status: late })));
    expect(shown).toContain("Not sent: waiting while Reeve is paused");
    expect(shown).not.toContain(`Will leave ${first.leaves.text}`);
    // Still in its ten minutes, or not paused: the time is said as before.
    for (const status of [{ ...late, now: { ...late.now, at: first.leaves.at - 60 } }, { ...late, mode: "running" }])
      expect(text(today(home.en, null, context("en", { status })))).toContain(`Will leave ${first.leaves.text}`);
  });

  it("offers sentences to start from: at once when nothing runs, behind one link later (T-UX-960)", () => {
    for (const lang of ["en", "id"]) {
      const ready = example("ready")[lang].sentences;
      const empty = { ...home[lang], automations: [] };
      const filled: unknown[][] = [];
      const c = context(lang, { fill: (...args: unknown[]) => void filled.push(args) });
      const screen = today(empty, null, c, { ready }) as Node;
      expect(text(screen)).toContain(WORDS[lang].startFrom);
      press(screen, "ready-0");
      // A press only fills the box: nothing is sent.
      expect(filled).toEqual([["tell-words", ready[0]]]);
      expect(c.sent).toEqual([]);
      // Something runs: the box and its sentences are behind "Tell Reeve something new".
      expect(text(today(home[lang], null, context(lang), { ready }))).not.toContain(ready[0]);
    }
  });

  it("brings the box back for the second wish of a sentence (T-UX-960)", () => {
    const rest = "remind me every Monday to order gas";
    const filled: unknown[][] = [];
    const c = context("en", { fill: (...args: unknown[]) => void filled.push(args) });
    const screen = today(home.en, null, c, { ready: example("ready").en.sentences, rest }) as Node;
    expect(text(screen)).toContain(WORDS.en.alsoAsked);
    press(screen, "tell-rest");
    expect(filled).toEqual([["tell-words", rest]]);
    // The other sentences stay behind a link, and there is one way in, not two.
    expect(all(screen).some((n) => n.tag === "details" && text(n).includes(WORDS.en.whatCanIAsk))).toBe(true);
    expect(all(screen).some((n) => n.attrs["data-keep"] === "tell-new")).toBe(false);
  });

  it("says nothing runs when it is empty, and offers no change while Reeve is stopped", () => {
    const empty = { ...home.en, automations: [], attention: [], activity: [], leaving_soon: [] };
    expect(text(today(empty, null, context("en")))).toContain("Nothing runs yet.");
    const locked = today(home.en, null, context("en", { locked: true })) as Node;
    for (const b of all(locked).filter((n) => n.tag === "button")) expect(b.attrs.disabled).toBe(true);
  });
});
