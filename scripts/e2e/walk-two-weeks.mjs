// T-VF-750: two weeks of one owner who takes photos, runs trips and rents a room, in a real browser
// window. The story and its figures are the table "Story" in docs/06-design/delivery/INC-10-backlog.md.
// Run by scripts/e2e/runnable-reeve.mjs (`--only two-weeks`, with `--view` and `--pictures <folder>`).
//
// The figures are written down here by hand from that table. At the end the walk prints each one
// beside what the program and the screen say. The program runs with the network closed, except for
// this computer. Every name and sum is invented.

/** Day, what is still open after it, and what is on the desk at its start and at its end. */
const STORY = [
  { day: 1, open: 3_420_000, start: [], end: [] },
  { day: 2, open: 3_420_000, start: ["promises"], end: [] },
  { day: 3, open: 3_420_000, start: ["promises"], end: ["promises"] },
  { day: 4, open: 3_420_000, start: ["promises"], end: ["hand"] },
  { day: 5, open: 2_920_000, start: ["promises", "hand"], end: ["promises"] },
  { day: 6, open: 2_020_000, start: ["promises"], end: ["promises"] },
  { day: 7, open: 1_670_000, start: ["promises"], end: ["promises"] },
  { day: 8, open: 1_670_000, start: ["promises"], end: ["promises"] },
  { day: 10, open: 1_670_000, start: ["promises"], end: ["promises"] },
  { day: 11, open: 1_170_000, start: ["promises"], end: ["promises"] },
  { day: 12, open: 170_000, start: ["promises"], end: ["promises"] },
  { day: 14, open: 170_000, start: ["promises"], end: ["promises"] },
];

/** Day 14, in rupiah, and the texts by the owner's word. */
const LAST = { came: 3_250_000, after: 2_000_000, open: 170_000, sent: 4 };

/** Each text the owner said she sent: who, and the day of the story. */
const SENT = [["Rina Contoh", 2], ["Kopi Tiga", 4], ["Andi Contoh", 7], ["Rina Contoh", 10]];

export async function walkTwoWeeks(world, { step, snap, fail, begin }) {
  const { page, w, lang } = world;
  const words = w.promises;
  const table = [];
  /** One line of the last table. A difference does not stop the walk: all of them are shown at the end. */
  const compare = (what, wanted, shown) => table.push({ what, wanted: String(wanted), shown: String(shown) });
  const get = async (route) => (await page.api(route)).data;
  const list = () => get("/promises");
  const row = async (what) => { const l = await list(); return [...l.rows, ...l.closed].find((r) => r.what === what) ?? fail(`"${what}" is not on the list`); };
  const rupiah = (n) => `Rp${n.toLocaleString(lang === "id" ? "id-ID" : "en-US")}`;
  /** Waits until what the program says fits. */
  const until = async (test, what) => {
    for (let i = 0; i < 60; i++) {
      const got = await test();
      if (got) return got;
      await new Promise((done) => setTimeout(done, 120));
    }
    return fail(`waited for ${what}`);
  };
  const open = (...folds) => page.eval(`${JSON.stringify(folds)}.forEach((k) => (document.querySelector('details[data-keep="' + k + '"]').open = true))`);
  const set = (keep, value) => page.eval(`document.querySelector('[data-keep="${keep}"]').value = "${value}"`);
  let start;
  let today = 1;
  const date = (day) => new Date((start + 7 * 3600 + (day - 1) * 86400) * 1000).toISOString().slice(0, 10);
  const notes = async (what, part = "due") => {
    const { id, person } = await row(what);
    await page.waitKept(`${part}-note-${person}`);
    await open(`${part}-note-${person}`);
    if (await page.has(`${id}-note`)) await open(`${id}-note`);
    return id;
  };

  const desk = async () => (await get("/desk")).things;
  /** What the desk holds, by kind and in its order, in the program and on its screen. */
  const deskIs = async (when, wanted) => {
    const things = await until(async () => { const d = await desk(); return d && d; }, "the desk");
    compare(`day ${today}, desk ${when}`, wanted.join(", ") || "nothing", things.map((t) => t.kind).join(", ") || "nothing");
    await world.nav("desk");
    const view = await get("/desk");
    for (const words of [...view.things.flatMap((t) => [t.title, t.line]), view.nothing, view.more_text, view.after_text].filter(Boolean)) await page.waitText(words);
    const places = await page.eval(`(() => { const text = document.querySelector("main").innerText; return ${JSON.stringify(view.things.map((t) => t.title))}.map((t) => text.indexOf(t)); })()`);
    if (places.some((p, n) => n > 0 && p < places[n - 1])) fail("the desk on the screen has another order than the program");
    await snap(world, `day-${String(today).padStart(2, "0")}-desk-${when}`);
    await world.nav("promises");
  };
  /** The clock goes to this day, at about the same hour. */
  const goTo = async (day) => {
    while (today < day) {
      await page.api("/practice/skip", { to: "day" });
      today += 1;
    }
    const { at, text } = (await world.status()).now;
    // The screen looks at the clock every two seconds: a person reads the new day first.
    await page.waitText(text.split(",")[0]);
    // The practice clock also goes on by itself, for as long as the walk takes.
    const over = at - start - (day - 1) * 86400;
    if (over < 0 || over > 3600) fail(`day ${day} is not at the same hour`);
    await deskIs("start", STORY.find((s) => s.day === day).start);
  };
  const dayIsOver = async () => {
    const wanted = STORY.find((s) => s.day === today);
    const now = await list();
    compare(`day ${today}, not in yet`, wanted.open, now.open);
    await page.waitText(now.open_text);
    await snap(world, `day-${String(today).padStart(2, "0")}-list`);
    await deskIs("end", wanted.end);
  };
  const answer = async (...people) => {
    for (const name of people) {
      const { person } = (await list()).rows.find((r) => r.name === name);
      await page.click(`in-${person}`);
    }
    await page.click(people.length ? "came-in-save" : "came-in-none");
    await until(async () => !(await list()).ask, "the question to be answered");
  };
  /** Writes the text for whoever owes this, and presses the button that opens it. */
  const openText = async (what) => {
    const id = await notes(what);
    const { person } = await row(what);
    await page.click(`text-of-${person}`);
    const made = await until(async () => (await row(what)).text, "the text");
    await page.click(`${made.id}-open`);
    await page.waitKept(`${made.id}-sent`);
    if ((await row(what)).text.state !== "opened") fail(`the text about ${id} is not opened`);
    return made.id;
  };
  const sent = async (id) => {
    await page.click(`${id}-sent`);
    await until(async () => (await get("/hand")).messages.find((m) => m.id === id).state === "sent", "sent");
  };
  const came = async (what, sum, on, part = "due") => {
    const id = await notes(what, part);
    const before = (await row(what)).open;
    await page.type(`${id}-came`, String(sum));
    if (on) await set(`${id}-came-on`, date(on));
    await page.click(`${id}-part`);
    await until(async () => (await row(what)).open === before - sum, "the money to be written down");
  };

  await begin(world);
  for (let n = 0; n < 24; n++) {
    const hour = new Date(((await world.status()).now.at + 7 * 3600) * 1000).getUTCHours();
    if (hour >= 8 && hour < 12) break;
    await page.api("/practice/skip", { to: "hour" });
  }
  start = (await world.status()).now.at;

  await step("day 1: five things are pasted, nobody is late, and the desk asks nothing", async () => {
    await world.nav("promises");
    await page.waitKept("paste-box");
    await open("paste-box");
    await page.type("paste-text", [
      `Rina Contoh, foto nikah, 1.500.000, ${date(1)}`, `Budi Contoh, sisa kursi trip, 350rb, ${date(2)}`, `Kopi Tiga, video, 500rb, ${date(3)}`,
      `Dewi Contoh, sewa kamar, 900rb, ${date(5)}`, `Andi Contoh, dua kotak kue, 170rb, ${date(6)}`,
    ].join("\n"));
    await page.click("paste-show");
    await page.waitKept("paste-add");
    await page.click("paste-add");
    await until(async () => (await list()).rows.length === 5, "five things");
    const people = (await get("/people")).people;
    for (const [n, p] of people.entries()) await page.api(`/people/${p.alias}`, { phone: `0812-0000-01${String(n).padStart(2, "0")}` });
    await page.api("/people-agreed", { aliases: people.map((p) => p.alias), how: "contract", words: null });
    compare("day 1, late", 0, (await list()).late);
    await dayIsOver();
  });

  await step("day 2: nothing came in, and the text to Rina is opened and sent", async () => {
    await goTo(2);
    await answer();
    await sent(await openText("foto nikah"));
    await dayIsOver();
  });

  await step("day 3: Budi says when he pays", async () => {
    await goTo(3);
    const id = await notes("sisa kursi trip");
    await set(`${id}-named`, date(6));
    await page.click(`${id}-name-day`);
    await until(async () => (await row("sisa kursi trip")).promised === date(6), "the day Budi named");
    await dayIsOver();
  });

  await step("day 4: no text to Budi, and the text to Kopi Tiga is opened and not answered", async () => {
    await goTo(4);
    await answer();
    const { people } = (await list()).texts;
    compare("day 4, who can get a text", (await row("video")).person, people.join(", "));
    await openText("video");
    const { text } = await row("video");
    await page.waitText(text.words);
    await dayIsOver();
  });

  await step("day 5: the owner says it was sent, and a part comes from Rina", async () => {
    await goTo(5);
    await sent((await row("video")).text.id);
    await came("foto nikah", 500_000);
    compare("day 5, Rina", 1_000_000, (await row("foto nikah")).open);
    await dayIsOver();
  });

  await step("day 6: Dewi paid on day 5 and gets no text", async () => {
    await goTo(6);
    await came("sewa kamar", 900_000, 5);
    await answer();
    if ((await list()).texts.people.includes((await row("sewa kamar")).person)) fail("Dewi has paid and can get a text");
    await dayIsOver();
  });

  await step("day 7: Budi paid without any text, and the text to Andi is sent", async () => {
    await goTo(7);
    await answer("Budi Contoh");
    await sent(await openText("dua kotak kue"));
    const budi = (await row("sisa kursi trip")).person;
    compare("texts to Budi", 0, (await get("/hand")).messages.filter((m) => m.person === budi).length);
    await dayIsOver();
  });

  await step("day 8: the program is killed and started again, and what Andi says is wrong is in no text", async () => {
    await goTo(8);
    const before = await list();
    await world.crash();
    await world.restart();
    await world.nav("promises");
    const after = await list();
    if (JSON.stringify(after.rows) !== JSON.stringify(before.rows)) fail("the list is another one after the restart");
    compare("day 8, desk after the restart", "promises", (await desk()).map((t) => t.kind).join(", "));
    const id = await notes("dua kotak kue");
    await page.click(`${id}-wrong`);
    await until(async () => (await row("dua kotak kue")).state === "disputed", "the thing to be disputed");
    await dayIsOver();
  });

  await step("day 10: Andi's amount is right after all, and the second text to Rina is sent", async () => {
    await goTo(10);
    await page.waitKept("disputed-box");
    await open("disputed-box");
    const id = await notes("dua kotak kue", "disputed");
    await page.click(`${id}-right`);
    await until(async () => (await row("dua kotak kue")).state === "open", "the thing to be open again");
    await answer();
    await sent(await openText("foto nikah"));
    await dayIsOver();
  });

  await step("day 11: Kopi Tiga pays", async () => {
    await goTo(11);
    await came("video", 500_000);
    await dayIsOver();
  });

  await step("day 12: Rina pays the rest", async () => {
    await goTo(12);
    await came("foto nikah", 1_000_000);
    await dayIsOver();
  });

  await step("day 14: the figures of the story", async () => {
    await goTo(14);
    const after = await get("/came-after");
    compare("day 14, came in", LAST.came, after.came);
    compare("day 14, came in within 14 days after a text", LAST.after, after.after);
    compare("day 14, not in yet", LAST.open, (await list()).open);
    compare("day 14, texts sent by the owner's word", LAST.sent, after.texts.sent);
    const texts = (await get("/hand")).messages.filter((m) => m.state === "sent").map((m) => `${m.name} ${m.opened_on}`);
    compare("day 14, to whom and when", SENT.map(([name, day]) => `${name} ${date(day)}`).join(", "), texts.join(", "));
    // On the screen: the sum after a text, and behind it each week with what came in.
    await page.waitText(rupiah(LAST.after));
    await open("after-weeks");
    for (const week of after.weeks) for (const sum of [week.after_text, week.came_text]) await page.waitText(sum);
    compare("day 14, the weeks together", LAST.came, after.weeks.reduce((sum, week) => sum + week.came, 0));
    await dayIsOver();
  });

  await step("no difference between the story and Reeve, and the program called nobody", async () => {
    const wrong = table.filter((t) => t.wanted !== t.shown);
    const wide = Math.max(...table.map((t) => t.what.length));
    for (const t of table) console.log(`      ${t.wanted === t.shown ? " " : "≠"} ${t.what.padEnd(wide)}  ${t.wanted}${t.wanted === t.shown ? "" : `   Reeve: ${t.shown}`}`);
    if (wrong.length) fail(`${wrong.length} of ${table.length} figures differ from the story`);
    // One call to anything else than this computer would have ended the program (`closed`).
    if (world.program.proc.exitCode !== null || world.program.proc.signalCode !== null) fail("the program has ended");
  });
}
