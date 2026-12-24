// How somebody agreed to get messages (T-UX-962). Only the owner says it.
import { h } from "./ui.js";

const WAYS = ["said_so", "contract", "wrote_first"];

const ownWords = (c, keep) => [
  h("label", { for: `${keep}-words` }, c.w.otherWay),
  h("input", { id: `${keep}-words`, type: "text", autocomplete: "off", "data-keep": `${keep}-words` }),
];

/** A box to choose in, for a form that is saved with another button. */
export function choose(c, keep, question) {
  const { w } = c;
  return [
    h("label", { for: keep }, question),
    h("select", { id: keep, "data-keep": keep, onchange: () => c.redraw() },
      h("option", { value: "" }, w.notAgreed),
      [...WAYS, "other"].map((how) => h("option", { value: how }, w.how[how]))),
    // Asked for only by the answer that needs it: an empty box beside "Not yet" looks required.
    c.value(keep) === "other" && ownWords(c, keep),
  ];
}

/** What a filled box says: `null` for "not yet", or which of the screen's words says what is missing. */
export function chosen(c, keep) {
  const how = c.value(keep);
  if (!how) return { agreed: null };
  const words = (c.value(`${keep}-words`) || "").trim();
  if (how === "other" && !words) return { missing: "needHow" };
  return { agreed: { how, words: how === "other" ? words : null } };
}

/** One question, how: a press on a way, or own words. `said` gets `how` and `words`. */
export function askHow(c, keep, problem, said) {
  const { w } = c;
  const button = (key, label, act) =>
    h("button", { type: "button", class: "btn", "data-keep": `${keep}-${key}`, disabled: c.locked, onclick: act }, label);
  const own = () => {
    const words = (c.value(`${keep}-words`) || "").trim();
    return words ? said("other", words) : c.refuse(problem, "needHow");
  };
  return h("div", { class: "field" },
    h("p", {}, w.howAgreed),
    h("div", { class: "answers" }, WAYS.map((how) => button(how, w.how[how], () => said(how, null)))),
    h("details", { "data-keep": `${keep}-other-way` },
      h("summary", {}, w.anotherWay),
      h("div", { class: "field" }, ownWords(c, keep), button("own", w.saveWords, own))));
}
