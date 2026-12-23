// "Tell Reeve what you want" (T-UX-951): the words, a question, the people, the proposal and the
// yes. Nothing here approves anything: the approval is a card in the decision inbox.
import { h } from "./ui.js";
import { addPerson } from "./people.js";

const button = (c, keep, label, act, kind = "btn") =>
  h("button", { type: "button", class: kind, "data-keep": keep, disabled: c.locked, onclick: act }, label);

const refusal = (c) => c.problem?.id === "tell" && h("p", { class: "problem", role: "alert" }, c.problem.text);

/** The one box of an empty start. */
export function box(c, heading = "h1") {
  const { w } = c;
  const tell = async () => {
    const words = (c.value("tell-words") || "").trim();
    if (!words) return c.refuse("tell", "needWords");
    const pasted = (c.value("tell-pasted") || "").trim() || null;
    if (await c.send("tell", "/tell", { words, pasted }, ["tell-words", "tell-pasted"])) c.go("tell");
  };
  return h("div", { class: "card" },
    h(heading, { tabindex: "-1" }, h("label", { for: "tell-words" }, w.whatDo)),
    h("textarea", { id: "tell-words", rows: 3, "data-keep": "tell-words", placeholder: w.forExample }),
    h("details", { "data-keep": "tell-paste" },
      h("summary", {}, w.paste),
      h("div", { class: "field" },
        h("label", { for: "tell-pasted", class: "quiet" }, w.pasteNote),
        h("textarea", { id: "tell-pasted", rows: 4, "data-keep": "tell-pasted" }))),
    refusal(c),
    button(c, "tell-send", w.tellReeve, tell, "btn btn-main"));
}

function question(c, t, answer) {
  return h("div", { class: "card" },
    h("h1", { tabindex: "-1" }, t.question.question),
    refusal(c),
    h("div", { class: "answers" }, t.question.options.map((o) =>
      h("button", { type: "button", class: o.recommended ? "btn btn-main" : "btn", "data-keep": `tell-${o.answer}`, disabled: c.locked, onclick: () => answer({ answer: o.answer }) },
        h("span", {}, o.label),
        o.recommended && h("small", { class: "tag" }, c.w.recommended)))));
}

function needsPeople(c, t, people, answer) {
  return [
    h("h1", { tabindex: "-1" }, c.w.whoFor),
    h("p", {}, t.message),
    people.length > 0 && h("ul", { class: "plain" }, people.map((p) =>
      h("li", { class: "line" }, h("b", {}, p.name), h("small", {}, `${p.amount_text} · ${p.next_due.text}`)))),
    addPerson(c),
    refusal(c),
    people.length > 0 && button(c, "tell-go-on", c.w.lookAgain, () => answer({ go_on: true }), "btn btn-main"),
  ];
}

const list = (label, rows) =>
  rows.length > 0 && [h("h2", { class: "label" }, label), h("ul", {}, rows.map((row) => h("li", {}, row)))];

function proposal(c, t, answer) {
  const { w } = c;
  const p = t.proposal;
  // A refused change is explained at its own button, not above the whole proposal.
  const change = () =>
    answer({ change: { days_before: Number(c.value("change-days")), time: c.value("change-time"), message: c.value("change-message") } }, "change");
  return h("div", { class: "card" },
    h("h1", { tabindex: "-1" }, p.name),
    h("p", {}, p.goal),
    list(w.doesAlone, p.does_alone),
    list(w.asksFirst, p.asks_first),
    list(w.neverDoes, p.never_does),
    h("h2", { class: "label" }, w.looksLike),
    h("p", { class: "bubble" }, p.message_example),
    h("p", {}, h("b", {}, `${w.people}: `), p.people.map((person) => person.name).join(", ")),
    p.first_run && h("p", {}, h("b", {}, `${w.firstRun} `), p.first_run.text),
    h("p", {}, h("b", {}, `${w.cost}: `), p.cost),
    p.notes.map((note) => h("p", { class: "quiet" }, note)),
    refusal(c),
    t.step === "proposal" && [
      h("p", {}, t.message),
      button(c, "tell-yes", w.thatIsIt, () => answer({ this_is_it: true }), "btn btn-main"),
      h("details", { "data-keep": "change" },
        h("summary", {}, w.changeIt),
        h("div", { class: "field" },
          h("label", { for: "change-days" }, w.daysBefore),
          h("input", { id: "change-days", type: "number", min: 0, max: 31, value: p.days_before, "data-keep": "change-days" }),
          h("label", { for: "change-time" }, w.time),
          h("input", { id: "change-time", type: "time", value: p.time, "data-keep": "change-time" }),
          h("label", { for: "change-message" }, w.message),
          h("textarea", { id: "change-message", rows: 5, "data-keep": "change-message" }, p.message),
          c.problem?.id === "change" && h("p", { class: "problem", role: "alert" }, c.problem.text),
          button(c, "tell-change", w.useThis, change))),
    ]);
}

/** `current` is what `GET /tell` says the owner was busy with, or null. */
export function tell(current, people, c) {
  const t = current;
  if (!t || t.step === "dropped") return h("section", { class: "stack" }, box(c));
  const answer = (body, part = "tell") => c.send(part, `/tell/${encodeURIComponent(t.id)}`, body);
  const own = h("p", { class: "quiet" }, `${c.w.youSaid} ${t.words}`);
  const drop = button(c, "tell-drop", c.w.drop, () => answer({ drop: true }));
  let step;
  if (t.step === "not_possible") return h("section", { class: "stack" }, own, h("p", { class: "card" }, t.message), box(c));
  if (t.step === "question") step = question(c, t, answer);
  else if (t.step === "needs_people") step = needsPeople(c, t, people, answer);
  else if (t.step === "proposal") step = proposal(c, t, answer);
  else step = [
    h("p", { class: "card" }, t.message),
    h("a", { class: "btn btn-main", href: "#decisions", "data-keep": "to-approval", onclick: () => c.open(t.decision) }, c.w.openApproval),
    t.proposal && proposal(c, t, answer),
  ];
  return h("section", { class: "stack" }, own, step, drop);
}
