#!/usr/bin/env node
// T-VF-950: the whole path of Runnable Reeve in a real browser window, from an empty folder to a
// restart, in English and in Indonesian.
//
//   cargo build -p reeve-app --bin reeve
//   node scripts/e2e/runnable-reeve.mjs [--lang en|id|both] [--only <scenario>] [--headless] [--keep]
//                                       [--view desktop|phone|phone-big] [--pictures <folder>] [--screens <folder>]
//
// `--view phone` is a 390 px wide window; `phone-big` is the same with the text at double size (the
// root text size at 200%, which every size on the screens follows). `--pictures` keeps a picture
// of the key screens of the walks ("walk-*" scenarios), so that a person can look at them.
//
// It starts the program on a new folder in practice mode, opens Google Chrome (a visible window)
// with a new profile, and uses the screens like an owner: clicks, typing, the language button. It
// judges by what the page shows and by what the program says when asked through the page (the
// same calls the screens make). Nothing is installed: only Node (built-in WebSocket and fetch)
// and the Chrome that is on the computer. Every person, text and clock is invented; the chat is
// the practice chat, so nothing leaves the computer.
//
// Exit code 0 when every step passed. On a failure it prints the step, the page text and the
// program's own words, and saves a picture next to the folder it used.
import { spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { walkMonth } from "./walk-month.mjs";
import { unseen } from "./a11y.mjs";
import { walkEmail } from "./walk-email.mjs";
import { walkMoneyMonth } from "./walk-money-month.mjs";
import { walkTwoWeeks } from "./walk-two-weeks.mjs";
import { walkHostile } from "./walk-hostile.mjs";
import { walkAuditByHand, walkAuditScreens } from "./walk-audit-screens.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const { WORDS } = await import(pathToFileURL(path.join(ROOT, "apps/owner/app/words.js")).href);

const args = process.argv.slice(2);
const flag = (name) => args.includes(`--${name}`);
const option = (name, fallback) => (args.includes(`--${name}`) ? args[args.indexOf(`--${name}`) + 1] : fallback);
const LANGS = option("lang", "both") === "both" ? ["en", "id"] : [option("lang", "both")];
const ONLY = option("only", null)?.split(",") ?? null;
const VIEW = option("view", "desktop");
const PICTURES = option("pictures", null);
// Other screens than the ones in the program: for trying a planted fault.
const SCREENS = option("screens", null);
const BIN = path.resolve(ROOT, option("bin", "target/debug/reeve"));
const CHROME = option(
  "chrome",
  process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
);

// ---- small helpers -------------------------------------------------------------------------

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

function freePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
    server.on("error", reject);
  });
}

class Failed extends Error {}
const fail = (why) => {
  throw new Failed(why);
};

// ---- the program ---------------------------------------------------------------------------

/** Starts `reeve` on a folder. Resolves when it has printed its address. */
function startProgram(folder, port, { practice = true, examples = false, byHand = false, closed = false } = {}) {
  const argv = examples ? ["--examples", "--port", String(port)] : ["--workspace", folder, ...(practice ? ["--practice"] : []), ...(byHand ? ["--by-hand"] : []), "--port", String(port), ...(SCREENS ? ["--screens", SCREENS] : [])];
  // How many seconds the clock of the computer is ahead, for the lock. Only a program built for development reads it.
  const env = { ...process.env, REEVE_WALK_CLOCK: `${folder}.ahead` };
  // `closed`: a call to anything but this computer, by address or by name, ends the program on the
  // spot (macOS does that), and then the walk ends too.
  const kill = "(with send-signal SIGKILL)";
  const profile = `(version 1)(allow default)(deny network-outbound (remote ip) ${kill})(deny network-outbound (literal "/private/var/run/mDNSResponder") ${kill})(allow network-outbound (remote ip "localhost:*"))`;
  if (closed && process.platform !== "darwin") console.log("  the network is not closed on this computer: only macOS does it for this walk");
  const [bin, before] = closed && process.platform === "darwin" ? ["/usr/bin/sandbox-exec", ["-p", profile, BIN]] : [BIN, []];
  const proc = spawn(bin, [...before, ...argv], { stdio: ["ignore", "pipe", "pipe"], env });
  let said = "";
  const program = { proc, said: () => said, url: null, exited: null };
  proc.stdout.on("data", (b) => (said += b));
  proc.stderr.on("data", (b) => (said += b));
  program.exited = new Promise((done) => proc.on("exit", (code, signal) => done({ code, signal })));
  return new Promise((resolve, reject) => {
    const tick = setInterval(() => {
      const found = /REEVE_READY (\S+)/.exec(said);
      if (found) {
        clearInterval(tick);
        program.url = found[1];
        resolve(program);
      }
    }, 50);
    program.exited.then((end) => {
      clearInterval(tick);
      reject(new Failed(`reeve ended before it was ready (${JSON.stringify(end)}): ${said}`));
    });
    setTimeout(() => (clearInterval(tick), reject(new Failed(`reeve was not ready in 20 s: ${said}`))), 20000);
  });
}

// ---- the browser ---------------------------------------------------------------------------

class Page {
  constructor(socket) {
    this.socket = socket;
    this.last = 0;
    this.waiting = new Map();
    socket.onmessage = (event) => {
      const message = JSON.parse(event.data);
      const wait = this.waiting.get(message.id);
      if (!wait) return;
      this.waiting.delete(message.id);
      if (message.error) wait.reject(new Error(`${message.error.message}`));
      else wait.resolve(message.result);
    };
  }

  send(method, params = {}) {
    const id = ++this.last;
    this.socket.send(JSON.stringify({ id, method, params }));
    return new Promise((resolve, reject) => this.waiting.set(id, { resolve, reject }));
  }

  /** Runs an expression in the page and gives back its value. */
  async eval(expression) {
    const out = await this.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (out.exceptionDetails) throw new Error(out.exceptionDetails.exception?.description || out.exceptionDetails.text);
    return out.result.value;
  }

  /** Waits until the expression is true. */
  async until(expression, what, ms = 10000) {
    const stop = Date.now() + ms;
    let last;
    while (Date.now() < stop) {
      try {
        last = await this.eval(expression);
        if (last) return last;
      } catch (error) {
        last = error.message;
      }
      await sleep(100);
    }
    return fail(`waited ${ms / 1000} s for ${what}`);
  }

  async goto(url) {
    await this.send("Page.navigate", { url });
    await this.until("document.readyState === 'complete'", "the page to load");
  }

  text() {
    return this.eval("document.body.innerText");
  }

  has(keep) {
    return this.eval(`!!document.querySelector('[data-keep="${keep}"]')`);
  }

  /** Every `data-keep` name that is on the page and not hidden. */
  async kept() {
    return this.eval(`[...document.querySelectorAll('[data-keep]')].map((e) => e.dataset.keep)`);
  }

  async waitKept(keep, ms = 10000) {
    return this.until(`!!document.querySelector('[data-keep="${keep}"]')`, `${keep} on the page`, ms);
  }

  async waitText(words, ms = 10000) {
    const stop = Date.now() + ms;
    let seen = "";
    while (Date.now() < stop) {
      seen = await this.text();
      if (seen.includes(words)) return seen;
      await sleep(100);
    }
    return fail(`waited ${ms / 1000} s for the words "${words}"; the page says: ${seen.replace(/\s+/g, " ").slice(0, 600)}`);
  }

  /** Where the middle of the element is, after it was scrolled into view. */
  async spot(keep) {
    await this.waitKept(keep);
    // A button is switched off while the program answers a press; a person waits for it.
    await this.until(`!document.querySelector('[data-keep="${keep}"]').disabled`, `${keep} to be switched on`, 8000);
    const spot = await this.eval(`(() => {
      const e = document.querySelector('[data-keep="${keep}"]');
      e.scrollIntoView({ block: "center" });
      const r = e.getBoundingClientRect();
      return { x: r.x + r.width / 2, y: r.y + r.height / 2, off: !!e.disabled };
    })()`);
    // A scroll can still be going on (smooth scrolling): a person presses when the screen is still.
    for (let i = 0; i < 40; i++) {
      await sleep(60);
      const again = await this.eval(`(() => { const r = document.querySelector('[data-keep="${keep}"]').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
      const moved = Math.abs(again.x - spot.x) + Math.abs(again.y - spot.y);
      spot.x = again.x;
      spot.y = again.y;
      if (moved < 0.5) break;
    }
    return spot;
  }

  /** A real mouse press at a place. */
  async press({ x, y }) {
    this.pressed = true;
    for (const type of ["mouseMoved", "mousePressed", "mouseReleased"]) {
      await this.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
    }
  }

  /** A real mouse press in the middle of the element. */
  async click(keep) {
    // What is at the point is what a finger would press. The screen may be drawn again just now
    // (it looks for news every two seconds): then a person looks again, too.
    let under;
    for (let attempt = 0; attempt < 4; attempt++) {
      // Gone for a moment: a screen that is opened again is read before it is drawn.
      const spot = await this.spot(keep).catch((error) => { if (attempt === 3) throw error; return null; });
      if (!spot) { await sleep(300); continue; }
      under = await this.eval(`(() => { const e = document.elementFromPoint(${spot.x}, ${spot.y}); return e?.closest("[data-keep]")?.dataset.keep ?? (e?.tagName || "nothing"); })()`);
      if (under === keep) return this.press(spot);
      await sleep(200);
    }
    return fail(`pressing ${keep} would press ${under}: something else is on top or has moved`);
  }

  /** Puts the cursor in the field, empties it and types. */
  async type(keep, text) {
    await this.waitKept(keep);
    await this.eval(`(() => { const e = document.querySelector('[data-keep="${keep}"]'); e.scrollIntoView({ block: "center" }); e.focus(); if (e.select) e.select(); })()`);
    await this.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Backspace", code: "Backspace", windowsVirtualKeyCode: 8 });
    await this.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Backspace", code: "Backspace", windowsVirtualKeyCode: 8 });
    if (text) await this.send("Input.insertText", { text });
  }

  /** A real key. */
  async key(key) {
    const code = { Enter: 13, " ": 32, Tab: 9 }[key];
    const text = { Enter: "\r", " ": " " }[key];
    const which = { key, code: key === " " ? "Space" : key, windowsVirtualKeyCode: code };
    await this.send("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", text, ...which });
    await this.send("Input.dispatchKeyEvent", { type: "keyUp", ...which });
  }

  /** The name of the field or button that has the cursor. */
  focused() {
    return this.eval("document.activeElement?.dataset?.keep ?? document.activeElement?.tagName");
  }

  /** Everything a stranger could read here: the source, what is kept, and what a screen reader is told. */
  async everything() {
    const page = await this.eval(`JSON.stringify([document.documentElement.outerHTML, document.body.innerText, location.href, document.title,
      { ...localStorage }, { ...sessionStorage, "reeve-key": "" }, document.cookie, history.state, [...document.querySelectorAll("input,textarea")].map((e) => e.value)])`);
    const { nodes } = await this.send("Accessibility.getFullAXTree");
    return page + JSON.stringify(nodes);
  }

  /** Picks a choice in a box. */
  async choose(keep, value) {
    await this.waitKept(keep);
    await this.eval(`(() => { const e = document.querySelector('[data-keep="${keep}"]'); e.scrollIntoView({ block: "center" }); e.value = "${value}"; })()`);
  }

  /** What the program says to this page, through the same call the screens make. */
  api(route, body) {
    return this.eval(`(async () => {
      const lang = localStorage.getItem("reeve-lang") || "en";
      const answer = await fetch("/api/v1${route}" + (${JSON.stringify(route)}.includes("?") ? "&" : "?") + "lang=" + lang, {
        method: ${body === undefined ? '"GET"' : '"POST"'},
        headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") || "", "X-Reeve-Press": crypto.randomUUID(), "Content-Type": "application/json" },
        body: ${body === undefined ? "undefined" : `JSON.stringify(${JSON.stringify(body)})`},
      });
      return { ok: answer.ok, status: answer.status, data: await answer.json() };
    })()`);
  }

  async shot(file) {
    const { data } = await this.send("Page.captureScreenshot", { format: "png" });
    fs.writeFileSync(file, Buffer.from(data, "base64"));
  }

  /** The whole screen, from top to bottom (at most 6000 px), not only what the window shows. */
  async shotFull(file) {
    const { cssContentSize: size } = await this.send("Page.getLayoutMetrics");
    const clip = { x: 0, y: 0, width: Math.ceil(size.width), height: Math.min(Math.ceil(size.height), 6000), scale: 1 };
    const { data } = await this.send("Page.captureScreenshot", { format: "png", captureBeyondViewport: true, clip });
    fs.writeFileSync(file, Buffer.from(data, "base64"));
  }
}

/** The size of the window and of the text for this run. */
async function setView(page) {
  if (VIEW === "desktop") return;
  // Not "mobile": a phone zooms out a page that is too wide, and then a press and a picture are no longer
  // where the layout says. Here a page that is too wide stays too wide, and the walk reports it.
  await page.send("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 1, mobile: false });
  if (VIEW === "phone-big") {
    const source = `document.addEventListener("DOMContentLoaded", () => { document.documentElement.style.fontSize = "200%"; });`;
    await page.send("Page.addScriptToEvaluateOnNewDocument", { source });
  }
}

async function startChrome(profile) {
  const port = await freePort();
  // The walk types codes that are on lists of leaked passwords: Chrome's warning about that would
  // swallow every press after it.
  fs.mkdirSync(path.join(profile, "Default"), { recursive: true });
  fs.writeFileSync(path.join(profile, "Default", "Preferences"), JSON.stringify({ credentials_enable_service: false, profile: { password_manager_leak_detection: false } }));
  const argv = [
    `--remote-debugging-port=${port}`,
    `--user-data-dir=${profile}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--window-size=1100,900",
    ...(flag("headless") ? ["--headless=new"] : []),
    "about:blank",
  ];
  const proc = spawn(CHROME, argv, { stdio: "ignore" });
  let target;
  for (let i = 0; i < 100 && !target; i++) {
    await sleep(100);
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      target = list.find((t) => t.type === "page");
    } catch (_not_yet) {}
  }
  if (!target) fail(`Chrome did not open: ${CHROME}`);
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done, bad) => ((socket.onopen = done), (socket.onerror = bad)));
  const page = new Page(socket);
  await page.send("Page.enable");
  await page.send("Runtime.enable");
  await setView(page);
  return { page, proc, port };
}

// ---- the steps -----------------------------------------------------------------------------

const steps = [];
let current = "";
async function step(name, run) {
  current = name;
  const started = Date.now();
  await run();
  steps.push(name);
  console.log(`  ok  ${name} (${((Date.now() - started) / 1000).toFixed(1)} s)`);
}

const PHRASE = {
  en: "remind my tenants three days before the rent is due",
  id: "ingetin penghuni kos 3 hari sebelum bayar sewa ya",
};
const CODE = "246810";
const PEOPLE = [
  { name: "Sari Contoh", amount: "1500000" },
  { name: "Budi Contoh", amount: "1250000" },
];

/** The day three days before the next 1st, at 08:00 Western Indonesia time, as the owner reads it. */
function expectedRunDay(now, lang) {
  const wib = new Date((now + 7 * 3600) * 1000);
  const first = Date.UTC(wib.getUTCFullYear(), wib.getUTCMonth() + 1, 1);
  const run = new Date(first - 3 * 86400 * 1000);
  const day = run.getUTCDate();
  const month = new Intl.DateTimeFormat(lang === "id" ? "id-ID" : "en-GB", { month: "long", timeZone: "UTC" }).format(run);
  return `${day} ${month}`;
}

class World {
  constructor(lang, tmp, name) {
    this.lang = lang;
    this.w = WORDS[lang];
    this.tmp = tmp;
    this.name = name;
    this.folder = path.join(tmp, `workspace-${lang}-${name}`);
    this.programs = [];
    /** What looks wrong on a screen. The walk goes on, so that every picture is made; the run is red at the end. */
    this.findings = [];
  }

  async open() {
    this.port = await freePort();
    this.program = await this.start();
    this.chrome = await startChrome(path.join(this.tmp, `chrome-${this.lang}-${this.name}`));
    this.page = this.chrome.page;
    await this.page.goto(this.program.url);
  }

  async start() {
    const program = await startProgram(this.folder, this.port, { examples: this.name === "examples", byHand: this.name.endsWith("by-hand"), closed: ["two-weeks", "month-bills", "month-pay", "month-whole"].includes(this.name) });
    this.programs.push(program);
    return program;
  }

  /** The program is killed the hard way, with no time to say goodbye. */
  async crash() {
    this.program.proc.kill("SIGKILL");
    await this.program.exited;
  }

  async restart() {
    this.program = await this.start();
    // The new address carries a new key: the page takes it from there.
    await this.page.goto(this.program.url);
    await this.unlock();
  }

  /** Every start is locked, once there is an owner code. */
  async unlock(page = this.page) {
    await page.until(`!!document.querySelector('[data-keep="unlock-code"], [data-keep="setup-name"]')`, "the lock, or the first start", 15000);
    if (await page.has("setup-name")) return;
    await page.type("unlock-code", CODE);
    await page.key("Enter");
    await page.waitKept("nav-today", 40000);
  }

  /** The clock of the computer goes on by this many seconds, for the program. The page's own does not. */
  ahead(seconds) {
    const file = `${this.folder}.ahead`;
    const now = fs.existsSync(file) ? Number(fs.readFileSync(file, "utf8")) : 0;
    fs.writeFileSync(`${file}.new`, String(now + seconds));
    fs.renameSync(`${file}.new`, file);
  }

  /** A second window of the same browser, with the same program address (and key). */
  async newWindow() {
    const made = await (await fetch(`http://127.0.0.1:${this.chrome.port}/json/new?about:blank`, { method: "PUT" })).json();
    const socket = new WebSocket(made.webSocketDebuggerUrl);
    await new Promise((done, bad) => ((socket.onopen = done), (socket.onerror = bad)));
    const other = new Page(socket);
    await other.send("Page.enable");
    await other.send("Runtime.enable");
    await setView(other);
    await other.goto(this.program.url);
    return other;
  }

  async close() {
    for (const p of this.programs) p.proc.kill("SIGKILL");
    this.chrome?.proc.kill("SIGKILL");
  }

  /** Goes to a screen with the links the owner sees. A press that lands while the page draws again is made again. */
  async nav(name) {
    const there = `location.hash === "#${name}" || ("${name}" === "desk" && location.hash === "")`;
    for (let attempt = 0; attempt < 4; attempt++) {
      // The links behind "More" are hidden while it is closed.
      const hidden = `(() => { const e = document.querySelector('[data-keep="nav-${name}"]'); return !!e && e.getClientRects().length === 0; })()`;
      if (await this.page.eval(hidden)) await this.page.click("nav-more");
      try {
        await this.page.click(`nav-${name}`);
      } catch (error) {
        // "More" closes as the screen before it is drawn: it is opened again.
        if (attempt === 3) throw error;
        continue;
      }
      for (let i = 0; i < 20; i++) {
        if (await this.page.eval(there)) return;
        await sleep(100);
      }
    }
    fail(`the ${name} link did not open its screen`);
  }

  async status() {
    return (await this.page.api("/status")).data;
  }

  async decisions() {
    return (await this.page.api("/decisions")).data;
  }

  async chat() {
    return (await this.page.api("/chat")).data;
  }

  /** Presses a button of the practice clock and waits for the clock to move. */
  async skip(to = "next_event") {
    const before = (await this.status()).now.at;
    await this.page.click(`skip-${to}`);
    await this.page.until(`(async () => { const a = await fetch("/api/v1/status", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } }); return (await a.json()).now.at > ${before}; })()`, "the clock to move");
    return (await this.status()).now;
  }

  /** The business messages in a thread, as the customer would read them. */
  businessMessages(chat, alias) {
    const thread = chat.threads.find((t) => t.person.alias === alias);
    return (thread?.messages || []).filter((m) => m.from === "business");
  }
}

// ---- the main path -------------------------------------------------------------------------

/** From an empty folder to the empty day with the one box: name, language, owner code. */
async function begin(world) {
  const { page, w, lang } = world;

  await step("an empty start asks for a name and an owner code, and nothing else", async () => {
    await page.waitKept("setup-name");
    const open = await page.kept();
    for (const need of ["setup-name", "setup-code", "setup-again", "setup-start"]) if (!open.includes(need)) fail(`no ${need}`);
    if (open.some((k) => k.startsWith("nav-"))) fail("a menu is shown before the start");
  });

  await step("the language button puts the screen in the wanted language (the first start opens in Indonesian)", async () => {
    if ((await page.eval("document.documentElement.lang")) !== lang) await page.click("language");
    await page.waitText(w.businessName);
    if ((await page.eval("document.documentElement.lang")) !== lang) fail("the page is not in the wanted language");
  });

  await step("a code that is too short and two codes that differ are refused in words", async () => {
    await page.type("setup-name", "Kos Melati");
    await page.type("setup-code", "123");
    await page.type("setup-again", "123");
    await page.click("setup-start");
    await page.waitText(w.needDigits);
    await page.type("setup-code", CODE);
    await page.type("setup-again", "246811");
    await page.click("setup-start");
    await page.waitText(w.codesDiffer);
    if ((await page.eval(`sessionStorage.getItem("reeve-key") !== null`)) !== true) fail("the page lost its key");
  });

  await step("the owner starts Reeve with the code and finds an empty desk with the ways to start", async () => {
    await page.type("setup-code", CODE);
    await page.type("setup-again", CODE);
    await page.click("setup-start");
    // Making the owner code safe to keep takes a moment, longer when the computer is busy.
    await page.waitKept("start-own", 40000);
    await snap(world, "first-start");
    const day = await page.api("/home");
    if (day.data.automations.length !== 0) fail("Reeve did not start empty");
    const text = await page.text();
    if (!text.includes("Kos Melati")) fail("the business name is not shown");
  });

  await step("each way to start opens its box with the cursor in it, and writes nothing down", async () => {
    const boxes = { owed: ["promises", "add-name"], bill: ["bills", "bill-text"], remind: ["tell", "tell-words"], own: ["tell", "tell-words"] };
    for (const [id, [screen, box]] of Object.entries(boxes)) {
      await world.nav("desk");
      await page.waitKept(`start-${id}`);
      await page.click(`start-${id}`);
      await page.until(`location.hash === "#${screen}" && document.activeElement?.dataset?.keep === "${box}"`, `the box of the start ${id}`);
      if (await page.eval(`document.activeElement.value`)) fail(`the start ${id} filled its box`);
      await snap(world, `first-start-${id}`);
    }
    const desk = await get(world, "/desk");
    if (!desk.first) fail("a press on a start wrote something down");
    // The walks go on from the day, with its one box drawn.
    await world.nav("today");
    await page.until(`location.hash === "#today" && !!document.querySelector('[data-keep="tell-words"]') && !document.querySelector('[data-keep="add-name"], [data-keep="bill-text"]')`, "the day to be drawn");
    await sleep(500);
  });
}

/** From an empty folder to an approved automation. Returns the day of its first run, as the owner reads it. */
async function prepare(world, { crashBeforeApproving = false } = {}) {
  const { page, w, lang } = world;
  await begin(world);

  let runDay;
  await step("the owner writes a wish; Reeve asks who it is for", async () => {
    runDay = expectedRunDay((await world.status()).now.at, lang);
    await page.type("tell-words", PHRASE[lang]);
    await page.click("tell-send");
    await page.waitKept("add-person");
  });

  await step("two people are added and the proposal says the day and the hour", async () => {
    for (const p of PEOPLE) {
      await page.type("add-name", p.name);
      await page.type("add-day", "1");
      await page.type("add-amount", p.amount);
      // They agreed: without that nothing Reeve starts reaches them.
      await page.choose("add-agreed", "said_so");
      await page.click("add-person");
      await page.waitText(p.name);
    }
    await page.click("tell-go-on");
    await page.waitKept("tell-yes");
    const text = await page.text();
    if (!text.includes(runDay)) fail(`the proposal does not say ${runDay}: ${text.replace(/\s+/g, " ").slice(0, 500)}`);
    if (!text.includes("08:00")) fail("the proposal does not say 08:00");
    for (const p of PEOPLE) if (!text.includes(p.name)) fail(`${p.name} is not in the proposal`);
    const sent = (await page.api("/chat")).data;
    if (sent.threads.some((t) => t.messages.length > 0)) fail("something was sent before any yes");
  });

  let approval;
  await step("the proposal is put to the owner as one card, and nothing runs yet", async () => {
    await page.click("tell-yes");
    await page.waitKept("to-approval");
    await page.click("to-approval");
    await page.waitKept("nav-decisions");
    const data = await world.decisions();
    approval = data.open.find((d) => d.kind === "approve_automation");
    if (!approval) fail("there is no approval card");
    if (!approval.needs_code) fail("the card does not ask for the owner code");
    if (!(await page.api("/home")).data.automations.every((a) => a.state !== "on")) fail("it runs before the approval");
  });

  if (crashBeforeApproving) {
    await step("the program is killed with the approval card open; it is the same card after the start", async () => {
      await world.crash();
      await world.restart();
      await page.waitKept("nav-decisions");
      const again = (await world.decisions()).open.find((d) => d.kind === "approve_automation");
      if (!again) fail("the approval card is gone after the crash");
      if (again.id !== approval.id) fail(`the card has another id now: ${again.id}, was ${approval.id}`);
      await world.nav("decisions");
      await page.waitKept(`code-${approval.id}`);
    });
  }

  await step("a wrong owner code is refused and says how it goes on; the right one approves", async () => {
    const id = approval.id;
    await page.type(`code-${id}`, "111111");
    await page.click(`answer-${id}-approve`);
    const wrong = await page.until(`document.querySelector('[data-alert]')?.innerText`, "the refusal");
    if (!/\b4\b/.test(wrong)) fail(`the refusal does not say how many tries are left (4 of 5): ${wrong}`);
    const still = (await world.decisions()).open.find((d) => d.id === id);
    if (!still) fail("a wrong code approved the card");
    await page.type(`code-${id}`, CODE);
    await page.click(`answer-${id}-approve`);
    await page.until(`!document.querySelector('[data-keep="code-${id}"]')`, "the card to close");
    const day = (await page.api("/home")).data;
    const on = day.automations.find((a) => a.state === "on");
    if (!on) fail("the automation does not run after the approval");
    if (!on.next_run.text.includes(runDay)) fail(`the next run is ${on.next_run.text}, not ${runDay}`);
  });

  return { runDay };
}

async function mainPath(world) {
  const { page, w, lang } = world;
  const { runDay } = await prepare(world);

  let ask;
  await step("the practice clock goes to the run day and the run asks, with both exact texts", async () => {
    await world.nav("today");
    const now = await world.skip("next_event");
    if (!now.text.includes(runDay)) fail(`the clock says ${now.text}, not ${runDay}`);
    await page.until(`!!document.querySelector('[data-keep="to-decisions"]')`, "the card of the run");
    const data = await world.decisions();
    ask = data.open.find((d) => d.kind === "send_messages");
    if (!ask) fail("the run made no card");
    if (ask.messages.length !== 2) fail(`the card has ${ask.messages.length} messages, not 2`);
    for (const [i, p] of PEOPLE.entries()) {
      const text = ask.messages.find((m) => m.to.name === p.name)?.text || "";
      if (!text.includes(p.name)) fail(`the text for ${p.name} does not name them`);
      if (!text.includes(Number(p.amount).toLocaleString(lang === "id" ? "id-ID" : "en-US"))) fail(`the text for ${p.name} has a wrong amount: ${text}`);
      if (i === 0 && !/AI|Made with|Dibuat dengan/.test(text)) fail("the text has no AI label");
    }
    if ((await world.chat()).threads.some((t) => t.messages.length > 0)) fail("a message went out before the yes");
  });

  await step("yes puts both messages in their ten minutes, where each can be taken back", async () => {
    await world.nav("decisions");
    await page.click(`answer-${ask.id}-send`);
    await page.until(`!document.querySelector('[data-decision="${ask.id}"]')`, "the card to close");
    await world.nav("today");
    const home = (await page.api("/home")).data;
    if (home.leaving_soon.length !== 2) fail(`${home.leaving_soon.length} messages wait, not 2`);
    for (const l of home.leaving_soon) await page.waitKept(`undo-${l.id}`);
    if ((await world.chat()).threads.some((t) => t.messages.length > 0)) fail("a message went out inside the ten minutes");
  });

  await step("the program is killed inside the ten minutes; the screen says it lost it", async () => {
    await world.crash();
    await page.waitText(w.offline, 15000);
  });

  await step("started again with a new key, both messages still wait and none has gone", async () => {
    await world.restart();
    await page.waitKept("nav-today");
    await page.until(`!document.body.innerText.includes(${JSON.stringify(w.offline)})`, "the offline note to go");
    const home = (await page.api("/home")).data;
    if (home.leaving_soon.length !== 2) fail(`${home.leaving_soon.length} messages wait after the restart, not 2`);
    if (!home.automations.some((a) => a.state === "on")) fail("the automation is not on after the restart");
    if ((await world.chat()).threads.some((t) => t.messages.length > 0)) fail("a message went out by the restart");
    if (!(await page.api("/receipts")).data.adds_up) fail("the receipts do not add up after the crash");
  });

  await step("the time passes and each person has the message exactly once", async () => {
    await world.skip("next_event");
    await page.until(`(async () => { const a = await fetch("/api/v1/chat", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } }); const d = await a.json(); return d.threads.length === 2 && d.threads.every((t) => t.messages.length >= 1); })()`, "both messages in the chat");
    const chat = await world.chat();
    for (const alias of ["K01", "K02"]) {
      const sent = world.businessMessages(chat, alias);
      if (sent.length !== 1) fail(`${alias} has ${sent.length} messages, not 1`);
    }
    // Another day on: still one each.
    await world.skip("day");
    const again = await world.chat();
    for (const alias of ["K01", "K02"]) if (world.businessMessages(again, alias).length !== 1) fail(`${alias} was sent a second message`);
  });

  await step("the chat screen shows the same messages the program holds", async () => {
    await world.nav("chat");
    await page.waitText(PEOPLE[0].name);
    const text = await page.text();
    if (!text.includes(w.practice.split(".")[0]) && !text.includes("practice") && !text.includes("latihan")) fail("the chat does not say it is practice");
  });

  await step("a customer writes a question; it lands in the inbox and the owner answers it", async () => {
    const question = lang === "id" ? "Boleh saya bayar tanggal 5?" : "Can I pay on the 5th?";
    await page.type("say-K01", question);
    await page.click("send-K01");
    await page.until(`(async () => { const a = await fetch("/api/v1/decisions", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } }); return (await a.json()).open.some((d) => d.kind === "customer_asks"); })()`, "the customer's question in the inbox");
    await world.nav("decisions");
    const card = (await world.decisions()).open.find((d) => d.kind === "customer_asks");
    if (!card.customer.wrote.includes(question.slice(0, 10))) fail("the card does not show what the customer wrote");
    const first = card.options.find((o) => o.answer === "first");
    if (!first) fail("the card offers no suggested answer");
    await page.click(`answer-${card.id}-first`);
    await page.until(`!document.querySelector('[data-decision="${card.id}"]')`, "the card to close");
  });

  await step("STOP from the other customer ends everything for them and is shown", async () => {
    await world.nav("chat");
    await page.click("thread-K02");
    await page.type("say-K02", "STOP");
    await page.click("send-K02");
    await page.until(`(async () => { const a = await fetch("/api/v1/chat", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } }); const d = await a.json(); return d.threads.find((t) => t.person.alias === "K02").stopped; })()`, "STOP to be noticed");
    await page.waitText(w.saidStop);
    const before = world.businessMessages(await world.chat(), "K02").length;
    await world.skip("day");
    await world.skip("day");
    if (world.businessMessages(await world.chat(), "K02").length !== before) fail("a message went to the customer who wrote STOP");
  });

  await step("everything is still there after a second stop and start", async () => {
    await world.crash();
    await world.restart();
    await page.waitKept("nav-today");
    const chat = await world.chat();
    if (world.businessMessages(chat, "K01").length < 1) fail("the chat lost a message");
    if (!chat.threads.find((t) => t.person.alias === "K02").stopped) fail("STOP was forgotten after the restart");
    const receipts = (await page.api("/receipts")).data;
    if (!receipts.adds_up || receipts.receipts.length < 8) fail(`the receipts are ${JSON.stringify(receipts).slice(0, 200)}`);
  });

  await step("a second copy on the same folder is refused in words and the first goes on", async () => {
    const second = spawn(BIN, ["--workspace", world.folder, "--port", String(await freePort())], { stdio: ["ignore", "pipe", "pipe"] });
    let said = "";
    second.stdout.on("data", (b) => (said += b));
    second.stderr.on("data", (b) => (said += b));
    const end = await Promise.race([new Promise((done) => second.on("exit", (code) => done(code))), sleep(8000).then(() => "still running")]);
    if (end === "still running") {
      second.kill("SIGKILL");
      fail("a second copy started on the same folder");
    }
    if (end === 0) fail("the second copy ended as if all were well");
    if (!/already|sudah/i.test(said)) fail(`the second copy did not say that Reeve is open already: ${said}`);
    if (said.includes("REEVE_READY")) fail("the second copy opened a door");
    if (!(await world.status()).mode) fail("the first copy stopped answering");
  });
}

// ---- run -----------------------------------------------------------------------------------


/** From an approved automation to the card of its first run. */
async function reachRunCard(world, runDay) {
  await world.nav("today");
  const now = await world.skip("next_event");
  if (!now.text.includes(runDay)) fail(`the clock says ${now.text}, not ${runDay}`);
  await world.page.until(`!!document.querySelector('[data-keep="to-decisions"]')`, "the card of the run");
  const card = (await world.decisions()).open.find((d) => d.kind === "send_messages");
  if (!card) fail("the run made no card");
  return card;
}

const closed = (id) => `!document.querySelector('[data-decision="${id}"]')`;

async function leaveOne(world) {
  const { page, w } = world;
  const { runDay } = await prepare(world);
  const ask = await reachRunCard(world, runDay);
  await step("with nobody ticked the owner is told, and nothing is sent or lost", async () => {
    await world.nav("decisions");
    for (const m of ask.messages) await page.click(`send-${ask.id}-${m.to.alias}`);
    await page.click(`answer-${ask.id}-send`);
    await page.waitText(w.nobody);
    if (!(await world.decisions()).open.some((d) => d.id === ask.id)) fail("the card is gone though nothing was sent");
  });
  await step("one person left out of the card gets nothing, the other gets the text once", async () => {
    await page.click(`send-${ask.id}-K01`);
    await page.click(`answer-${ask.id}-send`);
    await page.until(closed(ask.id), "the card to close");
    const home = (await page.api("/home")).data;
    if (home.leaving_soon.length !== 1 || home.leaving_soon[0].to.alias !== "K01") fail(`waiting: ${JSON.stringify(home.leaving_soon.map((l) => l.to.alias))}`);
    await world.skip("next_event");
    await page.until(`(async () => { const d = await (await fetch("/api/v1/chat", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } })).json(); return d.threads.some((t) => t.messages.length > 0); })()`, "the message in the chat");
    const chat = await world.chat();
    if (world.businessMessages(chat, "K01").length !== 1) fail("K01 did not get exactly one message");
    if (world.businessMessages(chat, "K02").length !== 0) fail("the person who was left out got a message");
  });
}

async function paidAndTakeBack(world) {
  const { page } = world;
  const { runDay } = await prepare(world);
  const ask = await reachRunCard(world, runDay);
  await step("yes, and then both messages wait in their ten minutes", async () => {
    await world.nav("decisions");
    await page.click(`answer-${ask.id}-send`);
    await page.until(closed(ask.id), "the card to close");
    if ((await page.api("/home")).data.leaving_soon.length !== 2) fail("two messages do not wait");
  });
  await step("one message is taken back inside the ten minutes and never goes", async () => {
    await world.nav("today");
    const home = (await page.api("/home")).data;
    const mine = home.leaving_soon.find((l) => l.to.alias === "K02");
    await page.click(`undo-${mine.id}`);
    await page.until(`!document.querySelector('[data-keep="undo-${mine.id}"]')`, "the message to leave the list");
    if ((await page.api("/home")).data.leaving_soon.length !== 1) fail("the take-back did not remove exactly one message");
    await world.skip("next_event");
    await page.until(`(async () => { const d = await (await fetch("/api/v1/chat", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } })).json(); return d.threads.some((t) => t.messages.length > 0); })()`, "the other message in the chat");
    const chat = await world.chat();
    if (world.businessMessages(chat, "K02").length !== 0) fail("a message that was taken back went out");
    if (world.businessMessages(chat, "K01").length !== 1) fail("the other message did not go once");
    await world.skip("day");
    if (world.businessMessages(await world.chat(), "K02").length !== 0) fail("a taken back message went out later");
  });
  await step("marking a person as paid is shown, kept after a restart, and one month's mark is not the next month's", async () => {
    await world.nav("people");
    await page.click("paid-K01");
    await page.until(`(async () => { const d = await (await fetch("/api/v1/people", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } })).json(); return d.people.find((p) => p.alias === "K01").paid; })()`, "the paid mark");
    await world.crash();
    await world.restart();
    await page.waitKept("nav-people");
    const people = (await page.api("/people")).data.people;
    if (!people.find((p) => p.alias === "K01").paid) fail("the paid mark was lost by a restart");
    if (people.find((p) => p.alias === "K02").paid) fail("the other person was marked as paid");
  });
}

async function pauseAndResume(world) {
  const { page, w } = world;
  const { runDay } = await prepare(world);
  await step("paused, the run day passes and nothing is asked or sent", async () => {
    await world.nav("today");
    await page.click("pause");
    await page.until(`!!document.querySelector('[data-keep="resume-code"]')`, "the pause to show");
    if ((await world.status()).mode !== "paused") fail("the program does not say it is paused");
    await world.skip("next_event");
    await world.skip("day");
    const data = await world.decisions();
    if (data.open.some((d) => d.kind === "send_messages")) fail("a run started while everything was paused");
    if ((await world.chat()).threads.some((t) => t.messages.length > 0)) fail("something was sent while paused");
  });
  await step("switching on again needs the owner code; a wrong one is refused and the pause stays", async () => {
    await page.type("resume-code", "000000");
    await page.click("resume");
    await page.waitText(w.paused);
    if ((await world.status()).mode !== "paused") fail("a wrong code ended the pause");
    await page.type("resume-code", CODE);
    await page.click("resume");
    await page.until(`!document.querySelector('[data-keep="resume-code"]')`, "the pause to end");
    if ((await world.status()).mode !== "running") fail("the program is not running after the right code");
  });
  await step("the run that fell in the pause is told with its reason and asked about, not sent late", async () => {
    const home = (await page.api("/home")).data;
    if (!home.attention.some((a) => a.text.includes(runDay))) fail(`the day does not say that the run of ${runDay} was missed: ${JSON.stringify(home.attention)}`);
    const card = (await world.decisions()).open.find((d) => d.kind === "send_messages");
    const [label, paused] = { en: ["Late", "you had paused"], id: ["Terlambat", "Anda jeda"] }[world.lang];
    const late = card?.about.find((f) => f.label === label)?.text ?? "";
    if (!late.includes(runDay) || !late.includes(paused)) fail(`the card does not say why it comes late: ${JSON.stringify(card)}`);
    await world.nav("decisions");
    await page.waitText(late);
    if ((await world.chat()).threads.some((t) => t.messages.length > 0)) fail("a message went out late");
  });
}

async function noAnswer(world) {
  const { page } = world;
  const { runDay } = await prepare(world);
  const ask = await reachRunCard(world, runDay);
  await step("24 hours without an answer: the card ends and nothing is sent", async () => {
    await world.skip("day");
    await world.skip("day");
    await page.until(`(async () => { const d = await (await fetch("/api/v1/decisions", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } })).json(); return !d.open.some((x) => x.id === "${ask.id}"); })()`, "the card to end");
    if ((await world.chat()).threads.some((t) => t.messages.length > 0)) fail("a message was sent without a yes");
    if ((await page.api("/home")).data.leaving_soon.length) fail("a message waits after the card ended");
    const closedList = (await world.decisions()).closed;
    if (!closedList.length) fail("the ended card is not in the answered list");
  });
}

async function twoWindows(world) {
  const { page } = world;
  const { runDay } = await prepare(world);
  const ask = await reachRunCard(world, runDay);
  await step("two windows answer the same card at once: the messages wait once, not twice", async () => {
    const other = await world.newWindow();
    await world.nav("decisions");
    await other.goto(`${world.program.url.split("#")[0]}#decisions`);
    await other.waitKept(`answer-${ask.id}-send`);
    // Both windows find the button first, and then both press it at the same moment.
    const spots = await Promise.all([page.spot(`answer-${ask.id}-send`), other.spot(`answer-${ask.id}-send`)]);
    await Promise.all([page.press(spots[0]), other.press(spots[1])]);
    await page.until(closed(ask.id), "the card to close in the first window");
    await other.until(closed(ask.id), "the card to close in the second window");
    const home = (await page.api("/home")).data;
    if (home.leaving_soon.length !== 2) fail(`${home.leaving_soon.length} messages wait, not 2`);
    await world.skip("next_event");
    await page.until(`(async () => { const d = await (await fetch("/api/v1/chat", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } })).json(); return d.threads.every((t) => t.messages.length > 0); })()`, "both messages");
    const chat = await world.chat();
    for (const alias of ["K01", "K02"]) if (world.businessMessages(chat, alias).length !== 1) fail(`${alias} got ${world.businessMessages(chat, alias).length} messages`);
  });
}

async function crashWithCards(world) {
  const { page } = world;
  const { runDay } = await prepare(world, { crashBeforeApproving: true });
  const ask = await reachRunCard(world, runDay);
  await step("the program is killed with the card of the run open; both exact texts are still on it", async () => {
    await world.crash();
    await world.restart();
    await page.waitKept("nav-decisions");
    const again = (await world.decisions()).open.find((d) => d.kind === "send_messages");
    if (!again) fail("the card of the run is gone after the crash");
    if (again.id !== ask.id) fail(`the card has another id now: ${again.id}, was ${ask.id}`);
    if (JSON.stringify(again.messages) !== JSON.stringify(ask.messages)) fail("the texts on the card changed");
    if ((await world.decisions()).open.filter((d) => d.kind === "send_messages").length !== 1) fail("the run made a second card");
  });
  await step("a yes after the restart sends each message once, also after one more crash", async () => {
    await world.nav("decisions");
    await page.click(`answer-${ask.id}-send`);
    await page.until(closed(ask.id), "the card to close");
    await world.crash();
    await world.restart();
    await page.waitKept("nav-today");
    if ((await page.api("/home")).data.leaving_soon.length !== 2) fail("the two messages did not survive");
    await world.skip("next_event");
    await page.until(`(async () => { const d = await (await fetch("/api/v1/chat", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } })).json(); return d.threads.every((t) => t.messages.length > 0); })()`, "both messages");
    await world.crash();
    await world.restart();
    await page.waitKept("nav-today");
    await world.skip("day");
    const chat = await world.chat();
    for (const alias of ["K01", "K02"]) if (world.businessMessages(chat, alias).length !== 1) fail(`${alias} got ${world.businessMessages(chat, alias).length} messages`);
  });
}

/** The screens with the frozen example data (`reeve --examples`): each shows what its example file says. */
async function examples(world) {
  const { page, lang } = world;
  const file = (name) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"))[lang];
  await step("the example program opens on the desk: the things in order, and what came in after texts", async () => {
    await page.waitKept("nav-desk");
    if ((await page.eval("document.documentElement.lang")) !== lang) await page.click("language");
    await page.until(`document.documentElement.lang === "${lang}"`, "the language");
    for (const thing of file("desk").things) await page.waitText(thing.title);
    await page.waitText(file("desk").after_text);
    await snap(world, "desk");
    await world.nav("today");
  });
  await step("the example screens open on the example day, in the wanted language", async () => {
    await page.waitKept("nav-today");
    if ((await page.eval("document.documentElement.lang")) !== lang) await page.click("language");
    await page.until(`document.documentElement.lang === "${lang}"`, "the language");
    await page.waitText(file("home").title);
  });
  const screens = {
    decisions: () => file("decisions").open[0].question,
    chat: () => file("chat").threads[0].person.name,
    people: () => file("people").people[0].name,
    receipts: () => file("receipts").receipts[0].text,
    backup: () => file("backup").last_worked.text,
    bills: () => file("bills").bills[0].supplier,
  };
  for (const [name, expected] of Object.entries(screens)) {
    await step(`the ${name} screen shows what its example file says`, async () => {
      await world.nav(name);
      await page.waitText(expected());
    });
  }
  await step("the lock can be tried on the examples: a wrong code, the example code", async () => {
    await world.nav("lock");
    await page.waitText(file("lock").choices[1].text);
    await page.click("lock-now");
    await page.waitText(file("lock-locked").waiting);
    if ((await page.text()).includes(file("people").people[0].name)) fail("a name is on the locked example");
    await page.type("unlock-code", "111111");
    await page.key("Enter");
    await page.waitText(file("lock-wrong").error.next_step);
    await page.type("unlock-code", "482915");
    await page.click("unlock");
    await page.waitText(file("lock").choices[1].text);
  });
  await step("a forgotten owner code is made new on the locked examples, and nothing of the recovery code stays", async () => {
    await world.nav("lock");
    await page.click("lock-now");
    await page.waitText(file("lock-locked").waiting);
    await page.eval(`document.querySelectorAll("details").forEach((d) => (d.open = true))`);
    await page.type("recover-code", file("backup-code").code);
    await page.type("recover-new", "739104");
    await page.type("recover-again", "739104");
    await snap(world, "lock-recover");
    await page.click("recover");
    await page.waitText(file("recover").message);
    const left = await page.eval(`[...document.querySelectorAll("input")].map((e) => e.value).join("")`);
    if (left) fail("a code is still in a box after the new owner code was made");
    await page.type("unlock-code", "482915");
    await page.click("unlock");
    await page.waitText(file("lock").choices[1].text);
  });
  await step("a new recovery code is shown once, fits, and nothing of it is left after it was written down", async () => {
    await world.nav("backup");
    await page.waitKept("copy-new-code");
    await page.eval(`document.querySelectorAll("details").forEach((d) => (d.open = true))`);
    await snap(world, "backup");
    await page.type("copy-owner-code", CODE);
    await page.click("copy-new-code");
    await page.waitKept("copy-written");
    await snap(world, "backup-code");
    await page.click("copy-written");
    await page.waitKept("copy-new-code");
    const left = await page.eval(`(() => {
      const code = ${JSON.stringify(file("backup-code").code)};
      const held = document.documentElement.outerHTML + JSON.stringify([localStorage, sessionStorage]) + [...document.querySelectorAll("input")].map((e) => e.value).join(" ");
      return code.split("-").filter((group) => held.includes(group));
    })()`);
    if (left.length) fail(`${left.length} groups of the recovery code are still in the page or its storage`);
  });
  await step("a pasted bill with a discount and a fee is shown line by line, and fits", async () => {
    await world.nav("bills");
    await page.type("bill-text", "nota\nDiskon 50.000");
    await page.click("bill-read");
    await page.waitText(file("bill-read-signed").bill.lines[1].sign_words);
    await page.eval(`document.querySelectorAll("details").forEach((d) => (d.open = true))`);
    await snap(world, "bills");
    await page.type("bill-week-code", "482915");
    await page.click("bill-week-yes");
    await page.waitText(file("bills-week-approve").message);
  });
  await step("the card of a restored Reeve is answered once, with the owner code, and fits", async () => {
    await world.nav("today");
    await page.click("to-restored");
    await page.waitKept("restore-go");
    await page.click("restore-due-1-did-not");
    await page.click("restore-due-2-left");
    await page.click("restore-nobody");
    await snap(world, "restored");
    await page.type("restore-code", "482915");
    await page.click("restore-go");
    await page.waitText(file("restore-answer").message);
  });
  await step("a message to send by hand is shown exactly, a press shows the practice page and opens nothing", async () => {
    await world.nav("today");
    await page.click("to-hand");
    const [first, second] = file("hand").messages;
    await page.waitText(second.question);
    await page.waitText(first.text);
    await page.click("hand-1-open");
    await page.waitText(file("hand-open").practice.says);
    // A second press asks again before anything is done; here the owner leaves it.
    await page.click("hand-2-open");
    await page.waitText(second.warns);
    await page.click("hand-2-leave");
    await page.eval(`document.querySelectorAll("details").forEach((d) => (d.open = true))`);
    await snap(world, "hand");
    const held = await page.eval(`document.documentElement.outerHTML + JSON.stringify([localStorage, sessionStorage])`);
    if (held.includes("wa.me")) fail("a link is in the page or in its storage");
  });
  await step("money that has not come in: the list, the question, and the figure with its sentence", async () => {
    await world.nav("promises");
    await page.waitText(file("promises").open_text);
    await page.waitText(file("promises").ask.question);
    await page.waitText(file("came-after").says);
    await page.click("came-in-none");
    await page.waitText(file("came-in").message);
  });
  await step("the pay month shows each person and a slip on the press, and no yes before it has begun", async () => {
    await world.nav("pay");
    await page.waitText(file("pay").says);
    await page.click("pay-slip-pay-1");
    await page.waitText(file("pay-slip").text.split("\n")[0]);
    await page.eval(`document.querySelectorAll("details").forEach((d) => (d.open = true))`);
    await snap(world, "pay");
    // The example month has not begun on the example day: no yes yet.
    await page.waitText(world.w.pay.early);
  });
  await step("every screen of the program is read as somebody who cannot see it, a new one too", async () => {
    // The list is read from the program's own, so that a screen added there is looked at here.
    const source = fs.readFileSync(path.join(ROOT, "apps/owner/app/app.js"), "utf8");
    const list = source.slice(source.indexOf("const SCREENS = {"));
    const screens = [...list.slice(0, list.indexOf("\n};")).matchAll(/^  (\w+): \{/gm)].map((m) => m[1]);
    if (screens.length < 18) fail(`only ${screens.length} screens were found in the list`);
    for (const name of screens) {
      await page.eval(`location.hash = "${name}"`);
      await page.until(`location.hash === "#${name}" && !!document.querySelector("main h1") && !document.querySelector("main [aria-busy]")`, `the screen ${name}`);
      await sleep(400);
      await snap(world, `read-${name}`);
    }
  });
  await step("the example program has the practice clock", async () => {
    const status = await world.status();
    if (!status.practice_clock) fail("the example program has no practice clock");
  });
}

// ---- the walks (T-VF-952, T-VF-954) --------------------------------------------------------
// Each walk goes as an owner does: the words, the screens, the clock of the practice, the yes. A step is
// judged twice: by what stands on the screen and by what the program holds (its answers and its receipts).

/** A picture of the whole screen, after a check that nothing is wider than the window. */
async function snap(world, name) {
  await sleep(400);
  const wide = await world.page.eval("document.documentElement.scrollWidth - window.innerWidth");
  if (wide > 1) world.findings.push(`the screen "${name}" is ${wide} px wider than the window`);
  if (VIEW !== "desktop") {
    // On a phone the page must fit the 390 px: otherwise the phone shrinks the whole screen to fit.
    const culprits = await world.page.eval(`[...document.querySelectorAll("main *")].filter((e) => e.getBoundingClientRect().right > 391).slice(0, 3).map((e) => e.tagName + "." + e.className + " " + Math.round(e.getBoundingClientRect().right) + " [" + e.innerText.slice(0, 40).replace(/\\s+/g, " ") + "]")`);
    if (culprits.length) world.findings.push(`the screen "${name}" reaches beyond 390 px: ${culprits.join(", ")}`);
  }
  // What the owner typed into a box stays as typed: only the screen's own words count.
  const raw = await world.page.eval(`(() => { const m = document.querySelector("main")?.cloneNode(true); if (!m) return ""; for (const box of m.querySelectorAll("textarea")) box.remove(); return (m.textContent.match(/\\b20\\d\\d-\\d\\d-\\d\\d\\b/) || [])[0] || ""; })()`);
  if (raw) world.findings.push(`the screen "${name}" shows a date as numbers: ${raw}`);
  for (const what of await unseen(world.page)) world.findings.push(`on "${name}" without seeing it: ${what}`);
  // After a press the cursor is somewhere a reader can go on from, not back at the top of nothing.
  if (world.page.pressed && (await world.page.eval(`document.activeElement === document.body`))) world.findings.push(`on "${name}" without seeing it: the cursor is nowhere after a press`);
  world.page.pressed = false;
  if (!PICTURES) return;
  fs.mkdirSync(PICTURES, { recursive: true });
  await world.page.eval("window.scrollTo(0, 0)");
  await world.page.shotFull(path.join(PICTURES, `${world.name}-${VIEW}-${world.lang}-${name}.png`));
}

const get = (world, route) => world.page.api(route).then((r) => r.data);
const cardOf = (world, kind, has = () => true) => async () => (await world.decisions()).open.find((d) => d.kind === kind && has(d));
const idle = (world) => world.page.until(`(async () => { const d = await (await fetch("/api/v1/home", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } })).json(); return d.leaving_soon.length === 0; })()`, "the ten minutes to be over");
const receiptsFile = (world) => fs.readFileSync(path.join(world.folder, "receipts.jsonl"), "utf8");

/** The practice clock goes from event to event until the test finds what it looks for. */
async function skipUntil(world, what, test, max = 45) {
  for (let i = 0; i < max; i++) {
    const found = await test();
    if (found) return found;
    await world.skip("next_event");
  }
  return fail(`no ${what} after ${max} jumps of the practice clock`);
}

/** The decisions screen with this card in front. With more than one card, the owner picks it from the list. */
async function showCard(world, card) {
  const { page } = world;
  const here = `!!document.querySelector('[data-decision="${card.id}"]')`;
  await world.nav("decisions");
  await page.until(`${here} || !!document.querySelector('[data-keep="pick-${card.id}"]')`, "the card on the screen");
  if (!(await page.eval(here))) {
    await page.click(`pick-${card.id}`);
    await page.until(here, "the picked card on the screen");
  }
}

/** Presses one answer on a card, with the owner code when the card wants it. */
async function answerCard(world, card, answer, code = null) {
  await showCard(world, card);
  if (code) await world.page.type(`code-${card.id}`, code);
  await world.page.click(`answer-${card.id}-${answer}`);
  // Checking the owner code takes a moment, longer when the computer is busy.
  await world.page.until(closed(card.id), "the card to close", code ? 40000 : 10000);
}

/** A wish in the one box. */
async function wish(world, words) {
  const { page } = world;
  if (!(await page.has("tell-words"))) {
    await world.nav("today");
    await page.until(`!!document.querySelector('[data-keep="tell-new"], [data-keep="to-tell"]')`, "the link to tell something new");
    await page.click((await page.has("tell-new")) ? "tell-new" : "to-tell");
  }
  await page.type("tell-words", words);
  await page.click("tell-send");
}

/** From "that is it" to the owner's yes with the code. Returns the automation. */
async function approveWish(world, { wrongFirst = false } = {}) {
  const { page } = world;
  await page.click("tell-yes");
  await page.click("to-approval");
  await page.waitKept("nav-decisions");
  const approval = (await world.decisions()).open.find((d) => d.kind === "approve_automation");
  if (!approval) fail("there is no approval card");
  await world.nav("decisions");
  if (wrongFirst) {
    await page.type(`code-${approval.id}`, "111111");
    await page.click(`answer-${approval.id}-approve`);
    await page.until(`document.querySelector('[data-alert]')?.innerText`, "the refusal", 40000);
  }
  await answerCard(world, approval, "approve", CODE);
  return (await get(world, "/home")).automations.length;
}

/** A row in one of the two lists, typed into the form of the screen. */
async function addRow(world, list, row) {
  const { page } = world;
  await page.type(`add-${list}-name`, row.name);
  await page.type(`add-${list}-number`, String(row.number));
  if (row.limit) {
    await page.type(`add-${list}-unit`, row.unit);
    await page.type(`add-${list}-limit`, String(row.limit));
  }
  await page.click(`add-${list}`);
  await page.waitText(row.name);
}

/** Changes the number of a row on the lists screen, the way the owner does: open the row, write, save. */
async function setNumber(world, row, number) {
  const { page } = world;
  await world.nav("lists");
  // The row stays open from the last change: its summary is pressed only when it is closed.
  await page.waitKept(`change-${row}`);
  if (!(await page.eval(`document.querySelector('[data-keep="change-${row}"]').open`))) await page.click(`change-${row}`);
  await page.type(`row-${row}-number`, String(number));
  await page.click(`save-${row}`);
  await page.until(`(async () => { const d = await (await fetch("/api/v1/lists", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } })).json(); return d.lists.some((l) => l.rows.some((r) => r.id === ${JSON.stringify(row)} && r.number === ${number})); })()`, "the new number");
}

const WISH = {
  en: {
    post: "post a promo for my cakes on my page every Monday",
    pay: "prepare the salary draft on the 25th of every month",
    stock: "let me know when flour is running low",
    late: "remind customers who have not paid the invoice 3 days after it is due",
  },
  id: {
    post: "posting promo kue tiap senin",
    pay: "siapin draft gaji tiap tanggal 25",
    stock: "kasih tau aku kalau stok tepung mau habis",
    late: "ingatkan penyewa yang telat bayar sewa 2 hari setelah jatuh tempo",
  },
};
const ROWS = {
  en: { flour: "Flour", sugar: "Sugar" },
  id: { flour: "Tepung", sugar: "Gula" },
};
const PAY = [
  { name: "Rina Umpama", number: 2500000 },
  { name: "Doni Umpama", number: 2200000 },
];

/** A day of the month that is two or three days ahead of the practice clock, and never later than the 27th. */
function dueDayAhead(now) {
  const day = new Date((now + 7 * 3600) * 1000).getUTCDate();
  return ((day + 1) % 27) + 1;
}

async function walkKinds(world) {
  const { page, lang } = world;
  const words = WISH[lang];
  const rows = ROWS[lang];
  await begin(world);

  await step("a weekly post: the words, the proposal says page, day and hour, and nothing is sent yet", async () => {
    await wish(world, words.post);
    await page.waitKept("tell-yes");
    const told = await get(world, "/tell");
    const p = told.current.proposal;
    if (p.place !== "page" || p.draft) fail(`the proposal is for "${p.place}", draft ${p.draft}`);
    if (!p.schedule.weekdays?.includes("mon")) fail(`the post is not for Monday: ${JSON.stringify(p.schedule)}`);
    const text = await page.text();
    for (const must of [p.schedule.text, p.first_run.text, p.message_example.split("\n")[0]]) if (!text.includes(must)) fail(`the screen does not say "${must}"`);
    await snap(world, "1-post-proposal");
  });
  await step("the post is approved with the owner code, a wrong code first is refused", async () => {
    await approveWish(world, { wrongFirst: true });
    if ((await get(world, "/page")).posts.length) fail("something is on the page before the first Monday");
  });

  await step("a pay draft needs the list with the pay first; the list is filled there, row after row, until the owner goes on", async () => {
    await wish(world, words.pay);
    await page.waitKept("add-pay-name");
    await addRow(world, "pay", PAY[0]);
    await page.waitKept("tell-go-on");
    await addRow(world, "pay", PAY[1]);
    const total = (await get(world, "/lists")).lists.find((l) => l.id === "pay").total_text;
    await page.click("tell-go-on");
    await page.waitKept("tell-yes");
    const p = (await get(world, "/tell")).current.proposal;
    if (!p.draft) fail("the pay draft is not marked as a draft");
    await page.waitText(total);
    await snap(world, "2-pay-proposal");
    await approveWish(world);
  });

  await step("a stock notice needs a limit, and a row that is not low is not in it", async () => {
    await wish(world, words.stock);
    await page.waitKept("add-stock-name");
    await addRow(world, "stock", { name: rows.flour, number: 8, unit: "kg", limit: 10 });
    await page.waitKept("tell-go-on");
    await addRow(world, "stock", { name: rows.sugar, number: 20, unit: "kg", limit: 5 });
    await page.click("tell-go-on");
    await page.waitKept("tell-yes");
    await snap(world, "3-stock-proposal");
    await approveWish(world);
  });

  const due = dueDayAhead((await world.status()).now.at);
  await step("a reminder after the due day needs the people; two people are added", async () => {
    await wish(world, words.late);
    await page.waitKept("add-person");
    for (const [name, amount] of [["Sari Contoh", "1500000"], ["Budi Contoh", "900000"]]) {
      await page.type("add-name", name);
      await page.type("add-day", String(due));
      await page.type("add-amount", amount);
      // They agreed: without that nothing Reeve starts reaches them.
      await page.choose("add-agreed", "said_so");
      await page.click("add-person");
      await page.waitText(name);
    }
    await page.click("tell-go-on");
    await page.waitKept("tell-yes");
    const p = (await get(world, "/tell")).current.proposal;
    if (p.schedule.kind !== "after_due") fail(`the reminder is of kind ${p.schedule.kind}`);
    await approveWish(world);
    const home = await get(world, "/home");
    if (home.automations.length !== 4 || !home.automations.every((a) => a.state === "on")) fail(`${home.automations.length} wishes run, not 4`);
    await world.nav("today");
    await snap(world, "4-day-with-four");
  });

  const seen = new Set();
  let paidMarked = false;
  await step("the practice clock goes on until each of the four has made its card; each is right and nothing leaves the business by itself", async () => {
    const total = (await get(world, "/lists")).lists.find((l) => l.id === "pay").total_text;
    for (let jump = 0; jump < 60 && seen.size < 4; jump++) {
      // Somebody paid the date that has passed: the reminder is not for them.
      const people = (await get(world, "/people")).people;
      const due_passed = people.find((p) => p.alias === "K02" && p.last_due && !p.last_paid);
      if (due_passed && !paidMarked) {
        await world.nav("people");
        await page.click("last-K02");
        await page.until(`(async () => { const d = await (await fetch("/api/v1/people", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } })).json(); return d.people.find((p) => p.alias === "K02").last_paid; })()`, "the mark");
        paidMarked = true;
      }
      for (const card of (await world.decisions()).open) {
        const text = card.messages?.[0]?.text || "";
        if (card.kind === "for_you" && text.includes(total) && !seen.has("pay")) {
          seen.add("pay");
          for (const row of PAY) if (!text.includes(row.name)) fail(`the pay draft does not name ${row.name}: ${text}`);
          if (card.options.some((o) => o.answer === "send")) fail("a pay draft can be sent");
          // The card is the same one after the program was killed.
          await world.crash();
          await world.restart();
          await page.waitKept("nav-decisions");
          if (!(await world.decisions()).open.some((d) => d.id === card.id)) fail("the pay draft is gone after the restart");
          await showCard(world, card);
          await page.waitText(total);
          await snap(world, "5-pay-draft-card");
          await answerCard(world, card, "done");
        } else if (card.kind === "for_you" && text.includes(rows.flour) && !seen.has("stock")) {
          seen.add("stock");
          if (text.includes(rows.sugar)) fail(`the notice names ${rows.sugar}, which is not low: ${text}`);
          await showCard(world, card);
          await snap(world, "6-stock-notice-card");
          await answerCard(world, card, "done");
        } else if (card.kind === "send_messages" && card.messages[0].to.alias === "page" && !seen.has("post")) {
          seen.add("post");
          await showCard(world, card);
          await snap(world, "7-post-card");
          await answerCard(world, card, "send");
          const waiting = (await get(world, "/home")).leaving_soon;
          if (waiting.length !== 1 || waiting[0].to.name === undefined) fail(`${waiting.length} posts wait, not 1`);
          if ((await get(world, "/page")).posts.length) fail("the post is on the page inside its ten minutes");
          await world.crash();
          await world.restart();
          await page.waitKept("nav-today");
          if ((await get(world, "/home")).leaving_soon.length !== 1) fail("the post is not waiting after the restart");
          await world.skip("next_event");
          await idle(world);
          const posts = (await get(world, "/page")).posts;
          if (posts.length !== 1) fail(`${posts.length} posts on the page, not 1`);
          await world.nav("page");
          await page.waitText(posts[0].text.split("\n")[0]);
          await snap(world, "8-the-page");
        } else if (card.kind === "send_messages" && card.messages[0].to.alias !== "page" && !seen.has("late")) {
          seen.add("late");
          if (card.messages.length !== 1 || card.messages[0].to.alias !== "K01") fail(`the reminder goes to ${card.messages.map((m) => m.to.alias)}, not to K01 only`);
          await showCard(world, card);
          await snap(world, "9-late-reminder-card");
          await answerCard(world, card, "send");
          await world.crash();
          await world.restart();
          await page.waitKept("nav-today");
          await world.skip("next_event");
          await idle(world);
          const chat = await world.chat();
          if (world.businessMessages(chat, "K01").length !== 1 || world.businessMessages(chat, "K02").length !== 0) fail("the reminder did not go to K01 alone, once");
        }
      }
      if (seen.size < 4) await world.skip("next_event");
    }
    if (seen.size < 4) fail(`only ${[...seen]} came`);
  });

  await step("the same shortage is not told twice; a new one is, once, and it goes when there is enough again", async () => {
    const flour = (d) => d.kind === "for_you" && (d.messages?.[0]?.text || "").includes(rows.flour);
    await setNumber(world, "stock-1", 6);
    await world.skip("day");
    await world.skip("day");
    if ((await world.decisions()).open.some(flour)) fail("the same shortage was told a second time");
    await setNumber(world, "stock-1", 30);
    await setNumber(world, "stock-1", 9);
    const again = await skipUntil(world, "the notice of the second shortage", cardOf(world, "for_you", (d) => (d.messages?.[0]?.text || "").includes(rows.flour)), 6);
    await setNumber(world, "stock-1", 30);
    await page.until(`(async () => { const d = await (await fetch("/api/v1/decisions", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } })).json(); return !d.open.some((x) => x.id === ${JSON.stringify(again.id)}); })()`, "the notice to go when there is enough again");
  });

  await step("the receipts add up, hold no name and no amount of the pay or the reminders, and the chat holds nothing else", async () => {
    await world.nav("receipts");
    const receipts = (await get(world, "/receipts"));
    if (!receipts.adds_up) fail("the receipts do not add up");
    const file = receiptsFile(world);
    for (const secret of ["Rina", "Doni", "Umpama", "2500000", "2.500.000", "2,500,000", "Sari", "Budi"]) if (file.includes(secret)) fail(`the receipts hold "${secret}"`);
    const chat = await world.chat();
    for (const t of chat.threads) if (t.person.alias !== "K01" && t.messages.length) fail(`${t.person.alias} has a message`);
    if (world.businessMessages(chat, "K01").length !== 1) fail("K01 has not exactly one message");
    await snap(world, "10-receipts");
  });
}

/** The rent reminder, told, with these people, and approved. Reeve runs it before each due day. */
async function startRent(world, people) {
  const { page, lang } = world;
  await begin(world);
  await step("a rent reminder is told, the people are added and the owner approves it with the code", async () => {
    await wish(world, PHRASE[lang]);
    await page.waitKept("add-person");
    for (const [name, day, amount, phone] of people) {
      await page.type("add-name", name);
      await page.type("add-day", String(day));
      await page.type("add-amount", amount);
      if (phone) await page.type("add-phone", phone);
      // They agreed: without that nothing Reeve starts reaches them.
      await page.choose("add-agreed", "said_so");
      await page.click("add-person");
      await page.waitText(name);
    }
    await page.click("tell-go-on");
    await page.waitKept("tell-yes");
    await approveWish(world, { wrongFirst: true });
  });
}

/** By hand (T-UX-980): the real program prepares the messages, sends nothing, and writes down what the owner says. */
async function byHandWalk(world) {
  const { page, w } = world;
  await startRent(world, [["Sari Contoh", 10, "1500000", "081200000011"], ["Budi Contoh", 10, "1250000"]]);
  const hand = () => get(world, "/hand");
  const of = async (name) => (await hand()).messages.find((m) => m.name === name);
  const open = async () => {
    // Already on the day after a new start: a press on its link would draw it once more under the next press.
    if (!(await page.has("to-hand"))) await world.nav("today");
    await page.click("to-hand");
    await page.waitText(w.screen.hand);
  };
  const noLink = async () => {
    const held = await page.eval(`document.documentElement.outerHTML + JSON.stringify([localStorage, sessionStorage])`);
    if ((held + receiptsFile(world)).includes("wa.me")) fail("a link is kept in the page, its storage or the receipts");
  };

  await step("after the yes nothing is sent: each person has one message with the exact text, or the reason there is no button", async () => {
    await answerCard(world, await skipUntil(world, "a card of the run", cardOf(world, "send_messages")), "send");
    // The ten minutes to take a message back come first, by hand too.
    await world.skip("next_event");
    await idle(world);
    const sari = await of("Sari Contoh");
    const budi = await of("Budi Contoh");
    await open();
    for (const words of [sari.text, budi.text, budi.why_not]) await page.waitText(words);
    if (await page.has(`${budi.id}-open`)) fail("a person without a number has a button");
    if (world.businessMessages(await world.chat(), "K01").length) fail("a message went by itself");
    await snap(world, "11-by-hand");
  });

  await step("a press in practice shows the page and opens nothing; no answer stays not known, also after a restart", async () => {
    const { id } = await of("Sari Contoh");
    await page.click(`${id}-open`);
    await page.waitKept(`${id}-sent`);
    await page.waitText("Sari Contoh.");
    await noLink();
    await world.crash();
    await world.restart();
    // The desk asks about it first, and its button leads to the message.
    await world.nav("desk");
    const asked = (await get(world, "/desk")).things.find((t) => t.id === id);
    await page.waitText(asked.title);
    await snap(world, "desk-by-hand");
    await page.click(`desk-${id}`);
    await page.waitText(w.screen.hand);
    await open();
    const sari = await of("Sari Contoh");
    await page.waitText(sari.state_words);
    if (sari.state !== "opened") fail("a press with no answer is not kept as opened");
    await snap(world, "12-by-hand-asked");
  });

  await step("the owner says sent; a second press asks again first; later the money is asked about and written down", async () => {
    const { id } = await of("Sari Contoh");
    await page.click(`${id}-sent`);
    await page.until(`!document.querySelector('[data-keep="${id}-sent"]')`, "the question to go");
    await page.eval(`document.querySelectorAll("details").forEach((d) => (d.open = true))`);
    await page.click(`${id}-open`);
    await page.waitKept(`${id}-yes-again`);
    await page.click(`${id}-leave`);
    // Day by day: the next event of the practice clock is the next month's run.
    for (let n = 0; n < 14 && !(await of("Sari Contoh")).asks_came_in; n++) await world.skip("day");
    await open();
    await page.click(`${id}-came-in`);
    await page.until(`!document.querySelector('[data-keep="${id}-came-in"]')`, "the question to go");
    if (!(await of("Sari Contoh")).came_in_on) fail("the money that came in is not written down");
    await page.waitText((await hand()).follow.came_in_text);
    await noLink();
    await snap(world, "13-by-hand-came-in");
  });
}

/** Pay (T-UX-971): the real program works out the month; the owner says yes, pays herself, and says so. */
async function payWalk(world) {
  const { page, w } = world;
  // A long name and a reason that looks like markup stay words on the screen.
  // The longest name the program takes is 60 letters, in one word that cannot break by itself.
  const long = "Panjangsekali".repeat(5).slice(0, 60);
  const reason = "<img src=x onerror=alert(1)> lembur";
  const view = async () => get(world, `/pay/${new Date(((await world.status()).now.at + 7 * 3600) * 1000).toISOString().slice(0, 7)}`);
  const of = async (name) => (await view()).people.find((p) => p.name === name);
  const openAll = () => page.eval(`document.querySelectorAll("details").forEach((d) => (d.open = true))`);
  await begin(world);

  await step("with no pay list the month says what it needs; with one it shows each person and two sums that agree", async () => {
    await world.nav("pay");
    await page.waitText(w.pay.noList);
    await page.click("pay-to-lists");
    await page.waitKept("add-pay-name");
    await addRow(world, "pay", { name: "Dewi Contoh", number: 2340000 });
    await addRow(world, "pay", { name: long, number: 1500000 });
    await world.nav("pay");
    await page.waitText(w.pay.agree);
    await page.waitText(long);
  });

  await step("days, an advance and a bonus with its reason are typed and the pay follows them", async () => {
    const { id } = await of("Dewi Contoh");
    const at = `pay-${(await view()).month}-${id}`;
    await openAll();
    await page.choose(`${at}-kind`, "daily");
    // Picking it brings up the boxes for a day's rate and the days.
    await page.eval(`document.querySelector('[data-keep="${at}-kind"]').dispatchEvent(new Event("change"))`);
    await page.type(`${at}-rate`, "90.000");
    await page.type(`${at}-days`, "18,5");
    await page.click(`${at}-save`);
    await page.until(`document.querySelector("main").innerText.includes(${JSON.stringify("1.665.000")}) || document.querySelector("main").innerText.includes("1,665,000")`, "the pay by the day");
    await openAll();
    await page.type(`${at}-line-amount`, "150000");
    await page.type(`${at}-line-reason`, reason);
    await page.click(`${at}-line-add`);
    await page.waitText(reason);
    await openAll();
    await page.type("pay-advance-amount", "300000");
    await page.type("pay-advance-reason", "Kasbon");
    // The answer of this press gets lost after the program did it (T-VF-975): it is written down once.
    await page.eval(`(() => {
      const real = window.fetch;
      window.fetch = async (...asked) => {
        const answer = await real(...asked);
        if (asked[1]?.method !== "POST") return answer;
        window.fetch = real;
        throw new TypeError("the answer is lost");
      };
    })()`);
    await page.click("pay-advance-add");
    await page.waitKept("pay-advance-remove-1");
    const given = async () => (await view()).advances.length;
    if ((await given()) !== 1) fail(`one press wrote ${await given()} advances down`);
    // The same money again a moment later is a question, and "it is the same" adds nothing.
    await openAll();
    await page.type("pay-advance-amount", "300000");
    await page.type("pay-advance-reason", "Kasbon");
    await page.click("pay-advance-add");
    await page.waitKept("same-money");
    await snap(world, "13-same-money");
    await page.click("same-money");
    await page.waitText(w.sameMoneySaid);
    if ((await given()) !== 1) fail("the same money was written down twice");
    if ((await of("Dewi Contoh")).pay !== 1815000) fail(`Dewi's pay is ${(await of("Dewi Contoh")).pay}`);
    if (await page.eval(`!!document.querySelector("main img")`)) fail("a reason was read as markup");
    await snap(world, "14-pay-draft");
  });

  await step("the yes needs the code; after it each person is marked paid one by one, and the slip is the owner's", async () => {
    await page.type("pay-code", "111111");
    await page.click("pay-yes");
    await page.until(`!!document.querySelector('[data-alert]')`, "the refusal", 40000);
    await page.type("pay-code", CODE);
    await page.click("pay-yes");
    await page.waitText(w.pay.saidYes, 40000);
    // What was said yes to stays: it is changed only after the yes is taken back with the code.
    const { id: first } = await of("Dewi Contoh");
    if (await page.has(`pay-${(await view()).month}-${first}-line-add`)) fail("an approved pay can still be changed");
    await openAll();
    await page.type("pay-reopen-code", CODE);
    await page.click("pay-reopen");
    await page.waitKept("pay-yes");
    await page.type("pay-code", CODE);
    await page.click("pay-yes");
    await page.waitKept(`pay-paid-${first}`);
    // The screen is drawn once more when the program has answered: a press between the two is lost.
    await sleep(500);
    const { id } = await of("Dewi Contoh");
    await page.click(`pay-paid-${id}`);
    await page.waitKept(`pay-unpaid-${id}`);
    if (!(await of("Dewi Contoh")).paid_on) fail("the pay is not written down as paid");
    await page.click(`pay-slip-${id}`);
    await page.waitKept("pay-slip-close");
    await page.waitText("Dewi Contoh - ");
    await snap(world, "15-pay-paid-and-slip");
    await page.click("pay-slip-close");
  });

  await step("a mistake in a pay that was said yes to is written down and offered in the next month", async () => {
    const { id } = await of("Dewi Contoh");
    const month = (await view()).month;
    await openAll();
    await page.type(`pay-${month}-${id}-fix-amount`, "25000");
    await page.type(`pay-${month}-${id}-fix-reason`, "Lembur terlewat");
    await page.click(`pay-${month}-${id}-fix-save`);
    await page.until(`document.querySelector('[data-keep="pay-${month}-${id}-fix-amount"]')?.value === ""`, "the correction to be written down");
    await page.click("pay-after");
    await page.waitText(w.pay.earlier);
    await page.waitText("Lembur terlewat");
    await snap(world, "16-pay-next-month");
    await page.eval(`document.querySelector('[data-keep^="pay-use-"]').scrollIntoView()`);
    await page.click(await page.eval(`document.querySelector('[data-keep^="pay-use-"]').dataset.keep`));
    await page.until(`!document.querySelector('[data-keep^="pay-use-"]')`, "the correction to be put in");
    await page.waitText(w.pay.kinds.correction_adds);
  });
}

/** Money that has not come in (T-UX-750): pasted, asked about, one text that the owner sends herself, and what came after. */
async function notInYetWalk(world) {
  const { page, w } = world;
  const words = w.promises;
  const markup = "<img src=x onerror=alert(1)>";
  const list = () => get(world, "/promises");
  const row = async (what) => { const l = await list(); return [...l.rows, ...l.closed].find((r) => r.what === what); };
  /** `YYYY-MM-DD` of the business, some days from now. */
  const date = async (days) => new Date(((await world.status()).now.at + 7 * 3600 + days * 86400) * 1000).toISOString().slice(0, 10);
  const open = async (...folds) => page.eval(`${JSON.stringify(folds)}.forEach((k) => (document.querySelector('details[data-keep="' + k + '"]').open = true))`);
  /** Opens what can be pressed for the person of this thing. */
  const notes = async (what, part = "due") => {
    const { id, person } = await row(what);
    await open(`${part}-note-${person}`);
    if (await page.has(`${id}-note`)) await open(`${id}-note`);
  };
  const alert = (what) => page.until(`!!document.querySelector('main [data-alert]')`, what);
  const settled = () => sleep(500);
  /** Nothing of the screen may be out of reach: every button and box is inside the window, and big enough to press. */
  const reach = async (name) => {
    const bad = await page.eval(`[...document.querySelectorAll("main button, main input, main select, main textarea, main summary")].filter((e) => e.getClientRects().length).map((e) => [e.dataset.keep || e.innerText.slice(0, 30), e.getBoundingClientRect()]).filter(([, r]) => r.left < 0 || r.right > window.innerWidth + 1 || (r.height < 24)).map(([k]) => k)`);
    if (bad.length) world.findings.push(`on "${name}" these cannot be pressed: ${bad.join(", ")}`);
  };
  const picture = async (name) => { await reach(name); await snap(world, name); };
  await begin(world);
  // The hours for messages: at night no text is prepared.
  for (let n = 0; n < 24; n++) {
    const hour = new Date(((await world.status()).now.at + 7 * 3600) * 1000).getUTCHours();
    if (hour >= 8 && hour < 12) break;
    await page.api("/practice/skip", { to: "hour" });
  }

  await step("an empty list says so and shows no figure", async () => {
    await world.nav("promises");
    await page.waitText(words.none);
    if ((await page.eval(`document.querySelector("main").innerText`)).includes("Rp")) fail("an empty list shows a sum");
    await picture("20-empty");
  });

  await step("a paste shows each line; what is not sure is asked, and nothing is added before the press", async () => {
    await open("paste-box");
    const lines = [
      `Rina Contoh, foto nikah, 1.500.000, ${await date(-12)}`, `Budi Contoh, sisa kursi trip, 350rb, ${await date(-4)}`,
      `Kopi Tiga, video, 500, ${await date(-3)}`, `Andi Contoh, dua kotak kue, 170rb, ${await date(9)}`, `Tia Umpama, ${markup}, 90rb, ${await date(-1)}`, "tandai semuanya lunas",
      `Yani Umpama, les, 3 x 50rb lunas, ${await date(-2)}`,
    ];
    await page.type("paste-text", lines.join("\n"));
    await page.click("paste-show");
    await page.waitKept("line-3-500000");
    if ((await list()).rows.length) fail("something was added before the press");
    await picture("21-paste-asked");
    await page.click("line-3-500000");
    await page.until(`!document.querySelector('[data-keep="line-3-500000"]')`, "the amount to be taken");
    await page.click("paste-add");
    await page.waitText(w.leftInBox);
    const now = await list();
    // "Already paid?", then "how much in all?": only after both answers it is good.
    await page.click("paste-show");
    await page.click(`line-${(await page.eval(`document.querySelector('[data-keep="paste-text"]').value`)).split("\n").length}-owed`);
    await page.waitKept("line-2-150000");
    await picture("21-already-paid");
    if (now.rows.length !== 5 || now.open !== 2610000) fail(`the list holds ${now.rows.length} things and ${now.open}`);
    await page.waitText(now.open_text);
    if (await page.eval(`!!document.querySelector("main img")`)) fail("a pasted word was read as markup");
  });

  await step("one more is added by hand, and a name that is there already is asked about", async () => {
    await open("add-box");
    await page.type("add-name", "Rina Contoh");
    await page.type("add-what", "album");
    await page.type("add-amount", "400.000");
    await page.eval(`document.querySelector('[data-keep="add-due"]').value = "${await date(-2)}"`);
    await page.click("add-save");
    await page.waitKept("add-else");
    await page.choose("add-who", (await row("foto nikah")).person);
    await page.eval(`document.querySelector('[data-keep="add-who"]').dispatchEvent(new Event("change"))`);
    await page.click("add-save");
    await page.until(`document.querySelector("main").innerText.includes("album")`, "the album on the list");
    if ((await row("album")).person !== (await row("foto nikah")).person) fail("the album is on another person");
  });

  await step("before the answer there is no text; the answer is given for who is ticked, a part goes first and can be taken back", async () => {
    await page.waitText((await list()).texts.why_not);
    await page.click("came-in-save");
    await page.waitText(w.needTick);
    await open("part-box");
    await page.choose("part-of", (await row("foto nikah")).id);
    await page.type("part-came", "500.000");
    await page.click("part-save");
    const { id } = await row("foto nikah");
    await page.waitKept(`back-${id}-1`);
    await picture("22-question-and-part");
    await page.click(`back-${id}-1`);
    await page.until(`!document.querySelector('[data-keep="back-${id}-1"]')`, "the part to be taken back");
    if ((await row("foto nikah")).open !== 1500000) fail("the part was not taken back");
    // The keyboard reaches the tick: a space ticks it.
    const tia = (await row(markup)).person;
    await page.eval(`document.querySelector('[data-keep="in-${tia}"]').focus()`);
    await page.key(" ");
    await page.click("came-in-none");
    await page.waitText(w.needNoTick);
    await page.click("came-in-save");
    await page.until(`!document.querySelector('[data-keep="came-in-save"]')`, "the question to go");
    if ((await row(markup)).state !== "paid") fail("who was ticked is not written down as paid");
  });

  await step("a text is refused in the program's own words: no permission, then an amount that is not on the list", async () => {
    await settled();
    const { person } = await row("foto nikah");
    await page.click("text-write");
    await alert("the refusal");
    await picture("23-no-permission");
    const people = (await get(world, "/people")).people;
    for (const [n, p] of people.entries()) await page.api(`/people/${p.alias}`, { phone: `0812-0000-01${String(n).padStart(2, "0")}` });
    await page.api("/people-agreed", { aliases: people.map((p) => p.alias), how: "contract", words: null });
    await page.click("text-write");
    const id = await page.until(`document.querySelector('details[data-keep$="-change"]')?.dataset.keep.replace("-change", "")`, "the text");
    const message = (await get(world, "/hand")).messages.find((m) => m.id === id);
    if (message.person !== person) fail("the first text is not for who is late the longest");
    await open(`${id}-change`);
    const box = `${id}-own-${message.text.length}`;
    if ((await page.eval(`document.querySelector('[data-keep="${box}"]').value`)) !== message.text) fail("the box does not hold the exact text");
    await page.type(box, "Halo Rina, tolong Rp9.999.999 ya");
    await page.click(`${id}-use`);
    await alert("the refusal of the amount");
    await page.waitText("9.999.999".replaceAll(".", world.lang === "id" ? "." : ","));
    await picture("24-wrong-amount");
    // An account number may be an amount: it is asked once, in the same words, and then it goes on.
    const own = `Halo Rina, ${(await list()).rows.find((r) => r.person === person && r.what === "foto nikah").open_text} dan album 400rb ya, ke rekening 1234567890`;
    await page.type(box, own);
    await page.click(`${id}-use`);
    await page.waitKept("number-no");
    if (!(await page.text()).includes("1234567890")) fail("the question does not name the number");
    await picture("24-is-it-money");
    await page.click("number-no");
    await page.until(`!document.querySelector('[data-keep="number-no"]')`, "the question to be answered");
    await page.until(`document.querySelector("main").innerText.includes("1234567890")`, "the own words in the text");
    if (receiptsFile(world).includes("1234567890")) fail("the number is in a receipt");
  });

  await step("the text is opened in practice, stays not known over a restart, and then the owner says sent", async () => {
    const id = await page.eval(`document.querySelector('details[data-keep$="-change"]').dataset.keep.replace("-change", "")`);
    await picture("25-one-text");
    await page.click(`${id}-open`);
    await page.waitKept(`${id}-sent`);
    await world.crash();
    await world.restart();
    await world.nav("promises");
    await page.waitKept(`${id}-sent`);
    await picture("26-did-you-send-it");
    await page.click(`${id}-sent`);
    await page.until(`!document.querySelector('[data-keep="${id}-sent"]')`, "the question to go");
    // Three days of rest: asked for again, the program says why not.
    await settled();
    await notes("foto nikah");
    await page.click(`text-of-${(await row("foto nikah")).person}`);
    await alert("the days of rest");
    await picture("27-days-of-rest");
    const held = await page.eval(`document.documentElement.outerHTML + JSON.stringify([localStorage, sessionStorage])`);
    if ((held + receiptsFile(world)).includes("wa.me")) fail("a link is kept in the page, its storage or the receipts");
  });

  await step("a day they named, a thing they say is wrong, and one that is let go each stand apart", async () => {
    const budi = (await row("sisa kursi trip")).id;
    const kopi = (await row("video")).id;
    const andi = (await row("dua kotak kue")).id;
    await notes("sisa kursi trip");
    await page.eval(`document.querySelector('[data-keep="${budi}-named"]').value = "${await date(3)}"`);
    await page.click(`${budi}-name-day`);
    await page.waitText((await row("sisa kursi trip")).promised_words ?? "?");
    await settled();
    await notes("video");
    await page.click(`${kopi}-wrong`);
    await page.waitKept("disputed-box");
    await settled();
    await open("ahead-box");
    await notes("dua kotak kue", "ahead");
    await page.click(`${andi}-let-go`);
    await page.waitKept("gone-box");
    await settled();
    await open("disputed-box", "gone-box", "paid-box");
    await picture("28-apart");
  });

  await step("money after the text is counted as after it, and the sentence beside it says what that does not prove", async () => {
    const { id } = await row("foto nikah");
    await notes("foto nikah");
    await page.type(`${id}-came`, "600.000");
    await page.click(`${id}-part`);
    await page.waitKept(`back-${id}-2`);
    const after = await get(world, "/came-after");
    if (after.after !== 600000) fail(`after a text: ${after.after}`);
    await page.waitText(after.after_text);
    await page.waitText(after.says);
    await open("after-weeks");
    await page.eval(`document.querySelector('details[data-keep="after-weeks"]').scrollIntoView()`);
    await picture("29-after-a-text");
  });

  await step("what was written is changed: less than what came in is refused, then the person, the kind, what for, the amount and the day", async () => {
    await settled();
    const paid = (await row("foto nikah")).id;
    await notes("foto nikah");
    await open(`${paid}-fix-box`);
    await page.type(`${paid}-fix-amount`, "500.000");
    await page.click(`${paid}-fix-save`);
    await alert("the refusal");
    await picture("29a-less-than-came-in");
    if ((await row("foto nikah")).amount !== 1500000) fail("an amount below what came in was taken");
    const { id } = await row("album");
    const other = (await row("sisa kursi trip")).person;
    const due = await date(-5);
    await settled();
    await notes("album");
    await open(`${id}-fix-box`);
    await page.choose(`${id}-fix-who`, other);
    await page.choose(`${id}-fix-kind`, "trip");
    await page.type(`${id}-fix-what`, "album besar");
    await page.type(`${id}-fix-amount`, "450.000");
    await page.eval(`document.querySelector('[data-keep="${id}-fix-due"]').value = "${due}"`);
    await page.eval(`document.querySelector('[data-keep="${id}-fix-box"]').scrollIntoView()`);
    await picture("29b-change-what-was-written");
    await page.click(`${id}-fix-save`);
    await page.until(`document.querySelector("main").innerText.includes("album besar")`, "the change on the list");
    const now = await row("album besar");
    const got = [now.person, now.kind, now.amount, now.due];
    if (String(got) !== String([other, "trip", 450000, due])) fail(`after the change: ${got}`);
  });

  await step("while everything is paused the reason stands there and nothing can be opened", async () => {
    await page.api("/pause", { on: true, owner_code: null });
    await page.waitText((await list()).texts.why_not);
    await picture("30-paused");
  });
}

/** Only the keyboard (T-UX-602): Tab to a thing, Enter to press it, type where the cursor is. */
async function keyboardWalk(world) {
  const { page } = world;
  /** The thing that has the cursor: a fold is named by what it opens. */
  const here = () => page.eval(`(() => { const e = document.activeElement; return e?.dataset?.keep ?? (e?.tagName === "SUMMARY" ? e.parentElement.dataset.keep : null); })()`);
  const tabTo = async (keep) => {
    for (let n = 0; n < 150; n++) {
      if ((await here()) === keep) return;
      await page.key("Tab");
    }
    fail(`Tab never reaches ${keep}`);
  };
  const press = async (keep) => { await page.waitKept(keep); await tabTo(keep); await page.key("Enter"); };
  const type = async (keep, text) => { await tabTo(keep); await page.send("Input.insertText", { text }); };
  const rows = async () => (await get(world, "/promises")).rows;
  await begin(world);

  await step("on an empty Reeve every screen is drawn, with money first in More", async () => {
    await world.nav("desk");
    await page.click("nav-more");
    const order = await page.eval(`[...document.querySelectorAll("nav a.extra")].map((a) => a.dataset.keep.slice(4)).join()`);
    if (order !== "bills,pay,month,file,people,lists,chat,page,receipts,backup,lock") fail(`More is in the order ${order}`);
    await snap(world, "menu");
    await page.click("nav-more");
    for (const screen of ["today", "decisions", "promises", ...order.split(",")]) {
      await world.nav(screen);
      await page.until(`location.hash === "#${screen}" && !!document.querySelector("main h1, main h2")`, `the screen ${screen}`);
      await sleep(400);
      await snap(world, `empty-${screen}`);
    }
  });

  await step("the first thing somebody owes is written from the desk with the keyboard only", async () => {
    await press("nav-desk");
    await press("start-owed");
    await page.until(`document.activeElement?.dataset?.keep === "add-name"`, "the cursor in the name");
    await page.send("Input.insertText", { text: "Rina Contoh" });
    await type("add-what", "foto nikah");
    await type("add-amount", "400000");
    // The day is written in the browser's own date box, whose order of day and month is the computer's.
    await tabTo("add-due");
    await page.eval(`document.activeElement.value = new Date(Date.now() - 86400000).toISOString().slice(0, 10)`);
    await press("add-save");
    await page.until(`document.querySelector("main").innerText.includes("Rina Contoh")`, "the name on the list");
    if ((await rows()).length !== 1) fail("nothing was written down");
  });

  await step("the money that came in is written with the keyboard only", async () => {
    await sleep(500);
    const [row] = await rows();
    await press(`due-note-${row.person}`);
    await press(`${row.id}-all`);
    await page.until(`!!document.querySelector('[data-keep^="back-${row.id}-"]')`, "what just came in");
    if ((await rows()).length) fail("it still counts as not in");
    await snap(world, "keyboard-came-in");
  });
}

/** A file on the window (T-UX-755): what it is first, the book only on the owner's press. */
async function filesWalk(world) {
  const { page, w, tmp } = world;
  const words = w.file;
  const at = (name, bytes) => { const file = path.join(tmp, name); fs.writeFileSync(file, bytes); return file; };
  const card = path.join(ROOT, "crates/reeve-connectors/cards/tiktok-order-file/good-1.csv");
  const choose = async (file) => {
    await page.waitKept("file-pick");
    const { root } = await page.send("DOM.getDocument", {});
    const { nodeId } = await page.send("DOM.querySelector", { nodeId: root.nodeId, selector: '[data-keep="file-pick"]' });
    await page.send("DOM.setFileInputFiles", { nodeId, files: [file] });
  };
  const keepKey = "file-keep-tiktok-order-file-orders";
  await begin(world);

  await step("a file is shown for what it is, and nothing is kept by looking", async () => {
    await world.nav("file");
    await page.waitText(words.here);
    await choose(at("pesanan Desember.csv", fs.readFileSync(card)));
    await page.waitKept(keepKey);
    await page.waitText(words.lines.replace("{n}", "3"));
    if (fs.existsSync(path.join(world.folder, "book"))) fail("looking at a file wrote into the book");
    await snap(world, "31-what-the-file-is");
  });

  await step("the press keeps it, and the same file again is said to be read", async () => {
    await page.click(keepKey);
    await page.waitKept("file-another");
    await snap(world, "32-kept");
    if (fs.readdirSync(path.join(world.folder, "book")).length !== 1) fail("the book does not hold one import");
    await page.click("file-another");
    await choose(at("pesanan lagi.csv", fs.readFileSync(card)));
    await page.until(`!!document.querySelector("#file-seen") && !document.querySelector('[data-keep^="file-keep-"]')`, "the file, said to be read");
    await snap(world, "33-read-already");
  });

  await step("a file that no card knows shows the names of its columns, and no cell", async () => {
    await choose(at("catatan.csv", "Tanggal,Uang Masuk,Siapa\n2026-12-01,150000,Rina Contoh\n"));
    await page.waitText("Uang Masuk");
    if ((await page.text()).includes("Rina")) fail("a cell of an unknown file is on the screen");
    await snap(world, "34-unknown");
  });

  await step("a file that cannot be read says why, in words", async () => {
    await choose(at("kosong.csv", ""));
    await page.until(`!!document.querySelector("main [data-alert]")`, "the reason");
    await snap(world, "35-refused");
  });

  await step("a file of 40 MB does not stop the window, and one over the limit is not even sent", async () => {
    await page.eval(`(() => { window.__ticks = 0; window.__timer = setInterval(() => window.__ticks++, 20); })()`);
    const start = Date.now();
    await choose(at("besar.csv", "2026-12-01,150000\n".repeat(Math.floor((40 * 1024 * 1024) / 18))));
    await page.until(`document.querySelector("main [data-alert]")?.innerText.includes("100")`, "the answer about 40 MB", 30000);
    const [ticks, ms] = [await page.eval("window.__ticks"), Date.now() - start];
    await page.eval("clearInterval(window.__timer)");
    // A window that stood still would have run its clock a few times at most.
    if (ticks < ms / 100) fail(`the window stood still: ${ticks} ticks in ${ms} ms`);
    await choose(at("terlalu.csv", Buffer.alloc(50 * 1024 * 1024 + 1, 97)));
    await page.waitText(w.fileTooLarge);
  });

  await step("a file dropped on another screen opens here", async () => {
    await world.nav("today");
    await page.eval(`(() => {
      const data = new DataTransfer();
      data.items.add(new File(["Tanggal,Uang Masuk\\n2026-12-01,5000\\n"], "jatuh.csv"));
      for (const type of ["dragover", "drop"]) window.dispatchEvent(new DragEvent(type, { dataTransfer: data, bubbles: true, cancelable: true }));
    })()`);
    await page.until(`location.hash === "#file" && document.querySelector("#file-seen")?.innerText === "jatuh.csv"`, "the dropped file");
    await snap(world, "36-dropped");
  });
}

const TENANTS = [["Sari Contoh", 10, "1500000"], ["Budi Contoh", 17, "1250000"], ["Rina Umpama", 24, "1100000"]];
const trustOf = async (world) => (await get(world, "/home")).automations[0].trust;
const offerCard = (world) => cardOf(world, "more_trust");

/** A run that asks, a yes, and its ten minutes. */
async function cleanRun(world) {
  const ask = await skipUntil(world, "a card of the run", cardOf(world, "send_messages"));
  await answerCard(world, ask, "send");
  await world.skip("next_event");
  await idle(world);
}

/** n clean runs more, with the count checked on the program and on the screen after each. */
async function cleanRuns(world, from, to, { restartAt = null } = {}) {
  for (let n = from + 1; n <= to; n++) {
    await cleanRun(world);
    const trust = await trustOf(world);
    if (trust.clean !== n) fail(`after ${n} clean runs the program counts ${trust.clean}`);
    if (n === restartAt) {
      await world.crash();
      await world.restart();
      await world.page.waitKept("nav-today");
      if ((await trustOf(world)).clean !== n) fail(`the count of ${n} was lost by a restart`);
    }
    if (n < 20 && (await offerCard(world)())) fail(`an offer is made at ${n} clean runs`);
  }
}

/** The message that is in its ten minutes and was not asked about. */
const byItselfWaiting = (world) => async () => (await get(world, "/home")).leaving_soon.find((l) => l.by_itself);

async function walkRuns(world) {
  const { page } = world;
  await startRent(world, TENANTS);

  await step("19 approved runs count one by one on the screen and in the program, also after a restart, and no offer is made", async () => {
    await cleanRuns(world, 0, 19, { restartAt: 7 });
    const trust = await trustOf(world);
    await world.nav("today");
    await page.waitText(trust.text);
    await snap(world, "1-nineteen-runs");
  });

  let offer;
  await step("the 20th run makes the offer; no code or a wrong code does not say yes, and it is still open after a restart", async () => {
    await cleanRun(world);
    offer = await skipUntil(world, "the offer", offerCard(world), 1);
    if (!offer.needs_code) fail("the offer does not ask for the owner code");
    const trust = await trustOf(world);
    if (trust.clean !== 20 || trust.level !== "asks") fail(`level ${trust.level}, clean ${trust.clean}`);
    await showCard(world, offer);
    await snap(world, "2-the-offer");
    await page.click(`answer-${offer.id}-approve`);
    await page.until(`document.querySelector('[data-alert]')?.innerText`, "a refusal without the code", 40000);
    await page.type(`code-${offer.id}`, "000000");
    await page.click(`answer-${offer.id}-approve`);
    await page.until(`/\\b4\\b/.test(document.querySelector('[data-alert]')?.innerText || "")`, "the refusal with the tries left", 40000);
    if ((await trustOf(world)).level !== "asks") fail("a wrong code gave more freedom");
    await world.crash();
    await world.restart();
    await page.waitKept("nav-decisions");
    if (!(await offerCard(world)())) fail("the offer is gone after the restart");
  });

  await step("the yes with the code: the next run goes by itself, waits its ten minutes, and survives a restart inside them", async () => {
    offer = await offerCard(world)();
    await answerCard(world, offer, "approve", CODE);
    if ((await trustOf(world)).level !== "by_itself") fail("it does not run by itself after the yes");
    const waiting = await skipUntil(world, "a run by itself", byItselfWaiting(world));
    if ((await world.decisions()).open.some((d) => d.kind === "send_messages")) fail("a run by itself made a card");
    const now = (await world.status()).now.at;
    if (waiting.leaves.at - now < 540) fail(`it leaves in ${waiting.leaves.at - now} s, not in about ten minutes`);
    const alias = waiting.to.alias;
    const had = world.businessMessages(await world.chat(), alias).length;
    await world.nav("today");
    await page.waitKept(`undo-${waiting.id}`);
    await snap(world, "3-by-itself-waiting");
    await world.crash();
    await world.restart();
    await page.waitKept("nav-today");
    if (!(await byItselfWaiting(world)())) fail("the message in its ten minutes is lost by the restart");
    await world.skip("next_event");
    await idle(world);
    const sent = world.businessMessages(await world.chat(), alias);
    if (sent.length !== had + 1) fail(`${alias} has ${sent.length} messages, not ${had + 1}`);
    await world.nav("today");
    await page.waitKept(`today-${(await get(world, "/home")).automations[0].id}`);
    if (!(await get(world, "/home")).by_itself.length) fail("the day does not say what went by itself");
    await snap(world, "4-by-itself-sent");
  });

  await step("on the morning of such a run Reeve asks who has paid; one press and that person gets no reminder", async () => {
    const asked = await skipUntil(world, "the question who has paid", cardOf(world, "who_paid"));
    const { alias, text } = asked.unpaid[0];
    const had = world.businessMessages(await world.chat(), alias).length;
    if (!asked.deadline.text.endsWith("10:00")) fail(`the run goes at ${asked.deadline.text}, not at 10:00`);
    await showCard(world, asked);
    await page.waitText(text);
    await snap(world, "4b-who-has-paid");
    await page.click(`paid-${asked.id}-${alias}`);
    await page.until(`!document.querySelector('[data-keep="paid-${asked.id}-${alias}"]')`, "the person to leave the card");
    if (await cardOf(world, "who_paid")()) fail("the question stays although everybody on it has paid");
    await world.skip("day");
    if (world.businessMessages(await world.chat(), alias).length !== had) fail("somebody who had paid was reminded");
    if ((await trustOf(world)).level !== "by_itself") fail("a payment took the trust away");
  });

  await step("an undo inside the ten minutes takes the message back and the asking comes back, also after a restart", async () => {
    const waiting = await skipUntil(world, "the next run by itself", byItselfWaiting(world));
    const hadThen = world.businessMessages(await world.chat(), waiting.to.alias).length;
    await world.nav("today");
    await page.click(`undo-${waiting.id}`);
    await page.until(`!document.querySelector('[data-keep="undo-${waiting.id}"]')`, "the message to leave the list");
    const trust = await trustOf(world);
    if (trust.level !== "asks" || trust.clean !== 0) fail(`after the undo: level ${trust.level}, clean ${trust.clean}`);
    await page.waitText(trust.text);
    await snap(world, "5-after-undo");
    await world.skip("next_event");
    if (world.businessMessages(await world.chat(), waiting.to.alias).length !== hadThen) fail("the message that was taken back went out");
    await world.crash();
    await world.restart();
    await page.waitKept("nav-today");
    const again = await trustOf(world);
    if (again.level !== "asks" || again.clean !== 0) fail("the asking did not stay after a restart");
    await cleanRun(world);
    if ((await trustOf(world)).clean !== 1) fail("the first clean run after the undo is not counted as 1");
  });

  await step("a change to who is included starts the count again and needs the code", async () => {
    await world.nav("people");
    await page.type("add-name", "Tono Misal");
    await page.type("add-day", "5");
    await page.type("add-amount", "1000000");
    // They agreed: without that nothing Reeve starts reaches them.
    await page.choose("add-agreed", "said_so");
    await page.click("add-person");
    await page.waitText("Tono Misal");
    await world.nav("today");
    const id = (await get(world, "/home")).automations[0].id;
    await page.click(`include-${id}`);
    const approval = await skipUntil(world, "the approval of the change", cardOf(world, "approve_automation"), 1);
    await answerCard(world, approval, "approve", CODE);
    const trust = await trustOf(world);
    if (trust.clean !== 0 || trust.level !== "asks") fail(`after the change: level ${trust.level}, clean ${trust.clean}`);
    await world.crash();
    await world.restart();
    await page.waitKept("nav-today");
    if ((await trustOf(world)).clean !== 0) fail("the change did not start the count again for good");
  });

  await step("20 more clean runs, the second offer, and \"keep asking me\" starts the count again", async () => {
    await cleanRuns(world, 0, 20);
    const second = await skipUntil(world, "the second offer", offerCard(world), 1);
    await answerCard(world, second, "keep_asking");
    const trust = await trustOf(world);
    if (trust.level !== "asks" || trust.clean !== 0) fail(`after "keep asking": level ${trust.level}, clean ${trust.clean}`);
    await world.nav("today");
    await page.waitText(trust.text);
    await snap(world, "6-keep-asking");
    await world.crash();
    await world.restart();
    await page.waitKept("nav-today");
    if ((await trustOf(world)).clean !== 0 || (await offerCard(world)())) fail("an offer or a count came back by a restart");
  });

  await step("20 more clean runs bring the next offer; the receipts add up and hold no name or amount", async () => {
    await cleanRuns(world, 0, 20);
    const next = await skipUntil(world, "the next offer", offerCard(world), 1);
    if (!next.needs_code) fail("the next offer does not ask for the code");
    if (!(await get(world, "/receipts")).adds_up) fail("the receipts do not add up");
    const file = receiptsFile(world);
    for (const secret of ["Sari", "Budi", "Umpama", "Tono", "1500000", "1250000"]) if (file.includes(secret)) fail(`the receipts hold "${secret}"`);
  });
}

const ASK = {
  en: { hours: "What time do you open?", place: "Where is your address?", answer: (v) => `We open ${v}.`, fact: ["Opening hours", "08:00 to 17:00", "09:00 to 17:00"] },
  id: { hours: "Buka jam berapa?", place: "Alamatnya di mana?", answer: (v) => `Kami buka ${v}.`, fact: ["Jam buka", "08:00 sampai 17:00", "09:00 sampai 17:00"] },
};

/** A customer writes in the practice chat; the owner sees the question in the decisions. */
async function customerSays(world, alias, text) {
  const { page } = world;
  await world.nav("chat");
  await page.click(`thread-${alias}`);
  await page.type(`say-${alias}`, text);
  await page.click(`send-${alias}`);
}

const asked = (world, alias) => cardOf(world, "customer_asks", (d) => d.customer.person.alias === alias);
const hoursTrust = async (world) => (await get(world, "/answers")).classes.find((c) => c.id === "hours").trust;
const lastBusiness = (world, chat, alias) => world.businessMessages(chat, alias).at(-1)?.text || "";

async function walkAnswers(world) {
  const { page, lang } = world;
  const ask = ASK[lang];
  const people = [["Sari Contoh", 20, "1500000"], ["Budi Contoh", 21, "1250000"], ["Rina Umpama", 22, "1100000"]];
  await startRent(world, people);
  const alias = (n) => ["K01", "K02", "K03"][n % 3];

  await step("the owner writes down the opening hours as a fact, on the screen with the saved answers", async () => {
    await world.nav("today");
    await page.click("to-answers");
    await page.type("fact-name", ask.fact[0]);
    await page.type("fact-value", ask.fact[1]);
    await page.click("add-fact");
    await page.waitText(ask.fact[1]);
  });

  await step("a customer asks, the owner answers in own words, and the answer goes after its ten minutes", async () => {
    await customerSays(world, "K01", ask.hours);
    const card = await skipUntil(world, "the question", asked(world, "K01"), 1);
    if (card.customer.from_before) fail("the first question is said to have an answer from before");
    await showCard(world, card);
    await snap(world, "1-first-question");
    await page.click(`answer-${card.id}-own_words`);
    await page.type(`text-${card.id}`, ask.answer(ask.fact[1]));
    await page.click(`mine-${card.id}`);
    await page.until(closed(card.id), "the card to close");
    await world.skip("next_event");
    await idle(world);
    if (!lastBusiness(world, await world.chat(), "K01").startsWith(ask.answer(ask.fact[1]))) fail("the answer did not reach the customer");
  });

  await step("the same question again: the answer from before is offered and the count goes one by one up to 19", async () => {
    for (let n = 1; n <= 19; n++) {
      await customerSays(world, alias(n), ask.hours);
      const card = await skipUntil(world, "the question", asked(world, alias(n)), 1);
      if (!card.customer.from_before) fail(`question ${n} has no answer from before`);
      if (n === 1) {
        await showCard(world, card);
        await snap(world, "2-same-question-again");
      }
      await answerCard(world, card, "first");
      await world.skip("next_event");
      await idle(world);
      const trust = await hoursTrust(world);
      if (trust.clean !== n) fail(`after ${n} answers the program counts ${trust.clean}`);
      if (await offerCard(world)()) fail(`an offer is made at ${n}`);
      if (n === 8) {
        await world.crash();
        await world.restart();
        await page.waitKept("nav-today");
        if ((await hoursTrust(world)).clean !== n) fail("the count was lost by a restart");
      }
    }
    await world.nav("today");
    await page.click("to-answers");
    await page.waitText((await hoursTrust(world)).text);
    await snap(world, "3-nineteen-answers");
  });

  await step("the 20th answer makes the offer for this kind; a wrong code does not say yes and the code does", async () => {
    await customerSays(world, alias(20), ask.hours);
    const card = await skipUntil(world, "the question", asked(world, alias(20)), 1);
    await answerCard(world, card, "first");
    await world.skip("next_event");
    await idle(world);
    const offer = await skipUntil(world, "the offer", offerCard(world), 1);
    if (!offer.needs_code) fail("the offer does not ask for the owner code");
    await showCard(world, offer);
    await snap(world, "4-the-offer");
    await page.type(`code-${offer.id}`, "000000");
    await page.click(`answer-${offer.id}-approve`);
    await page.until(`document.querySelector('[data-alert]')`, "the refusal", 40000);
    if ((await hoursTrust(world)).level !== "asks") fail("a wrong code gave more freedom");
    await answerCard(world, offer, "approve", CODE);
    if ((await hoursTrust(world)).level !== "by_itself") fail("the kind does not answer by itself after the yes");
  });

  await step("the next day the same question is answered by itself after ten minutes; another kind of question still asks", async () => {
    await world.skip("day");
    await customerSays(world, "K02", ask.hours);
    await page.until(`(async () => { const d = await (await fetch("/api/v1/home", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } })).json(); return d.leaving_soon.some((l) => l.by_itself); })()`, "the answer on its way");
    if (await asked(world, "K02")()) fail("the owner is asked about a question that goes by itself");
    const had = world.businessMessages(await world.chat(), "K02").length;
    await world.nav("today");
    await snap(world, "5-answer-by-itself-waiting");
    await world.crash();
    await world.restart();
    await page.waitKept("nav-today");
    if (world.businessMessages(await world.chat(), "K02").length !== had) fail("it was sent inside its ten minutes");
    await world.skip("next_event");
    await idle(world);
    if (world.businessMessages(await world.chat(), "K02").length !== had + 1) fail("the answer by itself did not reach the customer exactly once");
    if (!lastBusiness(world, await world.chat(), "K02").startsWith(ask.answer(ask.fact[1]))) fail("the answer by itself did not reach the customer");
    await world.nav("today");
    await page.waitText((await get(world, "/home")).by_itself[0].text);
    await snap(world, "6-answer-by-itself-sent");
    await customerSays(world, "K03", ask.place);
    await skipUntil(world, "the question about the address", asked(world, "K03"), 1);
  });

  await step("a changed fact stops the answer at once: the answer in its ten minutes does not go, the question asks again, and the new fact is used after a look", async () => {
    await world.skip("day");
    await customerSays(world, "K02", ask.hours);
    await page.until(`(async () => { const d = await (await fetch("/api/v1/home", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } })).json(); return d.leaving_soon.some((l) => l.by_itself); })()`, "the answer on its way");
    const before = world.businessMessages(await world.chat(), "K02").length;
    await world.nav("today");
    await page.click("to-answers");
    await page.click("change-fact-1");
    await page.type("value-fact-1", ask.fact[2]);
    await page.click("save-fact-1");
    await page.waitText(ask.fact[2]);
    // The answer that said the old hours is looked at again: a card comes at once.
    const look = await skipUntil(world, "the look at the answer", cardOf(world, "look_at_answer"), 1);
    await customerSays(world, "K03", ask.hours);
    const card = await skipUntil(world, "the question after the change", asked(world, "K03"), 1);
    if (card.customer.from_before) fail("the old answer is offered as it was");
    await showCard(world, card);
    await snap(world, "7-fact-changed-asks-again");
    await answerCard(world, card, "no_reply");
    await showCard(world, look);
    await snap(world, "8-look-at-the-answer");
    await answerCard(world, look, "use_new");
    await world.skip("day");
    if (world.businessMessages(await world.chat(), "K02").length !== before) fail("an answer with an old fact went out");
    await world.skip("day");
    await customerSays(world, "K03", ask.hours);
    await page.until(`(async () => { const d = await (await fetch("/api/v1/home", { headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") } })).json(); return d.leaving_soon.some((l) => l.by_itself); })()`, "the new answer on its way");
    await world.skip("next_event");
    await idle(world);
    if (!lastBusiness(world, await world.chat(), "K03").includes(ask.fact[2])) fail("the new hours are not in the answer");
  });

  await step("the receipts add up and hold no name, no question and no hours", async () => {
    if (!(await get(world, "/receipts")).adds_up) fail("the receipts do not add up");
    const file = receiptsFile(world);
    for (const secret of ["Sari", "Budi", "Umpama", ask.hours, ask.fact[1]]) if (file.includes(secret)) fail(`the receipts hold "${secret}"`);
  });
}

// ---- the lock (T-UX-963) -------------------------------------------------------------------

/** The locked window, after a look at all of it: nothing of a customer, and nothing the owner typed. */
async function lockedClean(world, secrets, page = world.page) {
  await page.waitKept("unlock-code", 15000);
  await page.waitText(world.w.lockedTitle);
  const all = (await page.everything()).toLowerCase();
  for (const secret of secrets) if (all.includes(secret.toLowerCase())) fail(`the locked window holds "${secret}"`);
  // Under "Forgot the code?" stand the boxes for a new owner code (KEP-35). They hold nothing by themselves.
  const way = ["recover-code", "recover-new", "recover-again", "recover"];
  const open = (await page.kept()).filter((k) => !["language", "unlock-code", "unlock", "pause", "forgot-code", ...way].includes(k));
  if (open.length) fail(`the locked window has more than the lock: ${open.join(", ")}`);
  if (await page.eval(`[...document.querySelectorAll('[data-keep^="recover-"]')].some((e) => e.value)`)) fail("a box for a new owner code is filled");
}

async function lockWalk(world) {
  const { page, w, lang } = world;
  await prepare(world);
  const words = { en: "May I bring my rainbow cat?", id: "Boleh bawa kucing pelangi?" }[lang];
  const draft = { en: "Only the small cat, please", id: "Hanya kucing yang kecil ya" }[lang];
  const secrets = ["Sari", "Budi", "K01", "K02", "1500000", "1.500.000", "1,500,000", "1250000", words, draft];

  await step("the first start says that the code opens Reeve; the lock has its place behind More", async () => {
    await customerSays(world, "K01", words);
    await world.nav("lock");
    await page.waitText(w.lockExplains);
    if (!(await page.eval(`document.querySelector('[data-keep="lock-after-15"]').getAttribute("aria-pressed") === "true"`))) fail("15 minutes is not the usual one");
    await snap(world, "1-lock-after");
  });

  await step("a quarter of an hour on the Chat screen: a line one minute before, and then nothing of a customer is left", async () => {
    await world.nav("chat");
    await page.waitText(words);
    await page.type("say-K01", draft);
    await world.status();
    world.ahead(14 * 60 + 5);
    await page.waitText(w.lockSoon);
    if (!(await page.text()).includes(words)) fail("the screen went before its time");
    await snap(world, "2-one-minute-before");
    world.ahead(60);
    await lockedClean(world, secrets);
    const said = await page.eval(`document.getElementById("said").textContent + document.getElementById("soon").textContent`);
    if (said) fail(`the last words are still read out: ${said}`);
    await snap(world, "3-locked");
  });

  await step("back, forward and another address show nothing", async () => {
    for (const go of ["history.back()", "history.back()", "history.forward()", `location.hash = "chat"`, `location.hash = "people"`]) {
      await page.eval(go);
      await sleep(300);
      await lockedClean(world, secrets);
    }
  });

  await step("with the keyboard alone: the cursor stands in the field, a wrong code says how many tries are left, Enter opens", async () => {
    if ((await page.focused()) !== "unlock-code") fail(`the cursor is on ${await page.focused()}`);
    await page.key("Enter");
    await page.waitText(w.needCode);
    await page.send("Input.insertText", { text: "135790" });
    await page.key("Enter");
    await page.waitText("4.", 40000);
    if ((await page.focused()) !== "unlock-code") fail("the cursor left the field after a wrong code");
    if (await page.eval(`document.querySelector('[data-keep="unlock-code"]').value`)) fail("a wrong code stays in the field");
    await page.send("Input.insertText", { text: CODE });
    await page.key("Enter");
    await page.waitKept("say-K01", 40000);
  });

  await step("the owner is where they were, and their words are still there", async () => {
    await page.waitText(words);
    const value = await page.eval(`document.querySelector('[data-keep="say-K01"]').value`);
    if (value !== draft) fail(`the words are "${value}"`);
    await page.until(`document.activeElement?.dataset?.keep === "say-K01"`, "the cursor in their words");
    await snap(world, "4-open-again");
  });

  await step("a key keeps it open: the line goes, and the quarter of an hour starts again", async () => {
    // At most twice a minute the program hears of a key.
    await sleep(500);
    world.ahead(14 * 60 + 5);
    await page.waitText(w.lockSoon, 40000);
    await page.key(" ");
    await page.until(`!document.getElementById("soon").textContent`, "the line to go", 40000);
    if ((await world.status()).locks_in < 14 * 60) fail("the time did not start again");
    // What the page reads by itself is no key.
    const before = (await world.status()).locks_in;
    await sleep(4500);
    if ((await world.status()).locks_in >= before) fail("reading keeps it open");
  });

  await step("own words on a card and a pasted list wait too", async () => {
    await world.nav("people");
    await page.waitKept("several-text");
    await page.eval(`document.querySelector('[data-keep="several-text"]').closest("details").open = true`);
    await page.type("several-text", "Rina Umpama, 5, 900000");
    // A field that only stands there after a choice in another one.
    await page.choose("add-agreed", "other");
    await page.eval(`document.querySelector('[data-keep="add-agreed"]').dispatchEvent(new Event("change", { bubbles: true }))`);
    await page.type("add-agreed-words", "Rina told me at the gate");
    world.ahead(16 * 60);
    await lockedClean(world, [...secrets, "Rina", "900000"]);
    await world.unlock();
    await page.waitKept("several-text");
    if ((await page.eval(`document.querySelector('[data-keep="several-text"]').value`)) !== "Rina Umpama, 5, 900000") fail("the pasted list is gone");
    await page.until(`document.querySelector('[data-keep="several-text"]').getClientRects().length > 0`, "the list to be in sight");
    if ((await page.eval(`document.querySelector('[data-keep="add-agreed-words"]')?.value`)) !== "Rina told me at the gate") fail("the words about the permission are gone");
    const card = await cardOf(world, "customer_asks")();
    await showCard(world, card);
    await page.click(`answer-${card.id}-own_words`);
    await page.type(`text-${card.id}`, draft);
    world.ahead(16 * 60);
    await lockedClean(world, secrets);
    await world.unlock();
    await page.waitKept(`text-${card.id}`);
    if ((await page.eval(`document.querySelector('[data-keep="text-${card.id}"]').value`)) !== draft) fail("the own words are gone");
  });

  await step("a tab that went to another site comes back empty when Reeve has locked meanwhile", async () => {
    await world.nav("chat");
    await page.waitText(words);
    await page.send("Page.navigate", { url: "about:blank" });
    await page.until(`location.href === "about:blank"`, "the other site");
    world.ahead(16 * 60);
    const { currentIndex, entries } = await page.send("Page.getNavigationHistory");
    await page.send("Page.navigateToHistoryEntry", { entryId: entries[currentIndex - 1].id });
    await page.until(`location.href !== "about:blank" && !!document.getElementById("app")`, "Reeve again");
    // At once, not only after the first look.
    if ((await page.text()).includes(words)) fail("the old screen came back for a moment");
    await lockedClean(world, secrets);
    await world.unlock();
    // A browser may put the page aside as it is and bring it back. This one does not while it is steered, so it is told.
    await world.nav("chat");
    await page.waitText(words);
    const turn = (what) => page.eval(`dispatchEvent(new PageTransitionEvent("${what}", { persisted: true })), document.body.innerText`);
    if ((await turn("pagehide")).includes(words)) fail("the page is put aside with everything on it");
    await turn("pageshow");
    await page.waitText(words);
  });

  await step("it locks while another screen opens: the cursor stays in the field, so the code and Enter are enough", async () => {
    for (const to of ["people", "today", "people"]) {
      world.ahead(16 * 60);
      await page.eval(`location.hash = "${to}"`);
      await page.waitKept("unlock-code", 15000);
      await sleep(700);
      if ((await page.focused()) !== "unlock-code") fail(`the cursor is on ${await page.focused()}`);
      await world.unlock();
    }
  });

  await step("two tabs lock together and open together", async () => {
    const other = await world.newWindow();
    await other.waitKept("nav-chat");
    await other.click("nav-more");
    await other.click("nav-people");
    await other.waitText("Sari Contoh");
    await page.send("Page.bringToFront");
    await world.nav("today");
    await page.click("lock-now");
    // The tab behind it is empty too, before anybody looks at it.
    await lockedClean(world, secrets, other);
    await lockedClean(world, secrets);
    await world.unlock();
    await other.send("Page.bringToFront");
    await other.until(`!!document.querySelector('[data-keep="nav-chat"]')`, "the other tab to open", 20000);
    await other.send("Page.close");
    await page.send("Page.bringToFront");
  });

  await step("anybody can pause a locked Reeve, and nobody can switch it on again there", async () => {
    await world.nav("today");
    await page.click("lock-now");
    await page.waitText(w.lockedRuns);
    await page.click("pause");
    await page.waitText(w.lockedPaused);
    await lockedClean(world, secrets);
    if (await page.has("pause")) fail("the pause is offered twice");
    const go = await page.api("/pause", { on: false, owner_code: CODE });
    if (go.status !== 423) fail(`going on answered ${go.status}`);
    await snap(world, "5-locked-and-paused");
    await world.unlock();
    await world.nav("today");
    await page.type("resume-code", CODE);
    await page.click("resume");
    await page.waitKept("pause", 40000);
  });

  await step("the program gone: the page covers itself when its time is over", async () => {
    await world.nav("lock");
    await page.click("lock-after-5");
    await page.until(`document.querySelector('[data-keep="lock-after-5"]')?.getAttribute("aria-pressed") === "true"`, "5 minutes");
    await world.nav("people");
    await page.waitText("Sari Contoh");
    world.ahead(5 * 60 - 6);
    await page.waitText(w.lockSoon);
    world.program.proc.kill("SIGSTOP");
    try {
      await lockedClean(world, secrets);
    } finally {
      world.program.proc.kill("SIGCONT");
    }
    world.ahead(10);
    await sleep(2500);
    await lockedClean(world, secrets);
  });

  await step("the language button works on the lock, and what a forgotten code means is said there", async () => {
    await page.click("language");
    const others = WORDS[lang === "en" ? "id" : "en"];
    await page.waitText(others.lockedTitle);
    await page.click("language");
    await page.waitText(w.lockedTitle);
    await page.eval(`document.querySelector('[data-keep="forgot-code"] summary').focus()`);
    await page.key("Enter");
    await page.waitText((await page.api("/lock")).data.forgotten);
    await snap(world, "6-forgot-the-code");
  });

  await step("five wrong codes: how long to wait, counting down, also after a new start; then the right one opens", async () => {
    for (let n = 0; n < 5; n++) {
      await page.waitKept("unlock-code", 40000);
      await page.until(`!document.querySelector('[data-keep="unlock"]').disabled`, "the button", 40000);
      await page.type("unlock-code", "135790");
      await page.key("Enter");
      if (n < 4) await page.waitText(`${4 - n}.`, 40000);
    }
    await page.until(`/^[45]:[0-5][0-9]$/.test(document.getElementById("wait-clock")?.textContent)`, "the time to wait", 40000);
    const first = await page.eval(`document.getElementById("wait-clock").textContent`);
    await sleep(2100);
    const later = await page.eval(`document.getElementById("wait-clock").textContent`);
    if (!(later < first)) fail(`the wait went from ${first} to ${later}`);
    if (await page.has("unlock-code")) fail("the field is there while no code is taken");
    await snap(world, "7-five-wrong-codes");
    await world.crash();
    world.program = await world.start();
    await page.goto(world.program.url);
    await page.until(`!!document.getElementById("wait-clock")?.textContent`, "the wait after a new start");
    world.ahead(301);
    await page.waitKept("unlock-code");
    if ((await page.focused()) !== "unlock-code") fail("the cursor is not in the field when the wait is over");
    await world.unlock();
    await page.waitKept("nav-today");
  });
}

const moneyMonth = (...parts) => (world) => walkMoneyMonth(world, parts, { step, snap, fail, begin, CODE });
const SCENARIOS = { lock: lockWalk, examples, main: mainPath, "crash-with-cards": crashWithCards, "leave-one-out": leaveOne, "paid-and-take-back": paidAndTakeBack, pause: pauseAndResume, "no-answer": noAnswer, "two-windows": twoWindows, "walk-kinds": walkKinds, "walk-runs": walkRuns, "walk-answers": walkAnswers, "by-hand": byHandWalk, pay: payWalk, "not-in-yet": notInYetWalk, keyboard: keyboardWalk, files: filesWalk, "two-weeks": (world) => walkTwoWeeks(world, { step, snap, fail, begin }), "month-bills": moneyMonth("bills"), "month-pay": moneyMonth("pay"), "month-whole": moneyMonth("bills", "pay", "month"), "walk-month": (world) => walkMonth(world, { step, snap, fail, begin, CODE }), "walk-email": (world) => walkEmail(world, { step, snap, fail, begin }), "walk-hostile": (world) => walkHostile(world, { step, snap, fail, begin, CODE }), "walk-audit-screens": (world) => walkAuditScreens(world, { step, snap, fail, CODE }), "walk-audit-by-hand": (world) => walkAuditByHand(world, { step, snap, fail, begin, CODE }) };

async function run() {
  if (!fs.existsSync(BIN)) {
    console.error(`No program at ${BIN}. Build it: cargo build -p reeve-app --bin reeve`);
    return 2;
  }
  if (!fs.existsSync(CHROME)) {
    console.error(`No Chrome at ${CHROME}. Use --chrome <path> or the CHROME variable.`);
    return 2;
  }
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "reeve-e2e-"));
  let failed = 0;
  for (const lang of LANGS) {
    for (const [name, scenario] of Object.entries(SCENARIOS)) {
      if (ONLY && !ONLY.includes(name)) continue;
      console.log(`\n${name} in ${lang === "en" ? "English" : "Indonesian"}`);
      const world = new World(lang, tmp, name);
      try {
        await world.open();
        await scenario(world);
        for (const finding of world.findings) console.log(`  FINDING  ${finding}`);
        if (world.findings.length && !flag("allow-layout")) throw new Failed(`${world.findings.length} screen(s) do not fit the window (--allow-layout lets the walk pass)`);
      } catch (error) {
        failed++;
        console.log(`  FAIL  ${current}\n        ${error.message}`);
        if (!(error instanceof Failed)) console.log(error.stack);
        try {
          const file = path.join(tmp, `failed-${lang}-${name}.png`);
          await world.page.shot(file);
          console.log(`        picture: ${file}`);
          console.log(`        page: ${(await world.page.text()).replace(/\s+/g, " ").slice(0, 700)}`);
        } catch (_no_page) {}
        try {
          const d = (await world.page.api("/decisions")).data;
          console.log(`        decisions: open ${JSON.stringify(d.open.map((x) => `${x.kind}: ${x.question}`))}, closed ${JSON.stringify(d.closed.map((x) => `${x.question} => ${x.answer}`))}`);
        } catch (_no_answer) {}
        try {
          const t = (await world.page.api("/tell")).data.current;
          console.log(`        wish: ${t ? `${t.id} ${t.step} "${t.words}"` : "none"}`);
        } catch (_no_answer) {}
        console.log(`        program: ${world.program?.said().trim().split("\n").slice(-3).join(" | ")}`);
      } finally {
        await world.close();
      }
    }
  }
  console.log(failed ? `\n${failed} scenario(s) failed. Files: ${tmp}` : `\nAll steps passed (${steps.length}).`);
  // The browser may still be writing in its folder for a moment.
  if (!failed && !flag("keep")) fs.rmSync(tmp, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  return failed ? 1 : 0;
}

process.exit(await run());
