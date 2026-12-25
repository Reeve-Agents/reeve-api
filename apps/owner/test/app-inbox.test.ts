import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// The decision inbox of Runnable Reeve (T-UX-942), fed with the frozen example data. A screen is
// plain objects until it is drawn, so it can be read here without a browser.
const ROOT = path.resolve(import.meta.dirname, "../../..");
const APP = path.join(ROOT, "apps/owner/app");
const load = async (name: string) => import(pathToFileURL(path.join(APP, name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));

interface Node {
  tag: string;
  attrs: Record<string, unknown>;
  children: (Node | string | number)[];
}

const { inbox, decide, ordered } = await load("inbox.js");
const { WORDS } = await load("words.js");
const { draw } = await load("ui.js");

const all = (node: Node | string | number): Node[] =>
  typeof node === "object" ? [node, ...node.children.flatMap(all)] : [];
const text = (node: Node | string | number): string =>
  typeof node === "object" ? node.children.map(text).join(" ") : String(node);
const actions = { choose: () => {}, answer: () => {}, write: () => {} };
const view = { chosen: null as string | null, problem: null, locked: false };
const cardOf = (screen: Node) => all(screen).find((n) => n.tag === "article")!;
const buttonsOf = (node: Node) => all(node).filter((n) => n.tag === "button");

describe("decision inbox (T-UX-942)", () => {
  const decisions = example("decisions");

  it("shows each decision with its question, options, cost and what silence does (EN and ID)", () => {
    for (const lang of ["en", "id"]) {
      const data = decisions[lang];
      const w = WORDS[lang];
      for (const d of data.open) {
        const card = cardOf(inbox(data, { ...view, chosen: d.id }, w, actions));
        const shown = text(card);
        for (const part of [d.question, d.reason, d.impact, d.risk, d.cost, d.explain, d.if_silent, d.undo, d.deadline.text]) {
          expect(shown).toContain(part);
        }
        // Who has paid is a fact: Reeve recommends no answer, and the other presses are the people.
        if (d.kind === "who_paid") {
          for (const row of d.unpaid) expect(shown).toContain(row.text);
          expect(d.options.map((o: { recommended: boolean }) => o.recommended)).toEqual([false]);
          continue;
        }
        expect(d.options.length).toBeGreaterThanOrEqual(2);
        expect(d.options.length).toBeLessThanOrEqual(4);
        for (const option of d.options) expect(shown).toContain(option.label);
        const main = buttonsOf(card).filter((b) => String(b.attrs.class).includes("btn-main"));
        expect(main).toHaveLength(1);
        expect(text(main[0]!)).toContain(d.options.find((o: { recommended: boolean }) => o.recommended).label);
        // Marked in words too, not by colour alone.
        expect(text(main[0]!)).toContain(w.recommended);
        for (const message of d.messages) expect(shown).toContain(message.text);
        if (d.customer) {
          expect(shown).toContain(d.customer.wrote);
          // The exact answer behind each button is on it.
          for (const suggestion of d.customer.suggestions) expect(buttonsOf(card).map(text).join("|")).toContain(suggestion);
        }
      }
    }
  });

  it("puts what runs out this morning first, then a waiting customer, then the soonest deadline, and lists the rest under it", () => {
    const data = decisions.en;
    expect(ordered(data.open).map((d: { kind: string }) => d.kind)).toEqual(["who_paid", "customer_asks", "approve_automation", "send_messages", "for_you", "send_messages", "more_trust", "look_at_answer"]);
    const screen = inbox(data, view, WORDS.en, actions);
    expect(cardOf(screen).attrs["data-decision"]).toBe("paid-rent-reminders-2027-01-29");
    const rows = buttonsOf(screen).filter((b) => b.attrs.class === "row").map(text);
    expect(rows).toHaveLength(7);
    expect(rows[1]).toContain("Approve this automation?");
    expect(text(screen)).toContain(data.closed[0].question);
    expect(text(inbox({ ...data, open: [] }, view, WORDS.en, actions))).toContain("Nothing waits for you.");
  });

  it("has one press for each person who has not paid, on the question and beside each message (EN and ID)", () => {
    for (const [lang, label] of [["en", "Already paid"], ["id", "Sudah bayar"]] as const) {
      const [who, run, post] = ["who_paid", "send_messages", "send_messages"].map((kind, i) =>
        decisions[lang].open.filter((d: { kind: string }) => d.kind === kind)[i === 2 ? 1 : 0]);
      for (const d of [who, run]) {
        const calls: unknown[] = [];
        const spy = { ...actions, paid: (one: { id: string }, alias: string) => calls.push([one.id, alias]) };
        const card = cardOf(inbox(decisions[lang], { ...view, chosen: d.id }, WORDS[lang], spy));
        const presses = buttonsOf(card).filter((b) => text(b) === label);
        // Read out with the name, because the label alone is the same for everybody.
        expect(presses.map((b) => b.attrs["aria-label"])).toEqual(d.unpaid.map((p: { name: string }) => `${label}: ${p.name}`));
        for (const press of presses) (press.attrs.onclick as () => void)();
        expect(calls).toEqual([[d.id, "K01"], [d.id, "K02"]]);
      }
      expect(buttonsOf(cardOf(inbox(decisions[lang], { ...view, chosen: post.id }, WORDS[lang], actions))).map(text)).not.toContain(label);
    }
  });

  it("asks for the owner code only to approve, and says it is not a passkey", () => {
    for (const d of decisions.en.open) {
      const card = cardOf(inbox(decisions.en, { ...view, chosen: d.id }, WORDS.en, actions));
      const codes = all(card).filter((n) => n.tag === "input" && n.attrs.type === "password");
      expect(codes).toHaveLength(d.needs_code ? 1 : 0);
      if (d.needs_code) {
        expect(codes[0]!.attrs.autocomplete).toBe("off");
        expect(text(card)).toContain("It is not a passkey: anyone who knows the code can approve.");
      }
    }
  });

  it("sends what the frozen requests show, and says what is missing instead of sending", () => {
    const [approve, send, ask] = decisions.en.open;
    expect(decide(send, "send", { leaveOut: ["K02"] })).toEqual({ body: example("decision-answer").request });
    expect(decide(approve, "approve", { code: "482915" })).toEqual({ body: example("decision-approve").request });
    expect(decide(approve, "approve", { code: " " })).toEqual({ missing: "needCode" });
    // Saying no needs no code, and a code typed earlier is not sent along.
    expect(decide(approve, "not_yet", { code: "000000" }).body.owner_code).toBeNull();
    expect(decide(send, "send", { leaveOut: ["K01", "K02"] })).toEqual({ missing: "nobody" });
    expect(decide(send, "dont_send", { leaveOut: ["K02"] }).body.leave_out).toEqual([]);
    expect(decide(ask, "own_words", { text: "  " })).toEqual({ missing: "needText" });
    expect(decide(ask, "own_words", { text: " The 5th is fine. " }).body.text).toBe("The 5th is fine.");
    expect(decide(ask, "first", { text: "typed but not chosen" }).body.text).toBeNull();
  });

  it("opens a box for an own answer only when asked, then says it sends it (EN and ID)", () => {
    for (const [lang, sendLabel] of [["en", "Send my answer"], ["id", "Kirim jawaban saya"]] as const) {
      const data = decisions[lang];
      const ask = data.open.find((d: { can_write: boolean }) => d.can_write);
      const open = ask.options.find((o: { answer: string }) => o.answer === "own_words").label;
      const calls: unknown[][] = [];
      const spy = { ...actions, write: (id: string) => calls.push(["write", id]), answer: (_: unknown, a: string) => calls.push(["answer", a]) };
      const boxes = (card: Node) => all(card).filter((n) => n.tag === "textarea");
      const press = (card: Node, label: string) => (buttonsOf(card).find((b) => text(b) === label)!.attrs.onclick as () => void)();

      const before = cardOf(inbox(data, { ...view, chosen: ask.id }, WORDS[lang], spy));
      expect(boxes(before)).toHaveLength(0);
      press(before, open);
      expect(calls).toEqual([["write", ask.id]]);

      const after = cardOf(inbox(data, { ...view, chosen: ask.id, writing: ask.id }, WORDS[lang], spy));
      expect(boxes(after)).toHaveLength(1);
      expect(buttonsOf(after).map(text)).not.toContain(open);
      press(after, sendLabel);
      expect(calls[1]).toEqual(["answer", "own_words"]);
    }
  });

  it("keeps what silence does in sight and the rest behind one 'Explain first'", () => {
    for (const lang of ["en", "id"]) {
      for (const d of decisions[lang].open) {
        const card = cardOf(inbox(decisions[lang], { ...view, chosen: d.id }, WORDS[lang], actions));
        const folds = all(card).filter((n) => n.tag === "details" && text(n).includes(d.explain));
        expect(folds).toHaveLength(1);
        for (const part of [d.impact, d.undo, d.risk, d.cost]) expect(text(folds[0]!)).toContain(part);
        // Outside every fold: what happens with no answer.
        const sight = (n: Node | string | number): string =>
          typeof n !== "object" ? String(n) : n.tag === "details" ? "" : n.children.map(sight).join(" ");
        expect(sight(card)).toContain(d.if_silent);
        for (const part of [d.impact, d.cost, d.explain]) expect(sight(card)).not.toContain(part);
      }
    }
  });

  it("keeps the question, the text and the buttons together, and the check under 'Explain first'", () => {
    const approve = decisions.en.open.find((d: { kind: string }) => d.kind === "approve_automation");
    const checked = approve.about[3];
    const card = cardOf(inbox(decisions.en, { ...view, chosen: approve.id }, WORDS.en, actions));
    const shown = text(card);
    // The text is read with words where a name or an amount is filled in later, not with braces.
    const before = approve.about[2].text.split("{")[0];
    expect(shown.indexOf(before)).toBeGreaterThan(-1);
    expect(shown.indexOf(before)).toBeLessThan(shown.indexOf("Not yet"));
    expect(shown).not.toMatch(/\{(name|amount|due_date)\}/);
    const slots = all(card).filter((n) => n.attrs.class === "slot").map(text);
    expect(slots).toContain("name");
    // How to stop it is read before the fold is opened.
    expect(all(card).some((n) => n.tag === "p" && text(n) === approve.undo)).toBe(true);
    expect(shown.indexOf(approve.reason)).toBeGreaterThan(shown.indexOf("Not yet"));
    expect(all(card).filter((n) => n.tag === "details").map(text).join()).toContain(checked.text);
    // What an approval takes the place of comes after the check in the list, and stays in sight.
    const replacing = { ...approve, about: [...approve.about, { label: "Takes the place of", text: "Old reminders 08:00." }] };
    const front = text(cardOf(inbox({ ...decisions.en, open: [replacing] }, view, WORDS.en, actions)));
    expect(front.indexOf("Old reminders 08:00.")).toBeLessThan(front.indexOf("Not yet"));
  });

  it("shows the limits of running by itself before the buttons, and the history under 'Explain first'", () => {
    for (const lang of ["en", "id"]) {
      const offer = decisions[lang].open.find((d: { kind: string }) => d.kind === "more_trust");
      const card = cardOf(inbox(decisions[lang], { ...view, chosen: offer.id }, WORDS[lang], actions));
      const shown = text(card);
      expect(offer.about).toHaveLength(3);
      for (const part of offer.about) expect(shown.indexOf(part.text)).toBeLessThan(shown.indexOf(offer.options[0].label));
      for (const part of offer.about) expect(shown.indexOf(part.text)).toBeGreaterThan(-1);
      const folds = all(card).filter((n) => n.tag === "details").map(text).join();
      expect(folds).toContain(offer.reason);
      for (const part of offer.about) expect(folds).not.toContain(part.text);
    }
  });

  it("says at a glance that a card has a reason of its own to ask, and which (EN and ID)", () => {
    for (const [lang, asked] of [["en", "Please look at this one"], ["id", "Mohon lihat yang ini"]] as const) {
      const send = decisions[lang].open.find((d: { kind: string }) => d.kind === "send_messages");
      const why = { label: "Budi Contoh", text: "This could not leave on its day, so Reeve asks you again." };
      const data = { ...decisions[lang], open: [{ ...send, about: [why] }] };
      const card = cardOf(inbox(data, view, WORDS[lang], actions));
      const shown = text(card);
      expect(shown).toContain(asked);
      expect(shown.indexOf(why.text)).toBeLessThan(shown.indexOf(send.options[1].label));
      // Information, not a fault: not drawn like an error.
      expect(all(card).some((n) => n.attrs.class === "attend" && text(n).includes(why.text))).toBe(true);
      expect(all(card).some((n) => n.attrs.class === "problem")).toBe(false);
      expect(text(cardOf(inbox(decisions[lang], { ...view, chosen: send.id }, WORDS[lang], actions)))).not.toContain(asked);
    }
  });

  it("keeps a risk that cannot be taken back in sight, above the buttons", () => {
    // Sending a message again can deliver it twice.
    const unsure = { ...decisions.en.open[1], id: "unsure-1", kind: "not_sure_it_arrived", risk: "They may get it twice.", messages: [] };
    const card = cardOf(inbox({ ...decisions.en, open: [unsure] }, view, WORDS.en, actions));
    const shown = text(card);
    expect(shown.indexOf(unsure.risk)).toBeGreaterThan(-1);
    expect(shown.indexOf(unsure.risk)).toBeLessThan(shown.indexOf(unsure.options[0].label));
    expect(all(card).filter((n) => n.tag === "details").map(text).join()).not.toContain(unsure.risk);
  });

  it("cannot be answered while Reeve is stopped or not reachable", () => {
    for (const d of decisions.en.open) {
      const card = cardOf(inbox(decisions.en, { ...view, chosen: d.id, locked: true }, WORDS.en, actions));
      for (const button of buttonsOf(card)) expect(button.attrs.disabled).toBe(true);
    }
  });

  it("only ever writes outside text as text", () => {
    for (const file of fs.readdirSync(APP).filter((f) => f.endsWith(".js"))) {
      expect(fs.readFileSync(path.join(APP, file), "utf8"), file).not.toMatch(/innerHTML|outerHTML|insertAdjacentHTML|document\.write|eval\(/);
    }
    const hostile = `"><img src=x onerror=alert(1)><script>alert(2)</script>`;
    const data = JSON.parse(JSON.stringify(decisions.en), (key, value) =>
      typeof value === "string" && !["id", "kind", "answer", "from", "alias"].includes(key) ? hostile : value);
    const made: string[] = [];
    const doc = {
      createTextNode: (value: string) => value,
      createElement: (tag: string) => {
        made.push(tag);
        return { setAttribute: (name: string) => expect(name).not.toMatch(/^on|href|src|style/), addEventListener: () => {}, append: () => {} };
      },
    };
    for (const d of data.open) draw(inbox(data, { ...view, chosen: d.id }, WORDS.en, actions), doc);
    expect(made).not.toContain("img");
    expect(made).not.toContain("script");
  });
});
