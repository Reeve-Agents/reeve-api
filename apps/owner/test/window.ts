import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { vi } from "vitest";

// Just enough of a window to start the program's screens (`app.js`) in a test.
export const ROOT = path.resolve(import.meta.dirname, "../../..");
export const APP = path.join(ROOT, "apps/owner/app");
export const load = async (name: string) => import(pathToFileURL(path.join(APP, name)).href);
export const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));
export const settle = () => new Promise((done) => setTimeout(done, 0));

export interface Asked {
  method: string;
  headers: Record<string, string>;
  body?: string;
}
/** What the program answers, when a test wants another answer than the frozen examples. */
export type Door = (url: string, asked?: Asked) => Promise<{ ok: boolean; json: () => Promise<unknown> }> | undefined;

export class Element {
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

/** The program's screens at this address, on a computer with this language. */
export async function screens(fragment: string, computer: string, status: object, posted: unknown[] = [], door?: Door) {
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
  vi.stubGlobal("CSS", { escape: (name: string) => name });
  vi.stubGlobal("location", location);
  vi.stubGlobal("history", { replaceState: () => (location.hash = "") });
  vi.stubGlobal("sessionStorage", store());
  vi.stubGlobal("localStorage", store());
  vi.stubGlobal("navigator", { language: computer });
  vi.stubGlobal("addEventListener", () => {});
  vi.stubGlobal("setInterval", () => 0);
  // The status as given; the day, which a running business reads next, from the frozen examples.
  const day = (url: string) => example(url.includes("/home") ? "home" : url.includes("/desk") ? "desk" : "tell-now").en;
  vi.stubGlobal("fetch", async (url: string, asked?: Asked) => {
    const own = door?.(url, asked);
    if (own) return own;
    if (asked?.method === "POST") posted.push([url.split("?")[0], JSON.parse(asked.body!)]);
    return { ok: true, json: async () => (url.includes("/status") ? status : day(url)) };
  });
  vi.resetModules();
  await load("app.js");
  for (let i = 0; i < 5; i++) await settle();
  return root;
}
