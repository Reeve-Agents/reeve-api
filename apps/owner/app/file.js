// A file on the window (T-UX-755): what it is, or why it is refused, before anything is kept. The
// sentences about a file are the program's own; the file is read on this computer and nowhere else.
import { h, refusal } from "./ui.js";

/** The same size as the program takes: a larger file is not even sent. */
export const MAX_FILE = 50 * 1024 * 1024;

const ENDINGS = ".xlsx,.xlsm,.csv,.tsv,.txt";

const button = (c, keep, label, act, main) =>
  h("button", { type: "button", class: main ? "btn btn-main" : "btn", "data-keep": keep, disabled: c.locked, onclick: act }, label);

/** One kind that fits the file, with what would be kept. */
function card(c, seen, one, several) {
  const w = c.w.file;
  const keep = (orders) => () => c.keepFile(one, orders);
  const name = `${one.id}-${one.thing}`;
  return h("div", { class: "card" },
    several && h("h3", {}, one.words),
    one.days && h("p", {}, one.days.words),
    !one.why_not && !one.orders_question && h("p", {}, w.lines.replace("{n}", one.lines)),
    one.why_not && h("p", { class: "attend" }, one.why_not),
    !seen.already && one.orders_question && [
      h("p", { class: "attend" }, one.orders_question),
      h("div", { class: "answers" },
        button(c, `file-orders-${name}`, w.areOrders, keep("yes")),
        button(c, `file-not-orders-${name}`, w.notOrders, keep("no"))),
    ],
    !seen.already && !one.why_not && !one.orders_question && button(c, `file-keep-${name}`, w.keep, keep("ask"), true));
}

function seenFile(c, seen) {
  const w = c.w.file;
  const several = seen.what === "several";
  return h("div", { class: "stack" },
    h("h2", { id: "file-seen", tabindex: "-1" }, seen.name),
    h("p", {}, h("b", {}, seen.words)),
    seen.already && h("p", { class: "attend" }, seen.already),
    h("ul", { class: "plain" }, seen.sheets.map((s) =>
      h("li", { class: "line" },
        h("span", {}, [s.name || w.oneSheet, w.rows.replace("{n}", s.rows)].join(" · ")),
        s.hidden && h("small", {}, w.hidden)))),
    seen.cards.map((one) => card(c, seen, one, several)),
    seen.what === "unknown" && [
      seen.headings.length > 0 && h("div", { class: "stack" },
        h("p", {}, w.headings),
        h("ul", {}, seen.headings.map((name) => h("li", {}, name)))),
      h("p", { class: "quiet" }, w.nothingKept),
    ]);
}

export function file(c) {
  const w = c.w.file;
  const now = c.file;
  const pick = (event) => c.pickFile(event.target.files?.[0]);
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, c.w.screen.file),
    h("p", { class: "quiet" }, w.here),
    h("div", { class: "card drop" },
      h("div", { class: "field" },
        h("label", { for: "file-pick" }, w.choose),
        h("input", { id: "file-pick", "data-keep": "file-pick", type: "file", accept: ENDINGS, disabled: c.locked, onchange: pick })),
      h("p", { class: "quiet" }, w.drop)),
    refusal(c, "file"),
    now?.reading && h("p", { role: "status" }, w.reading.replace("{name}", now.name)),
    now?.seen && seenFile(c, now.seen),
    now?.kept && h("div", { class: "stack" },
      h("p", { class: "attend" }, now.kept),
      button(c, "file-another", w.another, () => c.pickFile(null))));
}
