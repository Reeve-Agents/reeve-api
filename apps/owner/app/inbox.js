// The decision inbox (T-UX-942): what waits for the owner, one question in front at a time.
import { h } from "./ui.js";
import { askHow } from "./consent.js";

// Someone else is waiting, or something may have gone wrong: those come first.
const FIRST = ["customer_asks", "not_sure_it_arrived"];
// Before all others: it is only open for an hour or two, and then the reminders go.
const rank = (d) => (d.kind === "who_paid" ? -1 : FIRST.includes(d.kind) ? 0 : 1);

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
  // Only customers can be left out: a post and a note to the owner have no list of people. Who
  // cannot get it anyway is not counted.
  const can = decision.messages.filter((m) => gets(decision, m.to.alias)).length;
  if (answer === "send" && can && leaveOut.length >= can) {
    return { missing: "nobody" };
  }
  return { body: { answer, text, leave_out: leaveOut, owner_code: code } };
}

const facts = (rows) => h("dl", { class: "facts" }, rows.map(([label, text]) => [h("dt", {}, label), h("dd", {}, text)]));
// A text that is filled in later has places like {name}. The owner reads words there, not braces.
const filled = (text, w) =>
  text.split(/\{(\w+)\}/).map((part, i) => (i % 2 === 0 ? part : w.slot[part] ? h("span", { class: "slot" }, w.slot[part]) : `{${part}}`));

/** Label and text on one line where they fit: what is read before the buttons stays short. */
const brief = (rows, w) =>
  h("dl", { class: "brief" }, rows.map((f) => h("div", {}, h("dt", {}, `${f.label}:`), " ", h("dd", { class: "kept-lines" }, filled(f.text, w)))));

// A card of messages says something about itself only when there is a reason of its own to ask
// (why_asked in crates/reeve-app/src/decide.rs): it could not leave on its day, or it is not like the
// ones Reeve sends by itself.
const again = (d) => d.kind === "send_messages" && d.about.length > 0;

// Which facts of a card wait under "Explain first", by their place in the list. An approval's come
// from version_card_of in crates/reeve-app/src/decide.rs: what it does, for whom, the text, how it
// was checked, then what it takes the place of. The offer to run by itself folds no fact: there the
// owner gives power away, so what changes, what stays and how to take it back come before the yes.
const FOLDED = { approve_automation: (i) => i === 3 };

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

/** Whether this message reaches them: no, for want of a permission or because of a STOP. */
const gets = (d, alias) => d.reach?.find((r) => r.alias === alias)?.gets !== false;

// The number it goes to, or in words that they get nothing yet.
const address = (d, alias) => {
  const one = d.reach?.find((r) => r.alias === alias);
  return one && h("p", { class: one.gets ? "quiet" : "attend" }, one.text);
};

/**
 * Who gets it: the list on an approval (a card of messages says it beside each message), the words a
 * new number also gets, and one press for everyone who has no permission yet.
 */
function reach(d, view, w, actions) {
  const all = d.reach || [];
  const without = all.filter((r) => !r.agreed).map((r) => r.alias);
  const listed = d.messages.length === 0 && all.length > 0;
  if (!listed && !without.length && !d.first_words) return null;
  const said = (how, words) => actions.send(d.id, "/people-agreed", { aliases: without, how, words });
  const box = { w, locked: view.locked, value: actions.value, refuse: actions.refuse };
  return h("div", { class: "field" },
    listed && [
      h("p", { class: "label" }, w.whoGets),
      h("ul", { class: "plain" }, all.map((r) => h("li", { class: r.gets ? "line" : "line attend" }, h("b", {}, r.name), h("small", {}, r.text)))),
    ],
    d.first_words && [h("p", {}, w.firstWords), h("p", { class: "bubble kept-lines" }, d.first_words)],
    // With nobody to send to, writing it down is what there is to do: it stands open.
    without.length > 0 && h("details", { "data-keep": `agree-${d.id}`, open: all.every((r) => !r.gets) },
      h("summary", {}, w.theyAllAgreed),
      askHow(box, `agree-${d.id}`, d.id, said)));
}

/** "Already paid" for one person, pressed at once: no message about that date leaves. */
const paid = (d, alias, view, w, actions) =>
  d.unpaid.some((p) => p.alias === alias) &&
  h("button", { type: "button", class: "btn", "data-keep": `paid-${d.id}-${alias}`, "aria-label": `${w.alreadyPaid}: ${d.unpaid.find((p) => p.alias === alias).name}`, disabled: view.locked, onclick: () => actions.paid(d, alias) }, w.alreadyPaid);

/** The question on the morning of a run that goes by itself: who has paid? */
const whoPaid = (d, view, w, actions) =>
  h("ul", { class: "plain" }, d.unpaid.map((p) =>
    h("li", { class: "line" }, h("b", {}, p.name), h("small", {}, p.text), paid(d, p.alias, view, w, actions))));

// Many messages scroll in their own box, so the buttons under them stay close.
const messages = (d, view, w, actions) =>
  h("ul", d.messages.length > 2 ? { class: "plain many", tabindex: "0", "aria-label": w.kind.send_messages, "data-keep": `all-${d.id}` } : { class: "plain" }, d.messages.map((m) =>
    h("li", {},
      // No box to tick for somebody it cannot reach.
      toCustomer(m) && !gets(d, m.to.alias) && h("p", { class: "label" }, m.to.name),
      toCustomer(m) && gets(d, m.to.alias) && h("label", { class: "tick" },
        h("input", { type: "checkbox", checked: true, "data-keep": `send-${d.id}-${m.to.alias}`, "data-leave": m.to.alias }),
        `${w.sendTo} ${m.to.name}`),
      toCustomer(m) && address(d, m.to.alias),
      toPage(m) && h("p", { class: "label" }, w.onPage),
      h("p", { class: "bubble kept-lines" }, m.text),
      paid(d, m.to.alias, view, w, actions))));

function answers(d, view, w, actions) {
  const button = (option, said, act = () => actions.answer(d, option.answer), earlier = false) =>
    h("button", {
      type: "button",
      // Short answers stand two in a row. One that shows the words it sends takes a row of its own.
      class: `${option.recommended ? "btn btn-main" : "btn"}${said ? " wide" : ""}`,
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
  const folded = d.about.filter((_, i) => FOLDED[d.kind]?.(i));
  const front = d.about.filter((f) => !folded.includes(f));
  // Question, what and when, text and buttons together. Everything else comes after them.
  return h("article", { class: "card decision", "aria-labelledby": "question", "data-decision": d.id },
    h("p", { class: "label" }, `${(again(d) ? w.askedAgain : post ? w.postKind : w.kind[d.kind]) || ""} · ${w.answerBy} ${d.deadline.text}`),
    h("h2", { id: "question", tabindex: "-1" }, d.question),
    d.customer && customer(d.customer, w),
    front.length > 0 && (again(d) ? h("div", { class: "attend" }, brief(front, w)) : brief(front, w)),
    d.messages.length > 0 && (d.kind === "look_at_answer" ? compare(d) : messages(d, view, w, actions)),
    d.kind === "who_paid" && whoPaid(d, view, w, actions),
    reach(d, view, w, actions),
    d.needs_code && h("div", { class: "field" },
      h("label", { for: `code-${d.id}` }, w.code),
      h("input", { id: `code-${d.id}`, type: "password", inputmode: "numeric", autocomplete: "off", "data-keep": `code-${d.id}`, "aria-describedby": "not-passkey" })),
    view.problem?.id === d.id && h("p", { class: "problem", role: "alert" }, view.problem.text),
    inSight && h("p", { class: "problem" }, h("b", {}, `${w.risk}: `), d.risk),
    answers(d, view, w, actions),
    d.needs_code && h("p", { id: "not-passkey", class: "quiet" }, w.notPasskey, d.kind === "more_trust" && ` ${w.codeOnlyForYes}`),
    d.kind === "more_trust" && h("p", {}, w.noCostsNothing),
    // On the offer to run by itself the reason is the owner's own history, which can wait.
    d.kind !== "more_trust" && h("p", {}, d.reason),
    // Before a yes: that it can be stopped again, in sight and not only under "Explain first".
    d.kind === "approve_automation" && h("p", {}, d.undo),
    h("p", {}, h("b", {}, `${w.silent} `), d.if_silent),
    h("details", { "data-keep": `explain-${d.id}` },
      h("summary", {}, w.explain),
      d.kind === "more_trust" && h("p", {}, d.reason),
      folded.length > 0 && facts(folded.map((f) => [f.label, f.text])),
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
    h("p", { class: "quiet" }, shown ? data.summary : `${w.nothing} ${w.nothingYet}`),
    shown && card(shown, view, w, actions),
    others.length > 0 && h("section", { class: "stack" },
      h("h2", { class: "label" }, w.also),
      others.map((d) =>
        h("button", { type: "button", class: "row", "data-keep": `pick-${d.id}`, onclick: () => actions.choose(d.id) },
          h("span", {}, d.question),
          h("small", {}, `${again(d) ? `${w.askedAgain} · ` : ""}${w.answerBy} ${d.deadline.text}`)))),
    data.closed.length > 0 && h("details", { "data-keep": "answered" },
      h("summary", {}, w.answered),
      h("ul", { class: "plain" }, data.closed.map((c) => h("li", {}, `${c.when.text}: ${c.question} ${c.answer}`)))));
}
