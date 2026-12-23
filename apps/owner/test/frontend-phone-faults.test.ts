import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { describe, expect, it } from "vitest";

// The five faults of the first phone run (device-evidence.md, 2026-12-23). Runs the script of the
// shipped page against a small stand-in for the document. Sizes and wrapping are read from the
// page's own style rules; what they look like still has to be seen in a browser and on a phone.
const HTML = fs.readFileSync(path.resolve(import.meta.dirname, "../frontend/index.html"), "utf8");
const SCRIPT = HTML.slice(HTML.indexOf("<script>") + "<script>".length, HTML.lastIndexOf("</script>"));
const CSS = HTML.slice(HTML.indexOf("<style>") + "<style>".length, HTML.indexOf("</style>"));

interface Button {
  attrs: Record<string, string>;
  text: string;
  getAttribute(name: string): string | null;
  addEventListener(type: string, run: () => void): void;
  click(): void;
}

function buttonsOf(html: string): Button[] {
  return [...html.matchAll(/<button\b([^>]*)>([^<]*)<\/button>/g)].map(([, raw, text]) => {
    const attrs: Record<string, string> = {};
    for (const [, name, value] of raw!.matchAll(/\s([\w-]+)(?:="([^"]*)")?/g)) attrs[name!] = value ?? "";
    const listeners: (() => void)[] = [];
    return {
      attrs,
      text: text!,
      getAttribute: (name) => attrs[name] ?? null,
      addEventListener: (_type, run) => void listeners.push(run),
      click: () => listeners.forEach((run) => run()),
    };
  });
}

interface Options {
  search?: string;
  stored?: Map<string, string>;
  facts?: boolean;
  phoneBack?: boolean;
}

const tick = () => new Promise((resolve) => setImmediate(resolve));

function payload(lang: string, facts: boolean) {
  const id = lang === "id";
  const line = (hash: string, text: string) => ({ text, receipt_link: `/receipts/${hash}` });
  const fact = (hash: string, short: string, what: string) => ({
    receipt_link: `/receipts/${hash}`,
    what,
    short_when: short,
    when: `${short}, 21 Dec 2026 WIB`,
    checked: false,
  });
  const monday = id ? "Senin 08:00" : "Monday 08:00";
  return {
    business_name: id ? "Kost Mawar" : "Mawar Boarding House",
    domain: id ? "Rumah kos" : "Boarding house",
    scopes_restored: 0,
    scope_warning: null,
    proofs: facts ? [fact("aaaa", monday, "what-a"), fact("bbbb", monday, "what-b")] : [],
    view: {
      state: "ready",
      lang: id ? "indonesian" : "english",
      can_approve: true,
      data: {
        lang: id ? "indonesian" : "english",
        title: id ? "Hari Anda" : "Your day",
        summary_line: "s",
        decisions: [],
        attention: [],
        activity: [line("aaaa", "line-a"), line("bbbb", "line-b")],
        money_line: "m",
        prompt: null,
        default_line: "d",
      },
    },
  };
}

async function open(options: Options = {}) {
  const asked: string[] = [];
  let buttons: Button[] = [];
  let html = "";
  const root = {
    get innerHTML() {
      return html;
    },
    set innerHTML(next: string) {
      html = next;
      buttons = buttonsOf(next);
    },
    querySelectorAll: (selector: string) => buttons.filter((b) => selector.slice(1, -1) in b.attrs),
  };
  const stored = options.stored ?? new Map<string, string>();
  const popstate: (() => void)[] = [];
  let pushed = 0;
  const phone = options.phoneBack
    ? {
        history: { pushState: () => void pushed++, back: () => back() },
        addEventListener: (type: string, run: () => void) => void (type === "popstate" && popstate.push(run)),
      }
    : {};
  const back = () => {
    if (pushed === 0) return false;
    pushed -= 1;
    popstate.forEach((run) => run());
    return true;
  };
  const context = vm.createContext({
    window: {
      __TAURI__: {
        core: {
          invoke: async (_command: string, args: { lang: string }) => {
            asked.push(args.lang);
            return payload(args.lang, options.facts ?? true);
          },
        },
      },
    },
    document: {
      documentElement: { lang: "" },
      getElementById: (name: string) => (name === "app" ? root : buttons.find((b) => b.attrs.id === name)),
    },
    localStorage: {
      getItem: (key: string) => stored.get(key) ?? null,
      setItem: (key: string, value: string) => void stored.set(key, value),
    },
    location: { search: options.search ?? "" },
    URLSearchParams,
    ...phone,
  });
  vm.runInContext(SCRIPT, context);
  await tick();
  const proofs = () => buttons.filter((b) => "data-proof" in b.attrs);
  const press = async (button: Button | undefined) => {
    expect(button).toBeDefined();
    button!.click();
    await tick();
  };
  return {
    asked,
    stored,
    back,
    html: () => html,
    proofs,
    openProof: (n: number) => press(proofs()[n]),
    pressBack: () => press(buttons.find((b) => "data-back" in b.attrs)),
    switchLanguage: () => press(buttons.find((b) => b.attrs.id === "lang-switch")),
  };
}

/** The declarations of one rule of the page's style, by its exact selector. */
function rule(selector: string): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const found = CSS.match(new RegExp(`(?:^|\\n)${escaped} \\{([^}]*)\\}`));
  expect(found, selector).not.toBeNull();
  return found![1]!;
}

describe("owner page: faults found on the phone", () => {
  it("opens the facts of one receipt inside the screen, with a way back (EN and ID)", async () => {
    for (const [search, words] of [
      ["", ["Proof", "What happened", "When", "Checked", "Not checked", "Back"]],
      ["?lang=id", ["Bukti", "Apa yang terjadi", "Kapan", "Diperiksa", "Belum diperiksa", "Kembali"]],
    ] as const) {
      const page = await open({ search });
      expect(page.html()).not.toContain("href=");
      await page.openProof(1);
      for (const word of words) expect(page.html()).toContain(word);
      expect(page.html()).toContain("what-b");
      expect(page.html()).not.toContain("what-a");
      expect(page.html()).toContain("21 Dec 2026 WIB");
      expect(page.html()).not.toContain("line-a");
      await page.pressBack();
      expect(page.html()).toContain("line-a");
      expect(page.html()).not.toContain("what-b");
      expect(page.asked).toHaveLength(1);
    }
  });

  it("shows no proof control for an entry it has no facts for", async () => {
    const page = await open({ facts: false });
    expect(page.html()).toContain("line-a");
    expect(page.proofs()).toHaveLength(0);
    expect(page.html()).not.toContain("Proof");
  });

  it("gives each proof control its own name for a screen reader", async () => {
    const names = (await open()).proofs().map((b) => b.attrs["aria-label"]);
    expect(names).toEqual(["Proof for Monday 08:00", "Proof for Monday 08:00 (2)"]);
    const inIndonesian = (await open({ search: "?lang=id" })).proofs().map((b) => b.attrs["aria-label"]);
    expect(inIndonesian).toEqual(["Bukti untuk Senin 08:00", "Bukti untuk Senin 08:00 (2)"]);
  });

  it("keeps the chosen language after a proof tap and after opening the app again", async () => {
    const first = await open();
    await first.switchLanguage();
    expect(first.html()).toContain("Kost Mawar");
    await first.openProof(0);
    expect(first.html()).toContain("Kost Mawar");
    await first.pressBack();
    expect(first.html()).toContain("Kost Mawar");

    const again = await open({ stored: first.stored });
    expect(again.asked).toEqual(["id"]);
    // An address that names a language still wins over the saved choice.
    expect((await open({ stored: first.stored, search: "?lang=en" })).asked).toEqual(["en"]);
  });

  it("closes the facts with the phone's back button instead of leaving the app", async () => {
    const page = await open({ phoneBack: true });
    expect(page.back()).toBe(false);
    await page.openProof(0);
    expect(page.back()).toBe(true);
    expect(page.html()).toContain("line-a");
    await page.openProof(0);
    await page.pressBack();
    expect(page.html()).toContain("line-a");
    expect(page.back()).toBe(false);
  });

  it("lets the header grow with large text instead of spilling out of a fixed height", () => {
    const bar = rule(".owner__bar");
    expect(bar).toMatch(/\n\s*min-height:/);
    expect(bar).not.toMatch(/\n\s*height:/);
    expect(bar).toContain("flex-wrap: wrap");
    expect(bar).toContain("env(safe-area-inset-top, 0px)");
    expect(rule(".owner__biz")).not.toMatch(/nowrap|ellipsis/);
    expect(rule(".owner__switch")).toContain("white-space: nowrap");
  });

  it("makes the language button and the proof controls at least 48 dp", () => {
    for (const selector of [".owner__switch", ".o-proof"]) {
      expect(rule(selector)).toContain("min-height: 48px");
      expect(rule(selector)).toContain("min-width: 48px");
    }
  });

  it("breaks long text without spaces inside its card", () => {
    expect(rule(".owner")).toContain("overflow-wrap: anywhere");
  });

  it("moves a button to its own line before it breaks one of its words", () => {
    // `anywhere` lets a flex row shrink a button below its longest word ("decision/s").
    expect(rule(".o-actions .o-btn")).toContain("overflow-wrap: break-word");
    expect(rule(".o-actions .o-btn")).toContain("max-width: 100%");
    // Without this a button's longest word widens the card's column past the screen.
    expect(CSS).toMatch(/\.o-card,[^{]*\{\n\s*grid-template-columns: minmax\(0, 1fr\);/);
  });
});
