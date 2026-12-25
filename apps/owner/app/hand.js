// The messages the owner sends herself (T-UX-980): the exact text, one press that opens WhatsApp,
// then what she says happened. Reeve cannot see whether one was sent, and never says so.
import { h } from "./ui.js";

const button = (c, keep, label, act, main) =>
  h("button", { type: "button", class: main ? "btn btn-main" : "btn", "data-keep": keep, disabled: c.locked, onclick: act }, label);

/** "9 March". A day of the calendar, not a moment: no time zone may move it. */
export const day = (date, lang) =>
  new Intl.DateTimeFormat(lang === "id" ? "id-ID" : "en-GB", { day: "numeric", month: "long", timeZone: "UTC" }).format(new Date(`${date}T00:00:00Z`));

/** Still asks something of the owner. */
const waits = (m) => ["ready", "opened", "later"].includes(m.state) || Boolean(m.asks_came_in);

const path = (m, step) => `/hand/${encodeURIComponent(m.id)}/${step}`;

/** The press. The link is used here once and kept nowhere: not in the screen, not in a store. */
async function press(c, m, again) {
  // The tab is asked for while the press still counts: after the answer a browser would block it.
  const tab = c.outside();
  c.keepHand(null);
  const got = await c.send(m.id, path(m, "open"), { again });
  if (got?.link) return tab.go(got.link);
  tab.drop();
  if (got?.practice) c.keepHand({ id: m.id, practice: got.practice });
}

/** The press for this message is there: for a chat, the link; for an email, the email. */
export const canPress = (m) => (m.by_email ? m.by_email.can_send : m.can_open);

/** The press for an email: the core says when it goes. Never the link. */
function emailing(c, m, main) {
  const { w } = c;
  const mail = m.by_email;
  const undo = () => c.send(m.id, path(m, "email-undo"), {});
  const send = () => {
    c.keepHand(null);
    return c.send(m.id, path(m, "email"), {});
  };
  if (m.mail === "waiting") return h("div", { class: "attend answers" }, button(c, `${m.id}-email-undo`, w.mail.undo, undo));
  if (m.mail) return null;
  if (mail.can_send) return button(c, `${m.id}-email`, w.mail.send, send, main);
  return waits(m) && m.why_not && h("p", { class: "attend" }, m.why_not);
}

/** Before the press: the address, the subject and what the press does. */
function mailBrief(c, m) {
  const { w } = c;
  const mail = m.by_email;
  return h("div", { class: "mail-brief" },
    h("dl", { class: "brief" },
      h("div", {}, h("dt", {}, `${w.mail.to}:`), " ", h("dd", { class: "mail-to" }, mail.to || w.none)),
      h("div", {}, h("dt", {}, `${w.mail.subject}:`), " ", h("dd", { class: "mail-subject" }, mail.subject))),
    h("p", { class: "attend mail-practice" }, mail.says));
}

/** A first press opens at once. When it may be out already, it takes a second yes. */
function opening(c, m, main) {
  const { w } = c;
  if (m.by_email) return emailing(c, m, main);
  if (!m.can_open) return waits(m) && h("p", { class: "attend" }, m.why_not);
  if (!m.warns) return button(c, `${m.id}-open`, w.hand.open, () => press(c, m, false), main);
  if (c.hand?.id !== m.id || !c.hand.again) return button(c, `${m.id}-open`, w.hand.openAgain, () => c.keepHand({ id: m.id, again: true }), main);
  return h("div", { class: "attend answers" },
    h("p", {}, m.warns),
    button(c, `${m.id}-yes-again`, w.hand.yesAgain, () => press(c, m, true)),
    button(c, `${m.id}-leave`, w.hand.leave, () => c.keepHand(null)));
}

/** `main`: the one message whose next step stands out. */
export function card(c, m, main) {
  const { w } = c;
  const practice = c.hand?.id === m.id ? c.hand.practice : null;
  const answer = (said) => () => {
    c.keepHand(null);
    return c.send(m.id, path(m, "answer"), { answer: said });
  };
  const cameIn = (paid) => () => c.send(m.id, path(m, "came-in"), { paid });
  return h("li", { class: "card" },
    h("h2", {}, m.name),
    h("p", {}, m.about),
    // The practice page: what would have opened, and to whom.
    practice && h("p", { class: "attend" }, h("b", {}, practice.says), ` ${w.hand.to.replace("{name}", practice.to)}`),
    m.by_email && mailBrief(c, m),
    h("p", { class: "bubble kept-lines" }, practice ? practice.text : m.text),
    h("p", { class: "quiet" }, m.state_words),
    m.question && h("div", { class: "answers" },
      h("p", {}, h("b", {}, m.question)),
      button(c, `${m.id}-sent`, m.mail ? w.mail.sentYes : w.hand.sent, answer("sent"), main),
      button(c, `${m.id}-not-sent`, m.mail ? w.mail.sentNo : w.hand.notSent, answer("not_sent")),
      button(c, `${m.id}-later`, w.hand.later, answer("later"))),
    m.asks_came_in && h("div", { class: "answers" },
      h("p", {}, h("b", {}, m.asks_came_in)),
      button(c, `${m.id}-came-in`, w.hand.cameYes, cameIn(true), main && !m.question),
      button(c, `${m.id}-not-in`, w.hand.cameNo, cameIn(false))),
    opening(c, m, main && !m.question && !m.asks_came_in),
    c.problem?.id === m.id && h("p", { class: "problem", role: "alert" }, c.problem.text));
}

/** One line of the money lists: who, how much, and the day that matters. */
const owes = (rows, words, lang) =>
  h("ul", { class: "plain" }, rows.map((row) =>
    h("li", { class: "line" },
      h("b", {}, row.name),
      h("span", {}, [row.amount_text, words(row).map(([text, date]) => text.replace("{day}", day(date, lang)))].flat().join(" · ")))));

/** Who still owes after a message, and what came in after one. */
function money(c, follow) {
  const { w, lang } = c;
  return [
    follow.still_open.length > 0 && h("div", { class: "card" },
      h("h2", {}, w.hand.stillOpen),
      h("p", {}, h("b", {}, follow.still_open_text)),
      owes(follow.still_open, (row) => [[w.hand.due, row.due], ...(row.sent_on ? [[w.hand.messageOn, row.sent_on]] : [])], lang)),
    follow.came_in.length > 0 && h("div", { class: "card" },
      h("h2", {}, w.hand.cameIn),
      h("p", {}, follow.came_in_text),
      owes(follow.came_in, (row) => [[w.hand.paidOn, row.came_in_on]], lang)),
  ];
}

export function hand(data, c) {
  const { w } = c;
  const todo = data.messages.filter(waits);
  const done = data.messages.filter((m) => !waits(m));
  // An answer owed comes first, then the next message to open, then the money.
  const next = todo.find((m) => m.question) || todo.find((m) => canPress(m) && !m.asks_came_in) || todo.find((m) => m.asks_came_in);
  return h("section", { class: "stack" },
    h("h1", { tabindex: "-1" }, w.screen.hand),
    h("p", { class: "quiet" }, data.says),
    todo.length === 0 && h("p", {}, w.hand.none),
    h("ul", { class: "plain stack" }, todo.map((m) => card(c, m, m === next))),
    money(c, data.follow),
    done.length > 0 && h("details", { "data-keep": "hand-done" },
      h("summary", {}, w.hand.answered.replace("{n}", done.length)),
      h("ul", { class: "plain stack" }, done.map((m) => card(c, m)))));
}

/** The line on Today while messages wait, money is asked about or still open. */
export function handLine(data, c, first = true) {
  if (!data?.follow) return null;
  const { w } = c;
  const asks = data.messages.some((m) => m.asks_came_in);
  const owed = data.follow.still_open.length > 0;
  if (!data.open && !asks && !owed) return null;
  return h("div", { class: "card" },
    data.open > 0 && h("p", {}, h("b", {}, data.open === 1 ? w.hand.oneWaits : w.hand.waiting.replace("{n}", data.open))),
    asks && h("p", {}, w.hand.asksMoney),
    owed && h("p", {}, data.follow.still_open_text),
    button(c, "to-hand", w.hand.see, () => c.go("hand"), first && data.open > 0 && !c.status.open_decisions));
}
