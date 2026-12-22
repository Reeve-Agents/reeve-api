// "Kenapa saya didenda?" over Telegram, the inbound channel that works today. A tenant links their
// chat once with a code the owner made (t.me/<bot>?start=<code>); after that their questions go to
// the read-only ask agent, which answers from the Meko trace and the ledger with a "lihat bukti"
// link. The answer is a traced decision. The reply rides in the webhook response (Telegram's
// "reply with a method" feature), so no bot token is needed and nothing is sent to anyone else.
// A tenant who sends STOP (or BERHENTI) gets no more reminders on that chat, and the ones still
// waiting are cancelled; only their own MULAI (or START) opens it again (F-CN-02).
// Only when the deployment sets TELEGRAM_BOT_TOKEN (so the live billing tick can message tenants) is
// the chat id itself also kept, per pseudonym, in `meko_links.push`; without it only an HMAC is.
// WhatsApp stays a wa.me link the owner opens and sends themselves.
import { createHmac, randomBytes, timingSafeEqual } from "node:crypto";
import { type AskLlm, AskBusiness, loadOutbox } from "@reeve/crew";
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
    return chat === undefined || links().stops?.[chatKey(chat)] ? null : chat;
  };
  const keepChat = (subject: string, chat: string | number) => {
    const l = links();
    const id = String(chat);
    let changed = false;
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

  /** A tenant's own STOP: saved first, then every reminder still waiting for this chat is cancelled for good. */
  const stop = async (subject: string, chat: string | number) => {
    const l = links();
    const at = new Date(now()).toISOString();
    (l.stops ??= {})[chatKey(chat)] = { at };
    const here = new Set([subject, ...Object.entries(l.push ?? {}).filter(([, p]) => p.chat_id === String(chat)).map(([k]) => k)]);
    for (const i of loadOutbox(deps.store.data)) {
      if (i.status === "staged" && here.has(String(i.args.to))) Object.assign(i, { status: "undone", undone_at: at, error: "penghuni minta berhenti" });
    }
    deps.store.save();
    const agent = await (await deps.open()).run(`run_contact_${now().toString(36)}`).agent("operator", `Penghuni minta berhenti: ${subject}`);
    await agent.decide({
      input: `${subject} mengirim kata berhenti lewat Telegram`,
      output: { subject, contact: "stopped" },
      reasoning: "The tenant asked to stop, so Reeve pushes nothing to this chat and the reminders that were still waiting are cancelled. Only the tenant's own MULAI opens it again.",
      action: "contact_stopped",
      action_class: "reminder",
      subject,
    });
  };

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
      if (/^\/ringkasan(@\w+)?$/i.test(text) && deps.digest) return reply(await deps.digest());
      const a = await (await ask()).ask(text.slice(0, 300), { role: "owner", channel: "telegram" });
      return reply(a.text.replace(/\nLihat bukti: /, "\n\nLihat bukti: "));
    }
    if (STOP_WORDS.includes(bare(text))) {
      await stop(who.subject, chat);
      return reply("Baik. Reeve tidak akan mengirim pengingat lagi ke chat ini. Balas MULAI kalau ingin menerimanya lagi.");
    }
    if (START_WORDS.includes(bare(text)) && l.stops?.[chatKey(chat)]) {
      delete l.stops[chatKey(chat)];
      deps.store.save();
      return reply("Baik, pengingat boleh dikirim lagi ke chat ini.");
    }
    const a = await (await ask()).ask(text.slice(0, 300), { role: "tenant", subject: who.subject, channel: "telegram" });
    return reply(a.text.replace(/\nLihat bukti: /, "\n\nLihat bukti: "));
  }

  return { handle, createLink, createOwnerLink, ownerLinked, explainForWhatsApp, chatFor };
}
