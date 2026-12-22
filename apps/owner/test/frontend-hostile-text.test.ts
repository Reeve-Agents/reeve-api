import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { describe, expect, it } from "vitest";

// Runs the script of the shipped page, not a copy of it, and reads back what it writes into the
// document. In the Tauri shell a script that got into the page could call the app's commands.
const HTML = fs.readFileSync(path.resolve(import.meta.dirname, "../frontend/index.html"), "utf8");
const SCRIPT = HTML.slice(HTML.indexOf("<script>") + "<script>".length, HTML.lastIndexOf("</script>"));

const HOSTILE = `"><img src=x onerror="window.__pwned=1"><script>window.__pwned=1</script>' onfocus='x`;
const TAGS = new Set(["div", "header", "span", "button", "main", "p", "section", "h1", "h2", "ul", "li", "b", "a"]);
const ATTRIBUTES = new Set(["class", "id", "type", "role", "href", "disabled", "aria-label", "data-lang", "data-action", "data-index", "data-version"]);

async function render(invoke: () => Promise<unknown>): Promise<string> {
  const root = { innerHTML: "" };
  const button = { addEventListener: () => {} };
  Object.assign(root, { querySelectorAll: () => [] });
  const context = vm.createContext({
    window: { __TAURI__: { core: { invoke } } },
    document: {
      documentElement: { lang: "" },
      getElementById: (id: string) => (id === "app" ? root : button),
    },
    location: { search: "" },
    URLSearchParams,
  });
  vm.runInContext(SCRIPT, context);
  await new Promise((resolve) => setImmediate(resolve));
  return root.innerHTML;
}

/** Every tag and attribute the page wrote must be one of its own, and no link may run code. */
function expectOnlyOwnMarkup(html: string): void {
  const tag = /<\/?([a-zA-Z][\w-]*)((?:\s+[\w-]+(?:="[^"]*")?)*)\s*>/g;
  for (const [, name, attributes] of html.matchAll(tag)) {
    expect(TAGS).toContain(name);
    for (const [, attribute, value] of attributes!.matchAll(/\s+([\w-]+)(?:="([^"]*)")?/g)) {
      expect(ATTRIBUTES).toContain(attribute);
      if (attribute === "href") expect(value).toMatch(/^\/receipts\/[\w.:-]+$/);
    }
  }
  expect(html.replace(tag, "")).not.toContain("<");
}

function view(link: string) {
  const data = {
    owner: HOSTILE,
    lang: "english",
    title: HOSTILE,
    summary_line: HOSTILE,
    decisions: [{ version_hash: HOSTILE, question: HOSTILE, summary: HOSTILE, deadline: HOSTILE, can_approve: true }],
    activity: [{ text: HOSTILE, receipt_link: link }],
    attention: [{ text: HOSTILE, receipt_link: link }],
    money_line: HOSTILE,
    prompt: { question: HOSTILE, options: [{ label: HOSTILE, recommended: true }] },
    default_line: HOSTILE,
  };
  return data;
}

const payload = (state: object) => ({
  business_name: HOSTILE,
  domain: HOSTILE,
  scopes_restored: 0,
  scope_warning: HOSTILE,
  view: { lang: "english", message: HOSTILE, next_step: HOSTILE, ...state },
});

const LINKS = [HOSTILE, "javascript:window.__pwned=1", "JAVASCRIPT:alert(1)", "data:text/html,x", "//other.example", "/receipts/../x"];

describe("owner page: text from outside is shown, never run (T-UX-906)", () => {
  it("writes only its own markup for hostile data in every state", async () => {
    for (const link of LINKS) {
      const states = [
        { state: "ready", can_approve: true, data: view(link) },
        { state: "offline", can_approve: false, cached: view(link) },
        { state: "loading", can_approve: false },
        { state: "error", can_approve: false },
      ];
      for (const state of states) {
        const html = await render(async () => payload(state));
        expectOnlyOwnMarkup(html);
        expect(html).toContain("&lt;script&gt;");
      }
    }
  });

  it("keeps a real proof link", async () => {
    const html = await render(async () =>
      payload({ state: "ready", can_approve: true, data: view("/receipts/0a1b2c") })
    );
    expectOnlyOwnMarkup(html);
    expect(html.match(/href="\/receipts\/0a1b2c"/g)).toHaveLength(2);
  });

  it("does not put an error's own text into the page", async () => {
    const html = await render(async () => {
      throw new Error(HOSTILE);
    });
    expectOnlyOwnMarkup(html);
    expect(html).toContain("could not be loaded");
    expect(html).not.toContain("pwned");
  });
});
