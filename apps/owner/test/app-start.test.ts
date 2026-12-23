import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { describe, expect, it } from "vitest";

// The start page of the app (T-PL-961), run as shipped against a small stand-in for the document
// and for the app behind it.
const START = path.resolve(import.meta.dirname, "../start");
const SCRIPT = fs.readFileSync(path.join(START, "start.js"), "utf8");

class Element {
  textContent = "";
  className = "";
  type = "";
  disabled = false;
  children: Element[] = [];
  private press: (() => void)[] = [];
  setAttribute() {}
  addEventListener(_type: string, run: () => void) {
    this.press.push(run);
  }
  append(...children: Element[]) {
    this.children.push(...children);
  }
  replaceChildren(...children: Element[]) {
    this.children = children;
  }
  text(): string {
    return [this.textContent, ...this.children.map((c) => c.text())].filter(Boolean).join("\n");
  }
  button(words: string): Element {
    const found = this.all().find((e) => e.type === "button" && e.text().includes(words));
    if (!found) throw new Error(`no button "${words}" in:\n${this.text()}`);
    return found;
  }
  all(): Element[] {
    return this.children.flatMap((c) => [c, ...c.all()]);
  }
  click() {
    this.press.forEach((run) => run());
  }
}

const settle = () => new Promise((done) => setTimeout(done, 0));

async function open(language: string, answer: (command: string) => Promise<unknown>) {
  const page = new Element();
  const calls: unknown[][] = [];
  const invoke = (command: string, args?: object) => {
    calls.push(args ? [command, { ...args }] : [command]);
    return answer(command);
  };
  vm.runInNewContext(SCRIPT, {
    window: { __TAURI__: { core: { invoke } } },
    navigator: { language },
    document: { getElementById: () => page, createElement: () => new Element(), documentElement: {} },
  });
  await settle();
  return { page, calls };
}

describe("the Android release build", () => {
  it("allows plain http for the program on the phone itself and nowhere else", () => {
    const release = path.resolve(START, "../src-tauri/android/release");
    const rules = fs.readFileSync(path.join(release, "res/xml/network_security_config.xml"), "utf8");
    expect(rules).toContain('<base-config cleartextTrafficPermitted="false" />');
    expect([...rules.matchAll(/<domain [^>]*>([^<]*)<\/domain>/g)].map((m) => m[1])).toEqual(["127.0.0.1"]);
    expect(rules.match(/cleartextTrafficPermitted="true"/g)).toHaveLength(1);
    const manifest = fs.readFileSync(path.join(release, "AndroidManifest.xml"), "utf8");
    expect(manifest).toContain('android:networkSecurityConfig="@xml/network_security_config"');
    expect(manifest).not.toContain("usesCleartextTraffic");
  });
});

describe("the first start of the app", () => {
  it("asks one thing, recommends practice and says that nothing real is sent", async () => {
    const { page, calls } = await open("en-US", async () => null);
    expect(page.text()).toContain("How do you want to start?");
    expect(page.button("Try it with a practice clock").text()).toContain("Recommended");
    expect(page.text()).toContain("Nothing real is sent in either");
    page.button("Start for my business").click();
    await settle();
    expect(calls).toEqual([["trouble"], ["choose", { kind: "business" }]]);
  });

  it("speaks Indonesian and can be switched", async () => {
    const { page } = await open("id-ID", async () => null);
    expect(page.text()).toContain("Coba dengan jam latihan");
    expect(page.text()).toContain("tidak ada yang benar-benar dikirim");
    page.button("English").click();
    expect(page.text()).toContain("Try it with a practice clock");
  });

  it("shows why the last folder cannot be opened and tries that one again", async () => {
    const why = { kind: "business", en: "Reeve is already open with this folder.", id: "Reeve sudah terbuka." };
    const { page, calls } = await open("en", async (command) => (command === "trouble" ? why : null));
    expect(page.text()).toContain("Reeve could not open");
    expect(page.text()).toContain(why.en);
    page.button("Try again").click();
    await settle();
    expect(calls.at(-1)).toEqual(["choose", { kind: "business" }]);
  });

  it("keeps the words of a refused choice on the page, as text", async () => {
    const hostile = `<img src=x onerror=alert(1)>`;
    const { page } = await open("en", async (command) => {
      if (command === "choose") throw { en: `Reeve cannot use this folder: ${hostile}`, id: "x" };
      return null;
    });
    page.button("Try it with a practice clock").click();
    await settle();
    expect(page.text()).toContain(hostile);
    page.button("Choose again").click();
    expect(page.text()).toContain("How do you want to start?");
  });

  it("loads nothing but its own two files and has no script or style in the page", () => {
    const html = fs.readFileSync(path.join(START, "index.html"), "utf8");
    expect(html).not.toMatch(/https?:\/\/|<style|<script>|\son\w+=/);
    expect(SCRIPT).not.toMatch(/innerHTML|https?:\/\//);
    const conf = JSON.parse(fs.readFileSync(path.resolve(START, "../src-tauri/tauri.conf.json"), "utf8"));
    expect(conf.build.frontendDist).toBe("../start");
    expect(conf.app.security.csp).not.toContain("unsafe");
  });
});
