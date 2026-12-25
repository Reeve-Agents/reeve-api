import fs from "node:fs";
import path from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";
import { APP, type Asked, type Element, example, load, screens, settle } from "./window.js";

// One press counts once (T-VF-975): every change that a screen sends has the id of its press, a lost
// answer is asked for again with the same id, and the same money a moment later is a question.
const { WORDS } = await load("words.js");
const running = { ...example("status").en, language: "en", chosen_language: "en" };
const answer = (ok: boolean, data: unknown) => Promise.resolve({ ok, json: async () => data });
const asked = { error: { code: "asked", message: "Rp400,000 for this was written down 2 minutes ago. Is this other money?", next_step: "", ask: "again" } };
const later = async () => {
  for (let i = 0; i < 8; i++) await settle();
};

describe("one press", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("has one door, so no screen can send a change without an id", () => {
    const files = fs.readdirSync(APP).filter((name) => /\.(js|html)$/.test(name));
    expect(files.length).toBeGreaterThan(20);
    const doors = files.flatMap((name) => {
      const text = fs.readFileSync(path.join(APP, name), "utf8");
      const found = text.match(/\bfetch\b\s*[(,;)]|XMLHttpRequest|sendBeacon|WebSocket|EventSource|<form|h\("form"/g) || [];
      return found.map((what) => `${name}: ${what}`);
    });
    expect(doors).toEqual(["app.js: fetch("]);
    expect(fs.readFileSync(path.join(APP, "app.js"), "utf8")).toContain('"X-Reeve-Press": press');
  });

  it("is sent again with the same id when its answer was lost, and another press has another id", async () => {
    const sent: Asked[] = [];
    let lost = 2;
    const door = (_: string, call?: Asked) => {
      if (call?.method !== "POST") return undefined;
      sent.push(call);
      return lost-- > 0 ? Promise.reject(new TypeError("gone")) : answer(true, { message: "", revision: 1 });
    };
    const wait = vi.fn((run: () => void) => setImmediate(run));
    const root = await screens("#key=k", "en-US", running, [], door);
    vi.stubGlobal("setTimeout", wait);
    root.button("Bahasa ID").click();
    for (let i = 0; i < 40; i++) await new Promise((done) => setImmediate(done));
    vi.unstubAllGlobals();
    const ids = sent.map((call) => call.headers["X-Reeve-Press"]!);
    expect(sent.map((call) => call.body)).toEqual(Array(3).fill('{"language":"id"}'));
    expect(ids[0]).toMatch(/^[a-z0-9-]{8,64}$/);
    expect(new Set(ids).size).toBe(1);
    // It waits longer each time.
    expect(wait.mock.calls.map((call) => (call as unknown[])[1])).toEqual([300, 900]);
  });

  /** The screen "Not in yet", where one press says that all of it came in. */
  async function moneyScreen() {
    const sent: { path: string; body: Record<string, unknown>; id: string }[] = [];
    const door = (url: string, call?: Asked) => {
      const at = url.split("?")[0]!.replace("/api/v1", "");
      if (call?.method === "POST") {
        const body = JSON.parse(call.body!);
        sent.push({ path: at, body, id: call.headers["X-Reeve-Press"]! });
        return body.again ? answer(true, { message: "Written down.", revision: 2 }) : answer(false, asked);
      }
      const name = { "/promises": "promises", "/hand": "hand", "/came-after": "came-after", "/people": "people" }[at];
      return name ? answer(true, example(name).en) : undefined;
    };
    const root: Element = await screens("#promises", "en-US", running, [], door);
    const all = WORDS.en.promises.allIn.split("{sum}")[0];
    root.button(all).click();
    await later();
    return { root, sent };
  }

  it("asks if the same money a moment later is other money, and yes sends it as a press of its own", async () => {
    const { root, sent } = await moneyScreen();
    expect(root.text().replace(/\s+/g, " ")).toContain("Is this other money?");
    expect(sent).toHaveLength(1);
    root.button(WORDS.en.otherMoney).click();
    await later();
    expect(sent).toHaveLength(2);
    expect(sent[1]!.body).toEqual({ ...sent[0]!.body, again: true });
    expect(sent[1]!.path).toBe(sent[0]!.path);
    expect(sent[1]!.id).not.toBe(sent[0]!.id);
    expect(root.text()).not.toContain("Is this other money?");
  });

  it("sends nothing more when it was the same money", async () => {
    const { root, sent } = await moneyScreen();
    root.button(WORDS.en.sameMoney).click();
    await later();
    expect(sent).toHaveLength(1);
    expect(root.text()).not.toContain("Is this other money?");
  });

  it("has the question on every screen that writes money down", () => {
    for (const name of ["promises", "bills", "pay", "month"]) {
      const text = fs.readFileSync(path.join(APP, `${name}.js`), "utf8");
      expect(text, name).toContain('import { h, refusal } from "./ui.js"');
      expect(text, name).not.toContain("const refusal =");
    }
  });
});
