// The auditor's look at the money screens (T-UX-970, T-UX-971, T-UX-972): markup and very long words
// in the fields of bills, pay and the month, shown in a real window. Nothing of it may run or become
// part of the page, and nothing may be wider than the window. Run by runnable-reeve.mjs:
//   node scripts/e2e/runnable-reeve.mjs --only walk-hostile --view phone-big --pictures <folder>
// Every name and sum is invented.

const MARKUP = '<img src=x onerror="window.__ran=1"><script>window.__ran=1</script>';
// Without a place to break: the worst a word can be on a narrow screen. A name has at most 60.
const EIGHTY = "Namayangsangatpanjangsekali".repeat(3).slice(0, 80);
const LONG = EIGHTY.slice(0, 60);
const REASON = `${MARKUP} {{x}} &amp;`;

const monthOf = (at) => new Date((at + 7 * 3600) * 1000).toISOString().slice(0, 7);

export async function walkHostile(world, { step, snap, fail, begin, CODE }) {
  const { page } = world;
  await begin(world);
  const ym = monthOf((await world.status()).now.at);
  const api = async (route, body) => page.api(route, body);
  const must = async (route, body) => {
    const got = await api(route, body);
    if (!got.ok) fail(`${route} was refused: ${JSON.stringify(got.data)}`);
    return got.data;
  };

  /** Nothing from a field runs or is built into the page, and the page is as wide as the window. */
  const clean = async (where) => {
    const seen = await page.eval(
      `({ ran: window.__ran === 1, built: document.querySelectorAll('img[src="x"], main script').length, wide: document.documentElement.scrollWidth - window.innerWidth })`,
    );
    if (seen.ran) fail(`${where}: the markup ran`);
    if (seen.built) fail(`${where}: the markup became part of the page`);
    if (seen.wide > 1) world.findings.push(`${where}: the page is ${seen.wide}px wider than the window`);
  };
  const open = async (screen, kept) => {
    await world.nav(screen);
    await page.waitKept(kept);
    await page.eval(`document.querySelectorAll("main details").forEach((d) => (d.open = true))`);
  };

  await step("a pasted bill with markup and long words is shown as words", async () => {
    await open("bills", "bill-read");
    await page.type("bill-text", `Supplier: Toko ${MARKUP}\nNumber: H-0\nDate: ${ym}-01\nDue: ${ym}-28\n${LONG}; 1 pcs; 1000`);
    await page.click("bill-read");
    await page.until(`document.querySelector("main").innerText.length > 200`, "the reading");
    await clean("bills, read");
    await snap(world, "1-bill-read");
    const got = await api("/bills", { text: `Supplier: ${LONG}\nNumber: H-1\nDate: ${ym}-01\nDue: ${ym}-28\n${MARKUP}; 1 pcs; 1000` });
    if (got.ok && got.data.id) await must(`/bills/${got.data.id}`, { note: REASON });
    await open("bills", "bill-read");
    await clean("bills, list");
    await snap(world, "2-bills");
  });

  await step("a long name and a reason with markup on the pay, and its slip, are words", async () => {
    const eighty = await api("/lists/pay", { name: EIGHTY, number: 1000000 });
    if (eighty.ok) fail("a name of 80 characters was taken");
    await must("/lists/pay", { name: LONG, number: 1000000 });
    await must("/pay/advances", { person: "pay-1", amount: 1000, reason: REASON, date: `${ym}-01` });
    await must(`/pay/${ym}/person/pay-1`, { add_line: { kind: "bonus", amount: 5000, reason: REASON } });
    await open("pay", "pay-advance-reason");
    await clean("pay");
    if (!(await page.text()).includes("<img src=x")) fail("the reason is not on the screen as it was written");
    await snap(world, "3-pay");
    const slip = (await page.kept()).find((k) => k.includes("slip"));
    if (!slip) fail("no button for the slip");
    await page.click(slip);
    await page.until(`document.querySelector("main").innerText.includes(${JSON.stringify(LONG.slice(0, 20))} + "") && /minimum|upah/i.test(document.querySelector("main").innerText)`, "the slip");
    await clean("slip");
    await snap(world, "4-slip");
    const view = (await api(`/pay/${ym}`)).data;
    await must(`/pay/${ym}/approve`, { hash: view.hash, owner_code: CODE });
    await must(`/pay/${ym}/paid/pay-1`, { paid: true });
  });

  await step("a typed note with markup on the month, and the text to copy, are words", async () => {
    await must(`/month/${ym}/typed`, { note: MARKUP.slice(0, 80), amount: 2000 });
    await must(`/month/${ym}/typed`, { note: LONG, amount: 3000 });
    await open("month", "month-add");
    await clean("month");
    await snap(world, "5-month");
    await page.click("month-copy");
    await page.until(`!!document.getElementById("month-text")`, "the text to copy");
    await clean("month, text to copy");
    await snap(world, "6-month-copy");
  });
}
