// The supplier bills (T-UX-970): paste one, see what Reeve read and what to check, then add it. The
// week's list with the owner's yes, and what was paid. Reading changes nothing. Reeve pays nothing,
// and says so.
import { h } from "./ui.js";
import { whole } from "./lists.js";

const BOX = "bill-text";

/** "17 January 2027", as a bill has it. A day of the calendar, not a moment: no time zone may move it. */
export const dated = (date, lang) =>
  new Intl.DateTimeFormat(lang === "id" ? "id-ID" : "en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" }).format(new Date(`${date}T00:00:00Z`));

const button = (c, keep, label, act, main) =>
  h("button", { type: "button", class: main ? "btn btn-main" : "btn", "data-keep": keep, disabled: c.locked, onclick: act }, label);

const field = (keep, label, value, attrs) =>
  h("div", { class: "field" }, h("label", { for: keep }, label),
    h("input", { id: keep, "data-keep": keep, type: "text", autocomplete: "off", value, ...attrs }));

// The screen keeps what a box holds when it is drawn again, also a box that Reeve has filled anew. So
// the boxes of each reading have their own names.
const next = (c) => (c.bill?.n || 0) + 1;
const at = (got, name) => `bill-${got.n}-${name}`;

/** Reads a bill again. What the owner answered before goes with it, and the box it was read from. */
async function read(c, box, request, unread) {
  const got = await c.send("bill", "/bills/read", request);
  if (!got) return;
  // Words that were corrected by hand carry no unread lines: the ones from before stay in sight.
  c.keepBill({ n: next(c), box, request, read: got, unread: request.words ? unread : got.unread });
}

const HEADS = ["supplier", "number", "part", "bill_date", "due", "total", "note"];
const CELLS = ["what", "quantity", "price", "total"];

/** The words of each field as they stand on the screen now. */
function corrected(c, got) {
  const { parsed } = got.read;
  const words = { ...parsed };
  for (const key of HEADS) words[key] = c.value(at(got, key)) ?? parsed[key];
  words.lines = parsed.lines.map((line, i) => {
    const changed = { ...line };
    for (const key of CELLS) changed[key] = c.value(at(got, `${i}-${key}`)) ?? line[key];
    return changed;
  });
  return words;
}

const fromWords = (got, words) => ({ words, ...(got.request.same_as ? { same_as: got.request.same_as } : {}) });

/** What the program needs to add exactly what was shown. */
export function addBody(got, reason) {
  const held = got.read.checks.filter((check) => check.holds).map((check) => check.code);
  const accept = [...new Set(held)];
  return { ...got.request, accept, ...(reason ? { keep_written: reason } : {}) };
}

/** The due day as the owner said it: a word of the field, or a line under the pasted text. */
export function withDue(request, due) {
  if (request.words) return { ...request, words: { ...request.words, due } };
  return { ...request, text: `${request.text}\nDue: ${due}` };
}

/** One line of a bill: a discount or a fee is said in words, goods with their figures. */
export const lineText = (line) =>
  line.sign_words ? `${line.what}: ${line.sign_words}` : `${line.what}: ${line.quantity_text} x ${line.unit_price_text} = ${line.line_total_text}`;

function preview(c, bill) {
  const { w, lang } = c;
  const written = bill.written_total_text;
  const due = dated(bill.due_date, lang);
  return [
    h("dl", { class: "facts" },
      h("dt", {}, w.bills.supplier), h("dd", {}, bill.supplier),
      bill.number && [h("dt", {}, w.bills.number), h("dd", {}, bill.number)],
      bill.part && [h("dt", {}, w.bills.part), h("dd", {}, bill.part)],
      h("dt", {}, w.bills.date), h("dd", {}, dated(bill.bill_date, lang)),
      h("dt", {}, w.bills.due), h("dd", {}, bill.due_words ? `${due} (${bill.due_words})` : due)),
    h("ul", { class: "plain" }, bill.lines.map((line) => h("li", { class: "line" }, lineText(line)))),
    h("p", {}, h("b", {}, `${w.bills.total} ${bill.total_text}`), written && written !== bill.total_text && ` · ${w.bills.written} ${written}`),
  ];
}

/** The fields as Reeve read them, to correct one without writing the whole bill again. */
function correct(c, got) {
  const { w } = c;
  const { parsed, sources } = got.read;
  if (!parsed) return null;
  const names = { supplier: w.bills.supplier, number: w.bills.number, part: w.bills.part, bill_date: w.bills.date, due: w.bills.due, total: w.bills.total, note: w.bills.note };
  const cells = { what: w.bills.what, quantity: w.bills.quantity, price: w.bills.price, total: w.bills.lineTotal };
  const again = () => read(c, got.box, fromWords(got, corrected(c, got)), got.unread);
  return h("details", { "data-keep": "bill-correct" },
    h("summary", {}, w.bills.correct),
    h("div", { class: "stack" },
      HEADS.map((key) => field(at(got, key), names[key], parsed[key])),
      parsed.lines.map((line, i) =>
        h("div", { class: "stack" },
          h("p", { class: "quiet" }, `${w.bills.line} ${i + 1}${sources[i] ? `: ${sources[i]}` : ""}`),
          Object.entries(cells).map(([key, label]) => field(at(got, `${i}-${key}`), `${label} (${w.bills.line} ${i + 1})`, line[key])))),
      button(c, "bill-again", w.bills.readAgain, again)));
}

/** What Reeve asks before it can add the bill. */
function questions(c, got) {
  const { w } = c;
  const { read: r, request } = got;
  const answer = (name, larger) => {
    const others = (request.answers || []).filter((a) => a.field !== name);
    return read(c, got.box, { ...request, answers: [...others, { field: name, larger }] }, got.unread);
  };
  const due = (value) => read(c, got.box, withDue(request, value), got.unread);
  return [
    r.asks.map((ask) =>
      h("div", { class: "card" },
        h("p", {}, ask.words),
        button(c, `bill-${ask.field}-smaller`, ask.smaller_text, () => answer(ask.field, false)),
        button(c, `bill-${ask.field}-larger`, ask.larger_text, () => answer(ask.field, true)))),
    r.due_question && h("div", { class: "card" },
      h("p", {}, r.due_question),
      button(c, "bill-paid-already", w.bills.paidAlready, () => due("already paid")),
      button(c, "bill-due-today", w.bills.today, () => due("today")),
      field("bill-due-day", w.bills.otherDay, "", { type: "date" }),
      button(c, "bill-due-set", w.bills.useDay, () => {
        const day = c.value("bill-due-day");
        return day ? due(day) : c.refuse("bill", "needDay", "bill-due-day");
      })),
    r.maybe_same && !request.same_as && h("div", { class: "card" },
      h("p", {}, w.bills.sameAs.replace("{name}", r.maybe_same)),
      button(c, "bill-same", w.bills.yesSame, () => read(c, got.box, { ...request, same_as: r.maybe_same }, got.unread))),
  ];
}

/** What Reeve read of the bill in the box, and the one press that adds it. */
function reading(c, got) {
  const { w } = c;
  const r = got.read;
  const ready = r.bill && r.asks.length === 0 && !r.due_question && r.refusals.length === 0 && !r.text_fault;
  const sumOff = r.checks.some((check) => check.code === "sum_off" && check.line === null) && r.bill?.written_total_text;
  const add = async () => {
    // What was read is what gets added. After a change in the box or in a field, it is read again.
    const box = c.value(BOX) || "";
    if (box !== got.box) return read(c, box, { text: box });
    const words = r.parsed && corrected(c, got);
    if (words && JSON.stringify(words) !== JSON.stringify(r.parsed)) return read(c, box, fromWords(got, words), got.unread);
    const reason = sumOff ? (c.value("bill-reason") || "").trim() : "";
    const done = await c.send("bill", "/bills", addBody(got, reason));
    if (!done) return;
    if (!done.id) return c.keepBill({ ...got, n: next(c), read: done.read, refused: done.message });
    c.fill(BOX, "");
    c.keepBill({ done: done.message });
  };
  return [
    r.text_fault && h("p", { class: "problem", role: "alert" }, r.text_fault),
    r.bill && preview(c, r.bill),
    r.refusals.length > 0 && h("ul", { class: "plain" }, r.refusals.map((refusal) => h("li", { class: "line attend" }, refusal.words))),
    questions(c, got),
    r.notes.map((note) => h("p", { class: "quiet" }, note)),
    (got.unread || []).length > 0 && h("div", { class: "attend" },
      h("p", {}, h("b", {}, w.bills.unread)),
      h("ul", { class: "plain" }, got.unread.map((line) => h("li", {}, line.words)))),
    r.checks.length > 0 && h("ul", { class: "plain" }, r.checks.map((check) => h("li", { class: check.holds ? "line attend" : "line" }, check.words))),
    correct(c, got),
    got.refused && h("p", { class: "problem", role: "alert" }, got.refused),
    ready && sumOff && field("bill-reason", w.bills.keepWritten, ""),
    ready && button(c, "bill-add", r.held || (got.unread || []).length > 0 ? w.bills.addAnyway : w.bills.add, add, true),
  ];
}

function adding(c) {
  const { w } = c;
  const got = c.bill;
  const show = () => {
    const text = c.value(BOX) || "";
    return text.trim() ? read(c, text, { text }) : c.refuse("bill", "needBill", BOX);
  };
  return h("div", { class: "card" },
    h("h2", {}, w.bills.addTitle),
    h("div", { class: "field" },
      h("label", { for: BOX }, w.bills.paste),
      h("p", { class: "quiet", id: "bill-hint" }, w.bills.pasteHint),
      h("textarea", { id: BOX, rows: 6, "data-keep": BOX, "aria-describedby": "bill-hint" })),
    button(c, "bill-read", w.bills.read, show, !got?.read),
    c.problem?.id === "bill" && h("p", { class: "problem", role: "alert" }, c.problem.text),
    got?.done && h("p", { class: "attend" }, got.done),
    got?.read && reading(c, got));
}

const refusal = (c, id) => c.problem?.id === id && h("p", { class: "problem", role: "alert" }, c.problem.text);

/** What is due this week and late, the owner's yes to exactly this list, and the limit that warns. */
function thisWeek(c, week) {
  const { w } = c;
  const yes = () => {
    const code = (c.value("bill-week-code") || "").trim();
    if (!code) return c.refuse("week", "needCode", "bill-week-code");
    return c.send("week", "/bills/week/approve", { list_hash: week.list_hash, owner_code: code }, ["bill-week-code"]);
  };
  const limit = () => {
    const amount = whole(c.value("bill-limit"));
    return amount === null ? c.refuse("limit", "needNumber", "bill-limit") : c.send("limit", "/bills/week/limit", { limit: amount });
  };
  const noLimit = async () => {
    if (await c.send("limit", "/bills/week/limit", { limit: null })) c.fill("bill-limit", "");
  };
  return h("div", { class: "card" },
    h("h2", {}, w.bills.week),
    week.items.length === 0 && h("p", {}, w.bills.nothingDue),
    h("ul", { class: "plain" }, week.items.map((item) =>
      h("li", { class: item.overdue ? "line attend" : "line" },
        h("b", {}, [item.supplier, item.number].filter(Boolean).join(" · ")),
        h("span", {}, `${item.open_text} · ${item.due_words}`)))),
    week.items.length > 0 && h("p", {}, h("b", {}, `${w.bills.together} ${week.total_text}`)),
    week.over_limit_text && h("p", { class: "attend" }, week.over_limit_text),
    week.approved && h("p", {}, w.bills.saidYes),
    !week.approved && week.items.length > 0 && [
      field("bill-week-code", w.code, "", { type: "password", inputmode: "numeric" }),
      refusal(c, "week"),
      button(c, "bill-week-yes", w.bills.yesList, yes, true),
    ],
    h("p", { class: "quiet" }, week.says),
    h("details", { "data-keep": "bill-limit-box" },
      h("summary", {}, w.bills.limit),
      h("div", { class: "stack" },
        h("p", { class: "quiet" }, w.bills.limitWhy),
        field("bill-limit", w.bills.limitAmount, week.limit ?? "", { inputmode: "numeric" }),
        refusal(c, "limit"),
        button(c, "bill-limit-set", w.bills.setLimit, limit),
        week.limit !== null && button(c, "bill-limit-none", w.bills.noLimit, noLimit))));
}

/** What the owner paid in their own bank app, written down. */
function paying(c, bill) {
  const { w } = c;
  const id = `bill-${bill.id}`;
  const box = `bill-pay-${bill.id}`;
  const change = (body) => c.send(id, `/bills/${encodeURIComponent(bill.id)}`, body);
  const pay = async (amount) => {
    if (amount === null) return c.refuse(id, "needNumber", box);
    if (await change({ pay: amount })) c.fill(box, "");
  };
  const marked = bill.payments.some((payment) => !payment.taken_back);
  return [
    bill.payments.length > 0 && h("ul", { class: "plain" }, bill.payments.map((payment) =>
      h("li", { class: "line" },
        h("span", {}, `${dated(payment.date, c.lang)} · ${payment.amount_text}${payment.taken_back ? ` · ${w.bills.takenBack}` : ""}`),
        payment.outside_list && h("small", {}, w.bills.outsideList),
        payment.can_take_back && button(c, `${box}-back-${payment.id}`, w.takeBack, () => change({ take_back: payment.id }))))),
    bill.state !== "paid" && [
      field(box, w.bills.paidAmount, "", { inputmode: "numeric" }),
      button(c, `${box}-some`, w.bills.markPaid, () => pay(whole(c.value(box)))),
      button(c, `${box}-all`, `${w.bills.markAll} ${bill.open_text}`, () => pay(bill.open)),
    ],
    refusal(c, id),
    h("details", { "data-keep": `bill-more-${bill.id}` },
      h("summary", {}, w.bills.noteOrRemove),
      h("div", { class: "stack" },
        field(`bill-note-${bill.id}`, w.bills.note, bill.note, {}),
        button(c, `bill-note-save-${bill.id}`, w.bills.saveNote, () => change({ note: (c.value(`bill-note-${bill.id}`) || "").trim() })),
        !marked && button(c, `bill-remove-${bill.id}`, w.bills.remove, () => change({ remove: true })))),
  ];
}

/** One bill on the list. */
function row(c, bill) {
  const { w } = c;
  const paid = bill.state === "paid";
  return h("li", { class: "card" },
    h("p", { class: "label" }, paid ? w.bills.paid : bill.due_words),
    h("h3", {}, [bill.supplier, bill.number, bill.part].filter(Boolean).join(" · ")),
    h("p", {}, `${w.bills.total} ${bill.total_text}`, !paid && bill.open !== bill.total && ` · ${w.bills.stillOpen} ${bill.open_text}`),
    h("details", { "data-keep": `bill-lines-${bill.id}` },
      h("summary", {}, w.bills.details),
      h("p", { class: "quiet" }, `${w.bills.date} ${dated(bill.bill_date, c.lang)} · ${w.bills.due} ${dated(bill.due_date, c.lang)}`),
      h("ul", { class: "plain" }, bill.lines.map((line) => h("li", { class: "line" }, lineText(line)))),
      bill.kept_written && h("p", {}, `${w.bills.keptBecause} ${bill.kept_written}`),
      bill.checks.map((check) => h("p", { class: "quiet" }, check.words))),
    bill.note && h("p", { class: "quiet" }, bill.note),
    paying(c, bill));
}

export function bills(list, week, c) {
  const { w } = c;
  // What is paid is out of the way, but not while the owner can still take the payment back.
  const done = (bill) => bill.state === "paid" && !bill.payments.some((payment) => payment.can_take_back);
  const paid = list.bills.filter(done);
  const rows = (all) => h("ul", { class: "plain stack" }, all.map((bill) => row(c, bill)));
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, w.screen.bills),
    h("p", { class: "attend" }, list.says),
    week && list.bills.length > 0 && thisWeek(c, week),
    adding(c),
    h("h2", {}, list.bills.length > 0 ? `${w.bills.yours} · ${w.bills.stillOpen} ${list.open_text}` : w.bills.yours),
    list.bills.length === 0 && h("p", {}, w.bills.none),
    rows(list.bills.filter((bill) => !done(bill))),
    paid.length > 0 && h("details", { "data-keep": "bills-paid" }, h("summary", {}, `${w.bills.paid} (${paid.length})`), rows(paid)));
}
