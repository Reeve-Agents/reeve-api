// Words that may mean "stop" but are not a plain STOP (KEP-26), and the reminders they hold. The
// word rules are the same as in the Rust core (contact_stop.rs, may_mean_stop). While a tenant is
// held, nothing staged for them goes out, and only the owner's answer or the tenant's own STOP or
// MULAI ends the hold. No answer keeps it.

export interface ContactHold {
  /** When they wrote it. The owner's answer covers these words, not newer ones. */
  at: string;
  /** Their words, pseudonymised, for the owner. */
  words: string;
  /** HMAC of the chat they wrote in. */
  chat: string;
  /** The `at` the owner was last shown. */
  shown?: string;
}

/** Pseudonym -> the words that hold their reminders. */
export function loadHolds(data: object): Record<string, ContactHold> {
  const d = data as { meko_holds?: Record<string, ContactHold> };
  return (d.meko_holds ??= {});
}

/** The error on a staged reminder that ended unsent because the tenant asked to stop. */
export const STOPPED_ERROR = "penghuni minta berhenti";
/** What the owner reads for such a reminder. */
export const NOT_SENT_STOPPED = { id: "Tidak dikirim, penghuni minta kami berhenti mengirim pesan.", en: "Not sent, the customer asked us to stop." };

/** Pseudonym -> when they said STOP. A reminder for them ends unsent, also one staged afterwards. */
export function loadStopped(data: object): Record<string, string> {
  const d = data as { meko_stopped?: Record<string, string> };
  return (d.meko_stopped ??= {});
}

const HALT_STEMS = ["stop", "setop", "berhenti", "brenti", "unsub"];
const REFUSALS = ["jangan", "jgn", "dont", "gausah", "nggausah"];
const USAH = ["ga", "gak", "nggak", "ngga", "tidak", "tak"];
const CONTACT_STEMS = ["kirim", "chat", "hubungi", "contact", "message", "text", "send", "spam", "ganggu", "telp"];
const CONTACT_WORDS = ["wa", "whatsapp", "sms", "email", "mail"];
const PLAIN = ["stop", "berhenti", "unsubscribe", "start", "mulai"];

/**
 * True for words that may ask us to stop, such as "stop please" or "udah ya jangan chat". It asks
 * too often rather than too seldom: a sentence about something else only costs one question. The
 * plain STOP and MULAI words are not unclear.
 */
export function mayMeanStop(text: string): boolean {
  const lower = text.toLowerCase();
  if (PLAIN.includes(lower.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, ""))) return false;
  const words = lower.replace(/['\u2019]/g, "").split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  return words.some((word, i) => {
    const before = (any: string[]) => i > 0 && any.includes(words[i - 1]!);
    const next = words.slice(i + 1, i + 4);
    const halt = word !== "stopkontak" && HALT_STEMS.some((s) => word.includes(s));
    const refusal = REFUSALS.includes(word) || (word === "usah" && before(USAH)) || (word === "not" && before(["do"])) || (word === "more" && before(["no"]));
    // "jangan lupa kirim" asks for the message.
    const forget = next[0] === "lupa" || next[0] === "forget";
    const contact = next.some((w) => CONTACT_WORDS.includes(w) || CONTACT_STEMS.some((s) => w.includes(s)));
    const remove = ["hapus", "delete", "remove"].includes(word) && next.some((w) => ["nomor", "nomer", "number", "me"].includes(w));
    return halt || (refusal && !forget && contact) || remove;
  });
}

/** The owner's question, one block per held tenant. Empty when nothing waits. */
export function holdQuestions(data: object): string[] {
  return Object.entries(loadHolds(data)).map(
    ([subject, h]) => `Apakah ${subject} minta kami berhenti? Pesannya: "${h.words}". Pengingat ditahan sampai Anda menjawab: /ya ${subject} (berhenti) atau /lanjut ${subject}.`,
  );
}
