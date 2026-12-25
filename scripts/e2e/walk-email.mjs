// T-UX-750: the screen for email, in a real browser window, as an owner uses it. It is run by
// scripts/e2e/runnable-reeve.mjs (`--only walk-email`, with `--view desktop|phone|phone-big` and
// `--pictures <folder>`). Every name, address and sum is invented practice data. Nothing leaves the
// computer: practice mail is written to a file in the workspace folder.
import fs from "node:fs";
import path from "node:path";

export async function walkEmail(world, { step, snap, fail, begin }) {
  const { page, w, lang } = world;
  const api = async (route, body) => {
    const got = await page.api(route, body);
    if (!got.ok) fail(`${route} was refused: ${JSON.stringify(got.data)}`);
    return got.data;
  };
  const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
  const iso = async (days) => new Date(((await world.status()).now.at + 7 * 3600 + days * 86400) * 1000).toISOString().slice(0, 10);
  const hand = async () => (await api("/hand")).messages;
  const mailFile = () => {
    const file = path.join(world.folder, "practice-mail.jsonl");
    return fs.existsSync(file) ? fs.readFileSync(file, "utf8").trim().split("\n").filter(Boolean).map((l) => JSON.parse(l)) : [];
  };
  const hash = (name) => page.eval(`location.hash = "#${name}"`);
  await begin(world);
  // The hours for messages: at night no text is prepared.
  for (let n = 0; n < 24; n++) {
    const hour = new Date(((await world.status()).now.at + 7 * 3600) * 1000).getUTCHours();
    if (hour >= 8 && hour < 12) break;
    await page.api("/practice/skip", { to: "hour" });
  }

  await step("a person who owes is on the list with a phone and a permission, and gets texts by chat at first", async () => {
    await api("/promise-lines", { text: `Rina Contoh, foto nikah, 1.500.000, ${await iso(-12)}`, kind: "service", add: true });
    await api("/people/K01", { phone: "0812-0000-0100" });
    await api("/people-agreed", { aliases: ["K01"], how: "contract", words: null });
    await world.nav("people");
    await page.waitText(w.way.label);
    const seen = await page.text();
    if (!seen.includes(w.way.chat)) fail("the usual way is not said");
    if (!seen.includes(w.way.needEmail)) fail("it is not said why email cannot be chosen");
    if (await page.has("way-email-K01")) fail("email can be chosen without an address");
    await snap(world, "1-way-without-address");
  });

  await step("an address is written, and then email can be chosen; the way is kept", async () => {
    await page.eval(`document.querySelector('details[data-keep="change-K01"]').open = true`);
    await page.type("K01-email", "rina.contoh@example.org");
    await page.click("save-K01");
    await page.waitKept("way-email-K01");
    await page.click("way-email-K01");
    await page.waitKept("way-chat-K01");
    const row = (await api("/people")).people[0];
    if (row.way !== "email") fail(`the way is ${row.way}`);
    await snap(world, "2-way-email");
  });

  await step("the owner says nothing came in, and the screen Not in yet has one text, with its address, subject and the practice words", async () => {
    await api("/came-in", { day: await iso(0), came: [] });
    await world.nav("promises");
    await page.click("text-write");
    const message = await page.until(`document.querySelector('[data-keep$="-email"]')?.dataset.keep.replace("-email", "")`, "the button for email");
    if (await page.has(`${message}-copy`) || await page.has(`${message}-open`)) fail("a button for chat is there for a person who gets email");
    const m = (await hand()).find((x) => x.id === message);
    const seen = await page.text();
    for (const words of [m.text, m.by_email.to, m.by_email.subject, m.by_email.says, w.mail.to, w.mail.subject, w.mail.send]) {
      if (!seen.replace(/\s+/g, " ").includes(words.replace(/\s+/g, " "))) fail(`"${words}" is not on the screen`);
    }
    if (!m.by_email.practice) fail("this is not practice");
    await snap(world, "3-before-the-press");
  });

  let id;
  await step("the press does not open a link; it says when the mail goes, and it can be taken back", async () => {
    id = (await hand())[0].id;
    await page.click(`${id}-email`);
    await page.waitKept(`${id}-email-undo`);
    const m = (await hand())[0];
    if (m.mail !== "waiting") fail(`the mail is ${m.mail}`);
    if (!(await page.text()).includes(m.state_words)) fail("the time it goes is not said");
    if (await page.has(`${id}-email`)) fail("the press is still there while it waits");
    if (mailFile().length) fail("the mail left before its ten minutes");
    await snap(world, "4-waiting");
  });

  await step("on the screen of the messages the same card has the same answer", async () => {
    await hash("hand");
    await page.waitKept(`${id}-email-undo`);
    await snap(world, "5-waiting-on-messages");
  });

  await step("taking it back leaves nothing to send, and the press is there again", async () => {
    await page.click(`${id}-email-undo`);
    await page.waitKept(`${id}-email`);
    if ((await hand())[0].mail) fail("the mail still waits");
    await api("/practice/skip", { to: "hour" });
    if (mailFile().length) fail("a mail that was taken back went");
  });

  await step("pressed again, it goes after its ten minutes, and the screen says handed over and not known if it arrived", async () => {
    await page.click(`${id}-email`);
    await page.waitKept(`${id}-email-undo`);
    await api("/practice/skip", { to: "next_event" });
    await page.until(`!document.querySelector('[data-keep="${id}-email-undo"]')`, "the take back to go");
    await sleep(300);
    const m = (await hand())[0];
    if (m.mail !== "sent") fail(`the mail is ${m.mail}`);
    await world.nav("promises");
    await page.waitText(m.state_words);
    if (/delivered|sampai ke tujuan/i.test((await page.text()).replace(m.state_words, ""))) fail("the screen says it arrived");
    const row = (await api("/promises")).rows[0].text.words;
    if (!/^(Handed to the mail server|Diserahkan ke server email)/.test(row)) fail(`the row of the list says "${row}"`);
    await page.waitText(row);
    await snap(world, "6-handed-over");
    const mails = mailFile();
    if (mails.length !== 1) fail(`${mails.length} mails in the practice file`);
    if (mails[0].text !== m.text || mails[0].to !== "rina.contoh@example.org") fail("the mail is not the text on the card");
    await hash("hand");
    await page.waitText(w.hand.answered.replace("{n}", "1"));
    await page.eval(`document.querySelectorAll("main details").forEach((d) => (d.open = true))`);
    await page.waitText(m.state_words);
    await snap(world, "7-handed-over-on-messages");
  });

  await step("no address, name or text is in the receipts", async () => {
    const receipts = fs.readFileSync(path.join(world.folder, "receipts.jsonl"), "utf8");
    for (const secret of ["rina.contoh@example.org", "Rina"]) if (receipts.includes(secret)) fail(`${secret} is in the receipts`);
  });
}
