// "Tell Reeve what you want" (T-UX-951): the words, a question, the people, the proposal and the
// yes. Nothing here approves anything: the approval is a card in the decision inbox.
import { h } from "./ui.js";
import { addPerson } from "./people.js";
import { severalPeople } from "./several.js";
import { numberList } from "./lists.js";

const button = (c, keep, label, act, kind = "btn") =>
  h("button", { type: "button", class: kind, "data-keep": keep, disabled: c.locked, onclick: act }, label);

const refusal = (c) => c.problem?.id === "tell" && h("p", { class: "problem", role: "alert" }, c.problem.text);

/** A sentence that a press puts in the box, where the owner can still change it. */
const sentence = (c, keep, words) =>
  h("button", { type: "button", class: "btn", "data-keep": keep, disabled: c.locked, onclick: () => c.fill("tell-words", words) }, words);

/**
 * The one box of an empty start. `ready`: sentences the program knows work (T-UX-960), shown while
 * `open` and behind a quiet link later. `rest`: the second wish of the last sentence.
 */
export function box(c, heading = "h1", { ready = [], open = false, rest = null } = {}) {
  const { w } = c;
  const tell = async () => {
    const words = (c.value("tell-words") || "").trim();
    if (!words) return c.refuse("tell", "needWords");
    const pasted = (c.value("tell-pasted") || "").trim() || null;
    if (await c.send("tell", "/tell", { words, pasted }, [], ["tell-words", "tell-pasted"])) c.go("tell");
  };
  const sentences = ready.length > 0 && h("ul", { class: "plain" }, ready.map((words, i) => h("li", {}, sentence(c, `ready-${i}`, words))));
  return h("div", { class: "card" },
    h(heading, { tabindex: "-1" }, h("label", { for: "tell-words" }, w.whatDo)),
    rest && h("div", { class: "field attend" }, h("p", {}, w.alsoAsked), sentence(c, "tell-rest", rest)),
    h("textarea", { id: "tell-words", rows: 3, "data-keep": "tell-words", placeholder: sentences ? null : w.forExample }),
    h("details", { "data-keep": "tell-paste" },
      h("summary", {}, w.paste),
      h("div", { class: "field" },
        h("label", { for: "tell-pasted", class: "quiet" }, w.pasteNote),
        h("textarea", { id: "tell-pasted", rows: 4, "data-keep": "tell-pasted" }))),
    refusal(c),
    button(c, "tell-send", w.tellReeve, tell, "btn btn-main"),
    sentences && open && [h("p", { class: "quiet" }, w.startFrom), sentences],
    sentences && !open && h("details", { "data-keep": "ready" }, h("summary", {}, w.whatCanIAsk), sentences));
}

function question(c, t, answer) {
  const own = () => {
    const text = (c.value("tell-own") || "").trim();
    return text ? answer({ text }) : c.refuse("tell", "needText");
  };
  return h("div", { class: "card" },
    h("h1", { tabindex: "-1" }, t.question.question),
    refusal(c),
    h("div", { class: "answers" }, t.question.options.map((o) =>
      h("button", { type: "button", class: o.recommended ? "btn btn-main" : "btn", "data-keep": `tell-${o.answer}`, disabled: c.locked, onclick: () => answer({ answer: o.answer }) },
        h("span", {}, o.label),
        o.recommended && h("small", { class: "tag" }, c.w.recommended)))),
    t.question.can_write && h("div", { class: "field" },
      h("label", { for: "tell-own" }, c.w.ownWords),
      h("textarea", { id: "tell-own", rows: 3, "data-keep": "tell-own" }),
      button(c, "tell-own-send", c.w.useMine, own)));
}

function needsPeople(c, t, people, answer) {
  return [
    h("h1", { tabindex: "-1" }, c.w.whoFor),
    h("p", {}, t.message),
    people.length > 0 && h("ul", { class: "plain" }, people.map((p) =>
      h("li", { class: "line" }, h("b", {}, p.name), h("small", {}, `${p.amount_text} · ${p.next_due.text}`)))),
    addPerson(c),
    severalPeople(c),
    refusal(c),
    people.length > 0 && button(c, "tell-go-on", c.w.lookAgain, () => answer({ go_on: true }), "btn btn-main"),
  ];
}

/** A list Reeve needs something on before it can go on. */
function needsList(c, t, lists, answer) {
  const wanted = lists.find((one) => one.id === t.list);
  return [
    h("h1", { tabindex: "-1" }, c.w.needsList),
    h("p", {}, t.message),
    wanted && numberList(wanted, c),
    refusal(c),
    wanted?.rows.length > 0 && button(c, "tell-go-on", c.w.goOn, () => answer({ go_on: true }), "btn btn-main"),
  ];
}

const DAYS = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/** The fields that change when it runs: only what belongs to this kind of schedule. */
function when(c, p) {
  const { w } = c;
  const number = (id, label, value, min, max) => [
    h("label", { for: id }, label),
    h("input", { id, type: "number", min, max, value, "data-keep": id }),
  ];
  const { kind, days, weekdays, month_day } = p.schedule;
  if (kind === "before_due") return number("change-days", w.daysBefore, days, 0, 31);
  if (kind === "after_due") return number("change-after", w.daysAfter, days, 1, 27);
  if (kind === "each_month") return number("change-month-day", w.monthDay, month_day, 1, 31);
  if (kind !== "each_week") return [];
  return h("fieldset", { class: "days" },
    h("legend", {}, w.daysOfWeek),
    DAYS.map((day) =>
      h("label", { class: "tick" },
        h("input", { type: "checkbox", checked: weekdays.includes(day), "data-keep": `change-${day}` }),
        w.weekday[day])));
}

/** What to send for a change of a proposal of this kind. */
export function changeBody(schedule, form) {
  const change = { time: form.value("change-time"), message: form.value("change-message") };
  if (schedule.kind === "before_due") change.days_before = Number(form.value("change-days"));
  if (schedule.kind === "after_due") change.days_after = Number(form.value("change-after"));
  if (schedule.kind === "each_month") change.month_day = Number(form.value("change-month-day"));
  if (schedule.kind === "each_week") change.weekdays = DAYS.filter((day) => form.checked(`change-${day}`));
  return { change };
}

const list = (label, rows) =>
  rows.length > 0 && [h("h2", { class: "label" }, label), h("ul", {}, rows.map((row) => h("li", {}, row)))];

function proposal(c, t, answer) {
  const { w } = c;
  const p = t.proposal;
  // A refused change is explained at its own button, not above the whole proposal.
  const change = () => answer(changeBody(p.schedule, c), "change");
  return h("div", { class: "card" },
    h("h1", { tabindex: "-1" }, p.name),
    h("p", {}, p.goal),
    // What is being said yes to comes first: the text, when, for whom. The long lists come after.
    h("h2", { class: "label" }, p.draft ? w.draftLooks : p.place === "page" ? w.postLooks : w.looksLike),
    h("p", { class: "bubble kept-lines" }, p.message_example),
    h("p", {}, h("b", {}, `${w.when}: `), p.schedule.text),
    p.people.length > 0 && h("p", {}, h("b", {}, `${w.people}: `), p.people.map((person) => person.name).join(", ")),
    p.first_run && h("p", {}, h("b", {}, `${w.firstRun} `), p.first_run.text),
    p.notes.map((note) => h("p", { class: "quiet" }, note)),
    refusal(c),
    t.step === "proposal" && [
      h("p", {}, t.message),
      button(c, "tell-yes", w.thatIsIt, () => answer({ this_is_it: true }), "btn btn-main"),
    ],
    h("p", {}, h("b", {}, `${w.where}: `), w.place[p.place]),
    h("p", {}, h("b", {}, `${w.cost}: `), p.cost),
    list(w.doesAlone, p.does_alone),
    list(w.asksFirst, p.asks_first),
    list(w.neverDoes, p.never_does),
    t.step === "proposal" &&
      h("details", { "data-keep": "change" },
        h("summary", {}, w.changeIt),
        h("div", { class: "field" },
          when(c, p),
          h("label", { for: "change-time" }, w.time),
          h("input", { id: "change-time", type: "time", value: p.time, "data-keep": "change-time" }),
          h("label", { for: "change-message" }, w.message(p.fields)),
          h("textarea", { id: "change-message", rows: 5, "data-keep": "change-message" }, p.message),
          c.problem?.id === "change" && h("p", { class: "problem", role: "alert" }, c.problem.text),
          button(c, "tell-change", w.useThis, change))));
}

/** `current` is what `GET /tell` says the owner was busy with, or null. */
export function tell(current, people, c, lists = [], { ready, rest } = {}) {
  const t = current;
  const { w } = c;
  if (!t || t.step === "dropped") return h("section", { class: "stack" }, box(c, "h1", { ready, rest }));
  const answer = (body, part = "tell") => c.send(part, `/tell/${encodeURIComponent(t.id)}`, body);
  const own = h("p", { class: "quiet" }, `${c.w.youSaid} ${t.words}`);
  const drop = button(c, "tell-drop", c.w.drop, () => answer({ drop: true }));
  let step;
  // After a "not yet", what does work is shown at once. A sentence Reeve guessed is one press: it
  // is told as if the owner had typed it, so nothing is on before the yes on its card (W6-4R-8).
  const guess = async () => {
    if (await c.send("tell", "/tell", { words: t.guess, pasted: null })) c.go("tell");
  };
  if (t.step === "not_possible") return h("section", { class: "stack" }, own,
    h("div", { class: "card" }, h("p", {}, t.message), t.guess && button(c, "tell-guess", w.useGuess, guess, "btn btn-main")),
    box(c, "h1", { ready, open: true }));
  if (t.step === "question") step = question(c, t, answer);
  else if (t.step === "needs_people") step = needsPeople(c, t, people, answer);
  else if (t.step === "needs_list") step = needsList(c, t, lists, answer);
  else if (t.step === "proposal") step = proposal(c, t, answer);
  else step = [
    h("p", { class: "card" }, t.message),
    h("a", { class: "btn btn-main", href: "#decisions", "data-keep": "to-approval", onclick: () => c.open(t.decision) }, c.w.openApproval),
    t.proposal && proposal(c, t, answer),
  ];
  return h("section", { class: "stack" }, own, step, drop);
}
