// T-UX-972: the month, in a real browser window, as an owner uses it. It is run by
// scripts/e2e/runnable-reeve.mjs (`--only walk-month`, with `--view desktop|phone|phone-big` and
// `--pictures <folder>`). Every name, bill and sum is invented practice data.

/** The month of the practice clock, `YYYY-MM`, as the owner reads it. */
const monthOf = (at) => new Date((at + 7 * 3600) * 1000).toISOString().slice(0, 7);

export async function walkMonth(world, { step, snap, fail, begin, CODE }) {
  const { page, w, lang } = world;
  const m = w.month;
  await begin(world);
  const status = await world.status();
  const ym = monthOf(status.now.at);
  const api = async (route, body) => {
    const got = await page.api(route, body);
    if (!got.ok) fail(`${route} was refused: ${JSON.stringify(got.data)}`);
    return got.data;
  };

  await step("the screen of the month is one press away, says what it is not, and has one next step for an empty month", async () => {
    await world.nav("month");
    await page.waitKept("month-add");
    const shown = await page.waitText(m.nothing);
    const page0 = await api(`/month/${ym}`);
    if (!shown.includes(page0.says)) fail("the words saying what it is not are missing");
    if (!shown.includes(m.nextEmpty)) fail("an empty month has no next step");
    await snap(world, "1-empty");
  });

  await step("bills, pay and an advance that were told to Reeve are counted by themselves", async () => {
    for (const [name, number] of [["Dewi", 2340000], ["Budi", 1500000]]) await api("/lists/pay", { name, number });
    await api("/bills", { text: `Supplier: Toko Makmur\nNumber: M-0412\nDate: ${ym}-01\nDue: ${ym}-28\nFlour; 4 sack; 350.000; 1.400.000\nSugar; 10 kg; 17.500\nTotal: 1.575.000` });
    await api("/bills", { text: `Supplier: Pak Joko\nNumber: J-88\nDate: ${ym}-01\nDue: ${ym}-28\nEggs; 12 kg; 28.000` });
    await api("/bills/B001", { pay: 1575000 });
    await api("/pay/advances", { person: "pay-1", amount: 300000, reason: "Advance in cash", date: `${ym}-01` });
    const pay = await api(`/pay/${ym}`);
    await api(`/pay/${ym}/approve`, { hash: pay.hash, owner_code: CODE });
    await api(`/pay/${ym}/paid/pay-2`, { paid: true });
    await page.waitText(m.bills);
    const text = await page.text();
    const now = await api(`/month/${ym}`);
    for (const words of [now.went_out_text, now.left_text, now.went_out_bills.total_text, now.went_out_pay.total_text, now.open_pay.total_text, now.open_bills.total_text]) {
      // A sum below nothing is drawn with a real minus sign.
      if (!text.includes(words.replace(/^-/, "\u2212"))) fail(`"${words}" is not on the screen`);
    }
    if (!text.includes(m.nextBills.replace("{n}", now.open_bills.count))) fail("the next step does not say how many bills are open");
    await snap(world, "2-counted");
  });

  await step("the owner types what came in, sees it said to be typed and not checked, and the figures move", async () => {
    await page.click("month-add");
    await page.waitText(w.needNote);
    await page.type("month-note", "Counter sales");
    await page.click("month-add");
    await page.waitText(w.needAmount);
    await page.type("month-amount", "11.350.000");
    await page.click("month-add");
    await page.waitText("Rp11,350,000".replace(/,/g, lang === "id" ? "." : ","));
    const now = await api(`/month/${ym}`);
    const row = now.came_in.rows.find((r) => r.typed_id !== null);
    if (!row || row.amount !== 11350000) fail("the typed line is not in the month");
    const text = await page.text();
    if (!text.includes(row.words)) fail("a typed line is not said to be typed");
    if ((await page.eval(`document.querySelector('[data-keep="month-note"]').value`)) !== "") fail("the box was not emptied");
    await snap(world, "3-typed");
  });

  await step("the owner changes the typed line, then takes it away, and the figures follow", async () => {
    const id = (await api(`/month/${ym}`)).came_in.rows.find((r) => r.typed_id !== null).typed_id;
    await page.click(`month-edit-${id}`);
    await page.type(`month-amount-${id}`, "12000000");
    await snap(world, "4-changing");
    await page.click(`month-save-${id}`);
    await page.until(`document.body.innerText.includes(${JSON.stringify(lang === "id" ? "Rp12.000.000" : "Rp12,000,000")})`, "the changed sum");
    if ((await api(`/month/${ym}`)).came_in.total !== 12000000) fail("the change did not reach the month");
    await page.click(`month-edit-${id}`).catch(() => {});
    await page.click(`month-remove-${id}`);
    await page.until(`!document.querySelector('[data-keep="month-remove-${id}"]')`, "the line to go");
    if ((await api(`/month/${ym}`)).came_in.count !== 0) fail("the line was not taken away");
    await page.click("month-add").catch(() => {});
    await page.type("month-note", "Counter sales");
    await page.type("month-amount", "11350000");
    await page.click("month-add");
    await page.until(`document.body.innerText.includes(${JSON.stringify(lang === "id" ? "Rp11.350.000" : "Rp11,350,000")})`, "the new line");
  });

  await step("the month before is empty and says so, and one press brings the owner back to this month", async () => {
    await page.click("month-before");
    await page.waitText(m.nothing);
    await snap(world, "5-month-before");
    await page.click("month-now");
    await page.waitText(m.bills);
    await page.waitKept("month-add");
  });

  await step("the plain text to copy is on the screen and has the same words as the page", async () => {
    await page.click("month-copy");
    const now = await api(`/month/${ym}`);
    const shown = await page.eval(`document.getElementById("month-text").innerText`);
    if (shown.replace(/\s+/g, " ").trim() !== now.text.replace(/\s+/g, " ").trim()) fail("the text to copy is not the text of the month");
    if (!shown.includes(now.says)) fail("the text to copy does not say what it is not");
    await snap(world, "6-text-to-copy");
  });

  await step("the open bills lead to the bills screen in one press", async () => {
    await page.click("month-go-bills");
    await page.waitKept("bill-read");
  });
}
