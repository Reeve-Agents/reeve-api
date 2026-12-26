import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";

// The screen for email (T-UX-750): the way a person gets texts, and the press that sends by email.
// Fed with the frozen example data; the parts the examples do not hold are written here, in the
// shape the program gives (`HandByEmail`, `PersonRow.way`).
const ROOT = path.resolve(import.meta.dirname, "../../..");
const load = async (name: string) => import(pathToFileURL(path.join(ROOT, "apps/owner/app", name)).href);
const example = (name: string) => JSON.parse(fs.readFileSync(path.join(ROOT, `crates/reeve-app/api/${name}.json`), "utf8"));

interface Node {
  tag: string;
  attrs: Record<string, any>;
  children: (Node | string | number)[];
}

const { hand } = await load("hand.js");
const { people } = await load("people.js");
const { WORDS } = await load("words.js");

const all = (node: Node | string | number): Node[] => (typeof node === "object" ? [node, ...node.children.flatMap(all)] : []);
const text = (node: Node | string | number): string => (typeof node === "object" ? node.children.map(text).join(" ") : String(node));
const keeps = (screen: Node) => all(screen).filter((n) => n.tag === "button").map((n) => n.attrs["data-keep"]);
const find = (screen: Node, keep: string) => all(screen).find((n) => n.tag === "button" && n.attrs["data-keep"] === keep);

function context(lang = "en", answer: unknown = {}) {
  const done: unknown[][] = [];
  const c = {
    done,
    lang,
    w: WORDS[lang],
    status: { open_decisions: 0 },
    hand: null as unknown,
    check: null,
    problem: null as null | { id: string; text: string },
    locked: false,
    go: () => {},
    keepHand: (value: unknown) => void (c.hand = value),
    keepCheck: () => {},
    value: () => "",
    refuse: () => {},
    outside: () => {
      done.push(["tab asked for"]);
      return { go: () => {}, drop: () => {} };
    },
    send: async (_id: string, where: string, body: unknown) => (done.push([where, body]), answer),
  };
  return c;
}

const byEmail = (extra: Record<string, unknown> = {}) => ({
  to: "sari@contoh.example",
  subject: "Not paid yet",
  practice: true,
  says: "Practice: nothing really leaves. The email only stays on this computer.",
  can_send: true,
  leaves_at: null,
  ...extra,
});

/** The first message of the example, as a text for a person who gets email. */
const listWith = (lang: string, change: Record<string, unknown>) => {
  const data = structuredClone(example("hand")[lang]);
  data.messages = [{ ...data.messages[0], ...change }];
  return data;
};

describe("a text by email on the screen of the messages", () => {
  it("shows the whole text, the subject, the address and what the practice does, before the press", () => {
    for (const lang of ["en", "id"]) {
      const c = context(lang);
      const m = listWith(lang, { by_email: byEmail({ says: lang === "en" ? "Practice: nothing really leaves." : "Latihan: tidak ada yang benar-benar keluar." }) }).messages[0];
      const seen = text(hand(listWith(lang, { by_email: m.by_email }), c));
      expect(seen).toContain(m.text);
      expect(seen).toContain("sari@contoh.example");
      expect(seen).toContain("Not paid yet");
      expect(seen).toContain(m.by_email.says);
      expect(seen).toContain(WORDS[lang].mail.to);
      expect(seen).toContain(WORDS[lang].mail.subject);
    }
  });

  it("the frozen example holds a text by email: the line about how to stop is under it, the button is for email", () => {
    for (const lang of ["en", "id"]) {
      const shown = hand(example("hand")[lang], context(lang));
      const m = example("hand")[lang].messages.find((x: { id: string }) => x.id === "hand-6");
      expect(text(shown)).toContain(m.text.split("\n")[1]);
      expect(text(shown)).toContain(m.by_email.subject);
      expect(keeps(shown)).toContain("hand-6-email");
      expect(keeps(shown)).not.toContain("hand-6-open");
      expect(m.text).not.toContain("STOP");
    }
  });

  it("has the button for email, not the one for chat, and it calls the email press and never the link", async () => {
    const c = context("en", { id: "hand-1", leaves_at: { at: 1, text: "Tuesday 16 March, 09:10" } });
    const data = listWith("en", { by_email: byEmail() });
    const keep = keeps(hand(data, c));
    expect(keep).toContain("hand-1-email");
    expect(keep).not.toContain("hand-1-open");
    expect(text(find(hand(data, c), "hand-1-email")!)).toBe("Send by email");
    await find(hand(data, c), "hand-1-email")!.attrs.onclick();
    expect(c.done).toEqual([["/hand/hand-1/email", {}]]);
  });

  it("says Kirim lewat email in Indonesian", () => {
    const c = context("id");
    expect(text(find(hand(listWith("id", { by_email: byEmail() }), c), "hand-1-email")!)).toBe("Kirim lewat email");
  });

  it("while it waits shows when it goes and a button to take it back, and nothing else to press", async () => {
    const c = context("en", { message: "Taken back. Nothing was sent." });
    const data = listWith("en", {
      mail: "waiting",
      can_open: false,
      state_words: "Goes by email from Tuesday 16 March, 09:10. You can take it back until it goes.",
      by_email: byEmail({ can_send: false, leaves_at: { at: 1, text: "Tuesday 16 March, 09:10" } }),
    });
    const shown = hand(data, c);
    expect(text(shown)).toContain("Goes by email from Tuesday 16 March, 09:10");
    expect(keeps(shown)).toContain("hand-1-email-undo");
    expect(keeps(shown)).not.toContain("hand-1-email");
    expect(text(find(shown, "hand-1-email-undo")!)).toBe("Take it back");
    await find(shown, "hand-1-email-undo")!.attrs.onclick();
    expect(c.done).toEqual([["/hand/hand-1/email-undo", {}]]);
  });

  it("after it went says what the program says: handed over, not known if it arrived", () => {
    const words = "Handed to the mail server on Tuesday 16 March, 09:10. Not known if it arrived.";
    const data = listWith("en", { mail: "sent", state: "sent", can_open: false, state_words: words, by_email: byEmail({ can_send: false }) });
    const seen = text(hand(data, context("en")));
    expect(seen).toContain(words);
    expect(seen).not.toMatch(/\barrived\b(?! *\.)|was delivered|delivered/);
    expect(keeps(hand(data, context("en")))).not.toContain("hand-1-email-undo");
  });

  it("when the server did not answer it says not known and asks what is in the mailbox", async () => {
    const c = context("en", {});
    const data = listWith("en", {
      mail: "unknown",
      state: "opened",
      can_open: false,
      state_words: "The mail server did not answer. It may be out already. Look in your mailbox and tell Reeve.",
      question: "Did the email go out? Look in your mailbox.",
      by_email: byEmail({ can_send: false }),
    });
    const shown = hand(data, c);
    expect(text(shown)).toContain("It may be out already");
    expect(text(shown)).toContain("Did the email go out? Look in your mailbox.");
    expect(text(find(shown, "hand-1-sent")!)).toBe("Yes, it went out");
    expect(text(find(shown, "hand-1-not-sent")!)).toBe("No, it did not");
    expect(keeps(shown)).not.toContain("hand-1-email");
    await find(shown, "hand-1-sent")!.attrs.onclick();
    expect(c.done).toEqual([["/hand/hand-1/answer", { answer: "sent" }]]);
  });

  it("in business mode there is no button and the card says that email goes out in practice only", () => {
    const says = "Email goes out in practice only for now.";
    const data = listWith("en", { by_email: byEmail({ practice: false, can_send: false, says }) });
    const shown = hand(data, context("en"));
    expect(text(shown)).toContain(says);
    expect(keeps(shown)).not.toContain("hand-1-email");
  });

  it("a text by chat has no address, no subject and no email button", () => {
    const shown = hand(listWith("en", {}), context("en"));
    expect(text(shown)).not.toContain(WORDS.en.mail.subject);
    expect(keeps(shown)).toContain("hand-1-open");
    expect(keeps(shown)).not.toContain("hand-1-email");
  });
});

describe("the way a person gets texts, on the screen of the people", () => {
  const withWay = (lang: string, change: Record<string, unknown>) => {
    const data = structuredClone(example("people")[lang]);
    data.people[0] = { ...data.people[0], ...change };
    return data;
  };

  it("shows chat for the usual way and lets the owner choose email when there is an address", async () => {
    const c = context("en", { message: "Changed.", check: [] });
    const shown = people(withWay("en", {}), c);
    expect(text(shown)).toContain("Messages reach them by:");
    expect(text(shown)).toContain("Chat");
    await find(shown, "way-email-K01")!.attrs.onclick();
    expect(c.done).toEqual([["/people/K01", { way: "email" }]]);
  });

  it("offers no choice of email without a written address, and says why", () => {
    const shown = people(withWay("en", { email: null }), context("en"));
    expect(find(shown, "way-email-K01")).toBeUndefined();
    expect(text(shown)).toContain(WORDS.en.way.needEmail);
    const bad = people(withWay("en", { email: "not an address" }), context("en"));
    expect(find(bad, "way-email-K01")).toBeUndefined();
  });

  it("shows email and a way back to chat for a person who gets email", async () => {
    const c = context("id", { message: "Diubah." });
    const shown = people(withWay("id", { way: "email" }), c);
    expect(text(shown)).toContain("Pesan sampai ke mereka lewat:");
    expect(find(shown, "way-email-K01")).toBeUndefined();
    await find(shown, "way-chat-K01")!.attrs.onclick();
    expect(c.done).toEqual([["/people/K01", { way: "chat" }]]);
  });

  it("shows the refusal of the program under the person", () => {
    const c = context("en");
    c.problem = { id: "K01", text: "Write a valid email address first." };
    const seen = text(people(withWay("en", {}), c));
    expect(seen).toContain("Write a valid email address first.");
  });
});
