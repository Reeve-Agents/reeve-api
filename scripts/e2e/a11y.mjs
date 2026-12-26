// A screen for somebody who cannot see it, or not well (T-UX-602). The walk asks this of every
// screen it takes a picture of, so that a new screen cannot forget it. The names and headings are
// read from the tree Chrome hands a screen reader; the contrast from the colours the page uses.
// Nothing on the computer is switched on or changed for it.

/** What a person presses or fills in. */
const CONTROLS = new Set(["button", "link", "textbox", "combobox", "checkbox", "radio", "spinbutton", "DisclosureTriangle", "Date", "InputTime"]);

/** A word that says what to do and not to what: alone it tells a listener nothing. */
const BARE = new Set([
  "save", "add", "add it", "remove", "change", "change it", "stop", "cancel", "yes", "no", "copy", "later", "go on", "send", "open", "back", "take it back", "write it down", "read it", "use these", "drop this",
  "simpan", "tambah", "tambahkan", "hapus", "ubah", "batalkan", "ya", "tidak", "salin", "nanti", "lanjut", "kirim", "buka", "kembali", "catat", "baca", "pakai ini",
]);

/** The tree as a list in reading order, without what a screen reader is not told. */
async function tree(page) {
  await page.send("Accessibility.enable");
  const { nodes } = await page.send("Accessibility.getFullAXTree");
  const byId = new Map(nodes.map((n) => [n.nodeId, n]));
  const out = [];
  const walk = (node) => {
    if (!node) return;
    if (!node.ignored) out.push(node);
    // The parts of the browser's own date box (day, month, year) are named by the box they are in.
    if (/^(Date|DateTime|InputTime)$/.test(node.role?.value)) return;
    for (const id of node.childIds || []) walk(byId.get(id));
  };
  walk(nodes.find((n) => !n.parentId));
  return out;
}

const value = (x) => x?.value ?? "";
const property = (node, name) => node.properties?.find((p) => p.name === name)?.value?.value;

/** Every control has a name, and one that is enough on its own. */
export function names(nodes) {
  const found = [];
  const seen = new Map();
  for (const node of nodes) {
    const role = value(node.role);
    if (!CONTROLS.has(role)) continue;
    const name = String(value(node.name)).trim();
    if (!name) found.push(`a ${role} has no name`);
    else if (BARE.has(name.toLowerCase())) found.push(`"${name}" does not say what (${role})`);
    else seen.set(`${role} "${name}"`, (seen.get(`${role} "${name}"`) || 0) + 1);
  }
  for (const [what, n] of seen) if (n > 1) found.push(`${n} times the same ${what}`);
  return found;
}

/** One title, then no level left out. */
export function headings(nodes) {
  const found = [];
  let last = 0;
  for (const node of nodes) {
    if (value(node.role) !== "heading") continue;
    const level = property(node, "level");
    const name = String(value(node.name)).slice(0, 40);
    if (!last && level !== 1) found.push(`the first heading "${name}" is of level ${level}`);
    else if (level > last + 1) found.push(`the heading "${name}" jumps from level ${last} to ${level}`);
    last = level;
  }
  if (!last) found.push("there is no heading");
  return found;
}

/** Said once: what speaks by itself stands outside what is drawn again. */
function spoken() {
  const drawn = [...document.querySelectorAll("#app [role=alert], #app [role=status], #app [aria-live]")];
  const read = (e) => {
    const without = e.cloneNode(true);
    for (const hidden of without.querySelectorAll("[aria-hidden=true]")) hidden.remove();
    return without.textContent.trim();
  };
  // Words that came earlier and still stand were read then; the box holds only what is new.
  const quiet = [...document.querySelectorAll("#app .problem")].filter((e) => e.getClientRects().length && read(e) && !e.closest("[data-alert]") && !document.getElementById("alert")?.textContent.includes(read(e)));
  return [
    ...drawn.map((e) => `"${e.innerText.slice(0, 40)}" would be read out again each time the screen is drawn`),
    ...quiet.map((e) => `"${read(e).slice(0, 60)}" is not read out`),
  ];
}

/** Text against what is behind it: at least 4.5 to 1. What is switched off is left out. */
function contrast() {
  const parse = (c) => {
    const [r, g, b, a = 1] = (c.match(/[\d.]+/g) || [0, 0, 0, 0]).map(Number);
    return { r, g, b, a };
  };
  const over = (top, under) => ({ r: top.r * top.a + under.r * (1 - top.a), g: top.g * top.a + under.g * (1 - top.a), b: top.b * top.a + under.b * (1 - top.a), a: 1 });
  const light = ({ r, g, b }) => {
    const one = (v) => (v / 255 <= 0.03928 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4);
    return 0.2126 * one(r) + 0.7152 * one(g) + 0.0722 * one(b);
  };
  const behind = (e) => {
    const layers = [];
    for (let at = e; at; at = at.parentElement) {
      const c = parse(getComputedStyle(at).backgroundColor);
      if (c.a > 0) layers.push(c);
      if (c.a >= 1) break;
    }
    return layers.reduceRight((under, top) => over(top, under), parse(getComputedStyle(document.body).backgroundColor));
  };
  const found = new Set();
  for (const e of document.querySelectorAll("body *")) {
    const words = [...e.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent).join("").trim();
    if (!words || !e.getClientRects().length || e.closest(":disabled") || e.closest("option") || e.getBoundingClientRect().width <= 1) continue;
    const back = behind(e);
    const front = over(parse(getComputedStyle(e).color), back);
    const [a, b] = [light(front), light(back)].sort((x, y) => y - x);
    const ratio = (a + 0.05) / (b + 0.05);
    if (ratio < 4.5) found.add(`"${words.slice(0, 40)}" has a contrast of ${ratio.toFixed(1)} to 1`);
  }
  return [...found];
}

/** Everything that is wrong on the screen as it is now. */
export async function unseen(page) {
  const nodes = await tree(page);
  return [...names(nodes), ...headings(nodes), ...(await page.eval(`(${spoken})()`)), ...(await page.eval(`(${contrast})()`))];
}

/**
 * Labels of the other language on the screen (W6-4R-10). `words` are the screens' own tables and
 * `same` the few words that are the same in both.
 */
export async function otherLanguage(page, words, same) {
  const lang = await page.eval("document.documentElement.lang");
  const others = new Set();
  const all = (value) => {
    if (typeof value === "string") others.add(value.trim());
    else if (value && typeof value === "object") Object.values(value).forEach(all);
  };
  all(words[lang === "en" ? "id" : "en"]);
  for (const word of same) others.delete(word);
  const shown = await page.eval(`[...document.querySelectorAll("#app :is(label, button, summary, h1, h2, h3, h4, legend, option, th, dt, p, small, a, b, [placeholder], [aria-label])")].flatMap((e) => [e.textContent, e.getAttribute("placeholder"), e.getAttribute("aria-label")]).filter(Boolean).map((t) => t.trim())`);
  return [...new Set(shown.filter((text) => others.has(text)))];
}
