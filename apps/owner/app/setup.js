// The first start (T-UX-950): the business's name, the language and the owner code.
import { h } from "./ui.js";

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
      h("p", { id: "not-passkey", class: "quiet" }, `${w.sixDigits} ${w.notPasskey}`),
      c.problem?.id === "setup" && h("p", { class: "problem", role: "alert" }, c.problem.text),
      h("button", { type: "button", class: "btn btn-main", "data-keep": "setup-start", disabled: c.locked, onclick: () => c.start() }, w.begin)));
}
