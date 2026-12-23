// The screens of Runnable Reeve: how to call the core, what to show and when to look again.
// The shapes are in crates/reeve-app/src/api.rs.
import { h, mount } from "./ui.js";
import { WORDS } from "./words.js";
import { decide, inbox } from "./inbox.js";

// The key comes behind the "#" of the first address. It is kept for this tab and taken out of the
// address, so it is not in the history and not in a shared link.
const given = new URLSearchParams(location.hash.slice(1)).get("key");
if (given) {
  sessionStorage.setItem("reeve-key", given);
  history.replaceState(null, "", location.pathname);
}

const root = document.getElementById("app");
const said = document.getElementById("said");
const saved = localStorage.getItem("reeve-lang");
const state = { lang: saved === "id" ? "id" : "en", status: null, data: null, error: null, offline: false, chosen: null, problem: null, busy: false };

async function call(path, body) {
  const answer = await fetch(`/api/v1${path}?lang=${state.lang}`, {
    method: body === undefined ? "GET" : "POST",
    headers: {
      "X-Reeve-Key": sessionStorage.getItem("reeve-key") || "",
      ...(body === undefined ? {} : { "Content-Type": "application/json" }),
    },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  return { ok: answer.ok, data: await answer.json() };
}

/** Asks for the small status, and reads the page again only when something changed. */
async function look(again) {
  try {
    const status = await call("/status");
    const changed = again || state.offline || !state.data || status.data.revision !== state.status?.revision;
    state.offline = false;
    state.error = status.ok ? null : status.data.error;
    if (!status.ok) return render();
    state.status = status.data;
    // The first start has no choice saved yet: the business's language is the one to use.
    if (!localStorage.getItem("reeve-lang") && status.data.language !== state.lang) {
      state.lang = status.data.language;
      localStorage.setItem("reeve-lang", state.lang);
      return look(true);
    }
    if (!changed) return;
    if (status.data.mode !== "setup") {
      const decisions = await call("/decisions");
      if (decisions.ok) state.data = decisions.data;
      else state.error = decisions.data.error;
    }
  } catch (_lost) {
    if (state.offline) return;
    state.offline = true;
  }
  render();
}

const actions = {
  choose(id) {
    state.chosen = id;
    state.problem = null;
    said.textContent = "";
    render();
    document.getElementById("question")?.focus();
  },
  async answer(decision, answer) {
    const kept = (name) => root.querySelector(`[data-keep="${CSS.escape(name)}"]`);
    const code = kept(`code-${decision.id}`);
    const made = decide(decision, answer, {
      text: kept(`text-${decision.id}`)?.value,
      code: code?.value,
      leaveOut: [...root.querySelectorAll("[data-leave]")].filter((e) => !e.checked).map((e) => e.dataset.leave),
    });
    state.problem = made.missing ? { id: decision.id, text: WORDS[state.lang][made.missing] } : null;
    if (made.missing) return render();
    state.busy = true;
    render();
    try {
      const done = await call(`/decisions/${encodeURIComponent(decision.id)}`, made.body);
      // The code is not kept in the page, right or wrong.
      const field = kept(`code-${decision.id}`);
      if (field) field.value = "";
      if (done.ok) {
        said.textContent = done.data.message;
        state.chosen = null;
      } else {
        state.problem = { id: decision.id, text: `${done.data.error.message} ${done.data.error.next_step}` };
      }
    } catch (_lost) {
      state.offline = true;
    }
    state.busy = false;
    await look(true);
    render();
  },
};

function switchLanguage() {
  state.lang = state.lang === "en" ? "id" : "en";
  localStorage.setItem("reeve-lang", state.lang);
  said.textContent = "";
  state.problem = null;
  look(true);
}

function render() {
  const w = WORDS[state.lang];
  document.documentElement.lang = state.lang;
  const status = state.status;
  const view = { chosen: state.chosen, problem: state.problem, locked: state.busy || state.offline || status?.mode === "stopped" };
  let screen;
  if (state.error) screen = h("p", { class: "problem", role: "alert" }, `${state.error.message} ${state.error.next_step}`);
  else if (status?.mode === "setup") screen = h("p", {}, w.notSetUp);
  else if (state.data) screen = inbox(state.data, view, w, actions);
  else screen = h("p", { class: "quiet" }, w.loading);
  mount(root, h("div", { class: "page" },
    h("header", {},
      h("div", {}, h("span", { class: "brand" }, "REEVE"), h("span", { class: "business" }, status?.business_name)),
      h("button", { type: "button", class: "switch", "data-keep": "language", onclick: switchLanguage }, w.switchTo)),
    status?.practice_clock && h("p", { class: "practice" }, `${w.practice} ${status.now.text}`),
    state.offline && h("p", { class: "problem", role: "alert" }, w.offline),
    (status?.notices || []).map((notice) => h("p", { class: "problem" }, notice)),
    h("main", {}, screen)));
}

render();
look(true);
// Every two seconds, and only while the page is in front.
setInterval(() => {
  if (document.visibilityState === "visible" && !state.busy) look(false);
}, 2000);
