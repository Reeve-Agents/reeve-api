// The day (T-UX-950): what is about to leave, what runs, what went wrong and what happened.
import { h } from "./ui.js";
import { box } from "./tell.js";
import { asking } from "./answers.js";
import { lockNow } from "./lock.js";
import { backupLine } from "./backup.js";
import { restoreLine } from "./restore.js";
import { handLine } from "./hand.js";

const button = (c, keep, label, act, main) =>
  h("button", { type: "button", class: main ? "btn btn-main" : "btn", "data-keep": keep, disabled: c.locked, onclick: act }, label);

const refusal = (c, id) => c.problem?.id === id && h("p", { class: "problem", role: "alert" }, c.problem.text);

const lines = (rows, look = "line") =>
  h("ul", { class: "plain" }, rows.map((line) => h("li", { class: look }, h("small", {}, line.when.text), h("span", {}, line.text))));

/** A pause can hold a message past its ten minutes: its time is then not a promise any more. */
const held = (c, l) => c.status.mode === "paused" && l.leaves.at <= c.status.now.at;

/** A message in its ten minutes: the one thing that cannot wait. By hand it gets ready, it does not leave. */
const leaving = (c, l, byHand) =>
  h("li", { class: "card" },
    h("p", { class: "label" }, `${held(c, l) ? (byHand ? c.w.hand.held : c.w.heldByPause) : `${byHand ? c.w.hand.readyAt : c.w.leavesAt} ${l.leaves.text}`} · ${l.to.name}`),
    h("p", { class: "bubble kept-lines" }, l.text),
    l.by_itself && h("p", { class: "quiet" }, c.w.notAsked),
    refusal(c, `undo-${l.id}`),
    button(c, `undo-${l.id}`, c.w.takeBack, () => c.send(`undo-${l.id}`, `/undo/${encodeURIComponent(l.id)}`, {})));

/** `above`: the press to ask again stands with what was sent today, and is not said twice. */
function automation(c, a, above) {
  const change = (action) => () => c.send(a.id, `/automations/${encodeURIComponent(a.id)}`, { action });
  return h("article", { class: "card" },
    h("p", { class: "label" }, a.state_text),
    h("h2", {}, a.name),
    h("ul", {}, a.does.map((line) => h("li", {}, line))),
    a.next_run && h("p", {}, h("b", {}, `${c.w.next} `), a.next_run.text),
    asking(c, a.trust && { ...a.trust, can_step_back: a.trust.can_step_back && !above }, `back-${a.id}`, `/automations/${encodeURIComponent(a.id)}`, a.name),
    a.not_included.length > 0 && a.state === "on" && [
      h("p", { class: "quiet" }, `${c.w.addedLater} ${a.not_included.length}`),
      button(c, `include-${a.id}`, c.w.include, change("include_everyone")),
    ],
    refusal(c, a.id),
    a.state !== "stopped" && button(c, `stop-${a.id}`, `${c.w.stop} ${a.name}`, change("stop")));
}

/** Pausing is one press. Switching on again needs the owner code. */
export function pause(c) {
  if (c.status.mode === "paused") {
    return h("div", { class: "card" },
      h("h2", {}, c.w.paused),
      h("div", { class: "field" },
        h("label", { for: "resume-code" }, c.w.code),
        h("input", { id: "resume-code", type: "password", inputmode: "numeric", autocomplete: "off", "data-keep": "resume-code" })),
      refusal(c, "pause"),
      button(c, "resume", c.w.resume, () => {
        const code = (c.value("resume-code") || "").trim();
        if (!code) return c.refuse("pause", "needCode", "resume-code");
        return c.send("pause", "/pause", { on: false, owner_code: code }, ["resume-code"]);
      }, true));
  }
  return [
    refusal(c, "pause"),
    button(c, "pause", c.w.pauseAll, () => c.send("pause", "/pause", { on: true, owner_code: null })),
  ];
}

/** Something went, or waits to go, without a question today. */
const wentAlone = (data) => (data.by_itself || []).length > 0 || data.leaving_soon.some((l) => l.by_itself);

/** What happened: the newest ten in sight, the rest behind one press. */
const happened = (c, rows) =>
  h("section", { class: "stack" },
    h("h2", { class: "label" }, c.w.happened),
    lines(rows.slice(0, 10)),
    rows.length > 10 && h("details", { "data-keep": "earlier-happened" },
      h("summary", {}, c.w.showEarlier.replace("{n}", rows.length - 10)),
      lines(rows.slice(10))));

/** What went out today without a question, with the press that makes Reeve ask again. */
function byItself(c, data) {
  const sent = data.by_itself || [];
  // A message still in its ten minutes counts: it is the moment to take it back.
  if (!wentAlone(data)) return null;
  return h("section", { class: "stack" },
    // While nothing has left yet, "did this by itself" would head an empty list: the press alone.
    sent.length > 0 && [h("h2", { class: "label" }, c.w.byItself), lines(sent)],
    data.automations.filter((a) => a.trust?.can_step_back).map((a) => [
      refusal(c, `today-${a.id}`),
      h("button", { type: "button", class: "btn", "data-keep": `today-${a.id}`, disabled: c.locked, onclick: () => c.send(`today-${a.id}`, `/automations/${encodeURIComponent(a.id)}`, { action: "ask_again" }) }, `${c.w.askAgain} ${a.name}`),
    ]));
}

export function today(data, telling, c, { ready, rest, copies, back, byHand } = {}) {
  const { w, status } = c;
  const open = status.open_decisions;
  // What was dropped or cannot be done is over: the owner may say something else.
  const busy = telling && !["dropped", "not_possible"].includes(telling.step);
  const held = restoreLine(back, c);
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, data.title),
    h("p", { class: "quiet" }, data.summary),
    // A Reeve that was put back holds everything: that is said before anything else.
    held,
    // Paused is said first, with the way back on. Otherwise the button to pause waits at the end.
    status.mode === "paused" && pause(c),
    open > 0 && h("a", { class: "btn btn-main", href: "#decisions", "data-keep": "to-decisions" }, `${w.answerNow} (${open})`),
    busy &&
      h("a", { class: "btn", href: "#tell", "data-keep": "to-tell" }, `${w.goOnWith} ${telling.words}`),
    // With nothing running yet, the one box is what the day is about. A second wish brings it back.
    (data.automations.length === 0 || rest) && !busy && box(c, "h2", { ready, rest, open: data.automations.length === 0 }),
    data.leaving_soon.length > 0 && h("section", { class: "stack" },
      h("h2", { class: "label" }, data.by_hand ? w.hand.soon : w.aboutToLeave),
      h("ul", { class: "plain" }, data.leaving_soon.map((l) => leaving(c, l, data.by_hand)))),
    // What did not happen comes before what did. It is marked, but not as a mistake of the owner.
    data.attention.length > 0 && h("section", { class: "stack" }, h("h2", { class: "label" }, w.attention), lines(data.attention, "line attend")),
    handLine(byHand, c, !held),
    data.bills_due && h("div", { class: data.bills_due.overdue > 0 ? "attend stack" : "card" },
      h("p", {}, data.bills_due.text),
      data.bills_due.approved && h("p", { class: "quiet" }, w.bills.saidYes),
      h("button", { type: "button", class: "btn", "data-keep": "to-bills", disabled: c.locked, onclick: () => c.go("bills") }, w.bills.see)),
    backupLine(copies, c),
    byItself(c, data),
    h("section", { class: "stack" },
      h("h2", { class: "label" }, w.running),
      data.automations.length === 0 && h("p", {}, w.nothingRuns),
      data.automations.map((a) => automation(c, a, wentAlone(data))),
      data.automations.length > 0 && !busy && !rest && h("a", { class: "btn", href: "#tell", "data-keep": "tell-new" }, w.tellMore)),
    data.activity.length > 0 && happened(c, data.activity),
    h("a", { class: "btn", href: "#answers", "data-keep": "to-answers" }, w.answersTitle),
    status.mode !== "paused" && pause(c),
    lockNow(c));
}
