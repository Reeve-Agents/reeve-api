// The card of a Reeve that was put back from a copy (T-UX-964, T-PL-965). The old Reeve may have sent
// messages since the copy was made, and Reeve cannot know. Nothing leaves until the owner has said.
import { h } from "./ui.js";

const refusal = (c, id) => c.problem?.id === id && h("p", { class: "problem", role: "alert" }, c.problem.text);

/** What the owner has pressed, over what the program already holds. */
export function chosen(view, kept) {
  const lines = {};
  for (const line of view.lines) if (line.answer !== "open") lines[line.id] = line.answer;
  const people = {};
  for (const person of view.people) if (person.answer !== "open") people[person.alias] = person.answer === "stopped";
  return { lines: { ...lines, ...kept?.lines }, people: { ...people, ...kept?.people }, nobody: kept?.nobody === true };
}

/** What to send. A message or a person that is not answered stays as it is: nothing goes. */
export function restoreBody(said, code) {
  return {
    lines: Object.entries(said.lines).map(([id, answer]) => ({ id, answer })),
    people: Object.entries(said.people).map(([alias, stopped]) => ({ alias, stopped })),
    nobody_stopped: said.nobody,
    owner_code: code,
  };
}

/** Two or more answers of which one can be pressed in. */
const either = (c, keep, label, pressed, act) =>
  h("button", { type: "button", class: pressed ? "btn btn-main" : "btn", "data-keep": keep, "aria-pressed": pressed ? "true" : "false", disabled: c.locked, onclick: act }, label);

/** On the day: what holds everything, and the way to the card. */
export function restoreLine(view, c) {
  if (!view || (view.mode !== "card" && view.mode !== "people")) return null;
  return h("div", { class: "attend stack" },
    h("p", {}, h("b", {}, view.mode === "card" ? c.w.restore.holds : c.w.restore.somePeople)),
    h("button", { type: "button", class: "btn btn-main", "data-keep": "to-restored", disabled: c.locked, onclick: () => c.go("restored") }, c.w.restore.answer));
}

export function restored(view, c) {
  const { w } = c;
  const head = h("h1", { tabindex: "-1" }, w.restore.title);
  if (view.mode !== "card" && view.mode !== "people") return h("section", { class: "stack" }, head, h("p", {}, w.restore.nothing));
  const said = chosen(view, c.restore);
  const keep = (part) => c.keepRestore({ ...said, ...part });
  const line = (id, answer) => () => keep({ lines: { ...said.lines, [id]: answer } });
  const person = (alias, stopped) => () => keep({ people: { ...said.people, [alias]: stopped } });
  const send = () => {
    const code = (c.value("restore-code") || "").trim();
    if (!code) return c.refuse("restore", "needCode", "restore-code");
    return c.send("restore", "/restore", restoreBody(said, code), ["restore-code"]);
  };
  // After the card is answered only the people who are still open are asked about.
  const people = view.mode === "people" ? view.people.filter((p) => p.answer === "open") : view.people;
  return h("section", { class: "stack" },
    head,
    h("p", {}, view.message),
    view.mode === "card" && h("ul", { class: "plain stack" }, view.lines.map((l) =>
      h("li", { class: "card" },
        h("p", { class: "label" }, l.due.text),
        h("p", {}, h("b", {}, l.name)),
        h("p", {}, l.what),
        either(c, `restore-${l.id}-left`, w.restore.left, said.lines[l.id] === "left", line(l.id, "left")),
        either(c, `restore-${l.id}-did-not`, w.restore.didNot, said.lines[l.id] === "did_not", line(l.id, "did_not"))))),
    view.mode === "card" && view.lines.length === 0 && h("p", {}, w.restore.noLines),
    view.mode === "card" && view.lines.length > 0 && h("p", { class: "quiet" }, w.restore.open),
    people.length > 0 && h("div", { class: "stack" },
      h("h2", {}, w.restore.stopTitle),
      either(c, "restore-nobody", w.restore.nobody, said.nobody, () => keep({ nobody: !said.nobody })),
      h("ul", { class: "plain stack" }, people.map((p) =>
        h("li", { class: "card" },
          h("p", {}, h("b", {}, p.name)),
          either(c, `restore-${p.alias}-stopped`, w.restore.stopped, said.people[p.alias] === true, person(p.alias, true)),
          either(c, `restore-${p.alias}-not`, w.restore.notStopped, said.people[p.alias] === false, person(p.alias, false)))))),
    view.removed_again && h("p", { class: "attend" }, view.removed_again),
    view.cannot_know.length > 0 && h("details", { "data-keep": "restore-cannot" },
      h("summary", {}, w.restore.cannot),
      h("ul", {}, view.cannot_know.map((words) => h("li", {}, words)))),
    h("div", { class: "field" },
      h("label", { for: "restore-code" }, w.code),
      h("input", { id: "restore-code", type: "password", inputmode: "numeric", autocomplete: "off", "data-keep": "restore-code" })),
    refusal(c, "restore"),
    h("button", { type: "button", class: "btn btn-main", "data-keep": "restore-go", disabled: c.locked, onclick: send }, w.restore.goOn));
}
