// A screen is described as plain objects, then drawn. A text only ever becomes a text node, so a
// name or a message from outside is shown, never read as markup.

export function h(tag, attrs, ...children) {
  const kept = children.flat(Infinity).filter((c) => c !== null && c !== undefined && c !== false && c !== "");
  return { tag, attrs: attrs || {}, children: kept };
}

// Sums ("Rp2,500,000", "1.500.000") and phone numbers. A line may break around one, never inside.
const FIGURE = /((?:Rp\s?)?\d{1,3}(?:[.,]\d{3})+|\d{4}-\d{4}-\d{2,})/;
export const pieces = (text) => String(text).split(FIGURE);

function words(text, doc) {
  const all = pieces(text);
  if (all.length === 1) return [doc.createTextNode(all[0])];
  // One wrapper, so that a box that stacks its parts (a button, a line of a list) keeps the sentence whole.
  const whole = doc.createElement("span");
  whole.append(...all.map((part, i) => (i % 2 === 0 ? doc.createTextNode(part) : draw(h("span", { class: "figure" }, part), doc, true))));
  return [whole];
}

export function draw(node, doc = document, whole = false) {
  if (typeof node !== "object") return doc.createTextNode(String(node));
  const element = doc.createElement(node.tag);
  for (const [name, value] of Object.entries(node.attrs)) {
    if (value === null || value === undefined || value === false) continue;
    if (typeof value === "function") element.addEventListener(name.slice(2), value);
    else element.setAttribute(name, value === true ? "" : String(value));
  }
  // An option and a box to write in hold words only.
  const plain = whole || node.tag === "option" || node.tag === "textarea";
  element.append(...node.children.flatMap((child) => (typeof child === "object" || plain ? [draw(child, doc)] : words(child, doc))));
  return element;
}

// Where the reader was, while that control is switched off for a call.
let waiting = null;

/** A control's name, also for the two headings a reader can be sent to. */
const nameOf = (e) => e?.dataset?.keep || (e?.tagName === "H1" ? "title" : e?.id === "question" ? "question" : null);
const HEADINGS = { title: "main h1", question: "#question" };

/** Draws again without losing what the owner typed, ticked or opened, or where they are. */
export function mount(root, node) {
  const before = new Map();
  for (const e of root.querySelectorAll("[data-keep]")) {
    before.set(e.dataset.keep, { value: e.value, checked: e.checked, open: e.open });
  }
  const focus = nameOf(document.activeElement) || (document.activeElement === document.body ? waiting : null);
  root.replaceChildren(draw(node));
  let same = null;
  for (const e of root.querySelectorAll("[data-keep]")) {
    const old = before.get(e.dataset.keep);
    if (old && e.type === "checkbox") e.checked = old.checked;
    else if (old && ["INPUT", "TEXTAREA", "SELECT"].includes(e.tagName)) e.value = old.value;
    else if (old && e.tagName === "DETAILS") e.open = old.open;
    if (e.dataset.keep === focus) same = e;
  }
  waiting = null;
  if (!focus) return;
  if (HEADINGS[focus]) same = root.querySelector(HEADINGS[focus]);
  // Switched off: come back to it later. Gone: the screen's title, not the top of the page.
  if (same?.disabled) waiting = focus;
  else (same || root.querySelector(HEADINGS.title))?.focus();
}

/**
 * What the program refused, at the button that was pressed (`id`). When it asks if this is other money
 * than a moment ago, the two answers stand below it.
 */
export function refusal(c, id) {
  if (c.problem?.id !== id) return false;
  const said = h("p", { class: "problem", role: "alert" }, c.problem.text);
  const { other } = c.problem;
  if (!other) return said;
  const answer = (keep, label, yes) =>
    h("button", { type: "button", class: "btn", "data-keep": keep, disabled: c.locked, onclick: () => other(yes) }, label);
  return h("div", { class: "stack" }, said,
    h("div", { class: "answers" }, answer("same-money", c.w.sameMoney, false), answer("other-money", c.w.otherMoney, true)));
}
