// The first start (T-UX-950): the business's name, the language and the owner code.
import { h } from "./ui.js";

/**
 * The language to show. The order: what the owner pressed, then the business's saved language, then
 * the computer's, then English. `pressed` is a press on a screen of this window, `chosen` the last
 * press the program kept from any window. `first` is a press on the app's start window in an earlier
 * run, which counts until there is a business: its saved language was chosen later.
 */
export function languageFor({ pressed, chosen, mode, saved, first, computer }) {
  if (pressed === "en" || pressed === "id") return pressed;
  if (chosen === "en" || chosen === "id") return chosen;
  if (mode !== "setup") return saved;
  if (first === "en" || first === "id") return first;
  return String(computer || "").toLowerCase().startsWith("id") ? "id" : "en";
}

/** What to send, or which of the screen's words says what is still missing. */
export function setupBody(language, form) {
  const name = (form.name || "").trim();
  const code = (form.code || "").trim();
  if (!name) return { missing: "needName" };
  if (!/^\d{6,}$/.test(code)) return { missing: "needDigits" };
  if (code !== (form.again || "").trim()) return { missing: "codesDiffer" };
  return { body: { business_name: name, language, owner_code: code } };
}

export function setup(c) {
  const { w } = c;
  const field = (name, label, attrs) =>
    h("div", { class: "field" }, h("label", { for: name }, label), h("input", { id: name, "data-keep": name, autocomplete: "off", ...attrs }));
  const code = { type: "password", inputmode: "numeric", "aria-describedby": "not-passkey" };
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, w.welcome),
    h("p", {}, w.startsEmpty),
    h("div", { class: "card" },
      field("setup-name", w.businessName, { type: "text" }),
      field("setup-code", w.code, code),
      field("setup-again", w.codeAgain, code),
      h("p", { id: "not-passkey", class: "quiet" }, `${w.sixDigits} ${w.notPasskey} ${w.writeItDown}`),
      c.problem?.id === "setup" && h("p", { class: "problem", role: "alert" }, c.problem.text),
      h("button", { type: "button", class: "btn btn-main", "data-keep": "setup-start", disabled: c.locked, onclick: () => c.start() }, w.begin)));
}
