// The people an automation is about (T-UX-951): add, change, mark as paid, take off the list.
import { h } from "./ui.js";
import { severalPeople } from "./several.js";
import { askHow, choose, chosen } from "./consent.js";

/**
 * What to send, or which of the screen's words says what is wrong. Amounts are whole rupiah. A phone
 * or an email goes with it when one is written, or when there was one (`had`) to take off.
 */
export function personBody(form, had) {
  const name = (form.name || "").trim();
  // Somebody who owes once has no monthly amount: nothing is asked of a day or an amount they do not have.
  if (had?.no_monthly && !(form.amount || "").replace(/[0\s.,]/g, "")) {
    if (!name) return { missing: "needPersonName", field: "name" };
    const body = { name };
    for (const key of ["phone", "email"]) {
      const value = (form[key] || "").trim();
      if (value || had?.[key]) body[key] = value;
    }
    return { body };
  }
  const due_day = Number(form.day);
  const written = (form.amount || "").trim();
  const amount = /^\d{1,3}([.,]\d{3})*$|^\d+$/.test(written) ? Number(written.replace(/[.,]/g, "")) : 0;
  if (!name) return { missing: "needPersonName", field: "name" };
  if (!Number.isInteger(due_day) || due_day < 1 || due_day > 31) return { missing: "needDayNumber", field: "due_day" };
  if (!amount) return { missing: "needAmount", field: "amount" };
  const body = { name, due_day, amount };
  for (const key of ["phone", "email"]) {
    const value = (form[key] || "").trim();
    if (value || had?.[key]) body[key] = value;
  }
  return { body };
}

const read = (c, prefix) =>
  Object.fromEntries(["name", "day", "amount", "phone", "email"].map((key) => [key, c.value(`${prefix}-${key}`)]));

const fields = (c, prefix, person) => {
  const field = (key, label, attrs) =>
    h("div", { class: "field" }, h("label", { for: `${prefix}-${key}` }, label),
      h("input", { id: `${prefix}-${key}`, "data-keep": `${prefix}-${key}`, autocomplete: "off", ...attrs }));
  return [
    field("name", c.w.name, { type: "text", value: person?.name }),
    field("day", c.w.dueDay, { type: "number", min: 1, max: 31, value: person?.due_day }),
    field("amount", c.w.amount, { type: "text", inputmode: "numeric", value: person?.no_monthly ? "" : person?.amount }),
    field("phone", c.w.phone, { type: "text", inputmode: "tel", value: person?.phone }),
    field("email", c.w.email, { type: "text", inputmode: "email", value: person?.email }),
  ];
};

const looksLikeEmail = (value) => /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test((value || "").trim());

/** How a text about money reaches this person: chat (the owner sends it) or email (practice). */
function way(c, p, change) {
  const { w } = c;
  const email = p.way === "email";
  const can = looksLikeEmail(p.email);
  return h("div", { class: "way" },
    h("p", {}, `${w.way.label}: `, h("b", { class: "way-now" }, email ? w.way.email : w.way.chat)),
    !email && !can && h("p", { class: "quiet" }, w.way.needEmail),
    email
      ? button(c, `way-chat-${p.alias}`, w.way.useChat, () => change({ way: "chat" }))
      : can && button(c, `way-email-${p.alias}`, w.way.useEmail, () => change({ way: "email" })));
}

const refusal = (c, id) => c.problem?.id === id && h("p", { class: "problem", role: "alert" }, c.problem.text);

const button = (c, keep, label, act, kind = "btn") =>
  h("button", { type: "button", class: kind, "data-keep": keep, disabled: c.locked, onclick: act }, label);

export function addPerson(c) {
  const add = () => {
    const made = personBody(read(c, "add"));
    if (made.missing) return c.refuse("add", made.missing, made.field);
    const said = chosen(c, "add-agreed");
    if (said.missing) return c.refuse("add", said.missing);
    const body = said.agreed ? { ...made.body, agreed: said.agreed } : made.body;
    const boxes = ["name", "day", "amount", "phone", "email", "agreed", "agreed-words"].map((key) => `add-${key}`);
    return c.send("add", "/people", body, [], boxes);
  };
  return h("div", { class: "card" }, h("h2", {}, c.w.addSomeone), fields(c, "add"),
    choose(c, "add-agreed", c.w.agreedQ), refusal(c, "add"), button(c, "add-person", c.w.add, add));
}

function row(c, p) {
  const { w } = c;
  const change = (body) => c.send(p.alias, `/people/${encodeURIComponent(p.alias)}`, body);
  const save = async () => {
    const made = personBody(read(c, p.alias), p);
    if (made.missing) return c.refuse(p.alias, made.missing, made.field);
    const done = await change(made.body);
    // An address that would change comes back to be looked at, and nothing is changed yet.
    if (done) c.keepCheck(done.check?.length ? { alias: p.alias, check: done.check, body: made.body } : null);
  };
  const look = c.check?.alias === p.alias && c.check;
  const newOne = async () => {
    if (await change({ ...look.body, seen: true })) c.keepCheck(null);
  };
  return h("li", { class: "card" },
    h("h2", {}, p.name),
    h("p", {}, `${p.amount_text} · ${w.nextDue} ${p.next_due.text}`),
    h("p", { class: "quiet" }, p.paid ? w.paid : w.notPaid),
    // The date that just passed, for a reminder after the due day.
    p.last_due && h("p", { class: "quiet" }, `${w.lastDue} ${p.last_due.text}: ${p.last_paid ? w.paidShort : w.notPaid}`),
    p.stopped && h("p", { class: "attend" }, w.saidStop),
    (p.phone || p.email) && h("p", {}, [p.phone, p.email].filter(Boolean).join(" · ")),
    (p.phone || p.email) && way(c, p, change),
    h("p", { class: p.agreed ? "quiet" : "attend" }, p.permission_text),
    p.shared_text && h("p", { class: "attend" }, p.shared_text),
    refusal(c, p.alias),
    look && h("div", { class: "attend" },
      h("dl", { class: "brief" }, look.check.map((a) => [
        h("div", {}, h("dt", {}, `${a.label}, ${w.oldOne}:`), " ", h("dd", {}, a.before)),
        h("div", {}, h("dt", {}, `${a.label}, ${w.newOne}:`), " ", h("dd", {}, a.after || w.none)),
      ])),
      h("div", { class: "answers" },
        button(c, `seen-${p.alias}`, w.saveNew, newOne),
        button(c, `keep-${p.alias}`, w.keepOld, () => c.keepCheck(null)))),
    button(c, `paid-${p.alias}`, p.paid ? w.markNotPaid : w.markPaid, () => change({ paid: !p.paid })),
    p.last_due && button(c, `last-${p.alias}`, `${p.last_paid ? w.markNotPaidFor : w.markPaidFor} ${p.last_due.text}`, () => change({ last_paid: !p.last_paid })),
    p.agreed
      ? button(c, `unagree-${p.alias}`, w.takePermission, () => change({ not_agreed: true }))
      : h("details", { "data-keep": `agreed-${p.alias}` },
        h("summary", {}, `${w.theyAgreed}: ${p.name}`),
        askHow(c, `agreed-${p.alias}`, p.alias, (how, words) => change({ agreed: { how, words } }))),
    h("details", { "data-keep": `change-${p.alias}` },
      h("summary", {}, `${w.changeIt2} ${p.name}`),
      h("div", { class: "field" }, fields(c, p.alias, p),
        button(c, `save-${p.alias}`, w.save, save),
        button(c, `remove-${p.alias}`, w.remove, () => change({ remove: true })))));
}

/** "They all agreed": one press and one question how, for everyone who has no permission yet. */
export function allAgreed(c, aliases) {
  const said = (how, words) => c.send("all", "/people-agreed", { aliases, how, words });
  return h("div", { class: "card" },
    h("p", {}, c.w.noPermission.replace("{n}", aliases.length)),
    refusal(c, "all"),
    h("details", { "data-keep": "all-agreed" }, h("summary", {}, c.w.theyAllAgreed), askHow(c, "all-agreed", "all", said)));
}

export function people(data, c) {
  const without = data.people.filter((p) => !p.agreed).map((p) => p.alias);
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, c.w.screen.people),
    without.length > 1 && allAgreed(c, without),
    data.people.length === 0 && h("p", {}, c.w.nobodyYet),
    h("ul", { class: "plain" }, data.people.map((p) => row(c, p))),
    addPerson(c),
    severalPeople(c));
}
