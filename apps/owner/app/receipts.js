// The receipts (T-UX-953): every step in plain words with its time, and if the chain adds up.
import { h } from "./ui.js";

export function receipts(data, c) {
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, c.w.screen.receipts),
    h("div", { class: data.adds_up ? "card" : "card problem", role: data.adds_up ? null : "alert" },
      h("h2", {}, data.adds_up ? c.w.addsUp : c.w.addsNot),
      h("p", {}, data.message)),
    data.receipts.length === 0 && h("p", {}, c.w.noReceipts),
    h("ol", { class: "plain" }, data.receipts.map((r) =>
      h("li", { class: "line" },
        h("small", {}, `${r.number} · ${r.when.text}`),
        h("span", {}, r.text),
        h("small", { class: "mono" }, r.fingerprint)))));
}
