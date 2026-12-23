// A screen is described as plain objects, then drawn. A text only ever becomes a text node, so a
// name or a message from outside is shown, never read as markup.

export function h(tag, attrs, ...children) {
  const kept = children.flat(Infinity).filter((c) => c !== null && c !== undefined && c !== false && c !== "");
  return { tag, attrs: attrs || {}, children: kept };
}

export function draw(node, doc = document) {
  if (typeof node !== "object") return doc.createTextNode(String(node));
  const element = doc.createElement(node.tag);
  for (const [name, value] of Object.entries(node.attrs)) {
    if (value === null || value === undefined || value === false) continue;
    if (typeof value === "function") element.addEventListener(name.slice(2), value);
    else element.setAttribute(name, value === true ? "" : String(value));
  }
  element.append(...node.children.map((child) => draw(child, doc)));
  return element;
}

/** Draws again without losing what the owner typed, ticked or opened, or where they are. */
export function mount(root, node) {
  const before = new Map();
  for (const e of root.querySelectorAll("[data-keep]")) {
    before.set(e.dataset.keep, { value: e.value, checked: e.checked, open: e.open });
  }
  const focus = document.activeElement?.dataset?.keep;
  root.replaceChildren(draw(node));
  for (const e of root.querySelectorAll("[data-keep]")) {
    const old = before.get(e.dataset.keep);
    if (old && e.type === "checkbox") e.checked = old.checked;
    else if (old && (e.tagName === "INPUT" || e.tagName === "TEXTAREA")) e.value = old.value;
    else if (old && e.tagName === "DETAILS") e.open = old.open;
    if (e.dataset.keep === focus) e.focus();
  }
}
