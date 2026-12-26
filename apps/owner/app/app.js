// The screens of Runnable Reeve: how to call the core, what to show and when to look again.
// The shapes are in crates/reeve-app/src/api.rs.
import { h, mount, hush } from "./ui.js";
import { file, MAX_FILE } from "./file.js";
import { WORDS } from "./words.js";
import { decide, inbox } from "./inbox.js";
import { languageFor, setup, setupBody } from "./setup.js";
import { today } from "./today.js";
import { tell } from "./tell.js";
import { people } from "./people.js";
import { chat } from "./chat.js";
import { lists } from "./lists.js";
import { backup } from "./backup.js";
import { bills } from "./bills.js";
import { month, monthPath } from "./month.js";
import { restored } from "./restore.js";
import { hand } from "./hand.js";
import { desk } from "./desk.js";
import { pay, today as dayOf } from "./pay.js";
import { promises } from "./promises.js";
import { page } from "./page.js";
import { receipts } from "./receipts.js";
import { answers } from "./answers.js";
import { countdown, lockChoices, lockScreen, putBack, recoverBody, typedIn } from "./lock.js";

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
  desk: { read: ["/desk", "/home", "/tell", "/ready", "/restore"], timely: true, view: ([view, home, telling, start, back], c) => desk(view, c, { home, telling: telling.current, ready: start.sentences, rest: telling.rest, back }) },
  today: { read: ["/home", "/tell", "/ready", "/backup", "/restore", "/hand"], view: ([home, telling, start, copies, back, byHand], c) => today(home, telling.current, c, { ready: start.sentences, rest: telling.rest, copies, back, byHand }) },
  tell: { read: ["/tell", "/people", "/lists", "/ready"], hidden: true, view: ([telling, list, numbers, start], c) => tell(telling.current, list.people, c, numbers.lists, { ready: start.sentences, rest: telling.rest }) },
  decisions: { read: ["/decisions"], view: ([data], c) => inbox(data, c, c.w, c) },
  promises: { read: ["/promises", "/hand", "/came-after", "/people"], timely: true, view: ([data, byHand, cameAfter, list], c) => promises(data, byHand, cameAfter, list, c) },
  // `extra` screens are behind "More", in the order of an owner's day: money first, then who and what,
  // then what was done, settings last.
  bills: { read: ["/bills", "/bills/week"], extra: true, view: ([data, week], c) => bills(data, week, c) },
  // `read` as a function: the month asked for, or the month the business is in.
  pay: { read: () => [`/pay/${state.month || dayOf(state.status.now.at).slice(0, 7)}`], extra: true, view: ([data], c) => pay(data, c) },
  month: { read: () => [monthPath(state.status)], extra: true, view: ([data], c) => month(data, c) },
  // A file is read on this computer; what is kept of it waits for a press (T-UX-755).
  file: { read: [], extra: true, view: (_, c) => file(c) },
  people: { read: ["/people"], extra: true, view: ([data], c) => people(data, c) },
  lists: { read: ["/lists"], extra: true, view: ([data], c) => lists(data, c) },
  chat: { read: ["/chat"], extra: true, view: ([data], c) => chat(data, c) },
  page: { read: ["/page"], extra: true, view: ([data], c) => page(data, c) },
  // `timely`: what can be pressed goes by the hour, so it is read again every minute.
  hand: { read: ["/hand"], hidden: true, timely: true, view: ([data], c) => hand(data, c) },
  // Reached from the day. A program without this part answers "not here".
  answers: { read: ["/answers"], hidden: true, later: true, view: ([data], c) => answers(data, c) },
  // Only a Reeve that was put back from a copy has this card. The day leads to it.
  restored: { read: ["/restore"], hidden: true, view: ([data], c) => restored(data, c) },
  receipts: { read: ["/receipts"], extra: true, view: ([data], c) => receipts(data, c) },
  backup: { read: ["/backup"], extra: true, view: ([data], c) => backup(data, c) },
  lock: { read: ["/lock"], extra: true, view: ([data], c) => lockChoices(data, c) },
};

/** A "no" above or below the window is brought into it, so that a press never seems to do nothing. */
function showRefusal() {
  root.querySelector("main [data-alert]")?.scrollIntoView?.({ block: "nearest" });
}

/** What each start on the desk opens: the screen, a fold on it, and the box for the cursor. */
const STARTS = {
  owed: { screen: "promises", open: "add-box", focus: "add-name" },
  bill: { screen: "bills", focus: "bill-text" },
  remind: { screen: "tell", open: "ready", focus: "tell-words" },
  own: { screen: "tell", focus: "tell-words" },
};

const root = document.getElementById("app");
const said = document.getElementById("said");
const soon = document.getElementById("soon");
const saved = localStorage.getItem("reeve-lang");
const route = () => (Object.hasOwn(SCREENS, location.hash.slice(1)) ? location.hash.slice(1) : "desk");
const state = { lang: saved === "id" ? "id" : "en", status: null, data: null, of: null, error: null, offline: false, more: false, chosen: null, writing: null, problem: null, several: null, check: null, recovery: null, bill: null, restore: null, hand: null, promises: null, month: null, slip: null, file: null, begin: null, busy: false, readAt: 0,
  // While Reeve is locked: what `GET /lock` said. Nothing else that was read is kept then.
  lock: null,
  // What the owner was typing when it locked, and where. In this window's memory and nowhere else.
  typed: null,
  // When it locks, and until when no code is taken, by the clock of this computer.
  lockAt: null, waitUntil: null,
  // The last time the program heard of a press, and the next time it will.
  told: 0, telling: null };

/** An id that no other press has. */
const newPress = () => [...crypto.getRandomValues(new Uint8Array(16))].map((byte) => byte.toString(16).padStart(2, "0")).join("");

/** How long to wait before the same press is sent again, when its answer was lost. */
const AGAIN_AFTER = [300, 900, 2700];

/**
 * The one door to the program. Every change is a press with an id of its own (T-VF-975): when the
 * answer is lost it is sent again with the same id, and the program does nothing a second time.
 */
async function call(path, body, raw) {
  const press = body === undefined && !raw ? null : newPress();
  const ask = async () => {
    const answer = await fetch(`/api/v1${path}?lang=${state.lang}`, {
      method: press ? "POST" : "GET",
      headers: {
        "X-Reeve-Key": sessionStorage.getItem("reeve-key") || "",
        ...(press ? { "X-Reeve-Press": press, "Content-Type": raw ? "application/octet-stream" : "application/json" } : {}),
      },
      body: raw || (press ? JSON.stringify(body) : undefined),
    });
    return { ok: answer.ok, data: await answer.json() };
  };
  let got;
  for (let lost = 0; !got; lost += 1) {
    try {
      got = await ask();
    } catch (error) {
      if (!press || lost === AGAIN_AFTER.length) throw error;
      await new Promise((done) => setTimeout(done, AGAIN_AFTER[lost]));
    }
  }
  if (got.data?.error?.code === "locked") shut();
  return got;
}

// ---- the lock (T-UX-963) ----

// Another tab of this window's browser: when one is locked, the others ask at once.
const tabs = globalThis.BroadcastChannel && new BroadcastChannel("reeve");
tabs?.unref?.();

/** Takes everything that was read off the page, at once and also when the program does not answer. */
function shut() {
  if (state.lock) return;
  state.typed ??= { route: route(), chosen: state.chosen, writing: state.writing, focus: document.activeElement?.dataset?.keep, fields: typedIn(root) };
  Object.assign(state, {
    lock: { business_name: state.status?.business_name, choices: [] },
    status: null, data: null, of: null, error: null, problem: null, several: null, check: null, recovery: null, bill: null, restore: null, hand: null, promises: null, slip: null, file: null, chosen: null, writing: null, more: false, lockAt: null,
  });
  said.textContent = "";
  soon.textContent = "";
  render();
  kept("unlock-code")?.focus();
  tabs?.postMessage("locked");
}

/** How the lock is now. Opened in another tab, it opens here too. */
async function lookAtLock() {
  try {
    const { ok, data: view } = await call("/lock");
    if (!state.lock) return;
    state.offline = false;
    if (!ok) state.problem = { id: "unlock", text: `${view.error.message} ${view.error.next_step}` };
    else {
      if (!view.locked) return reopen();
      state.waitUntil = view.wait_secs ? Date.now() + view.wait_secs * 1000 : null;
      const own = ownLanguage(view);
      if (own !== state.lang) {
        state.lang = own;
        return lookAtLock();
      }
      const same = JSON.stringify({ ...view, wait_secs: 0 }) === JSON.stringify({ ...state.lock, wait_secs: 0 });
      const field = kept("unlock-code");
      state.lock = view;
      if (same) return;
      render();
      if (!field) kept("unlock-code")?.focus();
      return;
    }
  } catch (_lost) {
    if (!state.lock || state.offline) return;
    state.offline = true;
  }
  render();
}

/** Back to where the owner was. What they were typing is put back by `render`. */
async function reopen() {
  Object.assign(state, { lock: null, problem: null, chosen: state.typed?.chosen ?? null, writing: state.typed?.writing ?? null });
  if (state.typed && state.typed.route !== route()) history.replaceState(null, "", `#${state.typed.route}`);
  said.textContent = "";
  render();
  await look(true);
}

/** Every second: the line before it locks, the lock itself, and the wait after five wrong codes. */
function second() {
  const now = Date.now();
  if (state.lock) {
    const clock = document.getElementById("wait-clock");
    if (!state.waitUntil || !clock) return;
    clock.textContent = countdown(state.waitUntil, now);
    if (now >= state.waitUntil) lookAtLock();
  } else if (state.lockAt) {
    if (now >= state.lockAt) {
      shut();
      lookAtLock();
      return;
    }
    const words = state.lockAt - now <= 60000 ? WORDS[state.lang].lockSoon : "";
    if (soon.textContent !== words) soon.textContent = words;
  }
}

/** The owner pressed something. The program hears of it at most twice a minute. */
function pressed(event) {
  if (!event.isTrusted || state.lock || !state.lockAt || state.telling) return;
  state.telling = setTimeout(async () => {
    state.telling = null;
    if (state.lock) return;
    state.told = Date.now();
    try {
      await call("/lock", { action: "still_here" });
      if (!state.lock && !state.busy) await look(false);
    } catch (_lost) {}
  }, Math.max(0, state.told + 30000 - Date.now()));
}

// The window's own store is lost when it closes (and the port changes), so the program keeps the
// press. Where it cannot write, the press still holds for this window.
const keepLanguage = (language) => call("/language", { language }).catch(() => {});

const ownLanguage = (from) => languageFor({
  pressed: localStorage.getItem("reeve-lang"),
  chosen: from.chosen_language,
  mode: from.mode,
  saved: from.language,
  first: sessionStorage.getItem("reeve-first-lang"),
  computer: navigator.language,
});

/** Asks for the small status, and reads the page again only when something changed. */
async function look(again) {
  if (state.lock) return lookAtLock();
  const name = route();
  try {
    const status = await call("/status");
    if (state.lock) return lookAtLock();
    const changed = again || state.offline || state.of !== name || status.data.revision !== state.status?.revision || status.data.mode !== state.status?.mode;
    state.offline = false;
    state.error = status.ok ? null : status.data.error;
    if (!status.ok) return render();
    state.status = status.data;
    state.lockAt = Number.isFinite(status.data.locks_in) ? Date.now() + status.data.locks_in * 1000 : null;
    const toKeep = sessionStorage.getItem("reeve-keep-lang");
    if (toKeep) {
      sessionStorage.removeItem("reeve-keep-lang");
      await keepLanguage(toKeep);
    }
    const own = ownLanguage(status.data);
    // Only a press is saved. What Reeve worked out by itself is worked out again each time.
    if (own !== state.lang) {
      state.lang = own;
      return look(true);
    }
    if (!changed) return;
    if (status.data.mode !== "setup") {
      const reads = typeof SCREENS[name].read === "function" ? SCREENS[name].read() : SCREENS[name].read;
      const pages = await Promise.all(reads.map((path) => call(path)));
      if (state.lock) return lookAtLock();
      // Another screen was opened while this one was being read: its own look draws it.
      if (name !== route()) return;
      const refused = pages.find((page) => !page.ok);
      if (SCREENS[name].later && refused?.data.error.code === "not_found") Object.assign(state, { data: [null], of: name });
      else if (refused) state.error = refused.data.error;
      else Object.assign(state, { data: pages.map((page) => page.data), of: name, readAt: Date.now() });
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
  /** A way to start from the desk: the screen, the box on it, and the cursor. Nothing is filled in. */
  beginWith(id) {
    const to = STARTS[id];
    if (!to) return;
    state.begin = to;
    location.hash = to.screen;
  },
  /** Whether this program's screens have the one asked for. */
  has: (name) => Object.hasOwn(SCREENS, name),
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
    hush();
    render();
    showRefusal();
    if (field) kept(field)?.focus();
  },
  /** What Reeve read from a paste of people, kept for the screen until another press. */
  keepSeveral(value) {
    state.several = value;
    render();
  },
  /** What the owner has pressed on the card of a restored Reeve, until it is sent. */
  keepRestore(value) {
    state.restore = value;
    render();
  },
  /** What Reeve read of the bill in the box, kept until it is added or another is read. */
  keepBill(value) {
    state.bill = value;
    render();
  },
  /** The second yes, or the practice page, of one message to send by hand. */
  keepHand(value) {
    state.hand = value;
    render();
  },
  /** What Reeve read of a paste of money that is owed, whose text is in front, and who is left out. */
  keepPromises(value) {
    state.promises = { ...state.promises, ...value };
    render();
  },
  /** Another month of pay. */
  payMonth(month) {
    Object.assign(state, { month, slip: null, problem: null });
    look(true);
  },
  /** A slip while it is on the screen. It is for the owner's eyes and is kept nowhere else. */
  keepSlip(value) {
    state.slip = value;
    render();
  },
  /** To the computer's own clipboard, on the owner's press. Where that is not allowed, the words are on the screen. */
  copy(text, words = WORDS[state.lang].pay.copied) {
    navigator.clipboard?.writeText(text).then(() => (said.textContent = words), () => {});
  },
  /**
   * A tab for the link of one press, asked for while the press still counts. In practice nothing is
   * opened. The app's window has no tabs: there the page is asked to go, and the app opens it outside.
   */
  outside() {
    const tab = state.status?.practice_clock ? null : window.open("", "_blank");
    if (tab) tab.opener = null;
    return { go: (link) => (tab ? tab.location.replace(link) : location.assign(link)), drop: () => tab?.close() };
  },
  /** A file chosen or dropped: what it is. Nothing is kept. `null`: an empty screen again. */
  async pickFile(chosen) {
    state.problem = null;
    said.textContent = "";
    state.file = chosen ? { name: chosen.name, blob: chosen, reading: true } : null;
    if (chosen && chosen.size > MAX_FILE) {
      state.file = null;
      return actions.refuse("file", "fileTooLarge");
    }
    render();
    if (!chosen) return;
    const mine = state.file;
    try {
      const { ok, data } = await call(`/file/look/${encodeURIComponent(chosen.name)}`, undefined, chosen);
      // Another file was chosen meanwhile: this answer is of no use.
      if (state.file !== mine) return;
      state.file = { ...mine, reading: false, seen: ok ? data : null };
      if (!ok) state.problem = { id: "file", text: `${data.error.message} ${data.error.next_step}`.trim() };
    } catch (_lost) {
      state.file = null;
      state.offline = true;
    }
    hush();
    render();
    if (state.problem) showRefusal();
    else root.querySelector("#file-seen")?.focus();
  },
  /** The owner's press: what one card reads of the file goes into the book. */
  async keepFile(card, orders) {
    const mine = state.file;
    state.problem = null;
    state.busy = true;
    render();
    try {
      const path = ["/file/keep", card.id, card.thing, orders, encodeURIComponent(mine.name)].join("/");
      const { ok, data } = await call(path, undefined, mine.blob);
      if (ok) {
        state.file = { kept: data.message };
        said.classList.add("unseen");
        said.textContent = data.message;
      } else state.problem = { id: "file", text: `${data.error.message} ${data.error.next_step}`.trim() };
    } catch (_lost) {
      state.offline = "lost";
    }
    state.busy = false;
    hush();
    render();
    if (state.problem) showRefusal();
    else kept("file-another")?.focus();
  },
  /** Draws again, for a choice that brings up or takes away a box. */
  redraw() {
    render();
  },
  /** The recovery code while it is on the screen. It is kept nowhere else (T-UX-964). */
  keepCode(value) {
    state.recovery = value;
    // The card says it: the words at the top are only read out. Written down, they go with it.
    if (value) said.classList.add("unseen");
    else said.textContent = "";
    render();
    if (value) root.querySelector("h1")?.focus();
  },
  /** An address that would change, old and new, until the owner has said which. */
  keepCheck(value) {
    state.check = value;
    render();
  },
  /**
   * `id` says which part of the screen shows a refusal. `secrets` are fields to empty after. Gives
   * back what the program answered, or `false`. The same money of the same thing a moment ago is a
   * question first: what was pressed goes on, or not, when the owner has answered it.
   */
  async send(id, path, body, secrets = []) {
    state.problem = null;
    state.busy = true;
    said.textContent = "";
    hush();
    render();
    let got = false;
    let again = null;
    try {
      const done = await call(path, body);
      // An owner code is not kept in the page, right or wrong.
      for (const name of secrets) if (kept(name)) kept(name).value = "";
      if (state.lock) {
        state.busy = false;
        await lookAtLock();
        return false;
      }
      got = done.ok && done.data;
      // What Reeve says while being told something is on that screen already: it is still read
      // out, but not shown a second time.
      // The same for a list of people: what Reeve read, and what it added, is on the screen.
      said.classList.toggle("unseen", path.startsWith("/tell") || path === "/people-lines" || path === "/promise-lines" || path === "/bills" || path === "/bills/read");
      if (done.ok) said.textContent = done.data.message || "";
      else state.problem = { id, text: `${done.data.error.message} ${done.data.error.next_step}`.trim(), ask: done.data.error.ask };
      if (state.problem?.ask === "again") again = new Promise((answer) => (state.problem.other = answer));
    } catch (_lost) {
      // The change may be done or not: the page says it as soon as the program answers.
      state.offline = "lost";
    }
    state.busy = false;
    await look(true);
    render();
    if (!got) showRefusal();
    // A refused owner code: stay in its field, so the next try is one step away.
    if (!got && secrets.length) kept(secrets[0])?.focus();
    if (!again) return got;
    kept("same-money")?.focus();
    if (await again) return actions.send(id, path, { ...body, again: true }, secrets);
    state.problem = null;
    said.textContent = WORDS[state.lang].sameMoneySaid;
    render();
    return false;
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
  /** "Already paid", on a card. The card stays, without them. */
  paid(decision, alias) {
    return actions.send(decision.id, `/decisions/${encodeURIComponent(decision.id)}`, { answer: "paid", text: null, leave_out: [], owner_code: null, paid: [alias] });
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
  async unlock() {
    if (state.busy) return;
    const code = (actions.value("unlock-code") || "").trim();
    if (!code) return actions.refuse("unlock", "needCode", "unlock-code");
    Object.assign(state, { busy: true, problem: null });
    render();
    let open = false;
    try {
      const done = await call("/lock", { action: "open", owner_code: code });
      open = done.ok;
      if (!open) state.problem = { id: "unlock", text: `${done.data.error.message} ${done.data.error.next_step}` };
    } catch (_lost) {
      state.offline = true;
    }
    state.busy = false;
    if (kept("unlock-code")) kept("unlock-code").value = "";
    if (open) return reopen();
    render();
    kept("unlock-code")?.focus();
    await lookAtLock();
  },
  /** A new owner code, made with the recovery code. Reeve stays locked until it is typed. */
  async recover() {
    if (state.busy) return;
    const made = recoverBody({ recovery: actions.value("recover-code"), code: actions.value("recover-new"), again: actions.value("recover-again") });
    if (made.missing) return actions.refuse("recover", made.missing, made.field);
    Object.assign(state, { busy: true, problem: null });
    render();
    let done = false;
    try {
      const got = await call("/recover", made.body);
      done = got.ok;
      if (done) said.textContent = got.data.message;
      else state.problem = { id: "recover", text: `${got.data.error.message} ${got.data.error.next_step}` };
    } catch (_lost) {
      state.offline = true;
    }
    state.busy = false;
    // An owner code is not kept in the page, and the recovery code goes too once it has done its work.
    for (const name of done ? ["recover-code", "recover-new", "recover-again"] : ["recover-new", "recover-again"]) if (kept(name)) kept(name).value = "";
    render();
    kept(done ? "unlock-code" : "recover-code")?.focus();
    await lookAtLock();
  },
  /** Anybody may pause: it can only make things safer. */
  async pauseLocked() {
    Object.assign(state, { busy: true, problem: null });
    render();
    try {
      const done = await call("/pause", { on: true, owner_code: null });
      if (done.ok) said.textContent = done.data.message;
      else state.problem = { id: "unlock", text: `${done.data.error.message} ${done.data.error.next_step}` };
    } catch (_lost) {
      state.offline = true;
    }
    state.busy = false;
    render();
    await lookAtLock();
  },
  async lockNow() {
    // Off the page first, whatever the program answers.
    const asked = call("/lock", { action: "lock" }).catch(() => {});
    state.busy = true;
    shut();
    await asked;
    state.busy = false;
    render();
    await lookAtLock();
  },
  /** Reads the screen again, after the owner chose what it shows (the month). */
  reread: () => look(true),
  more() {
    state.more = !state.more;
    render();
  },
  language(lang) {
    state.lang = lang;
    localStorage.setItem("reeve-lang", lang);
    if (state.lock) {
      // The program keeps it once it is open.
      sessionStorage.setItem("reeve-keep-lang", lang);
      state.problem = null;
      said.textContent = "";
      render();
      return void lookAtLock();
    }
    keepLanguage(lang);
    // Its lines are in the old language. The box keeps what was pasted.
    state.several = null;
    state.bill = null;
    state.hand = null;
    state.promises = null;
    state.slip = null;
    state.check = null;
    said.textContent = "";
    state.problem = null;
    // What the program said about a file is in the old language: it is asked again.
    if (state.file?.blob) actions.pickFile(state.file.blob);
    else state.file = null;
    look(true);
  },
};

/** The name of Reeve and the business, and the language. The same while it is locked. */
const head = (w, business) =>
  h("header", {},
    h("div", {}, h("span", { class: "brand" }, "REEVE"), h("span", { class: "business" }, business)),
    h("button", { type: "button", class: "switch", "data-keep": "language", onclick: () => actions.language(state.lang === "en" ? "id" : "en") }, w.switchTo));

function render() {
  const w = WORDS[state.lang];
  document.documentElement.lang = state.lang;
  if (state.lock) {
    return mount(root, h("div", { class: "page" },
      head(w, state.lock.business_name),
      state.offline && h("p", { class: "problem", role: "alert" }, w.offline),
      h("main", {}, lockScreen(state.lock, { ...actions, w, problem: state.problem, locked: state.busy || state.offline }))));
  }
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
    bill: state.bill,
    restore: state.restore,
    hand: state.hand,
    promises: state.promises,
    slip: state.slip,
    file: state.file,
    check: state.check,
    recovery: state.recovery,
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
      h("button", { type: "button", class: SCREENS[name].extra ? "more here" : "more", "data-keep": "nav-more", "aria-current": SCREENS[name].extra ? "true" : null, "aria-expanded": state.more ? "true" : "false", onclick: () => actions.more() }, w.more),
      shown.filter((key) => SCREENS[key].extra).map(link));
  mount(root, h("div", { class: "page" },
    head(w, status?.business_name),
    links,
    status?.practice_clock && h("div", { class: "practice" },
      h("p", {}, `${w.practice} ${status.now.text}`),
      status.mode !== "setup" && ["next_event", "day"].map((to) =>
        h("button", { type: "button", class: "small", "data-keep": `skip-${to}`, disabled: context.locked, onclick: () => actions.send("skip", "/practice/skip", { to }) }, w.skip[to]))),
    state.offline && h("p", { class: "problem", role: "alert" }, state.offline === "lost" ? w.lost : w.offline),
    (status?.notices || []).map((notice) => h("p", { class: "problem", role: "alert" }, notice)),
    h("main", {}, screen)));
  if (state.typed && state.of === name) {
    const { fields, focus } = state.typed;
    state.typed = null;
    putBack(root, fields);
    // Some fields only stand there after another one was chosen.
    render();
    putBack(root, fields);
    ((focus && kept(focus)) || root.querySelector("h1"))?.focus();
  }
}

/** After a start was pressed: opens its fold and puts the cursor in its box. Once. */
function begin() {
  const to = state.begin;
  state.begin = null;
  if (!to || to.screen !== route()) return false;
  if (to.open && kept(to.open)) kept(to.open).open = true;
  const box = kept(to.focus);
  box?.focus();
  return Boolean(box);
}

// Another screen: forget what belonged to the last one, and put a reader at its start.
// A file dropped anywhere on the window is the same as one chosen on its screen. Without this the
// window would leave Reeve and show the file.
addEventListener("dragover", (event) => event.preventDefault());
addEventListener("drop", (event) => {
  event.preventDefault();
  const dropped = event.dataTransfer?.files?.[0];
  if (!dropped || state.lock || !state.status || state.status.mode === "setup") return;
  location.hash = "file";
  actions.pickFile(dropped);
});
addEventListener("hashchange", async () => {
  takeKey();
  // Locked, no address shows anything, the one before this one neither.
  if (state.lock) return void lookAtLock();
  Object.assign(state, { typed: null, more: false, problem: null, several: null, check: null, recovery: null, bill: null, restore: null, hand: null, promises: null, month: null, slip: null, chosen: state.opening || null, opening: null, writing: null, of: null });
  render();
  await look(true);
  // It may have locked meanwhile: then the cursor stays in the field for the code.
  if (!state.lock && !begin()) root.querySelector("h1")?.focus();
});

// A page that the browser puts aside, to bring it back with "Back", is put aside empty.
addEventListener("pagehide", (event) => event.persisted && shut());
addEventListener("pageshow", (event) => event.persisted && lookAtLock());
addEventListener("visibilitychange", () => {
  if (document.visibilityState !== "visible") return;
  second();
  if (!state.busy) look(false);
});
for (const press of ["keydown", "pointerdown"]) addEventListener(press, pressed, true);
tabs?.addEventListener("message", () => !state.busy && look(false));
setInterval(second, 1000);

render();
look(true);
// Every two seconds, and only while the page is in front.
setInterval(() => {
  if (document.visibilityState === "visible" && !state.busy) look(Boolean(SCREENS[route()].timely) && Date.now() - state.readAt > 60000);
}, 2000);
