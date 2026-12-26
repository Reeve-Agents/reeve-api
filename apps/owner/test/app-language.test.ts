import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Element, ROOT, example, load, screens as open, settle } from "./window.js";

// Which language the owner gets (T-UX-906): what they pressed, then the business's saved language,
// then the computer, then English. The last tests go through the start window of the app into the
// screens of the program, as a first start does.
const START = fs.readFileSync(path.join(ROOT, "apps/owner/start/start.js"), "utf8");

const { languageFor } = await load("setup.js");

describe("the order of the language", () => {
  const nothing = { pressed: null, chosen: null, mode: "setup", saved: "id", first: null, computer: "de-DE" };

  it("takes what the owner pressed before everything", () => {
    for (const mode of ["setup", "running"]) {
      expect(languageFor({ ...nothing, mode, pressed: "id", saved: "en", first: "en", computer: "en-US" })).toBe("id");
      expect(languageFor({ ...nothing, mode, pressed: "en", saved: "id", first: "id", computer: "id-ID" })).toBe("en");
    }
  });

  it("then the last press the program kept, before any saved language", () => {
    for (const mode of ["setup", "running"]) {
      expect(languageFor({ ...nothing, mode, chosen: "id", saved: "en", first: "en", computer: "en-US" })).toBe("id");
      expect(languageFor({ ...nothing, mode, pressed: "en", chosen: "id" })).toBe("en");
    }
  });

  it("then the business's saved language, once there is a business", () => {
    for (const mode of ["running", "paused", "stopped"]) {
      expect(languageFor({ ...nothing, mode, saved: "en", first: "id", computer: "id-ID" })).toBe("en");
      expect(languageFor({ ...nothing, mode, saved: "id", computer: "en-US" })).toBe("id");
    }
  });

  it("then, before there is a business, what was pressed on the start window earlier", () => {
    expect(languageFor({ ...nothing, first: "id", computer: "en-ID" })).toBe("id");
    expect(languageFor({ ...nothing, first: "en", computer: "id-ID" })).toBe("en");
  });

  it("then the computer, and English for every other one", () => {
    expect(languageFor({ ...nothing, computer: "id-ID" })).toBe("id");
    expect(languageFor({ ...nothing, computer: "en-ID" })).toBe("en");
    expect(languageFor({ ...nothing, computer: "de-DE" })).toBe("en");
    expect(languageFor({ ...nothing, computer: undefined })).toBe("en");
    // What is not one of the two counts as not pressed.
    expect(languageFor({ ...nothing, pressed: "xx", first: "yy" })).toBe("en");
  });
});

/** The app's start window: presses these, and says what the app was asked. */
async function startWindow(computer: string, presses: string[]) {
  const page = new Element();
  const calls: unknown[] = [];
  vm.runInNewContext(START, {
    window: { __TAURI__: { core: { invoke: async (command: string, args?: object) => void (command === "choose" && calls.push({ ...args })) } } },
    navigator: { language: computer },
    document: { getElementById: () => page, createElement: () => new Element(), documentElement: {} },
  });
  for (const words of presses) page.button(words).click();
  await settle();
  return calls[0] as { kind: string; language?: string };
}

let lastPage: Element;
const screens = async (...asked: Parameters<typeof open>) => {
  lastPage = await open(...asked);
  return lastPage.text();
};

/** What a program with no business yet says: its own default is Indonesian. */
const empty = { ...example("status").id, mode: "setup", language: "id", business_name: null };

describe("from the start window into the program", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("keeps the language pressed on the start window", async () => {
    const asked = await startWindow("en-ID", ["Bahasa Indonesia", "Coba dengan jam latihan"]);
    expect(asked).toEqual({ kind: "practice", language: "id" });
    // The app puts it behind the key (`address_in` in apps/owner/src-tauri/src/desk.rs).
    expect(await screens(`#key=k&lang=${asked.language}`, "en-ID", empty)).toContain("Mulai Reeve");
    const english = await startWindow("id-ID", ["English", "Try it with a practice clock"]);
    expect(await screens(`#key=k&lang=${english.language}`, "id-ID", empty)).toContain("Start Reeve");
  });

  it("keeps it when the app was closed before the owner code was typed", async () => {
    expect(await screens("#key=k&first=id", "en-ID", empty)).toContain("Mulai Reeve");
    expect(await screens("#key=k&first=en", "id-ID", empty)).toContain("Start Reeve");
  });

  it("follows the computer when nothing was pressed", async () => {
    const asked = await startWindow("en-ID", ["Try it with a practice clock"]);
    expect(asked).toEqual({ kind: "practice" });
    expect(await screens("#key=k", "en-ID", empty)).toContain("Start Reeve");
    expect(await screens("#key=k", "id-ID", empty)).toContain("Mulai Reeve");
  });

  it("has the program keep a press on the switch, so it is there after closing", async () => {
    const running = { ...example("status").en, language: "en", chosen_language: null };
    const posted: unknown[] = [];
    await screens("#key=k", "en-US", running, posted);
    expect(posted).toEqual([]);
    lastPage.button("Bahasa ID").click();
    for (let i = 0; i < 5; i++) await settle();
    expect(posted).toEqual([["/api/v1/language", { language: "id" }]]);
    // The next window: nothing kept in the page, the program says what was pressed.
    expect(await screens("#key=k", "en-US", { ...running, chosen_language: "id" })).toContain("English");
    // A press on the start window is kept the same way.
    const fromStart: unknown[] = [];
    await screens("#key=k&lang=id", "en-US", running, fromStart);
    expect(fromStart).toEqual([["/api/v1/language", { language: "id" }]]);
  });

  it("speaks the business's language once there is one, unless the owner pressed just now", async () => {
    const running = { ...example("status").en, language: "en" };
    expect(await screens("#key=k&first=id", "id-ID", running)).toContain("Bahasa ID");
    expect(await screens("#key=k&lang=id", "en-US", running)).toContain("English");
  });
});

// Two lines with one name in a list of words: the later one silently takes the place of the earlier
// one, and a "choose the day" turns into "the day is a number from 1 to 31".
describe("the words", () => {
  it("has each name once in its list", () => {
    const open: { indent: number; name: string }[] = [];
    const seen = new Set<string>();
    const twice: string[] = [];
    for (const line of fs.readFileSync(path.resolve(import.meta.dirname, "../app/words.js"), "utf8").split("\n")) {
      const found = /^( +)([A-Za-z_]\w*):/.exec(line);
      if (!found) continue;
      const indent = found[1]!.length;
      while (open.length && open[open.length - 1]!.indent >= indent) open.pop();
      const full = [...open.map((o) => o.name), found[2]!].join(".");
      if (seen.has(full)) twice.push(full);
      seen.add(full);
      if (line.trimEnd().endsWith("{")) open.push({ indent, name: found[2]! });
    }
    expect(seen.size).toBeGreaterThan(500);
    expect(twice).toEqual([]);
  });
});
