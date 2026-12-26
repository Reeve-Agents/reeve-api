// The money that has not come in yet (T-UX-750): who owes what and since when, the question of the
// day, one text for one person that the owner sends herself, and what came in after her texts.
// Reeve collects nothing. What it cannot see is "not known", and every "no" is in the core's own words.
import { h, refusal } from "./ui.js";
import { whole } from "./lists.js";
import { card as message, day } from "./hand.js";
import { today } from "./pay.js";

/** How many people are shown before "show more". */
const FIRST = 5;
const MORE = 20;
export const KINDS = ["service", "trip", "brand", "preorder", "rent", "other"];

const button = (c, keep, label, act, main) =>
  h("button", { type: "button", class: main ? "btn btn-main" : "btn", "data-keep": keep, disabled: c.locked, onclick: act }, label);

const field = (keep, label, attrs) =>
  h("div", { class: "field" }, h("label", { for: keep }, label),
    h("input", { id: keep, "data-keep": keep, type: "text", autocomplete: "off", ...attrs }));

const choice = (keep, label, options, attrs) =>
  h("div", { class: "field" }, h("label", { for: keep }, label),
    h("select", { id: keep, "data-keep": keep, ...attrs }, options.map(([value, text, selected]) => h("option", { value, selected }, text))));

const tick = (keep, label) => h("label", { class: "tick" }, h("input", { type: "checkbox", "data-keep": keep }), h("span", {}, label));

const fold = (keep, title, ...inside) => h("details", { "data-keep": keep }, h("summary", {}, title), h("div", { class: "stack" }, inside));

/** A sum of several things, written as the core writes one: "Rp1,500,000", "Rp1.500.000". */
export const rupiah = (n, lang) => `Rp${n.toLocaleString(lang === "id" ? "id-ID" : "en-US")}`;

const change = (c, row, body, id = row.id) => c.send(id, `/promises/${encodeURIComponent(row.id)}`, body);

/** One entry for each person, whoever is late the longest first, in the order the core gives. */
export function byPerson(rows) {
  const all = new Map();
  for (const row of rows) {
    if (!all.has(row.person)) all.set(row.person, { person: row.person, name: row.name, rows: [], open: 0 });
    const one = all.get(row.person);
    one.rows.push(row);
    one.open += row.open;
  }
  return [...all.values()];
}

/** What is due, what is not due yet, what somebody says is wrong. */
export function groups(rows, now) {
  const open = rows.filter((r) => r.state !== "disputed");
  return {
    due: byPerson(open.filter((r) => r.due <= now)),
    ahead: byPerson(open.filter((r) => r.due > now)),
    disputed: byPerson(rows.filter((r) => r.state === "disputed")),
  };
}

// ---- one thing somebody owes ----

/** Money that came for one thing: all that is open, or a part, today or on another day. */
function money(c, row) {
  const { w } = c;
  const at = (name) => `${row.id}-${name}`;
  const part = async () => {
    const came = whole(c.value(at("came")));
    if (!came) return c.refuse(row.id, "needAmount", at("came"));
    const on = c.value(at("came-on"));
    if (await change(c, row, on ? { came, came_on: on } : { came })) c.fill(at("came"), "");
  };
  return [
    button(c, at("all"), w.promises.allIn.replace("{sum}", row.open_text), () => change(c, row, { came: row.open })),
    field(at("came"), w.promises.part, { inputmode: "numeric" }),
    field(at("came-on"), w.promises.partDay, { type: "date" }),
    button(c, at("part"), w.promises.writePart, part),
  ];
}

/**
 * What was written, put right: the person, the kind, what for, the amount, the day. A monthly amount
 * is changed on the people list. What the core does not let go through, it says in its own words.
 */
function correction(c, row, list) {
  const { w } = c;
  const at = (name) => `${row.id}-fix-${name}`;
  if (row.monthly) return h("p", { class: "quiet" }, w.promises.monthly);
  const save = () => {
    const amount = whole(c.value(at("amount")));
    if (!amount) return c.refuse(row.id, "needAmount", at("amount"));
    const body = {};
    const what = (c.value(at("what")) || "").trim();
    if (what && what !== row.what) body.what = what;
    if (amount !== row.amount) body.amount = amount;
    if (c.value(at("due")) && c.value(at("due")) !== row.due) body.due = c.value(at("due"));
    if (c.value(at("kind")) && c.value(at("kind")) !== row.kind) body.kind = c.value(at("kind"));
    if (c.value(at("who")) && c.value(at("who")) !== row.person) body.person = c.value(at("who"));
    return Object.keys(body).length ? change(c, row, body) : c.refuse(row.id, "nothingChanged", at("what"));
  };
  return fold(at("box"), w.promises.correct,
    choice(at("who"), w.promises.who, list.map((p) => [p.alias, p.name, p.alias === row.person])),
    choice(at("kind"), w.promises.kind, KINDS.map((kind) => [kind, w.promises.kinds[kind], kind === row.kind])),
    field(at("what"), w.promises.what, { value: row.what, maxlength: 80 }),
    field(at("amount"), w.promises.amountAll, { value: row.amount, inputmode: "numeric" }),
    field(at("due"), w.promises.due, { type: "date", value: row.due }),
    button(c, at("save"), w.promises.save, save));
}

function thing(c, row) {
  return h("li", { class: "line" },
    h("b", {}, row.what),
    h("span", {}, [row.open_text, row.due_words].filter(Boolean).join(" · ")),
    row.open !== row.amount && h("small", {}, c.w.promises.leftOf.replace("{sum}", row.amount_text)),
    [row.promised_words, row.text?.words, !row.look && row.waits].filter(Boolean).map((words) => h("small", {}, words)),
    row.look && [h("p", { class: "attend" }, row.waits), button(c, `${row.id}-looked`, c.w.promises.looked, () => change(c, row, { looked: true }))],
    refusal(c, row.id));
}

/** What the owner can write down about one thing. */
function notes(c, row, list) {
  const { w } = c;
  const at = (name) => `${row.id}-${name}`;
  const named = () => {
    const promised = c.value(at("named"));
    return promised ? change(c, row, { promised }) : c.refuse(row.id, "needDay", at("named"));
  };
  return [
    money(c, row),
    field(at("named"), w.promises.named, { type: "date", value: row.promised }),
    h("div", { class: "row-of" },
      button(c, at("name-day"), w.promises.writeDay, named),
      row.promised && button(c, at("no-day"), w.promises.noDay, () => change(c, row, { promised: "" }))),
    row.state === "disputed"
      ? button(c, at("right"), w.promises.right, () => change(c, row, { disputed: false }))
      : button(c, at("wrong"), w.promises.wrong, () => change(c, row, { disputed: true })),
    button(c, at("let-go"), w.promises.letGo, () => change(c, row, { given_up: true })),
    correction(c, row, list),
  ];
}

/** Writes the text for one person, in the core's words or in the owner's own. It comes in front. */
async function prepare(c, person, text, id, numbers) {
  if (await c.send(id, "/promise-text", { person, text, numbers })) c.keepPromises({ front: person, numbers: null });
}

/** One short entry for each person. What can be pressed for them is behind one line. */
function person(c, one, part, texts, list) {
  const { w, lang } = c;
  const id = `text-of-${one.person}`;
  return h("li", { class: "card" },
    h("h2", { class: "name" }, one.name),
    one.rows.length > 1 && h("p", {}, h("b", {}, w.promises.together.replace("{sum}", rupiah(one.open, lang)))),
    h("ul", { class: "plain" }, one.rows.map((row) => thing(c, row))),
    refusal(c, id),
    fold(`${part}-note-${one.person}`, w.promises.note.replace("{name}", one.name),
      // Also for somebody who gets none now: the core says why.
      texts && button(c, id, w.promises.textFor.replace("{name}", one.name), () => prepare(c, one.person, null, id)),
      one.rows.length > 1 ? one.rows.map((row) => fold(`${row.id}-note`, row.what, notes(c, row, list))) : notes(c, one.rows[0], list)));
}

// ---- the question of the day ----

/** Nothing is taken as "not paid" by silence: one press for those who are ticked, another for nobody. */
function question(c, data) {
  const { w } = c;
  const ask = data.ask;
  if (!ask) return null;
  const at = (p) => `in-${p.person}`;
  const ticked = () => ask.people.filter((p) => c.checked(at(p)));
  const answer = (came) => c.send("came-in", "/came-in", { day: ask.day, came });
  const some = () => (ticked().length ? answer(ticked().map((p) => p.person)) : c.refuse("came-in", "needTick"));
  const nobody = () => (ticked().length ? c.refuse("came-in", "needNoTick") : answer([]));
  const asked = new Set(ask.people.map((p) => p.person));
  const now = today(c.status.now.at);
  const due = data.rows.filter((r) => asked.has(r.person) && r.state === "open" && r.due <= now);
  const part = async () => {
    const row = due.find((r) => r.id === c.value("part-of"));
    const came = whole(c.value("part-came"));
    if (!row || !came) return c.refuse("part", "needAmount", "part-came");
    if (await change(c, row, { came }, "part")) c.fill("part-came", "");
  };
  return h("div", { class: "card" },
    h("h2", { id: "question", tabindex: "-1" }, ask.question),
    h("p", { class: "quiet" }, w.promises.tickAll),
    ask.people.map((p) => tick(at(p), `${p.name} · ${p.open_text} · ${p.about}`)),
    h("div", { class: "answers" },
      button(c, "came-in-save", w.promises.saveTicked, some, true),
      button(c, "came-in-none", ask.none, nobody)),
    refusal(c, "came-in"),
    due.length > 0 && fold("part-box", w.promises.onlyPart,
      choice("part-of", w.promises.whichThing, due.map((r) => [r.id, `${r.name}: ${r.what} (${r.open_text})`])),
      field("part-came", w.promises.part, { inputmode: "numeric" }),
      button(c, "part-save", w.promises.writePart, part),
      refusal(c, "part")));
}

/** What was just written down as come in, while it can be taken back. */
function undo(c, data) {
  const { w, lang } = c;
  const parts = [...data.rows, ...data.closed].flatMap((row) => row.parts.filter((p) => p.can_take_back).map((p) => ({ row, p })));
  return parts.length > 0 && h("div", { class: "card" },
    h("h2", {}, w.promises.justIn),
    h("p", { class: "quiet" }, w.promises.tenMinutes),
    h("ul", { class: "plain" }, parts.map(({ row, p }) =>
      h("li", { class: "line" },
        h("b", {}, `${row.name}: ${p.amount_text}`),
        h("small", {}, `${row.what} · ${day(p.date, lang)}`),
        button(c, `back-${row.id}-${p.id}`, w.promises.takeBack, () => change(c, row, { take_back: p.id }, "undo"))))),
    refusal(c, "undo"));
}

// ---- one text at a time ----

/**
 * The texts about these things: the ones that wait for "did you send it?" or for their mail to go (and
 * the ones handed over today, so the words of the program stay in view), then who can get one.
 */
export function textsToDo(data, messages, kept, day = null) {
  const last = new Map();
  for (const row of [...data.rows, ...data.closed]) {
    const found = row.text && messages.find((m) => m.id === row.text.id);
    if (found) last.set(found.id, found);
  }
  const asked = [...last.values()].filter((m) => m.question || m.mail === "waiting" || (m.mail === "sent" && day && m.opened_on === day));
  const waiting = (one) => [...last.values()].filter((m) => m.person === one && ["ready", "later"].includes(m.state)).at(-1);
  const people = data.texts.people.filter((one) => one === kept?.front || !kept?.skip?.includes(one));
  const first = (one) => (one === kept?.front ? 0 : waiting(one)?.state === "later" ? 2 : 1);
  return [
    ...asked.map((m) => ({ person: m.person, message: m })),
    ...people.toSorted((a, b) => first(a) - first(b)).map((one) => ({ person: one, message: waiting(one) })),
  ];
}

function text(c, data, messages) {
  const { w } = c;
  const kept = c.promises;
  const all = textsToDo(data, messages, kept, c.status?.now ? today(c.status.now.at) : null);
  const [one] = all;
  const why = data.texts.why_not && h("p", { class: "attend" }, data.texts.why_not);
  if (!one) return why && h("section", { class: "stack" }, h("h2", {}, w.promises.texts), why);
  const m = one.message;
  const row = [...data.rows, ...data.closed].find((r) => r.person === one.person);
  const name = m?.name || row?.name || one.person;
  const leftOut = data.texts.left_out.find((l) => l.person === one.person);
  // To copy is to press: it is asked first if the text is still right, and it counts as opened.
  const copy = async () => {
    c.keepHand(null);
    if (await c.send(m.id, `/hand/${encodeURIComponent(m.id)}/open`, { again: false })) c.copy(m.text, w.promises.copied);
  };
  // Another text in the same message starts the box afresh.
  const box = m && `${m.id}-own-${m.text.length}`;
  // "Is 1234567890 an amount of money?" is answered once for this text. Other words are asked afresh.
  const answered = (words) => (kept?.numbers?.words === words ? kept.numbers.all : undefined);
  const own = (answer) => {
    const words = (c.value(box) || "").trim();
    if (!words) return c.refuse("text", "needMessage", box);
    const all = answer ? { ...answered(words), ...answer } : answered(words);
    if (answer) c.keepPromises({ numbers: { words, all } });
    return prepare(c, one.person, words, "text", all);
  };
  const number = c.problem?.id === "text" && c.problem.ask;
  const skip = () => c.keepPromises({ front: null, skip: [...(kept?.skip || []), one.person] });
  return h("section", { class: "stack" },
    h("h2", {}, w.promises.texts),
    why,
    leftOut && h("p", { class: "attend" }, leftOut.words),
    m
      ? h("ul", { class: "plain stack" }, message(c, m, !data.ask))
      : h("div", { class: "card" }, h("h3", {}, name), h("p", { class: "quiet" }, w.promises.notWritten),
        button(c, "text-write", w.promises.textFor.replace("{name}", name), () => prepare(c, one.person, null, "text"), !data.ask)),
    m && !m.question && !m.mail && [
      m.can_open && !m.by_email && !m.warns && button(c, `${m.id}-copy`, w.promises.copy, copy),
      fold(`${m.id}-change`, w.promises.changeText,
        h("div", { class: "field" }, h("label", { for: box }, w.promises.yourWords),
          h("textarea", { id: box, "data-keep": box, rows: 6, maxlength: 1000 }, m.text)),
        h("p", { class: "quiet" }, w.promises.checked),
        button(c, `${m.id}-use`, w.promises.useMine, () => own()),
        button(c, `${m.id}-again`, w.promises.writeAgain, () => prepare(c, one.person, null, "text"))),
    ],
    refusal(c, "text"),
    number && h("div", { class: "answers" },
      button(c, "number-no", w.promises.notMoney, () => own({ [number]: false })),
      button(c, "number-yes", w.promises.isMoney, () => own({ [number]: true }))),
    !m && !number && c.problem?.id === "text" && button(c, "text-people", w.promises.toPeople, () => c.go("people")),
    !m?.question && !m?.mail && button(c, "text-skip", w.promises.notToday.replace("{name}", name), skip),
    all.length > 1 && h("p", { class: "quiet" }, w.promises.others.replace("{n}", all.length - 1)));
}

// ---- adding one, or many from a paste ----

function addOne(c, list, first) {
  const { w } = c;
  const who = c.value("add-who") || "new";
  const kinds = KINDS.map((kind) => [kind, w.promises.kinds[kind]]);
  const add = async () => {
    const name = (c.value("add-name") || "").trim();
    if (who === "new" && !name) return c.refuse("add", "needRowName", "add-name");
    const what = (c.value("add-what") || "").trim();
    if (!what) return c.refuse("add", "needWhat", "add-what");
    const amount = whole(c.value("add-amount"));
    if (!amount) return c.refuse("add", "needAmount", "add-amount");
    const due = c.value("add-due");
    if (!due) return c.refuse("add", "needDay", "add-due");
    const body = { ...(who === "new" ? { name } : { person: who }), what, kind: c.value("add-kind") || "service", amount, due };
    if (c.checked("add-else")) body.somebody_else = true;
    if (c.checked("add-second")) body.again = true;
    const done = await c.send("add", "/promises", body);
    if (done) for (const key of ["name", "what", "amount", "due"]) c.fill(`add-${key}`, "");
    c.keepPromises({ again: !done });
  };
  const box = fold("add-box", w.promises.addOne,
    choice("add-who", w.promises.who, [["new", w.promises.newPerson, true], ...list.map((p) => [p.alias, p.name])], { onchange: () => c.redraw() }),
    who === "new" && field("add-name", w.name, { maxlength: 60 }),
    field("add-what", w.promises.what, { maxlength: 80 }),
    choice("add-kind", w.promises.kind, kinds),
    field("add-amount", w.promises.amountAll, { inputmode: "numeric" }),
    field("add-due", w.promises.due, { type: "date" }),
    refusal(c, "add"),
    // Only after a "no": the core asked if it is somebody else, or a second one.
    c.promises?.again && [who === "new" && tick("add-else", w.promises.somebodyElse), tick("add-second", w.promises.second)],
    button(c, "add-save", w.promises.add, add));
  // With nothing on the list yet, the box to write the first one is open: one press less.
  if (first) box.attrs.open = true;
  return h("div", { class: "card" }, box);
}

const PASTE = "paste-text";

/** Nothing is added before the press, and what is not sure is asked line by line. */
function paste(c) {
  const { w } = c;
  const got = c.promises?.paste;
  const call = (from, add) => c.send("paste", "/promise-lines", { text: from.text, kind: from.kind, ...from.picks, add });
  const show = async (picks = {}) => {
    const from = { text: c.value(PASTE) || "", kind: c.value("paste-kind") || "service", picks };
    if (!from.text.trim()) return c.refuse("paste", "needLines", PASTE);
    const read = await call(from, false);
    if (read) c.keepPromises({ paste: { ...from, read } });
  };
  // What was shown is what gets added. After a change in the box, the lines are shown again first.
  const changed = () => c.value(PASTE) !== got.text || c.value("paste-kind") !== got.kind;
  const pick = (kind, number, value) => (changed() ? show() : show({ ...got.picks, [kind]: { ...got.picks[kind], [number]: value } }));
  const yes = (kind, number) => (changed() ? show() : show({ ...got.picks, [kind]: [...(got.picks[kind] || []), number] }));
  const add = async () => {
    if (changed()) return show();
    const done = await call(got, true);
    if (!done) return;
    // What was not added stays in the box, to be put right.
    const written = got.text.split("\n");
    const left = done.lines.filter((l) => l.state !== "good").map((l) => written[l.number - 1]);
    c.fill(PASTE, left.join("\n"));
    c.keepPromises({ paste: { done: done.message, left: left.length > 0 } });
  };
  const asks = {
    amount: (l) => l.choices.map((x) => button(c, `line-${l.number}-${x.amount}`, x.text, () => pick("amounts", l.number, x.amount))),
    name: (l) => l.names.map((x, n) => button(c, `line-${l.number}-name-${n}`, x, () => pick("names", l.number, x))),
    who: (l) => [
      ...l.people.map((p) => button(c, `line-${l.number}-${p.person}`, `${p.name}. ${p.about}`, () => pick("who", l.number, p.person))),
      button(c, `line-${l.number}-new`, w.promises.newPerson, () => pick("who", l.number, "new")),
    ],
    due: (l) => {
      const at = `line-${l.number}-due`;
      const use = () => (c.value(at) ? pick("dues", l.number, c.value(at)) : c.refuse("paste", "needDay", at));
      return [field(at, w.promises.due, { type: "date" }), button(c, `${at}-use`, w.promises.useDay, use)];
    },
    same: (l) => button(c, `line-${l.number}-second`, w.promises.second, () => yes("again", l.number)),
    paid: (l) => button(c, `line-${l.number}-owed`, w.promises.notPaidYet, () => yes("owed", l.number)),
  };
  const line = (l) => (l.state === "good"
    ? h("li", { class: "line" }, h("b", {}, l.name), h("small", {}, [l.what, l.amount_text, l.due_text].join(" · ")))
    : h("li", { class: "line attend" },
      h("b", {}, `${w.lineNo} ${l.number}: ${l.text}`),
      h("small", {}, l.problem),
      asks[l.state] && h("div", { class: "answers" }, asks[l.state](l))));
  return h("div", { class: "card" }, fold("paste-box", w.promises.pasteMany,
    h("div", { class: "field" },
      h("label", { for: PASTE }, w.promises.pasteLabel),
      h("p", { class: "quiet", id: "paste-hint" }, w.promises.pasteHint),
      h("textarea", { id: PASTE, rows: 6, "data-keep": PASTE, "aria-describedby": "paste-hint" })),
    choice("paste-kind", w.promises.kindAll, KINDS.map((kind) => [kind, w.promises.kinds[kind]])),
    button(c, "paste-show", w.showRead, () => show()),
    refusal(c, "paste"),
    got?.done && h("p", { class: "attend" }, got.done, got.left && ` ${w.leftInBox}`),
    got?.read && [
      h("p", {}, got.read.message),
      h("p", { class: "quiet" }, got.read.says),
      h("ul", { class: "plain" }, got.read.lines.map(line)),
      got.read.good > 0 && button(c, "paste-add", w.addGood.replace("{n}", got.read.good), add, true),
    ]));
}

// ---- what came in after a text ----

/** "After", never "because of". The sentence that says what it does not prove is always beside it. */
function after(c, data) {
  const { w } = c;
  return h("div", { class: "card" },
    h("p", {}, h("b", {}, data.after_text)),
    h("p", { class: "quiet" }, data.says),
    data.texts.not_known > 0 && h("p", { class: "quiet" }, w.promises.notKnown.replace("{n}", data.texts.not_known)),
    data.without_receipt > 0 && h("p", { class: "attend" }, w.promises.noReceipt.replace("{n}", data.without_receipt)),
    data.weeks.length > 0 && fold("after-weeks", w.promises.where,
      h("ul", { class: "plain" }, data.weeks.map((week) =>
        h("li", { class: "line" },
          h("b", {}, w.promises.week.replace("{day}", week.from_text)),
          h("small", {}, w.promises.weekSums.replace("{after}", week.after_text).replace("{all}", week.came_text).replace("{n}", week.sent)))))));
}

export function promises(data, byHand, cameAfter, list, c) {
  const { w } = c;
  const { due, ahead, disputed } = groups(data.rows, today(c.status.now.at));
  const shown = c.promises?.shown || FIRST;
  const texts = !data.texts.why_not;
  const people = (all, part, canText) => h("ul", { class: "plain stack" }, all.map((one) => person(c, one, part, canText, list.people)));
  const aside = (key, all, words) =>
    all.length > 0 && fold(`${key}-box`, `${w.promises[key]} (${all.length})`, words && h("p", { class: "quiet" }, words), people(all, key, false));
  const closed = (state) => data.closed.filter((row) => row.state === state);
  const gone = closed("given_up");
  const paid = closed("paid");
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, w.screen.promises),
    data.rows.length === 0
      ? h("p", {}, w.promises.none)
      : h("div", { class: "stack" },
        h("p", {}, h("b", {}, data.open_text), data.late > 0 && ` ${data.late === data.open ? w.promises.allLate : w.promises.late.replace("{sum}", data.late_text)}`),
        h("p", { class: "quiet" }, data.says)),
    people(due.slice(0, shown), "due", texts),
    due.length > shown && button(c, "show-more", w.promises.more.replace("{n}", due.length - shown), () => c.keepPromises({ shown: shown + MORE })),
    aside("ahead", ahead),
    aside("disputed", disputed, w.promises.disputedWhy),
    question(c, data),
    undo(c, data),
    text(c, data, byHand.messages),
    addOne(c, list.people, data.rows.length + data.closed.length === 0),
    paste(c),
    data.rows.length + data.closed.length > 0 && after(c, cameAfter),
    paid.length > 0 && fold("paid-box", `${w.promises.paid} (${paid.length})`,
      h("ul", { class: "plain" }, paid.map((row) =>
        h("li", { class: "line" }, h("b", {}, row.name), h("small", {}, `${row.what} · ${row.amount_text}`))))),
    gone.length > 0 && fold("gone-box", `${w.promises.gone} (${gone.length})`,
      h("ul", { class: "plain" }, gone.map((row) =>
        h("li", { class: "line" }, h("b", {}, row.name), h("small", {}, `${row.what} · ${row.amount_text}`),
          button(c, `${row.id}-open-again`, w.promises.openAgain, () => change(c, row, { given_up: false })),
          refusal(c, row.id))))));
}
