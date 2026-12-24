// Many people in one paste (T-UX-961): paste lines, see what Reeve read on each, then one press adds
// the good ones. Nothing is added before that press.
import { h } from "./ui.js";
import { choose, chosen as consentChosen } from "./consent.js";

const BOX = "several-text";

const button = (c, keep, label, act, kind = "btn") =>
  h("button", { type: "button", class: kind, "data-keep": keep, disabled: c.locked, onclick: act }, label);

export function severalPeople(c) {
  const { w } = c;
  const got = c.several;
  const call = (text, chosen, add, agreed) =>
    c.send("several", "/people-lines", { text, chosen, add, ...(agreed ? { agreed } : {}) });

  const show = async (chosen = {}) => {
    const text = c.value(BOX) || "";
    if (!text.trim()) return c.refuse("several", "needLines");
    const read = await call(text, chosen, false);
    if (read) c.keepSeveral({ text, chosen, read });
  };
  // What was shown is what gets added. After a change in the box, the lines are shown again first.
  const changed = () => c.value(BOX) !== got.text;
  const pick = (number, amount) => (changed() ? show() : show({ ...got.chosen, [number]: amount }));
  const add = async () => {
    if (changed()) return show();
    const said = consentChosen(c, "several-agreed");
    if (said.missing) return c.refuse("several", said.missing);
    const done = await call(got.text, got.chosen, true, said.agreed);
    if (!done) return;
    // What could not be added stays in the box, to be put right.
    const written = got.text.split("\n");
    const left = done.lines.filter((l) => l.state === "ask" || l.state === "unreadable").map((l) => written[l.number - 1]);
    c.fill(BOX, left.join("\n"));
    // Said here, beside the button that was pressed.
    c.keepSeveral({ done: done.message, left: left.length > 0 });
  };

  const line = (l) => l.state === "good"
    ? h("li", { class: "line" }, h("b", {}, l.name), h("small", {}, [`${w.dayShort} ${l.due_day}`, l.amount_text, l.phone, l.email].filter(Boolean).join(" · ")))
    : h("li", { class: "line attend" },
      h("b", {}, `${w.lineNo} ${l.number}: ${l.text}`),
      h("small", {}, l.problem),
      l.choices.length > 0 && h("div", { class: "answers" },
        l.choices.map((choice) => button(c, `several-${l.number}-${choice.amount}`, choice.text, () => pick(l.number, choice.amount)))));

  return h("div", { class: "card" },
    h("details", { "data-keep": "several" },
      h("summary", {}, w.addSeveral),
      h("div", { class: "field" },
        h("label", { for: BOX }, w.severalLabel),
        h("p", { class: "quiet", id: "several-hint" }, w.severalHint),
        h("textarea", { id: BOX, rows: 6, "data-keep": BOX, "aria-describedby": "several-hint" }),
        button(c, "several-show", w.showRead, () => show()),
        c.problem?.id === "several" && h("p", { class: "problem", role: "alert" }, c.problem.text),
        got?.done && h("p", { class: "attend" }, got.done, got.left && ` ${w.leftInBox}`),
        got?.read && [
          h("p", {}, got.read.message),
          h("ul", { class: "plain" }, got.read.lines.map(line)),
          got.read.good > 0 && choose(c, "several-agreed", w.agreedAllQ),
          got.read.good > 0 && button(c, "several-add", w.addGood.replace("{n}", got.read.good), add, "btn btn-main"),
        ])));
}
