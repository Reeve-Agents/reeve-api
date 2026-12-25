// The month (T-UX-972): what came in, what went out and what is still open, as the owner told Reeve.
// The owner can type what came in that Reeve cannot see (sales), change it or take it away. It is a
// list of what was written down, not books, not a tax figure and not advice, and it says so. Reeve
// pays nothing. The shapes are `MonthPage` and friends in crates/reeve-app/src/api.rs.
import { h } from "./ui.js";
import { whole } from "./lists.js";
import { day } from "./hand.js";

// The month on the screen, until the owner moves to another one. `null` is the month of today.
const shown = { month: null, copied: false };

const JAKARTA = 7 * 3600;

/** The month of the program's clock, `YYYY-MM`, as the owner reads it (Western Indonesia time). */
export const currentMonth = (status) => new Date(((status?.now?.at ?? Date.now() / 1000) + JAKARTA) * 1000).toISOString().slice(0, 7);

/** What to read for this screen: the month the owner looks at. */
export const monthPath = (status) => `/month/${shown.month || currentMonth(status)}`;

/** The month before (-1) or after (1) a month, `YYYY-MM`. */
export function moved(month, by) {
  const [year, number] = month.split("-").map(Number);
  const index = year * 12 + (number - 1) + by;
  return `${Math.floor(index / 12)}-${String((index % 12) + 1).padStart(2, "0")}`;
}

const button = (c, keep, label, act, main) =>
  h("button", { type: "button", class: main ? "btn btn-main" : "btn", "data-keep": keep, disabled: c.locked, onclick: act }, label);

const field = (keep, label, value, attrs) =>
  h("div", { class: "field" }, h("label", { for: keep }, label),
    h("input", { id: keep, "data-keep": keep, type: "text", autocomplete: "off", value, ...attrs }));

/** A sum below nothing keeps its sign with it when a line breaks: a real minus sign is not split from the figure. */
const signed = (text) => text.replace(/^-/, "\u2212");

const count = (w, n) => (n === 1 ? w.month.oneLine : w.month.lines.replace("{n}", n));
const refusal = (c, id) => c.problem?.id === id && h("p", { class: "problem", role: "alert" }, c.problem.text);

/** One line of a part: the day, who or what, the sum, and what Reeve says of it when it was typed. */
const line = (c, row) =>
  h("li", { class: "line" },
    h("span", {}, `${day(row.day, c.lang)} · ${row.what}`),
    h("b", {}, signed(row.amount_text)),
    row.words && h("small", {}, row.words));

/** A part with its count and total, and its lines when there are any. */
function part(c, key, title, p, open) {
  const { w } = c;
  const head = `${title} · ${count(w, p.count)} · ${signed(p.total_text)}`;
  const lines = p.count === 0 ? h("p", { class: "quiet" }, w.month.noLines) : h("ul", { class: "plain" }, p.rows.map((row) => line(c, row)));
  // What matters most is in sight; the rest opens with a press and stays as the owner left it.
  if (open) return h("div", { class: "stack" }, h("h3", {}, head), lines);
  return h("details", { "data-keep": `month-${key}` }, h("summary", {}, head), lines);
}

/** Moves to another month and reads it. */
function moveTo(c, month) {
  shown.month = month;
  shown.copied = false;
  return c.reread();
}

function chooser(c, page) {
  const { w } = c;
  return h("div", { class: "row-of" },
    button(c, "month-before", w.month.before, () => moveTo(c, moved(page.month, -1))),
    h("p", { class: "attend", "data-keep": "month-name" }, h("b", {}, page.month_text)),
    button(c, "month-after", w.month.after, () => moveTo(c, moved(page.month, 1))),
    page.month !== currentMonth(c.status) && button(c, "month-now", w.month.now, () => moveTo(c, currentMonth(c.status))));
}

/** The three figures, large and on their own, and under them where each comes from. Left over can be
 *  below nothing, and then it says so with a minus. */
function figures(c, page) {
  const { w } = c;
  return h("div", { class: "stack" },
    h("div", { class: "figures" },
      [[w.month.cameIn, page.came_in.total_text], [w.month.wentOut, page.went_out_text], [w.month.leftOver, signed(page.left_text)]].map(([name, sum]) =>
        h("div", { class: "figure-big" }, h("p", { class: "label" }, name), h("p", { class: "big" }, sum)))),
    h("div", { class: "card" },
      part(c, "came-in", w.month.cameIn, page.came_in, true),
      part(c, "bills", w.month.bills, page.went_out_bills, false),
      part(c, "pay", w.month.pay, page.went_out_pay, false),
      part(c, "advances", w.month.advances, page.went_out_advances, false)));
}

/** What is still open at the end of the month. It is not counted above. */
function open(c, page) {
  const { w } = c;
  return h("div", { class: "card" },
    h("h2", {}, w.month.stillOpen),
    part(c, "open-bills", w.month.openBills, page.open_bills, true),
    part(c, "open-pay", w.month.openPay, page.open_pay, true),
    h("p", {}, `${w.month.ifPaid} `, h("b", {}, signed(page.left_if_paid_text))),
    part(c, "owe", w.month.staffOwe, page.staff_owe, true));
}

/** The money that came in and was typed: add a line, change one, take one away. */
function typed(c, page) {
  const { w } = c;
  const base = `/month/${page.month}/typed`;
  const add = async () => {
    const note = (c.value("month-note") || "").trim();
    const amount = whole(c.value("month-amount"));
    if (!note) return c.refuse("month-add", "needNote", "month-note");
    if (amount === null || amount < 1) return c.refuse("month-add", "needAmount", "month-amount");
    const day = (c.value("month-day") || "").trim();
    const done = await c.send("month-add", base, { note, amount, ...(day ? { day } : {}) });
    if (!done) return;
    for (const name of ["month-note", "month-amount", "month-day"]) c.fill(name, "");
  };
  const mine = page.came_in.rows.filter((row) => row.typed_id !== null);
  return h("div", { class: "card" },
    h("h2", {}, w.month.typedTitle),
    h("p", { class: "quiet" }, w.month.typedHint),
    mine.length > 0 && h("ul", { class: "plain" }, mine.map((row) => {
      const id = row.typed_id;
      const change = (body) => c.send(`month-${id}`, `${base}/${id}`, body);
      const save = async () => {
        const note = (c.value(`month-note-${id}`) || "").trim();
        const amount = whole(c.value(`month-amount-${id}`));
        if (!note) return c.refuse(`month-${id}`, "needNote", `month-note-${id}`);
        if (amount === null || amount < 1) return c.refuse(`month-${id}`, "needAmount", `month-amount-${id}`);
        await change({ note, amount });
      };
      return h("li", { class: "card" },
        h("p", { class: "label" }, day(row.day, c.lang)),
        h("p", {}, h("b", {}, `${row.what} · ${row.amount_text}`)),
        row.words && h("p", { class: "quiet" }, row.words),
        h("details", { "data-keep": `month-edit-${id}` },
          h("summary", {}, w.month.change),
          h("div", { class: "stack" },
            field(`month-note-${id}`, w.month.note, row.what, {}),
            field(`month-amount-${id}`, w.month.amount, row.amount, { inputmode: "numeric" }),
            refusal(c, `month-${id}`),
            button(c, `month-save-${id}`, w.month.saveChange, save),
            button(c, `month-remove-${id}`, w.month.remove, () => change({ remove: true })))));
    })),
    h("h3", {}, w.month.addTitle),
    field("month-note", w.month.note, "", {}),
    field("month-amount", w.month.amount, "", { inputmode: "numeric" }),
    field("month-day", w.month.day, "", { type: "date", min: `${page.month}-01`, max: `${page.month}-31` }),
    refusal(c, "month-add"),
    button(c, "month-add", w.month.add, add, true));
}

/** One clear next step: the first thing that is still to do for this month. */
function next(c, page) {
  const { w } = c;
  if (page.empty) return h("div", { class: "attend stack" }, h("p", {}, h("b", {}, w.month.next)), h("p", {}, w.month.nextEmpty));
  if (page.open_bills.count > 0) {
    return h("div", { class: "attend stack" },
      h("p", {}, h("b", {}, w.month.next)),
      h("p", {}, w.month.nextBills.replace("{n}", page.open_bills.count)),
      button(c, "month-go-bills", w.month.goBills, () => c.go("bills"), true));
  }
  if (page.came_in.rows.every((row) => row.typed_id === null)) {
    return h("div", { class: "attend stack" }, h("p", {}, h("b", {}, w.month.next)), h("p", {}, w.month.nextSales));
  }
  return h("div", { class: "attend stack" }, h("p", {}, h("b", {}, w.month.next)), h("p", {}, w.month.nextDone));
}

/** The whole month as plain text, to copy into a message or a note. */
function copying(c, page) {
  const { w } = c;
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(page.text);
      shown.copied = true;
    } catch (_no_clipboard) {
      // The text is on the screen: it can be selected and copied by hand.
      shown.copied = false;
    }
    c.redraw();
  };
  return h("details", { "data-keep": "month-copy" },
    h("summary", {}, w.month.copyTitle),
    h("div", { class: "stack" },
      h("p", { class: "quiet" }, w.month.copyHint),
      h("p", { class: "kept-lines card", tabindex: "0", id: "month-text", "aria-label": w.month.copyTitle }, page.text),
      button(c, "month-copy-press", w.month.copy, copy),
      shown.copied && h("p", { class: "attend", role: "status" }, w.month.copied)));
}

export function month(page, c) {
  const { w } = c;
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, w.screen.month),
    chooser(c, page),
    h("p", { class: "attend" }, page.says),
    page.empty && h("p", {}, w.month.nothing),
    next(c, page),
    !page.empty && figures(c, page),
    !page.empty && open(c, page),
    typed(c, page),
    copying(c, page));
}
