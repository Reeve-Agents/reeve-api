// The desk (T-UX-751, F-UX-10), where Reeve opens: at most three things in the program's order, each
// with the way to the screen where it is decided. It decides nothing and sorts nothing.
import { h } from "./ui.js";
import { box } from "./tell.js";
import { pause } from "./today.js";
import { restoreLine } from "./restore.js";

const button = (c, keep, label, act, main) =>
  h("button", { type: "button", class: main ? "btn btn-main" : "btn", "data-keep": keep, disabled: c.locked, onclick: act }, label);

/** Where a thing is decided. A screen that this program does not have gets no button. */
const SCREEN = { decision: "decisions", hand: "hand", bills: "bills", promises: "promises" };

function card(c, thing, at, main) {
  const screen = SCREEN[thing.kind];
  const open = () => {
    if (thing.kind === "decision") c.open(thing.id);
    c.go(screen);
  };
  return h("li", { class: "card" },
    h("p", { class: "label" }, String(at + 1)),
    h("h2", {}, thing.title),
    h("p", {}, thing.line),
    screen && c.has(screen) && button(c, `desk-${thing.id}`, c.w.desk.open[thing.kind], open, main));
}

export function desk(view, c, { home, telling, ready, rest, back } = {}) {
  const { w } = c;
  // With nothing running yet, the one box is how the owner begins.
  const fresh = home.automations.length === 0;
  const busy = telling && !["dropped", "not_possible"].includes(telling.step);
  const held = restoreLine(back, c);
  const begin = fresh && !busy && box(c, "h2", { ready, rest, open: true });
  const things = view.things.length > 0 && h("ol", { class: "plain stack" }, view.things.map((thing, i) => card(c, thing, i, i === 0 && !held)));
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, w.desk.title),
    held,
    view.away && h("p", { class: "attend" }, view.away),
    !view.nothing && h("p", { class: "quiet" }, w.desk.looked.replace("{when}", view.looked.text)),
    // Paused is said first, with the way back on. Otherwise the button to pause waits at the end.
    view.paused && [h("p", { class: "attend" }, view.paused), pause(c)],
    view.nothing && h("p", {}, view.nothing),
    busy && h("a", { class: "btn", href: "#tell", "data-keep": "to-tell" }, `${w.goOnWith} ${telling.words}`),
    // What needs the owner stands on top. With nothing to decide, the box for a first wish does.
    things ? [things, begin] : begin,
    view.more > 0 && h("a", { class: "btn", href: "#today", "data-keep": "desk-more" }, view.more_text),
    view.after_text && h("div", { class: "card" },
      h("p", {}, view.after_text),
      c.has("promises") && button(c, "desk-after", w.desk.which, () => c.go("promises"))),
    !view.paused && pause(c));
}
