import path from "node:path";
import { pathToFileURL } from "node:url";
import { beforeEach, describe, expect, it } from "vitest";

// A screen is drawn again after every press. The reader must not be thrown to the top of the page.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const { h, mount } = await import(pathToFileURL(path.join(ROOT, "apps/owner/app/ui.js")).href);

class Element {
  dataset: { keep?: string } = {};
  attrs: Record<string, string> = {};
  children: (Element | string)[] = [];
  disabled = false;
  constructor(public tagName: string) {}
  get id() {
    return this.attrs.id ?? "";
  }
  setAttribute(name: string, value: string) {
    this.attrs[name] = value;
    if (name === "data-keep") this.dataset.keep = value;
    if (name === "disabled") this.disabled = true;
  }
  addEventListener() {}
  append(...children: (Element | string)[]) {
    this.children.push(...children);
  }
  all(): Element[] {
    return this.children.flatMap((c) => (typeof c === "string" ? [] : [c, ...c.all()]));
  }
  focus() {
    if (!this.disabled) doc.activeElement = this;
  }
  replaceChildren(...children: Element[]) {
    if (this.all().includes(doc.activeElement)) doc.activeElement = doc.body;
    this.children = children;
  }
  querySelectorAll() {
    return this.all().filter((e) => e.dataset.keep);
  }
  querySelector(selector: string) {
    return this.all().find((e) => (selector === "#question" ? e.id === "question" : e.tagName === "H1")) ?? null;
  }
}

const body = new Element("BODY");
const doc = {
  body,
  activeElement: body,
  createElement: (tag: string) => new Element(tag.toUpperCase()),
  createTextNode: (text: string) => text,
};
(globalThis as unknown as { document: unknown }).document = doc;

const root = new Element("DIV");
const screen = (button: { disabled?: boolean } | null) =>
  h("main", {},
    h("h1", { tabindex: "-1" }, "Title"),
    h("h2", { id: "question", tabindex: "-1" }, "Question?"),
    button && h("button", { "data-keep": "pay", disabled: button.disabled }, "Pay"));
const find = (tag: string) => root.all().find((e) => e.tagName === tag)!;

describe("focus across redraws", () => {
  beforeEach(() => {
    doc.activeElement = body;
    mount(root, screen({}));
    mount(root, screen({}));
  });

  it("returns to a button that was switched off while the call ran", () => {
    find("BUTTON").focus();
    mount(root, screen({ disabled: true }));
    mount(root, screen({ disabled: true }));
    mount(root, screen({}));
    expect(doc.activeElement).toBe(find("BUTTON"));
  });

  it("goes to the screen's title when the control is gone, and stays there", () => {
    find("BUTTON").focus();
    mount(root, screen(null));
    expect(doc.activeElement).toBe(find("H1"));
    mount(root, screen(null));
    expect(doc.activeElement).toBe(find("H1"));
  });

  it("keeps the question in focus when the page looks again", () => {
    find("H2").focus();
    mount(root, screen({}));
    expect(doc.activeElement).toBe(find("H2"));
  });

  it("takes nothing for a reader who was nowhere", () => {
    mount(root, screen({}));
    expect(doc.activeElement).toBe(body);
  });
});
