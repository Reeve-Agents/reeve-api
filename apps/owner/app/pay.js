// The pay of a month (T-UX-971): each person's figures, what was added or taken off and why, money
// given before pay, the owner's yes, the slips for her eyes only, and what she says she paid.
// Reeve pays nothing, checks no law, and says so.
import { h, refusal } from "./ui.js";
import { whole } from "./lists.js";
import { day } from "./hand.js";

const button = (c, keep, label, act, main) =>
  h("button", { type: "button", class: main ? "btn btn-main" : "btn", "data-keep": keep, disabled: c.locked, onclick: act }, label);

const field = (keep, label, value, attrs) =>
  h("div", { class: "field" }, h("label", { for: keep }, label),
    h("input", { id: keep, "data-keep": keep, type: "text", autocomplete: "off", value, ...attrs }));

const choice = (keep, label, options, chosen) =>
  h("div", { class: "field" }, h("label", { for: keep }, label),
    h("select", { id: keep, "data-keep": keep }, options.map(([value, text]) => h("option", { value, selected: value === chosen }, text))));

/** The month and the day of the business, seven hours ahead of UTC. */
export const today = (at) => new Date((at + 7 * 3600) * 1000).toISOString().slice(0, 10);

export function monthAfter(month, step) {
  const [y, m] = month.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1 + step, 1)).toISOString().slice(0, 7);
}

/** Days as halves: "18,5" is 37. Anything finer is refused, nothing is rounded without saying. */
export function halves(written) {
  const found = /^\s*(\d{1,2})(?:[.,]([05]))?\s*$/.exec(written || "");
  return found ? Number(found[1]) * 2 + (found[2] === "5" ? 1 : 0) : null;
}

const person = (view, id) => `/pay/${view.month}/person/${encodeURIComponent(id)}`;

/** How this person is paid, changed by the owner. */
function howPaid(c, view, p) {
  const { w } = c;
  const at = (name) => `pay-${view.month}-${p.id}-${name}`;
  const kind = c.value(at("kind")) || p.mode.kind;
  const save = () => {
    const mode = { kind };
    if (kind === "fixed") mode.amount = whole(c.value(at("amount")));
    else Object.assign(mode, { rate: whole(c.value(at("rate"))), halves: halves(c.value(at("days"))) });
    if (Object.values(mode).includes(null)) return c.refuse(p.id, kind === "fixed" ? "needAmount" : "needDays", at(kind === "fixed" ? "amount" : "days"));
    return c.send(p.id, person(view, p.id), { mode });
  };
  return h("details", { "data-keep": at("how") },
    h("summary", {}, w.pay.how),
    h("div", { class: "stack" },
      h("div", { class: "field" }, h("label", { for: at("kind") }, w.pay.kind),
        h("select", { id: at("kind"), "data-keep": at("kind"), onchange: () => c.redraw() },
          ["daily", "fixed"].map((value) => h("option", { value, selected: value === kind }, w.pay[value])))),
      kind === "fixed"
        ? field(at("amount"), w.pay.amount, p.mode.amount ?? "", { inputmode: "numeric" })
        : [field(at("rate"), w.pay.rate, p.mode.rate ?? "", { inputmode: "numeric" }),
           field(at("days"), w.pay.days, p.mode.halves === undefined ? "" : String(p.mode.halves / 2), { inputmode: "decimal" })],
      button(c, at("save"), w.pay.save, save)));
}

/** A bonus, a cut, money taken off for an advance, or a correction, always with its reason. */
function newLine(c, view, p) {
  const { w } = c;
  const at = (name) => `pay-${view.month}-${p.id}-line-${name}`;
  const add = async () => {
    const amount = whole(c.value(at("amount")));
    if (amount === null) return c.refuse(p.id, "needAmount", at("amount"));
    const reason = (c.value(at("reason")) || "").trim();
    if (reason.length < 3) return c.refuse(p.id, "needReason", at("reason"));
    if (await c.send(p.id, person(view, p.id), { add_line: { kind: c.value(at("kind")), amount, reason } })) {
      c.fill(at("amount"), "");
      c.fill(at("reason"), "");
    }
  };
  return h("details", { "data-keep": at("box") },
    h("summary", {}, w.pay.addLine),
    h("div", { class: "stack" },
      choice(at("kind"), w.pay.what, ["bonus", "cut", "advance"].map((kind) => [kind, w.pay.kinds[kind]]), "bonus"),
      field(at("amount"), w.pay.amount, "", { inputmode: "numeric" }),
      field(at("reason"), w.pay.reason, "", { maxlength: 120 }),
      button(c, at("add"), w.pay.add, add)));
}

/** A pay that was said yes to does not change: a mistake in it goes into a later month. */
function fixLater(c, view, p) {
  const { w } = c;
  const at = (name) => `pay-${view.month}-${p.id}-fix-${name}`;
  const id = `fix-${p.id}`;
  const save = async () => {
    const amount = whole(c.value(at("amount")));
    if (amount === null) return c.refuse(id, "needAmount", at("amount"));
    const reason = (c.value(at("reason")) || "").trim();
    if (reason.length < 3) return c.refuse(id, "needReason", at("reason"));
    if (await c.send(id, "/pay/corrections", { person: p.id, for_month: view.month, adds: c.value(at("way")) !== "less", amount, reason })) {
      c.fill(at("amount"), "");
      c.fill(at("reason"), "");
    }
  };
  return h("details", { "data-keep": at("box") },
    h("summary", {}, w.pay.wrong),
    h("div", { class: "stack" },
      h("p", { class: "quiet" }, w.pay.wrongWhy),
      choice(at("way"), w.pay.what, [["more", w.pay.tooLittle], ["less", w.pay.tooMuch]], "more"),
      field(at("amount"), w.pay.amount, "", { inputmode: "numeric" }),
      field(at("reason"), w.pay.reason, "", { maxlength: 100 }),
      button(c, at("save"), w.pay.writeDown, save),
      refusal(c, id)));
}

/** What waits from an earlier month: suggested, and put in only by the owner's press. */
function waiting(c, view) {
  const { w } = c;
  const rows = view.suggested || [];
  return rows.length > 0 && h("div", { class: "card" },
    h("h2", {}, w.pay.earlier),
    h("ul", { class: "plain" }, rows.map((r) =>
      h("li", { class: "line" },
        h("b", {}, `${r.name} · ${r.adds ? "+" : "-"} ${r.amount_text}`),
        h("small", {}, `${r.for_month_text}: ${r.reason}`),
        view.state !== "approved" && button(c, `pay-use-${r.id}`, w.pay.use, () => c.send("earlier", person(view, r.person), { use_correction: r.id })),
        button(c, `pay-drop-${r.id}`, w.pay.remove, () => c.send("earlier", `/pay/corrections/${r.id}`, { remove: true }))))),
    refusal(c, "earlier"));
}

/** The slip, for the owner's eyes: the same words as plain text, to copy. */
function slipOf(c, slip) {
  const { w } = c;
  return h("div", { class: "attend stack" },
    h("p", { class: "kept-lines" }, slip.text),
    button(c, "pay-slip-copy", w.pay.copy, () => c.copy(slip.text)),
    button(c, "pay-slip-close", w.pay.close, () => c.keepSlip(null)));
}

function card(c, view, p, main) {
  const { w, lang } = c;
  // What was said yes to stays as it is until she opens it again on purpose.
  const approved = view.state === "approved";
  const open = !approved && !p.paid_on;
  const show = async () => {
    const got = await c.send(p.id, `/pay/${view.month}/slip/${encodeURIComponent(p.id)}`);
    if (got) c.keepSlip(got);
  };
  const paid = (value) => () => c.send(p.id, `/pay/${view.month}/paid/${encodeURIComponent(p.id)}`, { paid: value });
  return h("li", { class: "card" },
    h("h2", {}, p.name),
    h("dl", { class: "facts" },
      h("dt", {}, p.days_text ? `${w.pay.base} (${p.days_text})` : w.pay.base), h("dd", {}, p.base_text),
      h("dt", {}, w.pay.added), h("dd", {}, p.extra_text),
      h("dt", {}, w.pay.takenOff), h("dd", {}, p.taken_off_text),
      h("dt", {}, h("b", {}, w.pay.pay)), h("dd", {}, h("b", {}, p.pay_text))),
    !view.advances_note && p.advance_open_text !== "Rp0" && h("p", {}, p.advance_open_text === p.advance_open_after_text
      ? w.pay.advanceLeft.replace("{after}", p.advance_open_after_text)
      : w.pay.advanceOpen.replace("{before}", p.advance_open_text).replace("{after}", p.advance_open_after_text)),
    p.advance_clipped && h("p", { class: "attend" }, w.pay.clipped),
    p.fault && h("p", { class: "problem", role: "alert" }, p.fault),
    p.lines.length > 0 && h("ul", { class: "plain" }, p.lines.map((line) =>
      h("li", { class: "line" },
        h("span", {}, `${w.pay.kinds[line.kind] || line.kind}: ${line.amount_text}${line.typed_text ? ` (${line.typed_text})` : ""}`),
        h("small", {}, line.reason),
        open && button(c, `pay-${view.month}-${p.id}-remove-${line.index}`, w.pay.remove, () => c.send(p.id, person(view, p.id), { remove_line: line.index }))))),
    p.paid_on && h("p", {}, h("b", {}, w.pay.paidOn.replace("{day}", day(p.paid_on, lang)))),
    p.paid_on === today(c.status.now.at) && button(c, `pay-unpaid-${p.id}`, w.takeBack, paid(false)),
    approved && !p.paid_on && button(c, `pay-paid-${p.id}`, w.pay.iPaid.replace("{amount}", p.pay_text), paid(true), main),
    open && [howPaid(c, view, p), newLine(c, view, p)],
    approved && fixLater(c, view, p),
    button(c, `pay-slip-${p.id}`, w.pay.slip, show),
    c.slip?.id === p.id && c.slip.month === view.month && slipOf(c, c.slip),
    refusal(c, p.id));
}

/** Money given before pay: written down on the day, taken off a pay later. */
function advances(c, view) {
  const { w, lang } = c;
  const give = async () => {
    const amount = whole(c.value("pay-advance-amount"));
    if (amount === null) return c.refuse("advance", "needAmount", "pay-advance-amount");
    const reason = (c.value("pay-advance-reason") || "").trim();
    if (reason.length < 3) return c.refuse("advance", "needReason", "pay-advance-reason");
    const date = c.value("pay-advance-date") || null;
    if (await c.send("advance", "/pay/advances", { person: c.value("pay-advance-person"), amount, reason, date })) {
      c.fill("pay-advance-amount", "");
      c.fill("pay-advance-reason", "");
    }
  };
  return h("div", { class: "card" },
    h("h2", {}, w.pay.advances),
    view.advances.length > 0 && h("ul", { class: "plain" }, view.advances.map((a) =>
      h("li", { class: "line" },
        h("span", {}, `${a.name} · ${a.amount_text} · ${day(a.date, lang)}`),
        h("small", {}, a.reason),
        a.can_remove && button(c, `pay-advance-remove-${a.id}`, w.pay.remove, () => c.send("advance", `/pay/advances/${a.id}`, { remove: true }))))),
    h("details", { "data-keep": "pay-advance-box" },
      h("summary", {}, w.pay.give),
      h("div", { class: "stack" },
        choice("pay-advance-person", w.pay.who, view.people.map((p) => [p.id, p.name])),
        field("pay-advance-amount", w.pay.amount, "", { inputmode: "numeric" }),
        field("pay-advance-reason", w.pay.reason, "", { maxlength: 120 }),
        field("pay-advance-date", w.pay.dayGiven, "", { type: "date" }),
        button(c, "pay-advance-add", w.pay.writeDown, give))),
    refusal(c, "advance"));
}

/** Taking the yes back, on purpose and with the code. Not once somebody is marked as paid. */
function again(c, view) {
  const { w } = c;
  if (view.people.some((p) => p.paid_on)) return h("p", { class: "quiet" }, w.pay.somePaid);
  const reopen = () => {
    const code = (c.value("pay-reopen-code") || "").trim();
    if (!code) return c.refuse("reopen", "needCode", "pay-reopen-code");
    return c.send("reopen", `/pay/${view.month}/reopen`, { owner_code: code }, ["pay-reopen-code"]);
  };
  return h("details", { "data-keep": "pay-reopen-box" },
    h("summary", {}, w.pay.change),
    h("div", { class: "stack" },
      h("p", { class: "quiet" }, w.pay.changeWhy),
      field("pay-reopen-code", w.code, "", { type: "password", inputmode: "numeric" }),
      button(c, "pay-reopen", w.pay.takeYesBack, reopen),
      refusal(c, "reopen")));
}

/** The whole month, the two counts, and the yes to exactly these figures. */
function total(c, view) {
  const { w } = c;
  const early = view.month > today(c.status.now.at).slice(0, 7);
  const yes = () => {
    const code = (c.value("pay-code") || "").trim();
    if (!code) return c.refuse("pay", "needCode", "pay-code");
    return c.send("pay", `/pay/${view.month}/approve`, { hash: view.hash, owner_code: code }, ["pay-code"]);
  };
  return h("div", { class: "card" },
    h("h2", {}, `${w.pay.together} ${view.totals.pay_text}`),
    h("p", { class: view.check.agrees ? "quiet" : "problem" }, view.check.agrees ? w.pay.agree : w.pay.differ),
    view.state === "approved" && [h("p", {}, w.pay.saidYes), again(c, view)],
    view.state !== "approved" && early && h("p", { class: "quiet" }, w.pay.early),
    view.state !== "approved" && !early && view.ready && view.check.agrees && [
      view.version > 1 && h("p", {}, w.pay.changed),
      field("pay-code", w.code, "", { type: "password", inputmode: "numeric" }),
      button(c, "pay-yes", w.pay.yes, yes, true),
    ],
    view.state !== "approved" && !view.ready && h("p", { class: "attend" }, w.pay.notReady),
    refusal(c, "pay"));
}

export function pay(view, c) {
  const { w } = c;
  const next = view.state === "approved" && view.people.find((p) => !p.paid_on);
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, `${w.screen.pay} · ${view.month_text}`),
    h("p", { class: "attend" }, view.says),
    view.people.length === 0
      ? [h("p", {}, w.pay.noList), button(c, "pay-to-lists", w.pay.toLists, () => c.go("lists"), true)]
      : [
          view.who_changed && h("p", { class: "attend" }, view.who_changed),
          view.advances_note && h("p", { class: "quiet" }, view.advances_note),
          waiting(c, view),
          h("ul", { class: "plain stack" }, view.people.map((p) => card(c, view, p, p === next))),
          total(c, view),
          advances(c, view),
        ],
    button(c, "pay-before", w.pay.before, () => c.payMonth(monthAfter(view.month, -1))),
    button(c, "pay-after", w.pay.after, () => c.payMonth(monthAfter(view.month, 1))));
}
