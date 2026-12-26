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

/** A control's name, also for the two headings a reader can be sent to, and for the line that opens a fold. */
const nameOf = (e) => e?.dataset?.keep || (e?.tagName === "H1" ? "title" : e?.id === "question" ? "question" : e?.tagName === "SUMMARY" && e.parentElement?.dataset?.keep ? `${FOLD}${e.parentElement.dataset.keep}` : null);
const FOLD = "fold ";
const HEADINGS = { title: "main h1", question: "#question" };

// ---- for somebody who cannot see the screen (T-UX-602) ----

/** What has been read out and is still on the screen. */
let spoken = new Set();

/** A new press: the same "no" as before is read out again. */
export function hush() {
  spoken = new Set();
}

/**
 * A screen is drawn anew many times. What speaks by itself would speak each time, so nothing in it
 * does: what is new is put into one box that stays (`#alert`), and read out once.
 */
function speak(root) {
  const found = [...root.querySelectorAll("[role=alert], [role=status]")].filter((e) => e.removeAttribute);
  for (const e of found) {
    e.removeAttribute("role");
    e.setAttribute("data-alert", "");
  }
  // What is hidden from a reader (a clock that counts down) is not part of what is read.
  const read = (e) => {
    if (!e.querySelector?.("[aria-hidden=true]")) return e.textContent.trim();
    const without = e.cloneNode(true);
    for (const hidden of without.querySelectorAll("[aria-hidden=true]")) hidden.remove();
    return without.textContent.trim();
  };
  const words = found.map(read);
  const fresh = words.filter((w) => !spoken.has(w));
  spoken = new Set(words);
  const box = root.ownerDocument?.getElementById("alert");
  if (box && (fresh.length || !words.length)) box.textContent = fresh.join(" ");
}

const TITLES = /^(H1|H2|H3|H4|SUMMARY|LEGEND|B|DT)$/;

/** What stands above a control and says what it belongs to, the nearest first. */
function above(e, root, own) {
  const out = [];
  const screen = root.querySelector("main h1")?.textContent.trim();
  for (let at = e.parentElement; at && at !== root; at = at.parentElement) {
    const title = [...at.children].find((c) => c !== e && TITLES.test(c.tagName));
    // A line of a list without a title of its own: the name in bold, then what it starts with.
    const titles = title ? [title] : at.tagName === "LI" ? [at.querySelector("b"), at.firstElementChild] : [];
    for (const one of titles) {
      const words = one && one !== e ? one.textContent.trim() : "";
      if (words && words !== own && !out.includes(words)) out.push(words);
    }
  }
  // With nothing else above it, the title of the screen.
  if (screen && screen !== own && !out.includes(screen)) out.push(screen);
  return out;
}

/**
 * "Save", "Remove", "Add it": short words say what is done and not to what, and the same words stand
 * on many buttons. A screen reader gets them with what stands above: "Save: Change days or rate,
 * Dewi". What is seen stays as it is, and comes first in the name.
 */
function nameControls(root) {
  // (A test's stand-in for the page has no names to give.)
  const controls = [...root.querySelectorAll("main button, main summary, main input, main select, main textarea")].filter((e) => e.getAttribute);
  const items = controls.map((e) => {
    const button = e.tagName === "BUTTON";
    const name = (e.getAttribute?.("aria-label") || e.labels?.[0]?.textContent || (button || e.tagName === "SUMMARY" ? e.textContent : "")).trim();
    const titles = above(e, root, name);
    return { e, name, titles, used: (button || e.tagName === "SUMMARY") && name.split(/\s+/).length <= 3 && titles.length ? 1 : 0 };
  });
  const full = (i) => (i.used ? `${i.name}: ${i.titles.slice(0, i.used).join(", ")}` : i.name);
  for (let round = 0; round < 4; round++) {
    const count = new Map();
    for (const i of items) count.set(`${i.e.tagName} ${full(i)}`, (count.get(`${i.e.tagName} ${full(i)}`) || 0) + 1);
    for (const i of items) if (count.get(`${i.e.tagName} ${full(i)}`) > 1 && i.used < i.titles.length) i.used++;
  }
  for (const i of items) if (i.used) i.e.setAttribute("aria-label", full(i));
}

// ---- the box that is refused (W6-4R-9) ----

/** What else a screen calls the box the program names so. */
const ALSO = { amount: ["came", "number"], due_day: ["day"], day: ["due", "named", "on", "date"] };

/**
 * Which box is at fault, of the ones the press read (`read`, their `data-keep`): the one called
 * `field`; else the only one there is; else none.
 */
export function atFault(field, read) {
  const called = (word) => read.find((name) => `-${name}-`.includes(`-${word.replaceAll("_", "-")}-`));
  const found = field && [field, ...(ALSO[field] || [])].map(called).find(Boolean);
  return found || (read.length === 1 ? read[0] : null);
}

/** Marks that box, so it is seen and read out with the reason, and opens the folds it is in. */
export function markRefused(root, box) {
  const said = root.querySelector("main .problem");
  if (said) {
    said.id = "refused";
    box.setAttribute("aria-describedby", "refused");
  }
  box.setAttribute("aria-invalid", "true");
  for (let fold = box.closest("details"); fold; fold = fold.parentElement.closest("details")) fold.open = true;
}

/** Draws again without losing what the owner typed, ticked or opened, or where they are. */
export function mount(root, node) {
  const before = new Map();
  for (const e of root.querySelectorAll("[data-keep]")) {
    before.set(e.dataset.keep, { value: e.value, checked: e.checked, open: e.open });
  }
  const focus = nameOf(document.activeElement) || (document.activeElement === document.body ? waiting : null);
  root.replaceChildren(draw(node));
  nameControls(root);
  speak(root);
  let same = null;
  for (const e of root.querySelectorAll("[data-keep]")) {
    const old = before.get(e.dataset.keep);
    if (old && e.type === "checkbox") e.checked = old.checked;
    else if (old && ["INPUT", "TEXTAREA", "SELECT"].includes(e.tagName)) e.value = old.value;
    else if (old && e.tagName === "DETAILS") e.open = old.open;
    if (e.dataset.keep === focus) same = e;
    else if (focus === `${FOLD}${e.dataset.keep}`) same = e.querySelector("summary");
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
