import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { pathToFileURL } from "node:url";
import { afterEach, describe, expect, it, vi } from "vitest";

// Which language the owner gets (T-UX-906): what they pressed, then the business's saved language,
// then the computer, then English. The last tests go through the start window of the app into the
// screens of the program, as a first start does.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const APP = path.join(ROOT, "apps/owner/app");
const START = fs.readFileSync(path.join(ROOT, "apps/owner/start/start.js"), "utf8");
const load = async (name: string) => import(pathToFileURL(path.join(APP, name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));
const settle = () => new Promise((done) => setTimeout(done, 0));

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

// Just enough of a page for the start window and for the program's screens.
class Element {
  children: Element[] = [];
  textContent = "";
  className = "";
  type = "";
  disabled = false;
  dataset: Record<string, string> = {};
  classList = { toggle: () => {} };
  private press: (() => void)[] = [];
  setAttribute(name: string, value: string) {
    if (name === "type") this.type = value;
  }
  addEventListener(_: string, run: () => void) {
    this.press.push(run);
  }
  append(...more: Element[]) {
    this.children.push(...more);
  }
  replaceChildren(...more: Element[]) {
    this.children = more;
  }
  querySelector() {
    return null;
  }
  querySelectorAll() {
    return [];
  }
  focus() {}
  all(): Element[] {
    return this.children.flatMap((c) => [c, ...c.all()]);
  }
  text(): string {
    return [this.textContent, ...this.children.map((c) => c.text())].join(" ");
  }
  button(words: string): Element {
    const found = this.all().find((e) => e.type === "button" && e.text().includes(words));
    if (!found) throw new Error(`no button "${words}" in:\n${this.text()}`);
    return found;
  }
  click() {
    this.press.forEach((run) => run());
  }
}

const textNode = (value: string) => Object.assign(new Element(), { textContent: value });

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

/** The program's screens at this address, on a computer with this language. */
async function screens(fragment: string, computer: string, status: object, posted: unknown[] = []) {
  const root = new Element();
  const said = new Element();
  const store = () => {
    const kept = new Map<string, string>();
    return {
      getItem: (k: string) => kept.get(k) ?? null,
      setItem: (k: string, v: string) => void kept.set(k, v),
      removeItem: (k: string) => void kept.delete(k),
    };
  };
  const location = { hash: fragment, pathname: "/" };
  vi.stubGlobal("document", {
    getElementById: (id: string) => (id === "app" ? root : said),
    createElement: () => new Element(),
    createTextNode: textNode,
    documentElement: {},
    activeElement: null,
    body: {},
  });
  vi.stubGlobal("location", location);
  vi.stubGlobal("history", { replaceState: () => (location.hash = "") });
  vi.stubGlobal("sessionStorage", store());
  vi.stubGlobal("localStorage", store());
  vi.stubGlobal("navigator", { language: computer });
  vi.stubGlobal("addEventListener", () => {});
  vi.stubGlobal("setInterval", () => 0);
  // The status as given; the day, which a running business reads next, from the frozen examples.
  const day = (url: string) => example(url.includes("/home") ? "home" : url.includes("/desk") ? "desk" : "tell-now").en;
  vi.stubGlobal("fetch", async (url: string, asked?: { method: string; body?: string }) => {
    if (asked?.method === "POST") posted.push([url.split("?")[0], JSON.parse(asked.body!)]);
    return { ok: true, json: async () => (url.includes("/status") ? status : day(url)) };
  });
  vi.resetModules();
  await load("app.js");
  for (let i = 0; i < 5; i++) await settle();
  lastPage = root;
  return root.text();
}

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
