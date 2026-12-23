// The practice page (T-UX-957): what Reeve has put on it. Nobody outside this computer sees it.
import { h } from "./ui.js";

export function page(data, c) {
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, c.w.screen.page),
    h("p", { class: "problem practice-sign" }, data.notice),
    data.posts.length === 0 && h("p", {}, c.w.noPosts),
    h("ul", { class: "plain" }, data.posts.map((post) =>
      h("li", { class: "card" }, h("p", { class: "label" }, post.when.text), h("p", { class: "kept-lines" }, post.text)))));
}
