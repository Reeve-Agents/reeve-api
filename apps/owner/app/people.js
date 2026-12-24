// The people an automation is about (T-UX-951): add, change, mark as paid, take off the list.
import { h } from "./ui.js";
import { severalPeople } from "./several.js";

/** What to send, or which of the screen's words says what is wrong. Amounts are whole rupiah. */
export function personBody(form) {
  const name = (form.name || "").trim();
  const due_day = Number(form.day);
  const written = (form.amount || "").trim();
  const amount = /^\d{1,3}([.,]\d{3})*$|^\d+$/.test(written) ? Number(written.replace(/[.,]/g, "")) : 0;
  if (!name) return { missing: "needPersonName" };
  if (!Number.isInteger(due_day) || due_day < 1 || due_day > 31) return { missing: "needDay" };
  if (!amount) return { missing: "needAmount" };
  return { body: { name, due_day, amount } };
}

const read = (c, prefix) => ({ name: c.value(`${prefix}-name`), day: c.value(`${prefix}-day`), amount: c.value(`${prefix}-amount`) });

const fields = (c, prefix, person) => {
  const field = (key, label, attrs) =>
    h("div", { class: "field" }, h("label", { for: `${prefix}-${key}` }, label),
      h("input", { id: `${prefix}-${key}`, "data-keep": `${prefix}-${key}`, autocomplete: "off", ...attrs }));
  return [
    field("name", c.w.name, { type: "text", value: person?.name }),
    field("day", c.w.dueDay, { type: "number", min: 1, max: 31, value: person?.due_day }),
    field("amount", c.w.amount, { type: "text", inputmode: "numeric", value: person?.amount }),
  ];
};

const refusal = (c, id) => c.problem?.id === id && h("p", { class: "problem", role: "alert" }, c.problem.text);

const button = (c, keep, label, act, kind = "btn") =>
  h("button", { type: "button", class: kind, "data-keep": keep, disabled: c.locked, onclick: act }, label);

export function addPerson(c) {
  const add = () => {
    const made = personBody(read(c, "add"));
    if (made.missing) return c.refuse("add", made.missing);
    return c.send("add", "/people", made.body, ["add-name", "add-day", "add-amount"]);
  };
  return h("div", { class: "card" }, h("h2", {}, c.w.addSomeone), fields(c, "add"), refusal(c, "add"), button(c, "add-person", c.w.add, add));
}

function row(c, p) {
  const { w } = c;
  const change = (body) => c.send(p.alias, `/people/${encodeURIComponent(p.alias)}`, body);
  const save = () => {
    const made = personBody(read(c, p.alias));
    return made.missing ? c.refuse(p.alias, made.missing) : change(made.body);
  };
  return h("li", { class: "card" },
    h("h2", {}, p.name),
    h("p", {}, `${p.amount_text} · ${w.nextDue} ${p.next_due.text}`),
    h("p", { class: "quiet" }, p.paid ? w.paid : w.notPaid),
    // The date that just passed, for a reminder after the due day.
    p.last_due && h("p", { class: "quiet" }, `${w.lastDue} ${p.last_due.text}: ${p.last_paid ? w.paidShort : w.notPaid}`),
    p.stopped && h("p", { class: "problem" }, w.saidStop),
    refusal(c, p.alias),
    button(c, `paid-${p.alias}`, p.paid ? w.markNotPaid : w.markPaid, () => change({ paid: !p.paid })),
    p.last_due && button(c, `last-${p.alias}`, `${p.last_paid ? w.markNotPaidFor : w.markPaidFor} ${p.last_due.text}`, () => change({ last_paid: !p.last_paid })),
    h("details", { "data-keep": `change-${p.alias}` },
      h("summary", {}, `${w.changeIt2} ${p.name}`),
      h("div", { class: "field" }, fields(c, p.alias, p),
        button(c, `save-${p.alias}`, w.save, save),
        button(c, `remove-${p.alias}`, w.remove, () => change({ remove: true })))));
}

export function people(data, c) {
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, c.w.screen.people),
    data.people.length === 0 && h("p", {}, c.w.nobodyYet),
    h("ul", { class: "plain" }, data.people.map((p) => row(c, p))),
    addPerson(c),
    severalPeople(c));
}
