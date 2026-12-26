// The two lists with numbers (T-UX-956): what is in stock and the pay. The owner writes the numbers.
import { h } from "./ui.js";

/** A whole number as people write it: 2500000, 2.500.000 or 2,500,000. Null when it is not one. */
export function whole(written) {
  const text = (written || "").trim();
  return /^\d{1,3}([.,]\d{3})+$|^\d+$/.test(text) ? Number(text.replace(/[.,]/g, "")) : null;
}

/** What to send for a row, or which of the screen's words says what is wrong. */
export function rowBody(form, hasLimit) {
  const name = (form.name || "").trim();
  const number = whole(form.number);
  if (!name) return { missing: "needRowName", field: "name" };
  if (number === null) return { missing: "needNumber", field: "number" };
  if (!hasLimit) return { body: { name, number, unit: null, limit: null } };
  const written = (form.limit || "").trim();
  const limit = written ? whole(written) : null;
  if (written && limit === null) return { missing: "needLimit", field: "limit" };
  return { body: { name, number, unit: (form.unit || "").trim() || null, limit } };
}

const read = (c, prefix) => ({
  name: c.value(`${prefix}-name`),
  number: c.value(`${prefix}-number`),
  unit: c.value(`${prefix}-unit`),
  limit: c.value(`${prefix}-limit`),
});

function fields(c, prefix, list, row) {
  const field = (key, label, value, mode) =>
    h("div", { class: "field" }, h("label", { for: `${prefix}-${key}` }, label),
      h("input", { id: `${prefix}-${key}`, "data-keep": `${prefix}-${key}`, type: "text", autocomplete: "off", inputmode: mode, value }));
  return [
    field("name", c.w.name, row?.name),
    field("number", list.number_label, row?.number, "numeric"),
    list.has_limit && field("unit", c.w.unit, row?.unit),
    list.has_limit && field("limit", c.w.limit, row?.limit, "numeric"),
  ];
}

const refusal = (c, id) => c.problem?.id === id && h("p", { class: "problem", role: "alert" }, c.problem.text);

const button = (c, keep, label, act) =>
  h("button", { type: "button", class: "btn", "data-keep": keep, disabled: c.locked, onclick: act }, label);

function addRow(c, list) {
  const id = `add-${list.id}`;
  const add = () => {
    const made = rowBody(read(c, id), list.has_limit);
    if (made.missing) return c.refuse(id, made.missing, made.field);
    return c.send(id, `/lists/${list.id}`, made.body, [], ["name", "number", "unit", "limit"].map((key) => `${id}-${key}`));
  };
  return h("div", { class: "card" }, h("h3", {}, `${c.w.addTo} ${list.name}`), fields(c, id, list), refusal(c, id), button(c, id, c.w.add, add));
}

function item(c, list, row) {
  const { w } = c;
  const id = `row-${row.id}`;
  const change = (body) => c.send(id, `/lists/${list.id}/${encodeURIComponent(row.id)}`, body);
  const save = () => {
    const made = rowBody(read(c, id), list.has_limit);
    return made.missing ? c.refuse(id, made.missing, made.field) : change(made.body);
  };
  return h("li", { class: "card" },
    h("h3", {}, row.name),
    h("p", {}, `${list.number_label}: ${row.number_text}`),
    row.limit_text && h("p", { class: "quiet" }, `${w.limit}: ${row.limit_text}`),
    // Said in words: a colour alone would not reach everyone.
    row.low && h("p", { class: "attend" }, w.low),
    refusal(c, id),
    h("details", { "data-keep": `change-${row.id}` },
      h("summary", {}, `${w.changeIt2} ${row.name}`),
      h("div", { class: "field" }, fields(c, id, list, row),
        button(c, `save-${row.id}`, w.save, save),
        button(c, `remove-${row.id}`, w.remove, () => change({ remove: true })))));
}

/** One list with its rows and the form to add one. Also shown while telling Reeve, when it is empty. */
export function numberList(list, c) {
  return h("section", { class: "stack" },
    h("h2", {}, list.name),
    list.rows.length === 0 && h("p", {}, c.w.emptyList),
    h("ul", { class: "plain" }, list.rows.map((row) => item(c, list, row))),
    list.total_text && h("p", {}, h("b", {}, `${c.w.total}: ${list.total_text}`)),
    addRow(c, list));
}

export function lists(data, c) {
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, c.w.screen.lists),
    data.lists.map((list) => numberList(list, c)));
}
