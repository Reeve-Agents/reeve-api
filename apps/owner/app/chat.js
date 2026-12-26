// The practice chat (T-UX-952): both sides, and a place to write as the customer.
import { h } from "./ui.js";

/** A new id for each message, so a double press or a second try is one message. */
const ids = new Map();
export function messageId(alias, text) {
  const key = `${alias}\n${text}`;
  if (!ids.has(key)) ids.set(key, `m-${crypto.randomUUID()}`);
  return ids.get(key);
}
export const sent = (alias, text) => ids.delete(`${alias}\n${text}`);

export function chat(data, c) {
  const { w } = c;
  const thread = data.threads.find((t) => t.person.alias === c.chosen) || data.threads[0];
  const head = [h("h1", { tabindex: "-1" }, w.screen.chat), h("p", { class: "practice" }, data.notice)];
  if (!thread) return h("section", { class: "stack" }, head, h("p", {}, w.noMessages));
  const { alias, name } = thread.person;
  const say = async () => {
    const text = (c.value(`say-${alias}`) || "").trim();
    if (!text) return c.refuse("chat", "needMessage");
    if (await c.send("chat", `/chat/${encodeURIComponent(alias)}`, { text, message_id: messageId(alias, text) }, [], [`say-${alias}`])) {
      sent(alias, text);
    }
  };
  return h("section", { class: "stack" }, head,
    data.threads.length > 1 && h("div", { class: "row-of", role: "group", "aria-label": w.people }, data.threads.map((t) =>
      h("button", { type: "button", class: "small", "data-keep": `thread-${t.person.alias}`, "aria-pressed": t === thread ? "true" : "false", onclick: () => c.choose(t.person.alias) }, t.person.name))),
    h("div", { class: "card" },
      h("h2", {}, name),
      thread.stopped && h("p", { class: "problem" }, w.saidStop),
      h("ol", { class: "plain" }, thread.messages.map((m) =>
        h("li", { class: m.from === "business" ? "said-by-us" : "said-by-them" },
          h("small", {}, `${m.from === "business" ? w.you : name} · ${m.when.text}`),
          h("p", { class: "bubble kept-lines" }, m.text)))),
      h("div", { class: "field" },
        h("label", { for: `say-${alias}` }, `${w.writeAs} ${name}`),
        h("textarea", { id: `say-${alias}`, rows: 2, "data-keep": `say-${alias}` }),
        c.problem?.id === "chat" && h("p", { class: "problem", role: "alert" }, c.problem.text),
        h("button", { type: "button", class: "btn btn-main", "data-keep": `send-${alias}`, disabled: c.locked, onclick: say }, w.sendAsThem))));
}
