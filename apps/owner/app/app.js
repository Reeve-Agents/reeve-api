// The screens of Runnable Reeve: how to call the core, what to show and when to look again.
// The shapes are in crates/reeve-app/src/api.rs.
import { h, mount } from "./ui.js";
import { WORDS } from "./words.js";
import { decide, inbox } from "./inbox.js";
import { languageFor, setup, setupBody } from "./setup.js";
import { today } from "./today.js";
import { tell } from "./tell.js";
import { people } from "./people.js";
import { chat } from "./chat.js";
import { lists } from "./lists.js";
import { page } from "./page.js";
import { receipts } from "./receipts.js";
import { answers } from "./answers.js";

// The key comes behind the "#" of the address the program prints. It is kept for this tab and taken
// out of the address, so it is not in the history and not in a shared link. It can also arrive in
// a tab that is already open, after the program was started again. The app adds a language pressed
// on its start window: `lang` when it was pressed just now, `first` when in an earlier run.
function takeKey() {
  const given = new URLSearchParams(location.hash.slice(1));
  if (!given.get("key")) return;
  sessionStorage.setItem("reeve-key", given.get("key"));
  const pressed = given.get("lang");
  if (pressed === "en" || pressed === "id") {
    localStorage.setItem("reeve-lang", pressed);
    // The program keeps it too, as soon as it can be asked.
    sessionStorage.setItem("reeve-keep-lang", pressed);
  }
  if (given.get("first")) sessionStorage.setItem("reeve-first-lang", given.get("first"));
  history.replaceState(null, "", location.pathname);
}
takeKey();

/**
 * Each screen: what it reads and how it is drawn. The first one is where Reeve opens. A hidden one
 * is reached from another screen and has no link of its own.
 */
const SCREENS = {
  today: { read: ["/home", "/tell", "/ready"], view: ([home, telling, start], c) => today(home, telling.current, c, { ready: start.sentences, rest: telling.rest }) },
  tell: { read: ["/tell", "/people", "/lists", "/ready"], hidden: true, view: ([telling, list, numbers, start], c) => tell(telling.current, list.people, c, numbers.lists, { ready: start.sentences, rest: telling.rest }) },
  decisions: { read: ["/decisions"], view: ([data], c) => inbox(data, c, c.w, c) },
  chat: { read: ["/chat"], view: ([data], c) => chat(data, c) },
  people: { read: ["/people"], view: ([data], c) => people(data, c) },
  // `extra` screens are behind "More" on a phone or a narrow window.
  lists: { read: ["/lists"], extra: true, view: ([data], c) => lists(data, c) },
  page: { read: ["/page"], extra: true, view: ([data], c) => page(data, c) },
  // Reached from the day. A program without this part answers "not here".
  answers: { read: ["/answers"], hidden: true, later: true, view: ([data], c) => answers(data, c) },
  receipts: { read: ["/receipts"], extra: true, view: ([data], c) => receipts(data, c) },
};

const root = document.getElementById("app");
const said = document.getElementById("said");
const saved = localStorage.getItem("reeve-lang");
const route = () => (Object.hasOwn(SCREENS, location.hash.slice(1)) ? location.hash.slice(1) : "today");
const state = { lang: saved === "id" ? "id" : "en", status: null, data: null, of: null, error: null, offline: false, more: false, chosen: null, writing: null, problem: null, several: null, check: null, busy: false };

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

// The window's own store is lost when it closes (and the port changes), so the program keeps the
// press. Where it cannot write, the press still holds for this window.
const keepLanguage = (language) => call("/language", { language }).catch(() => {});

/** Asks for the small status, and reads the page again only when something changed. */
async function look(again) {
  const name = route();
  try {
    const status = await call("/status");
    const changed = again || state.offline || state.of !== name || status.data.revision !== state.status?.revision;
    state.offline = false;
    state.error = status.ok ? null : status.data.error;
    if (!status.ok) return render();
    state.status = status.data;
    const toKeep = sessionStorage.getItem("reeve-keep-lang");
    if (toKeep) {
      sessionStorage.removeItem("reeve-keep-lang");
      await keepLanguage(toKeep);
    }
    const own = languageFor({
      pressed: localStorage.getItem("reeve-lang"),
      chosen: status.data.chosen_language,
      mode: status.data.mode,
      saved: status.data.language,
      first: sessionStorage.getItem("reeve-first-lang"),
      computer: navigator.language,
    });
    // Only a press is saved. What Reeve worked out by itself is worked out again each time.
    if (own !== state.lang) {
      state.lang = own;
      return look(true);
    }
    if (!changed) return;
    if (status.data.mode !== "setup") {
      const pages = await Promise.all(SCREENS[name].read.map((path) => call(path)));
      // Another screen was opened while this one was being read: its own look draws it.
      if (name !== route()) return;
      const refused = pages.find((page) => !page.ok);
      if (SCREENS[name].later && refused?.data.error.code === "not_found") Object.assign(state, { data: [null], of: name });
      else if (refused) state.error = refused.data.error;
      else Object.assign(state, { data: pages.map((page) => page.data), of: name });
    }
  } catch (_lost) {
    if (state.offline) return;
    state.offline = true;
  }
  render();
}

const kept = (name) => root.querySelector(`[data-keep="${CSS.escape(name)}"]`);

/** What the screens can ask for. Every change is one call after the owner pressed a button. */
const actions = {
  value: (name) => kept(name)?.value,
  checked: (name) => kept(name)?.checked === true,
  /** Puts words in a box and the cursor after them. Nothing is sent. */
  fill(name, value) {
    const field = kept(name);
    if (!field) return;
    field.value = value;
    if (value) field.focus();
  },
  go(name) {
    location.hash = name;
  },
  /** The decision to put in front on the inbox. */
  open(id) {
    state.opening = id;
  },
  choose(id) {
    state.chosen = id;
    state.problem = null;
    said.textContent = "";
    render();
    document.getElementById("question")?.focus();
  },
  /** Opens the box for the owner's own answer and puts the cursor in it. */
  write(id) {
    state.writing = id;
    state.problem = null;
    render();
    kept(`text-${id}`)?.focus();
  },
  refuse(id, word, field) {
    state.problem = { id, text: WORDS[state.lang][word] };
    render();
    if (field) kept(field)?.focus();
  },
  /** What Reeve read from a paste of people, kept for the screen until another press. */
  keepSeveral(value) {
    state.several = value;
    render();
  },
  /** Draws again, for a choice that brings up or takes away a box. */
  redraw() {
    render();
  },
  /** An address that would change, old and new, until the owner has said which. */
  keepCheck(value) {
    state.check = value;
    render();
  },
  /**
   * `id` says which part of the screen shows a refusal. `secrets` are fields to empty after. Gives
   * back what the program answered, or `false`.
   */
  async send(id, path, body, secrets = []) {
    state.problem = null;
    state.busy = true;
    said.textContent = "";
    render();
    let got = false;
    try {
      const done = await call(path, body);
      // An owner code is not kept in the page, right or wrong.
      for (const name of secrets) if (kept(name)) kept(name).value = "";
      got = done.ok && done.data;
      // What Reeve says while being told something is on that screen already: it is still read
      // out, but not shown a second time.
      // The same for a list of people: what Reeve read, and what it added, is on the screen.
      said.classList.toggle("unseen", path.startsWith("/tell") || path === "/people-lines");
      if (done.ok) said.textContent = done.data.message || "";
      else state.problem = { id, text: `${done.data.error.message} ${done.data.error.next_step}` };
    } catch (_lost) {
      state.offline = true;
    }
    state.busy = false;
    await look(true);
    render();
    // A refused owner code: stay in its field, so the next try is one step away.
    if (!got && secrets.length) kept(secrets[0])?.focus();
    return got;
  },
  async answer(decision, answer) {
    const code = `code-${decision.id}`;
    const made = decide(decision, answer, {
      text: actions.value(`text-${decision.id}`),
      code: actions.value(code),
      leaveOut: [...root.querySelectorAll("[data-leave]")].filter((e) => !e.checked).map((e) => e.dataset.leave),
    });
    if (made.missing) return actions.refuse(decision.id, made.missing, made.missing === "needCode" ? code : null);
    if (await actions.send(decision.id, `/decisions/${encodeURIComponent(decision.id)}`, made.body, [code])) {
      Object.assign(state, { chosen: null, writing: null });
      render();
    }
  },
  start() {
    const made = setupBody(state.lang, {
      name: actions.value("setup-name"),
      code: actions.value("setup-code"),
      again: actions.value("setup-again"),
    });
    const field = { needName: "setup-name", needDigits: "setup-code", codesDiffer: "setup-again" };
    if (made.missing) return actions.refuse("setup", made.missing, field[made.missing]);
    return actions.send("setup", "/setup", made.body, ["setup-code", "setup-again"]);
  },
  more() {
    state.more = !state.more;
    render();
  },
  language(lang) {
    state.lang = lang;
    localStorage.setItem("reeve-lang", lang);
    keepLanguage(lang);
    // Its lines are in the old language. The box keeps what was pasted.
    state.several = null;
    state.check = null;
    said.textContent = "";
    state.problem = null;
    look(true);
  },
};

function render() {
  const w = WORDS[state.lang];
  document.documentElement.lang = state.lang;
  const status = state.status;
  const name = route();
  const context = {
    ...actions,
    w,
    lang: state.lang,
    status,
    chosen: state.chosen,
    writing: state.writing,
    problem: state.problem,
    several: state.several,
    check: state.check,
    locked: state.busy || state.offline || status?.mode === "stopped",
  };
  let screen;
  if (state.error) screen = h("p", { class: "problem", role: "alert" }, `${state.error.message} ${state.error.next_step}`);
  else if (status?.mode === "setup") screen = setup(context);
  else if (state.of === name) screen = SCREENS[name].view(state.data, context);
  else screen = h("p", { class: "quiet" }, w.loading);
  const link = (key) =>
    h("a", { class: SCREENS[key].extra ? "extra" : null, href: `#${key}`, "data-keep": `nav-${key}`, "aria-current": key === name ? "page" : null },
      w.screen[key], key === "decisions" && status.open_decisions > 0 && h("span", { class: "count" }, status.open_decisions));
  const shown = Object.keys(SCREENS).filter((key) => !SCREENS[key].hidden);
  const links = status && status.mode !== "setup" &&
    h("nav", { "aria-label": w.screens, class: state.more ? "open" : null },
      shown.filter((key) => !SCREENS[key].extra).map(link),
      h("button", { type: "button", class: SCREENS[name].extra ? "more here" : "more", "data-keep": "nav-more", "aria-expanded": state.more ? "true" : "false", onclick: () => actions.more() }, w.more),
      shown.filter((key) => SCREENS[key].extra).map(link));
  mount(root, h("div", { class: "page" },
    h("header", {},
      h("div", {}, h("span", { class: "brand" }, "REEVE"), h("span", { class: "business" }, status?.business_name)),
      h("button", { type: "button", class: "switch", "data-keep": "language", onclick: () => actions.language(state.lang === "en" ? "id" : "en") }, w.switchTo)),
    links,
    status?.practice_clock && h("div", { class: "practice" },
      h("p", {}, `${w.practice} ${status.now.text}`),
      status.mode !== "setup" && ["next_event", "day"].map((to) =>
        h("button", { type: "button", class: "small", "data-keep": `skip-${to}`, disabled: context.locked, onclick: () => actions.send("skip", "/practice/skip", { to }) }, w.skip[to]))),
    state.offline && h("p", { class: "problem", role: "alert" }, w.offline),
    (status?.notices || []).map((notice) => h("p", { class: "problem" }, notice)),
    h("main", {}, screen)));
}

// Another screen: forget what belonged to the last one, and put a reader at its start.
addEventListener("hashchange", async () => {
  takeKey();
  Object.assign(state, { more: false, problem: null, several: null, check: null, chosen: state.opening || null, opening: null, writing: null, of: null });
  render();
  await look(true);
  root.querySelector("h1")?.focus();
});

render();
look(true);
// Every two seconds, and only while the page is in front.
setInterval(() => {
  if (document.visibilityState === "visible" && !state.busy) look(false);
}, 2000);
