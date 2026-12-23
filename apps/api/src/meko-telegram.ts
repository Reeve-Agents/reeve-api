// "Kenapa saya didenda?" over Telegram, the inbound channel that works today. A tenant links their
// chat once with a code the owner made (t.me/<bot>?start=<code>); after that their questions go to
// the read-only ask agent, which answers from the Meko trace and the ledger with a "lihat bukti"
// link. The answer is a traced decision. The reply rides in the webhook response (Telegram's
// "reply with a method" feature), so no bot token is needed and nothing is sent to anyone else.
// A tenant who sends STOP (or BERHENTI) gets no more reminders on that chat, and the ones still
// waiting are cancelled; only their own MULAI (or START) opens it again (F-CN-02). Words that may
// mean stop hold their reminders and the owner is asked, with no answer keeping them held (KEP-26).
// Only when the deployment sets TELEGRAM_BOT_TOKEN (so the live billing tick can message tenants) is
// the chat id itself also kept, per pseudonym, in `meko_links.push`; without it only an HMAC is.
// WhatsApp stays a wa.me link the owner opens and sends themselves.
import { createHmac, randomBytes, timingSafeEqual } from "node:crypto";
import { type AskLlm, AskBusiness, loadHolds, loadOutbox, loadStopped, mayMeanStop, STOPPED_ERROR } from "@reeve/crew";
import type { MekoWorkspace } from "@reeve/meko";
import type { Store } from "./store";

export interface MekoLinks {
  /** HMAC of the chat id -> who it is (the chat id itself is never stored). */
  chats: Record<string, { subject: string; at: string }>;
  codes: Record<string, { subject: string; expires: number }>;
  /** Pseudonym -> the raw chat id, kept only when push messages are on (TELEGRAM_BOT_TOKEN), so the bot can write first. */
  push?: Record<string, { chat_id: string; at: string }>;
  /** HMAC of a chat that said STOP -> when. Nothing is pushed to it until it says MULAI. */
  stops?: Record<string, { at: string }>;
}

export interface MekoTelegramDeps {
  secret?: string;
  /** Store of the Meko demo workspace; links live under `data.meko_links`. */
  store: Store;
  open: () => Promise<MekoWorkspace>;
  /** Absolute web origin for "lihat bukti" links. */
  webOrigin: string;
  botUsername?: string;
  /** Keep each linked tenant's chat id so reminders can be pushed (set when TELEGRAM_BOT_TOKEN is). Default: only the HMAC is kept. */
  keepChatIds?: boolean;
  /** The owner's daily digest text (built by code from the ledger); sent as the reply to /ringkasan. */
  digest?: () => Promise<string> | string;
  now?: () => number;
  /** Words answers to questions outside the ask patterns; without it they get the template reply. */
  askLlm?: AskLlm;
  /** Tells the owner that a question waits. True when the text left. Without it the owner sees it in the digest. */
  notifyOwner?: (text: string) => Promise<boolean>;
}

const SUBJECT = /^K\d{2,3}$/;
/** Subject of the owner's own chat link; tenant subjects are K05-style pseudonyms. */
export const OWNER_SUBJECT = "PEMILIK";
const CODE_TTL = 24 * 3_600_000;
// The same words as the Rust core (contact_stop.rs); the whole message, punctuation aside.
const STOP_WORDS = ["stop", "berhenti", "unsubscribe"];
const START_WORDS = ["start", "mulai"];
const bare = (text: string) => text.toLowerCase().replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, "");

export function mekoTelegram(deps: MekoTelegramDeps) {
  const now = deps.now ?? Date.now;
  const links = (): MekoLinks => {
    const d = deps.store.data as typeof deps.store.data & { meko_links?: MekoLinks };
    return (d.meko_links ??= { chats: {}, codes: {} });
  };
  const chatKey = (chat: string | number) => createHmac("sha256", deps.secret ?? "reeve").update(String(chat)).digest("hex").slice(0, 32);
  const proofUrl = (r: string) => `${deps.webOrigin.replace(/\/$/, "")}/?view=jejak&receipt=${r}`;
  const ask = async () => new AskBusiness(await deps.open(), proofUrl, deps.askLlm);

  /** Owner: a one-time code (24 h) that links one tenant's Telegram chat to their pseudonym. */
  function createLink(subject: string): { code: string; url: string | null; expires: string } {
    if (!SUBJECT.test(subject)) throw new Error("Kode penghuni harus seperti K05.");
    const code = randomBytes(6).toString("base64url");
    const l = links();
    for (const [k, v] of Object.entries(l.codes)) if (v.expires < now()) delete l.codes[k];
    l.codes[code] = { subject, expires: now() + CODE_TTL };
    deps.store.save();
    return { code, url: deps.botUsername ? `https://t.me/${deps.botUsername}?start=${code}` : null, expires: new Date(now() + CODE_TTL).toISOString() };
  }

  /** Owner: a one-time code that binds the owner's own chat, so it can ask /ringkasan. Tenant links are unchanged. */
  function createOwnerLink(): { code: string; url: string | null; expires: string } {
    const code = randomBytes(6).toString("base64url");
    const l = links();
    for (const [k, v] of Object.entries(l.codes)) if (v.expires < now()) delete l.codes[k];
    l.codes[code] = { subject: OWNER_SUBJECT, expires: now() + CODE_TTL };
    deps.store.save();
    return { code, url: deps.botUsername ? `https://t.me/${deps.botUsername}?start=${code}` : null, expires: new Date(now() + CODE_TTL).toISOString() };
  }

  /** The chat to push a message to for one tenant pseudonym, or null (not linked, or linked before push was on). */
  const chatFor = (subject: string): string | null => {
    const chat = links().push?.[subject]?.chat_id;
    return chat === undefined || links().stops?.[chatKey(chat)] || loadHolds(deps.store.data)[subject] ? null : chat;
  };
  const keepChat = (subject: string, chat: string | number) => {
    const l = links();
    const id = String(chat);
    let changed = false;
    // A stopped chat stays stopped under every pseudonym it gets.
    const said = l.stops?.[chatKey(chat)];
    if (said && subject !== OWNER_SUBJECT && !loadStopped(deps.store.data)[subject]) {
      loadStopped(deps.store.data)[subject] = said.at;
      changed = true;
    }
    // A chat that links again under another pseudonym (or becomes the owner's chat) must not stay the push target of the old one.
    for (const [other, p] of Object.entries(l.push ?? {})) {
      if (other !== subject && p.chat_id === id) {
        delete l.push![other];
        changed = true;
      }
    }
    if (deps.keepChatIds && subject !== OWNER_SUBJECT && l.push?.[subject]?.chat_id !== id) {
      (l.push ??= {})[subject] = { chat_id: id, at: new Date(now()).toISOString() };
      changed = true;
    }
    if (changed) deps.store.save();
  };

  /** Every pseudonym this chat is known under, the one it wrote as included. */
  const sameChat = (subject: string, key: string) => new Set([subject, ...Object.entries(links().push ?? {}).filter(([, p]) => chatKey(p.chat_id) === key).map(([k]) => k)]);
  const dropHolds = (key: string) => {
    const holds = loadHolds(deps.store.data);
    for (const [k, h] of Object.entries(holds)) if (h.chat === key) delete holds[k];
  };
  const trace = async (title: string, d: { input: string; subject: string; contact: string; reasoning: string; action: string }) => {
    const agent = await (await deps.open()).run(`run_contact_${now().toString(36)}`).agent("operator", title);
    await agent.decide({ input: d.input, output: { subject: d.subject, contact: d.contact }, reasoning: d.reasoning, action: d.action, action_class: "reminder", subject: d.subject });
  };

  /** A STOP, from the tenant or confirmed by the owner: saved first, then every reminder still waiting for this chat is cancelled for good. */
  const stop = async (subject: string, key: string, input = `${subject} mengirim kata berhenti lewat Telegram`) => {
    const l = links();
    const at = new Date(now()).toISOString();
    (l.stops ??= {})[key] = { at };
    const here = sameChat(subject, key);
    for (const k of here) loadStopped(deps.store.data)[k] = at;
    for (const i of loadOutbox(deps.store.data)) {
      if (i.status === "staged" && here.has(String(i.args.to))) Object.assign(i, { status: "undone", undone_at: at, error: STOPPED_ERROR });
    }
    dropHolds(key);
    deps.store.save();
    await trace(`Penghuni minta berhenti: ${subject}`, {
      input,
      subject,
      contact: "stopped",
      reasoning: "The tenant asked to stop, so Reeve pushes nothing to this chat and the reminders that were still waiting are cancelled. Only the tenant's own MULAI opens it again.",
      action: "contact_stopped",
    });
  };

  /** Words that may mean stop: hold first, then ask the owner once. Newer words replace the older ones. */
  const hold = async (subject: string, key: string, text: string) => {
    const holds = loadHolds(deps.store.data);
    const first = !Object.values(holds).some((h) => h.chat === key);
    const ws = await deps.open();
    const at = new Date(now()).toISOString();
    const words = ws.pseudonyms.redact(text.slice(0, 300));
    for (const k of sameChat(subject, key)) holds[k] = { at, words, chat: key };
    deps.store.save();
    if (!first) return;
    await trace(`Pengingat ditahan: ${subject}`, {
      input: `${subject} mengirim pesan yang mungkin berarti berhenti`,
      subject,
      contact: "held",
      reasoning: "The words may ask us to stop but are not a plain STOP, so every reminder for this tenant waits and the owner is asked. No answer keeps it held.",
      action: "contact_unsure",
    });
    if (await deps.notifyOwner?.(`Apakah ${subject} minta kami berhenti? Pesannya: "${words}". Pengingat ditahan. Balas /ya ${subject} (berhenti) atau /lanjut ${subject}.`).catch(() => false)) {
      for (const h of Object.values(holds)) if (h.chat === key) h.shown = h.at;
      deps.store.save();
    }
  };

  /** Owner: the questions that wait. Reading them counts as having seen these words. */
  function stopQuestions(): { subject: string; words: string; at: string }[] {
    const held = Object.entries(loadHolds(deps.store.data));
    for (const [, h] of held) h.shown = h.at;
    if (held.length) deps.store.save();
    return held.map(([subject, h]) => ({ subject, words: h.words, at: h.at }));
  }

  /** Owner: "yes, stop" or "no, go on" to the words written at `at`. "No" never covers words the owner has not seen. */
  async function answerStop(subject: string, yes: boolean, at: string | undefined, by: string): Promise<"stopped" | "released" | "missing" | "newer"> {
    const h = loadHolds(deps.store.data)[subject];
    if (!h) return "missing";
    if (yes) {
      await stop(subject, h.chat, `${by}: ${subject} memang minta berhenti`);
      return "stopped";
    }
    if (at !== h.at) return "newer";
    dropHolds(h.chat);
    deps.store.save();
    await trace(`Pengingat dilanjutkan: ${subject}`, {
      input: `${by}: ${subject} tidak minta berhenti`,
      subject,
      contact: "open",
      reasoning: "The owner read the words and said the tenant did not ask us to stop, so the reminders that were waiting may go out.",
      action: "contact_unsure_cleared",
    });
    return "released";
  }

  const ownerLinked = () => Object.values(links().chats).some((c) => c.subject === OWNER_SUBJECT);

  /** Owner: the same explanation as a wa.me link the owner sends themselves (no number, no API). */
  async function explainForWhatsApp(subject: string, question: string) {
    if (!SUBJECT.test(subject)) throw new Error("Kode penghuni harus seperti K05.");
    const a = await (await ask()).ask(question || "Kenapa saya didenda?", { role: "tenant", subject, channel: "wa.me (dikirim pemilik)" });
    return { ...a, wa_me: `https://wa.me/?text=${encodeURIComponent(a.text)}` };
  }

  /**
   * The Telegram webhook, tried before the workspaces. Null when the update is not for this demo
   * (unknown chat, no secret configured), so the workspaces still get it.
   */
  async function handle(req: Request): Promise<Response | null> {
    if (!deps.secret) return null;
    const sent = Buffer.from(req.headers.get("x-telegram-bot-api-secret-token") ?? "");
    const want = Buffer.from(deps.secret);
    if (sent.length !== want.length || !timingSafeEqual(sent, want)) return null;
    const update = (await req.json().catch(() => ({}))) as { message?: { chat?: { id?: number | string }; text?: string } };
    const chat = update.message?.chat?.id;
    const text = update.message?.text?.trim();
    if (chat === undefined || !text) return null;
    const reply = (t: string) => Response.json({ method: "sendMessage", chat_id: chat, text: t, link_preview_options: { is_disabled: true } });
    const l = links();
    const start = text.match(/^\/start\s+([A-Za-z0-9_-]{4,32})$/);
    if (start) {
      const c = l.codes[start[1]!];
      if (!c || c.expires < now()) return reply("Kode ini sudah tidak berlaku. Minta kode baru ke pemilik kos.");
      delete l.codes[start[1]!];
      l.chats[chatKey(chat)] = { subject: c.subject, at: new Date(now()).toISOString() };
      deps.store.save();
      keepChat(c.subject, chat);
      if (c.subject === OWNER_SUBJECT) return reply("Terhubung sebagai pemilik. Kirim /ringkasan kapan saja untuk ringkasan hari ini. Reeve tidak mengirim pesan sendiri kecuali Anda mengaktifkannya.");
      return reply(`Terhubung. Anda bisa bertanya, misalnya "Kenapa saya didenda?". Jawaban diambil dari catatan keputusan Reeve, lengkap dengan buktinya.`);
    }
    const who = l.chats[chatKey(chat)];
    if (!who) return null;
    keepChat(who.subject, chat); // a link made before push was on is upgraded by the tenant's next message
    if (who.subject === OWNER_SUBJECT) {
      if (/^\/ringkasan(@\w+)?$/i.test(text) && deps.digest) {
        const summary = await deps.digest();
        stopQuestions();
        return reply(summary);
      }
      const answer = text.match(/^\/(ya|lanjut)(?:@\w+)?\s+(K\d{2,3})$/i);
      if (answer) {
        const subject = answer[2]!.toUpperCase();
        const h = loadHolds(deps.store.data)[subject];
        const result = await answerStop(subject, answer[1]!.toLowerCase() === "ya", h?.shown, "Pemilik lewat Telegram");
        if (result === "missing") return reply(`Tidak ada pertanyaan terbuka untuk ${subject}.`);
        if (result === "stopped") return reply(`Baik. Tidak ada lagi pengingat ke ${subject}, sampai dia sendiri mengirim MULAI.`);
        if (result === "released") return reply(`Baik. Pengingat ke ${subject} dilanjutkan.`);
        const words = stopQuestions().find((q) => q.subject === subject)!.words;
        return reply(`${subject} menulis: "${words}". Kalau memang boleh dilanjutkan, kirim /lanjut ${subject} sekali lagi.`);
      }
      const a = await (await ask()).ask(text.slice(0, 300), { role: "owner", channel: "telegram" });
      return reply(a.text.replace(/\nLihat bukti: /, "\n\nLihat bukti: "));
    }
    const key = chatKey(chat);
    const held = Object.values(loadHolds(deps.store.data)).some((h) => h.chat === key);
    if (STOP_WORDS.includes(bare(text))) {
      await stop(who.subject, key);
      return reply("Baik. Reeve tidak akan mengirim pengingat lagi ke chat ini. Balas MULAI kalau ingin menerimanya lagi.");
    }
    if (START_WORDS.includes(bare(text)) && (l.stops?.[key] || held)) {
      delete l.stops?.[key];
      for (const k of sameChat(who.subject, key)) delete loadStopped(deps.store.data)[k];
      dropHolds(key);
      deps.store.save();
      return reply("Baik, pengingat boleh dikirim lagi ke chat ini.");
    }
    // A stopped chat gets nothing anyway, so there is nothing to ask the owner about.
    if (!l.stops?.[key] && mayMeanStop(text)) {
      await hold(who.subject, key, text);
      return reply("Pesan Anda diteruskan ke pemilik kos, dan pengingat ditahan dulu sampai pemilik memastikan. Kalau ingin berhenti sekarang, balas STOP.");
    }
    const a = await (await ask()).ask(text.slice(0, 300), { role: "tenant", subject: who.subject, channel: "telegram" });
    return reply(a.text.replace(/\nLihat bukti: /, "\n\nLihat bukti: "));
  }

  return { handle, createLink, createOwnerLink, ownerLinked, explainForWhatsApp, chatFor, stopQuestions, answerStop };
}
