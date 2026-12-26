// What the owner answered before and what the business says about itself (T-UX-959).
import { h } from "./ui.js";

const refusal = (c, id) => c.problem?.id === id && h("p", { class: "problem", role: "alert" }, c.problem.text);

const button = (c, keep, label, act) =>
  h("button", { type: "button", class: "btn", "data-keep": keep, disabled: c.locked, onclick: act }, label);

const field = (key, label, value) =>
  h("div", { class: "field" }, h("label", { for: key }, label),
    h("input", { id: key, "data-keep": key, type: "text", autocomplete: "off", value }));

/** The quiet line of how much Reeve asks, and the press that makes it ask again. No code. */
export function asking(c, trust, keep, path, about) {
  if (!trust) return null;
  return [
    h("p", { class: "quiet" }, trust.text),
    trust.can_step_back && button(c, keep, `${c.w.askAgain} ${about}`, () => c.send(keep, path, { action: "ask_again" })),
  ];
}

function answer(c, one) {
  const { w } = c;
  const id = `of-${one.id}`;
  const change = (body) => c.send(id, `/answers/${encodeURIComponent(one.id)}`, body);
  const save = () => {
    const text = (c.value(`text-${one.id}`) || "").trim();
    return text ? change({ text }) : c.refuse(id, "needText");
  };
  return h("li", { class: "card" },
    h("p", { class: "label" }, w.theyAsk),
    h("p", { class: "kept-lines" }, one.question),
    h("p", { class: "label" }, w.youAnswer),
    h("p", { class: "bubble kept-lines" }, one.answer),
    // Said in words: a colour alone would not reach everyone.
    h("p", { class: one.state === "look_again" ? "attend" : "quiet" }, `${one.state_text} · ${w.given(one.given)}`),
    refusal(c, id),
    h("details", { "data-keep": `change-${one.id}` },
      h("summary", {}, w.changeAnswer),
      h("div", { class: "field" },
        h("label", { for: `text-${one.id}` }, w.yourAnswer),
        h("textarea", { id: `text-${one.id}`, rows: 3, "data-keep": `text-${one.id}` }, one.answer),
        button(c, `save-${one.id}`, w.save, save),
        button(c, `remove-${one.id}`, w.removeAnswer, () => change({ remove: true })))));
}

function fact(c, one, said) {
  const { w } = c;
  const id = `of-${one.id}`;
  const change = (body) => c.send(id, `/facts/${encodeURIComponent(one.id)}`, body);
  const save = () => {
    const value = (c.value(`value-${one.id}`) || "").trim();
    return value ? change({ value }) : c.refuse(id, "needValue");
  };
  const uses = one.used_in.map((used) => said.get(used)).filter(Boolean);
  return h("li", { class: "card" },
    h("h3", {}, one.name),
    h("p", { class: "kept-lines" }, one.value),
    uses.length > 0 && [h("p", { class: "quiet" }, w.saidIn), h("ul", {}, uses.map((question) => h("li", {}, question)))],
    refusal(c, id),
    h("details", { "data-keep": `change-${one.id}` },
      h("summary", {}, `${w.changeIt2} ${one.name}`),
      h("div", { class: "field" },
        field(`value-${one.id}`, one.name, one.value),
        button(c, `save-${one.id}`, w.save, save),
        button(c, `remove-${one.id}`, w.removeFact, () => change({ remove: true })))));
}

function addFact(c) {
  const add = () => {
    const name = (c.value("fact-name") || "").trim();
    const value = (c.value("fact-value") || "").trim();
    if (!name || !value) return c.refuse("add-fact", "needFact");
    return c.send("add-fact", "/facts", { name, value }, [], ["fact-name", "fact-value"]);
  };
  return h("div", { class: "card" },
    h("h3", {}, c.w.addFact),
    field("fact-name", c.w.factName),
    field("fact-value", c.w.factValue),
    refusal(c, "add-fact"),
    button(c, "add-fact", c.w.add, add));
}

/** `data` is null when this version of the program does not keep answers yet. */
export function answers(data, c) {
  const { w } = c;
  const title = h("h1", { tabindex: "-1" }, w.answersTitle);
  if (!data) return h("section", { class: "stack" }, title, h("p", {}, w.notYet));
  const said = new Map(data.classes.flatMap((kind) => kind.answers.map((one) => [one.id, one.question])));
  return h("section", { class: "stack" },
    title,
    data.classes.length === 0 && h("p", {}, w.noAnswers),
    data.classes.map((kind) =>
      h("section", { class: "stack" },
        h("h2", {}, kind.name),
        refusal(c, `back-${kind.id}`),
        asking(c, kind.trust, `back-${kind.id}`, `/answer-classes/${encodeURIComponent(kind.id)}`, kind.name),
        h("ul", { class: "plain" }, kind.answers.map((one) => answer(c, one))))),
    h("section", { class: "stack" },
      h("h2", {}, w.facts),
      h("p", { class: "quiet" }, w.factsSay),
      data.facts.length === 0 && h("p", {}, w.noFacts),
      h("ul", { class: "plain" }, data.facts.map((one) => fact(c, one, said))),
      addFact(c)));
}
