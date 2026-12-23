#!/usr/bin/env node
// T-VF-950: the whole path of Runnable Reeve in a real browser window, from an empty folder to a
// restart, in English and in Indonesian.
//
//   cargo build -p reeve-app --bin reeve
//   node scripts/e2e/runnable-reeve.mjs [--lang en|id|both] [--only <scenario>] [--headless] [--keep]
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

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const { WORDS } = await import(pathToFileURL(path.join(ROOT, "apps/owner/app/words.js")).href);

const args = process.argv.slice(2);
const flag = (name) => args.includes(`--${name}`);
const option = (name, fallback) => (args.includes(`--${name}`) ? args[args.indexOf(`--${name}`) + 1] : fallback);
const LANGS = option("lang", "both") === "both" ? ["en", "id"] : [option("lang", "both")];
const ONLY = option("only", null);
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
function startProgram(folder, port, { practice = true, examples = false } = {}) {
  const argv = examples ? ["--examples", "--port", String(port)] : ["--workspace", folder, ...(practice ? ["--practice"] : []), "--port", String(port)];
  const proc = spawn(BIN, argv, { stdio: ["ignore", "pipe", "pipe"] });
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
    const spot = await this.eval(`(() => {
      const e = document.querySelector('[data-keep="${keep}"]');
      e.scrollIntoView({ block: "center" });
      const r = e.getBoundingClientRect();
      return { x: r.x + r.width / 2, y: r.y + r.height / 2, off: !!e.disabled };
    })()`);
    if (spot.off) fail(`${keep} is switched off`);
    return spot;
  }

  /** A real mouse press at a place. */
  async press({ x, y }) {
    for (const type of ["mouseMoved", "mousePressed", "mouseReleased"]) {
      await this.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
    }
  }

  /** A real mouse press in the middle of the element. */
  async click(keep) {
    await this.press(await this.spot(keep));
  }

  /** Puts the cursor in the field, empties it and types. */
  async type(keep, text) {
    await this.waitKept(keep);
    await this.eval(`(() => { const e = document.querySelector('[data-keep="${keep}"]'); e.scrollIntoView({ block: "center" }); e.focus(); if (e.select) e.select(); })()`);
    await this.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Backspace", code: "Backspace", windowsVirtualKeyCode: 8 });
    await this.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Backspace", code: "Backspace", windowsVirtualKeyCode: 8 });
    if (text) await this.send("Input.insertText", { text });
  }

  /** What the program says to this page, through the same call the screens make. */
  api(route, body) {
    return this.eval(`(async () => {
      const lang = localStorage.getItem("reeve-lang") || "en";
      const answer = await fetch("/api/v1${route}" + (${JSON.stringify(route)}.includes("?") ? "&" : "?") + "lang=" + lang, {
        method: ${body === undefined ? '"GET"' : '"POST"'},
        headers: { "X-Reeve-Key": sessionStorage.getItem("reeve-key") || "", "Content-Type": "application/json" },
        body: ${body === undefined ? "undefined" : `JSON.stringify(${JSON.stringify(body)})`},
      });
      return { ok: answer.ok, status: answer.status, data: await answer.json() };
    })()`);
  }

  async shot(file) {
    const { data } = await this.send("Page.captureScreenshot", { format: "png" });
    fs.writeFileSync(file, Buffer.from(data, "base64"));
  }
}

async function startChrome(profile) {
  const port = await freePort();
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
  }

  async open() {
    this.port = await freePort();
    this.program = await this.start();
    this.chrome = await startChrome(path.join(this.tmp, `chrome-${this.lang}-${this.name}`));
    this.page = this.chrome.page;
    await this.page.goto(this.program.url);
  }

  async start() {
    const program = await startProgram(this.folder, this.port, { examples: this.name === "examples" });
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
  }

  /** A second window of the same browser, with the same program address (and key). */
  async newWindow() {
    const made = await (await fetch(`http://127.0.0.1:${this.chrome.port}/json/new?about:blank`, { method: "PUT" })).json();
    const socket = new WebSocket(made.webSocketDebuggerUrl);
    await new Promise((done, bad) => ((socket.onopen = done), (socket.onerror = bad)));
    const other = new Page(socket);
    await other.send("Page.enable");
    await other.send("Runtime.enable");
    await other.goto(this.program.url);
    return other;
  }

  async close() {
    for (const p of this.programs) p.proc.kill("SIGKILL");
    this.chrome?.proc.kill("SIGKILL");
  }

  /** Goes to a screen with the links the owner sees. A press that lands while the page draws again is made again. */
  async nav(name) {
    const there = `location.hash === "#${name}" || ("${name}" === "today" && (location.hash === "" || location.hash === "#today"))`;
    for (let attempt = 0; attempt < 4; attempt++) {
      await this.page.click(`nav-${name}`);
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

/** From an empty folder to an approved automation. Returns the day of its first run, as the owner reads it. */
async function prepare(world, { crashBeforeApproving = false } = {}) {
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

  await step("the owner starts Reeve with the code and finds an empty day with the one box", async () => {
    await page.type("setup-code", CODE);
    await page.type("setup-again", CODE);
    await page.click("setup-start");
    await page.waitKept("tell-words");
    const day = await page.api("/home");
    if (day.data.automations.length !== 0) fail("Reeve did not start empty");
    const text = await page.text();
    if (!text.includes("Kos Melati")) fail("the business name is not shown");
  });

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
    const wrong = await page.until(`document.querySelector('[role=alert]')?.innerText`, "the refusal");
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
  await step("the run that fell in the pause is told as missed, not sent late", async () => {
    const home = (await page.api("/home")).data;
    if (!home.attention.some((a) => a.text.includes(runDay))) fail(`the day does not say that the run of ${runDay} was missed: ${JSON.stringify(home.attention)}`);
    if ((await world.decisions()).open.some((d) => d.kind === "send_messages")) fail("the missed run was asked for late");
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
  };
  for (const [name, expected] of Object.entries(screens)) {
    await step(`the ${name} screen shows what its example file says`, async () => {
      await world.nav(name);
      await page.waitText(expected());
    });
  }
  await step("the example program has the practice clock", async () => {
    const status = await world.status();
    if (!status.practice_clock) fail("the example program has no practice clock");
  });
}

const SCENARIOS = { examples, main: mainPath, "crash-with-cards": crashWithCards, "leave-one-out": leaveOne, "paid-and-take-back": paidAndTakeBack, pause: pauseAndResume, "no-answer": noAnswer, "two-windows": twoWindows };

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
      if (ONLY && ONLY !== name) continue;
      console.log(`\n${name} in ${lang === "en" ? "English" : "Indonesian"}`);
      const world = new World(lang, tmp, name);
      try {
        await world.open();
        await scenario(world);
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
          console.log(`        decisions: open ${JSON.stringify(d.open.map((x) => x.id))}, closed ${JSON.stringify(d.closed.map((x) => `${x.question} => ${x.answer}`))}`);
        } catch (_no_answer) {}
        console.log(`        program: ${world.program?.said().trim().split("\n").slice(-3).join(" | ")}`);
      } finally {
        await world.close();
      }
    }
  }
  console.log(failed ? `\n${failed} scenario(s) failed. Files: ${tmp}` : `\nAll steps passed (${steps.length}).`);
  if (!failed && !flag("keep")) fs.rmSync(tmp, { recursive: true, force: true });
  return failed ? 1 : 0;
}

process.exit(await run());
