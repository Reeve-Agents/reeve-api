import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Ladder, liveExecutor, Outbox, rentTick, TICK_TOOL } from "@reeve/crew";
import { FakeMeko, MekoWorkspace, verifyDecision } from "@reeve/meko";
import { Ledger } from "@reeve/receipts";
import { describe, expect, it } from "vitest";
import { mekoTelegram } from "../src/meko-telegram";
import { Store } from "../src/store";

const SECRET = "tg-test-secret";

async function setup() {
  const meko = new FakeMeko();
  const ledger = new Ledger(join(mkdtempSync(join(tmpdir(), "meko-tg-")), "ledger.jsonl"));
  const ws = await MekoWorkspace.open(meko, { workspace: "kos-melati", ledger });
  await rentTick(ws.run("run_tick"), [{ id: "K05", room: "5", due: "2026-12-01", paid: false, tenure_months: 4 }], "2026-12-08", { execute: async () => ({ ok: true, via: "log" }) });
  const store = new Store(null);
  const tg = mekoTelegram({ secret: SECRET, store, open: async () => ws, webOrigin: "https://reeve.example", botUsername: "reeve_demo_bot" });
  const post = (text: string, chat = 4242, secret = SECRET) =>
    tg.handle(new Request("http://x/api/webhooks/telegram", { method: "POST", headers: { "x-telegram-bot-api-secret-token": secret }, body: JSON.stringify({ message: { chat: { id: chat }, text } }) }));
  return { ws, store, tg, post };
}

describe("Meko Telegram: kenapa saya didenda?", () => {
  it("links a tenant with a one-time code, then answers from the trace with a proof link", async () => {
    const { ws, store, tg, post } = await setup();
    const link = tg.createLink("K05");
    expect(link.url).toBe(`https://t.me/reeve_demo_bot?start=${link.code}`);
    expect(await post("kenapa saya didenda?")).toBeNull(); // not linked yet: the workspaces get it
    const hello = (await (await post(`/start ${link.code}`))!.json()) as { method: string; chat_id: number; text: string };
    expect(hello).toMatchObject({ method: "sendMessage", chat_id: 4242 });
    expect(JSON.stringify(store.data)).not.toContain("4242"); // the chat id is stored only as an HMAC
    const again = (await (await post(`/start ${link.code}`, 999))!.json()) as { text: string };
    expect(again.text).toMatch(/tidak berlaku/);

    const res = (await (await post("Kenapa saya didenda?"))!.json()) as { text: string };
    expect(res.text).toContain("Rp75.000");
    expect(res.text).toMatch(/Lihat bukti: https:\/\/reeve\.example\/\?view=jejak&receipt=[0-9a-f]{64}/);
    const answer = ws.decisions({ agent: "ask" }).at(-1)!;
    expect(answer).toMatchObject({ action: "explain", subject: "K05" });
    expect((await verifyDecision(ws, answer.entry_hash)).ok).toBe(true);
    expect((await verifyDecision(ws, answer.entry_hash)).message?.input).toContain("via telegram");
  });

  it("ignores a wrong secret and offers the wa.me fallback", async () => {
    const { tg, post } = await setup();
    tg.createLink("K05");
    expect(await post("/start abcdef", 1, "wrong-secret-x")).toBeNull();
    const wa = await tg.explainForWhatsApp("K05", "kenapa saya didenda?");
    expect(wa.wa_me).toMatch(/^https:\/\/wa\.me\/\?text=/);
    expect(decodeURIComponent(wa.wa_me)).toContain("Rp75.000");
    expect(() => tg.createLink("Budi")).toThrow(/K05/);
  });
});

describe("A tenant's STOP holds on the Telegram route", () => {
  async function pushing() {
    const s = await setup();
    const sent: string[] = [];
    const store = s.store;
    const tg = mekoTelegram({ secret: SECRET, store, open: async () => s.ws, webOrigin: "https://reeve.example", keepChatIds: true });
    const post = async (text: string, chat = 4242) => {
      const res = await tg.handle(new Request("http://x/api/webhooks/telegram", { method: "POST", headers: { "x-telegram-bot-api-secret-token": SECRET }, body: JSON.stringify({ message: { chat: { id: chat }, text } }) }));
      return res ? ((await res.json()) as { text: string }).text : null;
    };
    const fetchFn = (async (_url: unknown, init: { body: string }) => {
      sent.push(String((JSON.parse(init.body) as { chat_id: string }).chat_id));
      return Response.json({ ok: true, result: { message_id: 1 } });
    }) as unknown as typeof fetch;
    const execute = liveExecutor({ token: "test-token", chatOf: (k) => tg.chatFor(k), fetchFn });
    const outbox = new Outbox(s.ws, store, new Ladder(s.ws));
    const stage = (to: string, at: number) => outbox.stage({ action_class: "reminder", tool: TICK_TOOL, args: { to, template: "reminder", days_late: 8 }, subject: to }, at);
    await post(`/start ${tg.createLink("K05").code}`);
    return { ...s, tg, post, sent, outbox, stage, execute };
  }
  const T = Date.parse("2026-12-08T02:00:00Z");
  const LATER = T + 3_600_000;

  it.each(["STOP", "/stop", "Berhenti.", " unsubscribe! "])("sends nothing after %j, until the tenant says MULAI", async (word) => {
    const { post, sent, outbox, stage, execute } = await pushing();
    const waiting = await stage("K05", T);
    expect(await post(word)).toContain("tidak akan mengirim");
    await stage("K05", T + 1_000);
    await outbox.flush(LATER, execute);
    expect(sent).toEqual([]);
    expect(await post("MULAI")).toContain("boleh dikirim lagi");
    await stage("K05", LATER);
    await outbox.flush(LATER + 3_600_000, execute);
    // Only the reminder written after MULAI: the one that was waiting at the STOP never goes.
    expect(sent).toEqual(["4242"]);
    expect(outbox.items().find((i) => i.id === waiting.id)!.status).toBe("undone");
  });

  it("still holds when the owner links the same chat under another code", async () => {
    const { tg, post, sent, outbox, stage, execute } = await pushing();
    await post("stop");
    await post(`/start ${tg.createLink("K06").code}`);
    await stage("K06", T);
    await outbox.flush(LATER, execute);
    expect(sent).toEqual([]);
  });

  const UNCLEAR = ["tolong berhenti kirim", "stop please", "jangan kirim lagi", "udah ya jangan chat", "saya berhenti sewa bulan depan"];

  it.each(UNCLEAR)("holds after %j and asks the owner once, without recording a STOP", async (word) => {
    const { post, sent, outbox, stage, execute, store, tg } = await pushing();
    const waiting = await stage("K05", T);
    expect(await post(word)).toContain("ditahan dulu");
    await post(word);
    await stage("K05", T + 1_000);
    await outbox.flush(LATER, execute);
    await outbox.flush(LATER + 30 * 86_400_000, execute);
    expect(sent).toEqual([]);
    expect(outbox.items().find((i) => i.id === waiting.id)!.status).toBe("staged");
    expect(tg.stopQuestions()).toEqual([expect.objectContaining({ subject: "K05", words: word })]);
    expect((store.data as { meko_links?: { stops?: object } }).meko_links?.stops).toBeUndefined();
  });

  it("sends what waited after the owner's no, but a no does not cover newer words", async () => {
    const { post, sent, outbox, stage, execute, tg } = await pushing();
    await stage("K05", T);
    await post("stop please");
    const [shown] = tg.stopQuestions();
    await new Promise((r) => setTimeout(r, 2));
    await post("jangan chat lagi");
    expect(await tg.answerStop("K05", false, shown!.at, "test")).toBe("newer");
    await outbox.flush(LATER, execute);
    expect(sent).toEqual([]);
    expect(await tg.answerStop("K05", false, tg.stopQuestions()[0]!.at, "test")).toBe("released");
    await outbox.flush(LATER, execute);
    expect(sent).toEqual(["4242"]);
    expect(await tg.answerStop("K05", true, shown!.at, "test")).toBe("missing");
  });

  it("treats the owner's yes as their STOP, until their own MULAI", async () => {
    const { post, sent, outbox, stage, execute, tg } = await pushing();
    const waiting = await stage("K05", T);
    await post("udah ya jangan chat");
    expect(await tg.answerStop("K05", true, undefined, "test")).toBe("stopped");
    await stage("K05", T + 1_000);
    await outbox.flush(LATER, execute);
    expect(sent).toEqual([]);
    expect(outbox.items().find((i) => i.id === waiting.id)!.status).toBe("undone");
    expect(await post("MULAI")).toContain("boleh dikirim lagi");
    await stage("K05", LATER);
    await outbox.flush(LATER + 3_600_000, execute);
    expect(sent).toEqual(["4242"]);
  });

  it("lets the owner answer from their own chat, and a held reminder can still be cancelled", async () => {
    const { post, sent, outbox, stage, execute, tg } = await pushing();
    const waiting = await stage("K05", T);
    await post("stop please");
    await post(`/start ${tg.createOwnerLink().code}`, 1);
    // The owner has not seen the words yet, so the first "go on" shows them.
    expect(await post("/lanjut K05", 1)).toContain('"stop please"');
    expect(await post("/lanjut K05", 1)).toContain("dilanjutkan");
    await post("stop please");
    await outbox.undo(waiting.id, LATER);
    await outbox.flush(LATER, execute);
    expect(sent).toEqual([]);
    expect(await post("/ya K05", 1)).toContain("Tidak ada lagi pengingat");
    expect(await post("/ya K05", 1)).toContain("Tidak ada pertanyaan");
  });

  it.each(["kapan jatuh tempo?", "jangan lupa kirim tagihan", "udah dikirim ya"])("does not hold after %j", async (word) => {
    const { post, sent, outbox, stage, execute, tg } = await pushing();
    await stage("K05", T);
    await post(word);
    await outbox.flush(LATER, execute);
    expect(sent).toEqual(["4242"]);
    expect(tg.stopQuestions()).toEqual([]);
  });

  it("ends a reminder staged after the STOP as not sent, and a later MULAI does not bring it back", async () => {
    const { post, sent, outbox, stage, execute, tg } = await pushing();
    await post("stop");
    const later = await stage("K05", T);
    await outbox.flush(LATER, execute);
    expect(outbox.items().find((i) => i.id === later.id)).toMatchObject({ status: "undone", error: "penghuni minta berhenti" });
    await post("MULAI");
    await outbox.flush(LATER + 3_600_000, execute);
    expect(sent).toEqual([]);
    // A second code for a stopped chat is stopped too.
    await post("stop");
    await post(`/start ${tg.createLink("K06").code}`);
    const other = await stage("K06", LATER);
    await outbox.flush(LATER + 7_200_000, execute);
    expect(outbox.items().find((i) => i.id === other.id)!.status).toBe("undone");
    expect(sent).toEqual([]);
  });
});
