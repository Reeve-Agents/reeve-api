// The decision inbox (T-UX-942): what waits for the owner, one question in front at a time.
import { h } from "./ui.js";

// Someone else is waiting, or something may have gone wrong: those come first.
const FIRST = ["customer_asks", "not_sure_it_arrived"];
const rank = (d) => (FIRST.includes(d.kind) ? 0 : 1);

// Where the risk is something that cannot be taken back, or money moving, it is not folded away.
// Sending a message again can deliver it twice. Nothing in Reeve moves money yet.
const RISK_IN_SIGHT = ["not_sure_it_arrived"];

export const ordered = (open) => [...open].sort((a, b) => rank(a) - rank(b) || a.deadline.at - b.deadline.at);

/** What to send for an answer, or which of the screen's words says what is still missing. */
export function decide(decision, answer, form) {
  const text = answer === "own_words" ? (form.text || "").trim() : null;
  if (answer === "own_words" && !text) return { missing: "needText" };
  const code = answer === "approve" && decision.needs_code ? (form.code || "").trim() : null;
  if (code === "") return { missing: "needCode" };
  const leaveOut = answer === "send" ? form.leaveOut || [] : [];
  // Only customers can be left out: a post and a note to the owner have no list of people.
  if (answer === "send" && decision.messages.length && leaveOut.length >= decision.messages.length) {
    return { missing: "nobody" };
  }
  return { body: { answer, text, leave_out: leaveOut, owner_code: code } };
}

const facts = (rows) => h("dl", { class: "facts" }, rows.map(([label, text]) => [h("dt", {}, label), h("dd", {}, text)]));

function customer(c, w) {
  const line = (b) => h("li", {}, h("b", {}, b.from === "business" ? w.you : c.person.name), " ", b.text);
  return [
    h("div", { class: "bubble" }, h("span", { class: "label" }, `${c.person.name} ${w.wrote}`), h("p", { class: "kept-lines" }, c.wrote)),
    c.before.length > 0 &&
      h("details", { "data-keep": "earlier" }, h("summary", {}, w.earlier), h("ul", { class: "plain" }, c.before.map(line))),
  ];
}

/** The words as they were and as they would be, next to each other where there is room. */
const compare = (d) =>
  h("ul", { class: "plain compare" }, d.messages.map((m) =>
    h("li", {}, h("p", { class: "label" }, m.to.name), h("p", { class: "bubble kept-lines" }, m.text))));

// Two codes are never a person (crates/reeve-app/src/api.rs).
const toPage = (m) => m.to.alias === "page";
const toCustomer = (m) => !toPage(m) && m.to.alias !== "owner";

const messages = (d, w) =>
  h("ul", { class: "plain" }, d.messages.map((m) =>
    h("li", {},
      toCustomer(m) && h("label", { class: "tick" },
        h("input", { type: "checkbox", checked: true, "data-keep": `send-${d.id}-${m.to.alias}`, "data-leave": m.to.alias }),
        `${w.sendTo} ${m.to.name}`),
      toPage(m) && h("p", { class: "label" }, w.onPage),
      h("p", { class: "bubble kept-lines" }, m.text))));

function answers(d, view, w, actions) {
  const button = (option, said, act = () => actions.answer(d, option.answer), earlier = false) =>
    h("button", {
      type: "button",
      class: option.recommended ? "btn btn-main" : "btn",
      "data-keep": `answer-${d.id}-${option.answer}`,
      disabled: view.locked,
      onclick: act,
    },
      h("span", {}, option.label),
      earlier && h("small", { class: "tag" }, earlier),
      option.recommended && h("small", { class: "tag" }, w.recommended),
      said && h("small", { class: "said-text" }, said));
  const suggested = (option) => d.customer?.suggestions[["first", "second"].indexOf(option.answer)];
  // The first button may be what the owner answered to the same question before.
  const before = (option) => option.answer === "first" && d.customer?.from_before && w.fromBefore;
  return h("div", { class: "answers" }, d.options.map((option) => {
    if (option.answer !== "own_words") return button(option, suggested(option), undefined, before(option));
    if (!d.can_write) return null;
    // Two steps: first the box is asked for, then what is in it is sent.
    if (view.writing !== d.id) return button(option, null, () => actions.write(d.id));
    return h("div", { class: "field" },
      h("label", { for: `text-${d.id}` }, w.yourAnswer),
      h("textarea", { id: `text-${d.id}`, rows: 3, "data-keep": `text-${d.id}` }),
      h("button", { type: "button", class: "btn", "data-keep": `mine-${d.id}`, disabled: view.locked, onclick: () => actions.answer(d, "own_words") }, w.sendMine));
  }));
}

function card(d, view, w, actions) {
  // That everyone can read a post is said above its text.
  const post = d.messages.length > 0 && d.messages.every(toPage);
  const inSight = RISK_IN_SIGHT.includes(d.kind);
  return h("article", { class: "card", "aria-labelledby": "question", "data-decision": d.id },
    h("p", { class: "label" }, `${(post ? w.postKind : w.kind[d.kind]) || ""} · ${w.answerBy} ${d.deadline.text}`),
    h("h2", { id: "question", tabindex: "-1" }, d.question),
    d.customer && customer(d.customer, w),
    d.about.length > 0 && facts(d.about.map((f) => [f.label, f.text])),
    d.messages.length > 0 && (d.kind === "look_at_answer" ? compare(d) : messages(d, w)),
    h("p", {}, d.reason),
    d.needs_code && h("div", { class: "field" },
      h("label", { for: `code-${d.id}` }, w.code),
      h("input", { id: `code-${d.id}`, type: "password", inputmode: "numeric", autocomplete: "off", "data-keep": `code-${d.id}`, "aria-describedby": "not-passkey" }),
      h("p", { id: "not-passkey", class: "quiet" }, w.notPasskey),
      d.kind === "more_trust" && h("p", { class: "quiet" }, w.codeOnlyForYes)),
    view.problem?.id === d.id && h("p", { class: "problem", role: "alert" }, view.problem.text),
    inSight && h("p", { class: "problem" }, h("b", {}, `${w.risk}: `), d.risk),
    answers(d, view, w, actions),
    d.kind === "more_trust" && h("p", {}, w.noCostsNothing),
    h("p", {}, h("b", {}, `${w.silent} `), d.if_silent),
    h("details", { "data-keep": `explain-${d.id}` },
      h("summary", {}, w.explain),
      facts([[w.happens, `${d.impact} ${d.undo}`], !inSight && [w.risk, d.risk], [w.cost, d.cost]].filter(Boolean)),
      h("p", {}, d.explain)));
}

/** `view`: which decision is chosen, what went wrong with an answer, and whether answering is off. */
export function inbox(data, view, w, actions) {
  const open = ordered(data.open);
  const shown = open.find((d) => d.id === view.chosen) || open[0];
  const others = open.filter((d) => d !== shown);
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, data.title),
    h("p", { class: "quiet" }, shown ? data.summary : w.nothing),
    shown && card(shown, view, w, actions),
    others.length > 0 && h("section", { class: "stack" },
      h("h2", { class: "label" }, w.also),
      others.map((d) =>
        h("button", { type: "button", class: "row", "data-keep": `pick-${d.id}`, onclick: () => actions.choose(d.id) },
          h("span", {}, d.question),
          h("small", {}, `${w.answerBy} ${d.deadline.text}`)))),
    data.closed.length > 0 && h("details", { "data-keep": "answered" },
      h("summary", {}, w.answered),
      h("ul", { class: "plain" }, data.closed.map((c) => h("li", {}, `${c.when.text}: ${c.question} ${c.answer}`)))));
}
