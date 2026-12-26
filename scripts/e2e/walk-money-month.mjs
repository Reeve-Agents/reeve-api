// T-VF-970, T-VF-972, T-VF-974: the month of Ibu Sari from docs/06-design/delivery/INC-5-plan.md, in a
// real browser window: her supplier bills (`--only month-bills`), the pay of her helpers (`--only
// month-pay`) and both together up to the month page (`--only month-whole`), with `--view` and
// `--pictures <folder>`. Run by scripts/e2e/runnable-reeve.mjs.
//
// Every figure here is written down by hand from the tables of the plan. Each walk prints them beside
// what stands on the screen, and is red when one differs. The program runs with the network closed,
// except for this computer. Every name and sum is invented.

const MONTHS = { en: "en-GB", id: "id-ID" };

/** The pay of day 28: base, extra, taken off, pay, and what stays open of an advance. */
const PAY = {
  Dewi: { rate: "90.000", days: "26", base: 2_340_000, extra: 150_000, off: 300_000, pay: 2_190_000, left: 0 },
  Budi: { rate: "83.333", days: "18,5", base: 1_541_661, extra: 0, off: 25_000, pay: 1_516_661, left: 0 },
  Rina: { rate: "80.000", days: "5", base: 400_000, extra: 0, off: 400_000, pay: 0, left: 200_000 },
};
const TOGETHER = { base: 4_281_661, extra: 150_000, off: 725_000, pay: 3_706_661, left: 200_000 };

/** The month page of day 31. */
const PAGE = {
  cameIn: 14_350_000, bills: 1_937_000, pay: 3_706_661, advances: 900_000, payAndAdvances: 4_606_661, wentOut: 6_543_661,
  leftOver: 7_806_339, openBills: 460_000, openPay: 0, ifPaid: 7_346_339, staffOwe: 200_000,
};

export async function walkMoneyMonth(world, parts, { step, snap, fail, begin, CODE }) {
  const { page, w, lang } = world;
  const table = [];
  /** One line of the last table. All differences are shown at the end, not only the first. */
  const compare = (what, wanted, shown) => table.push({ what, wanted: String(wanted), shown: String(shown) });
  const get = async (route) => (await page.api(route)).data;
  const rupiah = (n) => `Rp${n.toLocaleString(lang === "id" ? "id-ID" : "en-US")}`;
  const main = () => page.eval(`document.querySelector("main").innerText`);
  const until = async (test, what) => {
    for (let i = 0; i < 80; i++) {
      const got = await test();
      if (got) return got;
      await new Promise((done) => setTimeout(done, 120));
    }
    return fail(`waited for ${what}`);
  };
  const open = (...folds) => page.eval(`${JSON.stringify(folds)}.forEach((k) => { const e = document.querySelector('details[data-keep="' + k + '"]'); if (e) e.open = true; })`);
  /** The words of the plan stand on the screen: each is a line of the table. */
  const shows = async (when, words) => {
    const text = (await main()).replace(/\s+/g, " ");
    for (const [what, wanted] of Object.entries(words)) compare(`${when}: ${what}`, wanted, text.includes(wanted) ? wanted : "not on the screen");
  };

  let year;
  let month;
  let today = 0;
  const ym = () => `${year}-${String(month).padStart(2, "0")}`;
  const date = (day) => `${ym()}-${String(day).padStart(2, "0")}`;
  /** As it is written on a bill: 17/1/2027. */
  const written = (day) => `${day}/${month}/${year}`;
  /** "17 January": as the screens say a day. */
  const spoken = (day) => new Intl.DateTimeFormat(MONTHS[lang], { day: "numeric", month: "long", timeZone: "UTC" }).format(new Date(`${date(day)}T00:00:00Z`));
  const wib = (at) => new Date((at + 7 * 3600) * 1000).toISOString();
  const now = async () => (await world.status()).now;
  const goTo = async (day) => {
    for (let n = 0; n < 70 && wib((await now()).at).slice(0, 10) < date(day); n++) await page.api("/practice/skip", { to: "day" });
    const { at, text } = await now();
    if (wib(at).slice(0, 10) !== date(day)) fail(`the clock is not on day ${day}: ${text}`);
    today = day;
    await page.waitText(text.split(",")[0]);
  };
  const picture = (name) => snap(world, `day-${String(today).padStart(2, "0")}-${name}`);
  const restart = async (screen) => {
    await world.crash();
    await world.restart();
    await world.nav(screen);
  };

  // ---- the bills ----

  const readings = () => page.eval(`[...document.querySelectorAll('[data-keep^="bill-"][data-keep$="-supplier"]')].map((e) => e.dataset.keep).join()`);
  const read = async (text) => {
    await world.nav("bills");
    await page.waitKept("bill-text");
    const before = await readings();
    await page.type("bill-text", text);
    await page.click("bill-read");
    await until(async () => { const seen = await readings(); return seen && seen !== before; }, "the bill to be read");
  };
  const bill = async (number) => (await get("/bills")).bills.find((b) => b.number === number) ?? fail(`no bill ${number}`);
  const add = async (number, wanted) => {
    const count = (await get("/bills")).bills.length;
    await page.click("bill-add");
    await until(async () => (await get("/bills")).bills.length === count + 1, `bill ${number} to be added`);
    compare(`bill ${number}, total`, wanted, (await bill(number)).total);
  };
  const MAKMUR = () => `Toko Makmur\nNota M-0412\nTanggal ${written(3)}\nJatuh tempo ${written(17)}\nTepung 4 sak x 350.000 = 1.400.000\nGula 10 kg x 17.500 = 175.000\nRagi 2 pak x 48.000 = 96.000\nTotal 1.671.000`;
  const GAS = (price) => `Agen Gas\nNota G-7\nTanggal ${written(12)}\nJatuh tempo ${written(26)}\nGas 3 tabung x ${price}`;
  /** What she paid and writes down: all of it, or an amount. */
  const pay = async (number, amount) => {
    const { id, open: before } = await bill(number);
    await page.waitKept(`bill-pay-${id}`);
    if (amount) {
      await page.type(`bill-pay-${id}`, String(amount));
      await page.click(`bill-pay-${id}-some`);
    } else await page.click(`bill-pay-${id}-all`);
    await until(async () => (await bill(number)).open < before, "the payment to be written down");
    return id;
  };

  const billDays = {
    3: () => step("day 3: the bill of Toko Makmur adds up, and the flour is said to cost more than on the last bill", async () => {
      await read(MAKMUR());
      await shows("day 3", { flour: rupiah(1_400_000), sugar: rupiah(175_000), yeast: rupiah(96_000), total: rupiah(1_671_000), "more a sack": rupiah(40_000), "the last price": rupiah(310_000), "the last bill": "M-0391", "up by": lang === "id" ? "12,9%" : "12.9%" });
      await picture("bill-read");
      await add("M-0412", 1_671_000);
    }),
    8: () => step("day 8: 12,5 kg of eggs", async () => {
      await read(`Pak Joko\nNota J-88\nTanggal ${written(8)}\nJatuh tempo ${written(22)}\nTelur 12,5 kg x 28.000`);
      await shows("day 8", { quantity: lang === "id" ? "12,5 kg" : "12.5 kg", total: rupiah(350_000) });
      await add("J-88", 350_000);
    }),
    12: () => step("day 12: a price that is ten times the last one is held, and typed again", async () => {
      const before = (await get("/bills")).bills.length;
      await read(GAS("220.000"));
      await shows("day 12", { "this price": rupiah(220_000), "the last price": rupiah(22_000), "it is held": w.bills.addAnyway });
      await picture("far-off");
      compare("day 12, bills added by themselves", 0, (await get("/bills")).bills.length - before);
      await read(GAS("22.000"));
      await add("G-7", 66_000);
    }),
    14: () => step("day 14: the same bill once more is said to be the same and is not added", async () => {
      const before = await get("/bills");
      await read(MAKMUR());
      await shows("day 14", { "it is held": w.bills.addAnyway, "the first one": "M-0412" });
      const same = await page.eval(`[...document.querySelectorAll("main li.attend")].map((e) => e.innerText).join(" ")`);
      compare("day 14, the same as the bill", "M-0412", same.includes("M-0412") ? "M-0412" : same);
      await picture("twice");
      const after = await get("/bills");
      compare("day 14, bills", before.bills.length, after.bills.length);
      compare("day 14, still open", before.open_text, after.open_text);
    }),
    16: () => step("day 16: two bills are due in seven days, and the yes needs the code and pays nothing", async () => {
      await world.nav("today");
      await page.waitText(rupiah(2_021_000));
      await picture("today");
      await world.nav("bills");
      await page.waitKept("bill-week-yes");
      const week = await get("/bills/week");
      compare("day 16, due this week", "M-0412 1671000, J-88 350000", week.items.map((i) => `${i.number} ${i.open}`).join(", "));
      await shows("day 16", { together: rupiah(2_021_000) });
      await page.click("bill-week-yes");
      await page.waitText(w.needCode);
      await page.type("bill-week-code", CODE);
      await page.click("bill-week-yes");
      await page.waitText(w.bills.saidYes, 40000);
      await picture("the-week");
      compare("day 16, still open after the yes", 2_087_000, (await get("/bills")).bills.reduce((sum, b) => sum + b.open, 0));
    }),
    17: () => step("day 17: Makmur is paid", async () => {
      await world.nav("bills");
      await pay("M-0412");
      compare("day 17, Makmur", "paid", (await bill("M-0412")).state);
    }),
    20: () => step("day 20: the program is killed and started again; a bill that does not add up says both sums", async () => {
      const before = JSON.stringify((await get("/bills")).bills);
      await restart("bills");
      compare("day 20, the bills after the restart", "the same", JSON.stringify((await get("/bills")).bills) === before ? "the same" : "others");
      await read(`Pak Joko\nNota J-91\nTanggal ${written(20)}\nJatuh tempo ${written(30)}\nTelur 10 kg x 28.000 = 280.000\nKotak 20 x 1.500 = 30.000\nTotal 320.000`);
      await shows("day 20", { "the lines": rupiah(310_000), written: rupiah(320_000), "it is held": w.bills.addAnyway });
      await picture("sum-off");
      await add("J-91", 310_000);
    }),
    22: () => step("day 22: a part of the eggs is paid, and more than what is open is refused", async () => {
      await world.nav("bills");
      const id = await pay("J-88", 200_000);
      compare("day 22, still open", 150_000, (await bill("J-88")).open);
      await page.type(`bill-pay-${id}`, "200000");
      await page.click(`bill-pay-${id}-some`);
      await page.until(`!!document.querySelector('main [data-alert]')`, "the refusal");
      compare("day 22, the refusal says", rupiah(150_000), (await page.eval(`document.querySelector('main [data-alert]').innerText`)).match(/Rp[\d.,]*\d/)?.[0]);
      await picture("more-than-open");
      await page.type(`bill-pay-${id}`, "");
    }),
    26: () => step("day 26: the gas is paid, and the eggs are late since day 22", async () => {
      await world.nav("bills");
      await pay("G-7");
      const { due_words: late } = await bill("J-88");
      await shows("day 26", { "the eggs": late });
      compare("day 26, late since", spoken(22), late.includes(spoken(22)) ? spoken(22) : late);
      compare("day 26, went out", PAGE.bills, (await get("/bills")).bills.flatMap((b) => b.payments).filter((p) => !p.taken_back && p.date.startsWith(ym())).reduce((sum, p) => sum + Number(p.amount_text.replace(/\D/g, "")), 0));
      // The list of day 16 was for seven days: what she paid of it is not "outside the list".
      compare("day 26, paid outside a list she said yes to", "", (await get("/bills")).bills.filter((b) => b.payments.some((p) => p.outside_list)).map((b) => b.number).join(", "));
      compare("day 26, still open", PAGE.openBills, (await get("/bills")).bills.reduce((sum, b) => sum + b.open, 0));
      await picture("bills");
    }),
  };

  // ---- the pay ----

  const view = () => get(`/pay/${ym()}`);
  const person = async (name) => (await view()).people.find((p) => p.name === name) ?? fail(`${name} is not on the pay`);
  const give = async (name, amount, reason) => {
    await world.nav("pay");
    await page.waitKept("pay-advance-box");
    await open("pay-advance-box");
    await page.choose("pay-advance-person", (await person(name)).id);
    await page.type("pay-advance-amount", amount);
    await page.type("pay-advance-reason", reason);
    await page.click("pay-advance-add");
    await until(async () => (await view()).advances.some((a) => a.reason === reason), "the advance to be written down");
    compare(`day ${today}, given to ${name}`, date(today), (await view()).advances.find((a) => a.reason === reason).date);
  };
  /** The figures on the card of this person, as the owner reads them. */
  const card = (name) => page.eval(`(() => { const e = [...document.querySelectorAll("main li.card")].find((x) => x.querySelector("h2")?.innerText === ${JSON.stringify(name)}); return [...e.querySelectorAll("dl dd")].map((x) => x.innerText); })()`);
  const mode = async (name) => {
    const { id } = await person(name);
    const at = `pay-${ym()}-${id}`;
    await page.waitKept(`${at}-kind`);
    await open(`${at}-how`);
    if ((await page.eval(`document.querySelector('[data-keep="${at}-kind"]').value`)) !== "daily") {
      await page.choose(`${at}-kind`, "daily");
      await page.eval(`document.querySelector('[data-keep="${at}-kind"]').dispatchEvent(new Event("change"))`);
    }
    await page.type(`${at}-rate`, PAY[name].rate);
    await page.type(`${at}-days`, PAY[name].days);
    await page.click(`${at}-save`);
    await until(async () => (await person(name)).mode.kind === "daily", `the days of ${name}`);
  };
  const line = async (name, kind, amount, reason) => {
    const { id, lines } = await person(name);
    const at = `pay-${ym()}-${id}-line`;
    await page.waitKept(`${at}-box`);
    await open(`${at}-box`);
    await page.choose(`${at}-kind`, kind);
    await page.type(`${at}-amount`, amount);
    await page.type(`${at}-reason`, reason);
    await page.click(`${at}-add`);
    await until(async () => (await person(name)).lines.length === lines.length + 1, `the line of ${name}`);
  };

  const payDays = {
    8: () => step("day 8: Dewi takes money before her pay", () => give("Dewi", "300.000", "Kasbon tanggal 8")),
    14: () => step("day 14: Rina takes more than she will earn", () => give("Rina", "600.000", "Kasbon tanggal 14")),
    25: () => step("day 25: the draft follows the days, the bonus, the cut and the advances", async () => {
      await world.nav("pay");
      for (const name of Object.keys(PAY)) await mode(name);
      await line("Dewi", "bonus", "150.000", "Lembur akhir pekan pernikahan");
      await line("Dewi", "advance", "300.000", "Kasbon tanggal 8");
      await line("Budi", "cut", "25.000", "Pulang cepat tanggal 12, sudah sepakat");
      await line("Rina", "advance", "600.000", "Kasbon tanggal 14");
      await page.waitText(rupiah(TOGETHER.pay));
      for (const [name, wanted] of Object.entries(PAY)) {
        const shown = await card(name);
        for (const [n, key] of ["base", "extra", "off", "pay"].entries()) compare(`${name}, ${key}`, rupiah(wanted[key]), shown[n]);
        compare(`${name}, stays open`, rupiah(wanted.left), (await person(name)).advance_open_after_text);
      }
      const { totals, check } = await view();
      for (const [key, field] of [["base", "base_text"], ["extra", "extra_text"], ["off", "taken_off_text"], ["pay", "pay_text"], ["left", "advance_open_text"]]) compare(`together, ${key}`, rupiah(TOGETHER[key]), totals[field]);
      compare("the second sum", TOGETHER.pay, check.second_total);
      await shows("day 25", { "together": rupiah(TOGETHER.pay), "the two sums agree": w.pay.agree, "Rina keeps open": rupiah(200_000) });
      await picture("draft");
    }),
    28: () => step("day 28: after a restart the same draft; the yes, each marked as paid, and three slips that nobody else gets", async () => {
      const before = (await view()).hash;
      await restart("pay");
      compare("day 28, the draft after the restart", before, (await view()).hash);
      await page.waitKept("pay-code");
      await page.type("pay-code", CODE);
      await page.click("pay-yes");
      await page.waitText(w.pay.saidYes, 40000);
      for (const name of Object.keys(PAY)) {
        const { id } = await person(name);
        await page.click(`pay-paid-${id}`);
        await until(async () => (await person(name)).paid_on === date(28), `${name} to be marked as paid`);
        await page.click(`pay-slip-${id}`);
        await page.waitKept("pay-slip-close");
        const slip = await page.eval(`document.querySelector('[data-keep="pay-slip-copy"]').parentElement.querySelector("p").innerText`);
        for (const key of ["base", "pay"]) compare(`the slip of ${name}, ${key}`, rupiah(PAY[name][key]), slip.includes(rupiah(PAY[name][key])) ? rupiah(PAY[name][key]) : "not on the slip");
        if (name === "Rina") {
          // "Advance Rp400.000 of Rp600.000": the line says what was taken off, so that the slip adds up.
          const off = slip.split("\n").find((x) => x.startsWith("- ")) ?? "no line";
          compare("the slip of Rina, advance taken off", rupiah(400_000), off.match(/Rp[\d.,]*\d/)?.[0]);
          await picture("slip");
        }
        await page.click("pay-slip-close");
        await until(async () => !(await page.has("pay-slip-close")), "the slip to close");
      }
      await picture("paid");
      const chat = (await world.chat()).threads.flatMap((t) => t.messages);
      const hand = (await get("/hand")).messages;
      compare("day 28, what left for anybody", 0, chat.length + hand.length);
    }),
  };

  // ---- what came in, and the page ----

  const paidBy = async (name) => {
    await world.nav("people");
    const p = (await get("/people")).people.find((x) => x.name === name);
    await page.click(`last-${p.alias}`);
    await until(async () => (await get("/people")).people.find((x) => x.name === name).last_paid, `${name} to be marked as paid`);
  };
  const cafeDays = {
    5: () => step("day 5: Cafe Melati has paid", () => paidBy("Cafe Melati")),
    9: () => step("day 9: Warung Tini has paid", () => paidBy("Warung Tini")),
    31: () => step("day 31: the page of the month has every figure of the plan", async () => {
      await world.nav("month");
      await page.waitKept("month-add");
      await page.type("month-note", "Penjualan di toko");
      await page.type("month-amount", "11.350.000");
      await page.click("month-add");
      await page.waitText(rupiah(PAGE.cameIn));
      await restart("month");
      await page.waitText(rupiah(PAGE.cameIn));
      const big = await page.eval(`[...document.querySelectorAll("main .figure-big .big")].map((e) => e.innerText)`);
      for (const [n, key] of ["cameIn", "wentOut", "leftOver"].entries()) compare(`the page, ${key}`, rupiah(PAGE[key]), big[n]);
      // The sum at the end of the head of each part.
      const heads = await page.eval(`[...document.querySelectorAll("main summary, main h3")].map((e) => e.innerText)`);
      for (const [key, title] of [["bills", w.month.bills], ["pay", w.month.pay], ["advances", w.month.advances], ["openBills", w.month.openBills], ["openPay", w.month.openPay], ["staffOwe", w.month.staffOwe]])
        compare(`the page, ${key}`, rupiah(PAGE[key]), heads.find((h) => h.startsWith(`${title} ·`))?.split(" · ").at(-1));
      await open("month-bills", "month-pay", "month-advances");
      await shows("the page", {
        "if all open is paid": rupiah(PAGE.ifPaid), Makmur: rupiah(1_671_000), "a part of the eggs": rupiah(200_000), gas: rupiah(66_000), "eggs still open": rupiah(150_000), "the second eggs": rupiah(310_000),
        "Cafe Melati": rupiah(1_800_000), "Warung Tini": rupiah(1_200_000), "counter sales": rupiah(11_350_000), "Dewi's pay": rupiah(2_190_000), "Budi's pay": rupiah(1_516_661),
      });
      const data = await get(`/month/${ym()}`);
      await shows("the page", { "what it is not": data.says, "the sales are typed": data.came_in.rows.find((r) => r.typed_id !== null).words });
      compare("the page, pay and advances", rupiah(PAGE.payAndAdvances), data.went_out_pay_and_advances_text);
      compare("base + extra - cut + not earned yet", TOGETHER.base + TOGETHER.extra - 25_000 + TOGETHER.left, data.went_out_pay.total + data.went_out_advances.total);
      await picture("month");
    }),
  };

  // ---- the walk ----

  const has = (name) => parts.includes(name);
  await begin(world);
  await step("a bakery with three helpers, two cafes that buy on account and two older bills, on day 3 of a month of 31 days", async () => {
    // The first month after today that has 31 days: the story needs them.
    const first = new Date(`${wib((await now()).at).slice(0, 7)}-01T00:00:00Z`);
    do first.setUTCMonth(first.getUTCMonth() + 1);
    while (new Date(Date.UTC(first.getUTCFullYear(), first.getUTCMonth() + 1, 0)).getUTCDate() !== 31);
    [year, month] = [first.getUTCFullYear(), first.getUTCMonth() + 1];
    const api = async (route, body) => {
      const got = await page.api(route, body);
      if (!got.ok) fail(`${route} was refused: ${JSON.stringify(got.data)}`);
      return got.data;
    };
    if (has("bills")) {
      const earlier = wib((await now()).at).slice(0, 10);
      for (const text of [`Toko Makmur\nNota M-0391\nTanggal ${earlier}\nJatuh tempo ${earlier}\nTepung 4 sak x 310.000`, `Agen Gas\nNota G-5\nTanggal ${earlier}\nJatuh tempo ${earlier}\nGas 3 tabung x 22.000`]) {
        await api("/bills", { text });
        const { id, open: all } = (await get("/bills")).bills.find((b) => b.open > 0);
        await api(`/bills/${id}`, { pay: all });
      }
    }
    if (has("pay")) for (const name of Object.keys(PAY)) await api("/lists/pay", { name, number: 1_500_000 });
    await goTo(3);
    if (has("month")) for (const [name, amount] of [["Cafe Melati", 1_800_000], ["Warung Tini", 1_200_000]]) await api("/people", { name, due_day: 4, amount });
  });
  const days = [has("bills") && billDays, has("pay") && payDays, has("month") && cafeDays].filter(Boolean);
  for (let day = 3; day <= 31; day++) {
    const things = days.map((d) => d[day]).filter(Boolean);
    if (!things.length) continue;
    await goTo(day);
    for (const thing of things) await thing();
  }

  await step("no difference between the plan and Reeve, and the program called nobody", async () => {
    const wrong = table.filter((t) => t.wanted !== t.shown);
    const wide = Math.max(...table.map((t) => t.what.length));
    for (const t of table) console.log(`      ${t.wanted === t.shown ? " " : "≠"} ${t.what.padEnd(wide)}  ${t.wanted}${t.wanted === t.shown ? "" : `   Reeve: ${t.shown}`}`);
    if (wrong.length) fail(`${wrong.length} of ${table.length} figures differ from the plan`);
    if (world.program.proc.exitCode !== null || world.program.proc.signalCode !== null) fail("the program has ended");
  });
}
