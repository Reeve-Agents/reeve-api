import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// The lock on the screens (T-UX-963). The whole path is walked in a browser by scripts/e2e/runnable-reeve.mjs
// ("lock"); here is what one look at the parts can say.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = (file: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", file)).href);
const { countdown, lockScreen, putBack, recoverBody, typedIn } = await load("lock.js");
const { WORDS } = await load("words.js");
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));

type Node = { tag: string; attrs: Record<string, unknown>; children: (Node | string)[] };
const all = (n: Node): Node[] => [n, ...n.children.flatMap((c) => (typeof c === "object" ? all(c) : []))];
const text = (n: Node): string => n.children.map((c) => (typeof c === "object" ? text(c) : String(c))).join(" ");
const names = (n: Node) => all(n).map((e) => e.attrs["data-keep"]).filter(Boolean);

const field = (name: string, of: object) => ({ dataset: { keep: name }, tagName: "INPUT", type: "text", defaultValue: "", ...of });
const page = (...fields: object[]) => ({
  querySelectorAll: () => fields,
  querySelector: (selector: string) => fields.find((f) => selector.includes(`"${(f as { dataset: { keep: string } }).dataset.keep}"`)) ?? null,
});

describe("what the owner was typing", () => {
  it("is only what they changed, and never a code", () => {
    const typed = typedIn(page(
      field("say-K01", { tagName: "TEXTAREA", value: "Only the small cat" }),
      field("name-K01", { value: "Sari Contoh", defaultValue: "Sari Contoh" }),
      field("amount-K01", { value: "1600000", defaultValue: "1500000" }),
      field("resume-code", { type: "password", value: "246810" }),
      field("leave-K02", { type: "checkbox", checked: false, defaultChecked: true, value: "on" }),
      field("leave-K03", { type: "checkbox", checked: true, defaultChecked: true, value: "on" }),
      field("agreed", { tagName: "SELECT", value: "", options: [{ selected: true, defaultSelected: true }] }),
      field("several", { tagName: "DETAILS", open: true }),
      field("closed", { tagName: "DETAILS", open: false }),
      field("send", { tagName: "BUTTON", value: "" }),
    ));
    expect(typed).toEqual([
      { name: "say-K01", value: "Only the small cat" },
      { name: "amount-K01", value: "1600000" },
      { name: "leave-K02", checked: false },
      { name: "several", open: true },
    ]);
  });

  it("goes back where the same field stands again, and nowhere else", () => {
    (globalThis as unknown as { CSS: object }).CSS ??= { escape: (s: string) => s };
    const say = { ...field("say-K01", { value: "" }) } as { value?: string };
    putBack(page(say), [{ name: "gone", value: "x" }, { name: "say-K01", value: "Only the small cat" }]);
    expect(say.value).toBe("Only the small cat");
  });
});

describe("the locked window", () => {
  for (const lang of ["en", "id"] as const) {
    const view = example("lock-locked")[lang];
    const draw = (of: object, c: object = {}) => lockScreen({ ...view, ...of }, { w: WORDS[lang], problem: null, locked: false, ...c }) as Node;

    it(`has one field, two buttons and the honest words (${lang})`, () => {
      const screen = draw({});
      expect(names(screen)).toEqual(["unlock-code", "unlock", "pause", "forgot-code", "recover-code", "recover-new", "recover-again", "recover"]);
      for (const words of [WORDS[lang].lockedTitle, view.waiting, WORDS[lang].lockedRuns, view.forgotten]) expect(text(screen)).toContain(words);
    });

    it(`paused, stopped or closed for a while it offers only what helps (${lang})`, () => {
      expect(names(draw({ mode: "paused" }))).not.toContain("pause");
      expect(text(draw({ mode: "stopped" }))).toContain(WORDS[lang].lockedStopped);
      const wait = draw({ wait: "Wait.", wait_secs: 272 }, { problem: { id: "unlock", text: "Wrong." } });
      expect(names(wait)).not.toContain("unlock-code");
      expect(text(wait)).toContain("Wait.");
      expect(text(wait)).not.toContain("Wrong.");
    });
  }

  it("draws before the program has said more than that it is locked", () => {
    expect(names(lockScreen({ business_name: "Kos", choices: [] }, { w: WORDS.en }) as Node)).toContain("unlock-code");
  });

  it("makes a new owner code only with a recovery code and the same new code twice", () => {
    const form = { recovery: " K7M2-9QXD ", code: "739104", again: "739104" };
    expect(recoverBody(form)).toEqual({ body: { recovery_code: "K7M2-9QXD", new_owner_code: "739104" } });
    for (const [wrong, missing] of [[{ recovery: "" }, "needRecoveryCode"], [{ code: "123" }, "needDigits"], [{ again: "739105" }, "codesDiffer"]] as const) {
      expect(recoverBody({ ...form, ...wrong }).missing).toBe(missing);
      for (const lang of ["en", "id"]) expect(WORDS[lang][missing]).toBeTruthy();
    }
  });

  it("counts down to nothing", () => {
    expect([300_000, 272_000, 9_100, 1, 0, -5].map((left) => countdown(1_000_000 + left, 1_000_000))).toEqual(["5:00", "4:32", "0:10", "0:01", "", ""]);
  });
});
