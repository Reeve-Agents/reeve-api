import { describe, expect, it } from "vitest";
import { example, load } from "./window.js";

// What an owner meets on the first day (findings W6-4R-8, 9 and 10).
const { tell } = await load("tell.js");
const { atFault } = await load("ui.js");
const { WORDS, SAME_IN_BOTH } = await load("words.js");

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}
const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);

describe("the guess the answer speaks of (W6-4R-8)", () => {
  for (const lang of ["en", "id"]) {
    it(`is a button that tells it as if it were typed, ${lang}`, async () => {
      const said = example("tell-guess")[lang];
      const sent: unknown[] = [];
      const c = { w: WORDS[lang], problem: null, locked: false, value: () => "", send: async (_id: string, where: string, body: unknown) => (sent.push([where, body]), true), go: (to: string) => void sent.push(to) };
      const screen = tell(said, [], c) as Node;
      const press = all(screen).find((n) => n.attrs["data-keep"] === "tell-guess");
      expect(press?.children).toContain(WORDS[lang].useGuess);
      await (press!.attrs.onclick as () => unknown)();
      expect(sent).toEqual([["/tell", { words: said.guess, pasted: null }], "tell"]);

      const without = tell({ ...said, guess: undefined }, [], c) as Node;
      expect(all(without).some((n) => n.attrs["data-keep"] === "tell-guess")).toBe(false);
    });
  }
});

describe("which box a refusal is about (W6-4R-9)", () => {
  it("is the one the program or the screen names, of those the press read", () => {
    const person = ["add-name", "add-day", "add-amount", "add-phone", "add-email", "add-agreed", "add-agreed-words"];
    expect(atFault("phone", person)).toBe("add-phone");
    expect(atFault("name", person)).toBe("add-name");
    expect(atFault("due_day", person)).toBe("add-day");
    expect(atFault("words", person)).toBe("add-agreed-words");
    expect(atFault("amount", ["owed-1-came", "owed-1-on"])).toBe("owed-1-came");
    expect(atFault("day", ["add-who", "add-name", "add-due"])).toBe("add-due");
    expect(atFault("note", ["month-note-3", "month-amount-3"])).toBe("month-note-3");
  });

  it("is the only box when nothing is named, and none when there are several", () => {
    expect(atFault(undefined, ["say-K01"])).toBe("say-K01");
    expect(atFault(undefined, ["fact-name", "fact-value"])).toBe(null);
    expect(atFault("phone", ["fact-name", "fact-value"])).toBe(null);
    expect(atFault(undefined, [])).toBe(null);
  });
});

describe("no label of the other language (W6-4R-10)", () => {
  it("has other words in each language, but for the few that are the same", () => {
    const same: string[] = [];
    const look = (en: unknown, id: unknown, at: string) => {
      if (typeof en === "string" && en === id && !SAME_IN_BOTH.includes(en)) same.push(at);
      else if (en && typeof en === "object") for (const [key, value] of Object.entries(en)) look(value, (id as Record<string, unknown>)[key], `${at}.${key}`);
    };
    look(WORDS.en, WORDS.id, "words");
    expect(same).toEqual([]);
  });
});
