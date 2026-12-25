// The lock (T-UX-963). The program is what is locked; this shows it, and keeps nothing on the page that
// a stranger at this computer should not see.
import { h } from "./ui.js";

const TYPED = ["INPUT", "TEXTAREA", "SELECT"];

/**
 * What the owner typed, ticked or opened and has not sent, by the name of its field. Only what differs
 * from what the program had put there: the rest was read, and is forgotten. Never a code.
 */
export function typedIn(root) {
  const all = [];
  for (const e of root.querySelectorAll("[data-keep]")) {
    const name = e.dataset.keep;
    if (e.tagName === "DETAILS") {
      if (e.open) all.push({ name, open: true });
    } else if (e.type === "checkbox") {
      if (e.checked !== e.defaultChecked) all.push({ name, checked: e.checked });
    } else if (e.tagName === "SELECT") {
      if ([...e.options].some((o) => o.selected !== o.defaultSelected)) all.push({ name, value: e.value });
    } else if (TYPED.includes(e.tagName) && e.type !== "password" && e.value !== e.defaultValue) {
      all.push({ name, value: e.value });
    }
  }
  return all;
}

/** Puts it back where the same field stands again. */
export function putBack(root, typed) {
  for (const { name, open, checked, value } of typed) {
    const e = root.querySelector(`[data-keep="${CSS.escape(name)}"]`);
    if (!e) continue;
    if (open) e.open = true;
    else if (checked !== undefined) e.checked = checked;
    else e.value = value;
  }
}

/** "4:32", and nothing when the time is over. */
export function countdown(until, now) {
  const left = Math.ceil((until - now) / 1000);
  return left > 0 ? `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}` : "";
}

// While the program says that something holds everything back, nothing is said to go on.
const goesOn = (view, w) => (view.mode !== "stopped" && view.holds) || { running: w.lockedRuns, paused: w.lockedPaused, stopped: w.lockedStopped }[view.mode];

/** All there is while Reeve is locked. `view` is `GET /lock`; it has no customer, amount or text. */
export function lockScreen(view, c) {
  const { w } = c;
  const refusal = c.problem?.id === "unlock" && !view.wait && h("p", { class: "problem", role: "alert", id: "unlock-problem" }, c.problem.text);
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, w.lockedTitle),
    h("p", {}, view.waiting),
    h("p", { class: "quiet" }, goesOn(view, w)),
    h("div", { class: "card" },
      view.wait
        ? h("p", { class: "problem", role: "alert" }, view.wait, " ", h("b", { id: "wait-clock", "aria-hidden": "true" }))
        : h("div", { class: "field" },
          h("label", { for: "unlock-code" }, w.code),
          h("input", {
            id: "unlock-code", type: "password", inputmode: "numeric", autocomplete: "off", "data-keep": "unlock-code",
            "aria-describedby": refusal ? "unlock-problem" : null,
            onkeydown: (event) => event.key === "Enter" && c.unlock(),
          }),
          refusal,
          h("button", { type: "button", class: "btn btn-main", "data-keep": "unlock", disabled: c.locked, onclick: () => c.unlock() }, w.openIt))),
    view.mode === "running" && h("button", { type: "button", class: "btn", "data-keep": "pause", disabled: c.locked, onclick: () => c.pauseLocked() }, w.pauseAll),
    h("details", { "data-keep": "forgot-code" }, h("summary", {}, w.forgotCode), h("p", {}, view.forgotten), view.forgotten && wayBack(c)));
}

/** A forgotten owner code is made new with the recovery code of the copies (KEP-35). */
function wayBack(c) {
  const { w } = c;
  const field = (id, label, attrs) =>
    h("div", { class: "field" }, h("label", { for: id }, label), h("input", { id, "data-keep": id, autocomplete: "off", spellcheck: "false", ...attrs }));
  const code = { type: "password", inputmode: "numeric" };
  return h("div", { class: "stack" },
    field("recover-code", w.recoveryCode, { type: "text", autocapitalize: "characters" }),
    field("recover-new", w.recoverNew, code),
    field("recover-again", w.codeAgain, code),
    c.problem?.id === "recover" && h("p", { class: "problem", role: "alert" }, c.problem.text),
    h("button", { type: "button", class: "btn", "data-keep": "recover", disabled: c.locked, onclick: () => c.recover() }, w.recoverDo));
}

/** What to send for a new owner code, or what is still missing. */
export function recoverBody(form) {
  const recovery = (form.recovery || "").trim();
  const code = (form.code || "").trim();
  if (!recovery) return { missing: "needRecoveryCode", field: "recover-code" };
  if (!/^\d{6,}$/.test(code)) return { missing: "needDigits", field: "recover-new" };
  if (code !== (form.again || "").trim()) return { missing: "codesDiffer", field: "recover-again" };
  return { body: { recovery_code: recovery, new_owner_code: code } };
}

export const lockNow = (c) =>
  h("button", { type: "button", class: "btn", "data-keep": "lock-now", disabled: c.locked, onclick: () => c.lockNow() }, c.w.lockNow);

/** Under More: after how long, and what the code means. */
export function lockChoices(view, c) {
  const { w } = c;
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, w.screen.lock),
    h("p", {}, w.lockExplains),
    h("div", { class: "card" },
      h("h2", { id: "lock-after" }, w.lockAfter),
      h("div", { class: "row-of", role: "group", "aria-labelledby": "lock-after" }, view.choices.map((choice) =>
        h("button", { type: "button", class: "small", "data-keep": `lock-after-${choice.minutes}`, "aria-pressed": choice.minutes === view.minutes ? "true" : "false", disabled: c.locked, onclick: () => c.send("lock", "/lock", { action: "minutes", minutes: choice.minutes }) }, choice.text))),
      c.problem?.id === "lock" && h("p", { class: "problem", role: "alert" }, c.problem.text)),
    lockNow(c),
    h("details", { "data-keep": "forgot-code" }, h("summary", {}, w.forgotCode), h("p", {}, view.forgotten)));
}
