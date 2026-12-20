import { describe, expect, it } from "vitest";
import { prepareAudit } from "@reeve/auditor";
import { compile } from "@reeve/builder";
import { bimbelRecords, kosMelatiScenario, loadFixtureRulebook, repoRoot, runOperate } from "@reeve/pipeline";
import { MockRail } from "@reeve/rails";
import type { InvoiceRequest } from "@reeve/rails";
import { LocalSandbox } from "@reeve/sandbox";
import { GenericOperator, LedgerWriteError, newGenericOperation, newOperation, Operator, WAS_IT_SENT, type GenericOperation, type RentOperationRecord, type ToolCall } from "../src/index";
import { PaymentsConnector } from "../src/payments";

// Replay safety (gate 11, BL-019): a run that stopped just after a send, before it was marked done, must not send the same thing twice.
// Everything here is mocked: no real sender, no hosted database.

const rb = loadFixtureRulebook("bimbel-cerdas");
const rulesPy = compile(rb).files["rules.py"];
const constraintsJson = prepareAudit(rb, rulesPy).files["constraints.json"]!;

type Call = { connector: string; tool: string; args: Record<string, unknown> };

/** A run that can be "crashed": `crashOn` makes the receipt of the first matching event throw a plain error (not a ledger failure). */
function env() {
  const order: string[] = [];
  const entries: { event: string; ref?: string }[] = [];
  const calls: Call[] = [];
  const state = { crashOn: "", savedStateFails: false, crashed: false };
  return { order, entries, calls, state };
}

function generic(e = env(), op = newGenericOperation({ id: "op_g", rulebookId: "rb", receiptHash: "r", datasetId: "sample", startDate: "2026-11-02" })) {
  const operator = new GenericOperator(op, rb, {
    runRules: (scenario) => runOperate({ repoRoot, rulesPy, constraintsJson, scenario, sandbox: new LocalSandbox() }),
    execute: async (connector, tool, args) => {
      e.calls.push({ connector, tool, args });
      if (tool !== "LOG") e.order.push(`send:${tool}`);
      return { ok: true, connector: tool === "GMAIL_SEND_EMAIL" ? "composio" : "log" };
    },
    records: async () => bimbelRecords().records,
    record: (b) => {
      e.entries.push(b);
      e.order.push(`receipt:${b.event}`);
      if (e.state.crashOn && e.state.crashOn.split(",").includes(b.event) && !e.state.crashed) {
        e.state.crashed = true;
        throw new Error("process died");
      }
    },
    durable: async () => undefined,
    savedState: async () => {
      e.order.push("stored");
      if (e.state.savedStateFails) throw new Error("store unavailable");
    },
    save: () => undefined,
  });
  return { op: op as GenericOperation, operator };
}

const sends = (calls: Call[]) => calls.filter((c) => c.tool !== "LOG");
const key = (c: Call) => `${c.tool}:${String(c.args.chat_id ?? c.args.recipient_email ?? "")}`;

describe("replay: a send that may have gone out is not sent again (BL-019, generic rules)", () => {
  it("a crash right after the send leaves a question, not a second send", async () => {
    const clean = env();
    await generic(clean).operator.advance("2026-11-02");
    const total = sends(clean.calls).length;
    expect(total).toBeGreaterThan(2);

    const e = env();
    e.state.crashOn = "message_sent,message_logged,invoice_created"; // the first outcome receipt after a call is lost
    const first = generic(e);
    await expect(first.operator.advance("2026-11-02")).rejects.toThrow("process died");
    expect(sends(e.calls)).toHaveLength(1);

    // A new process: it only has the stored copy of the operation record.
    const stored = structuredClone(first.op) as GenericOperation;
    expect(stored.sending).toHaveLength(1);
    expect(stored.done ?? []).not.toContain(stored.sending![0]!);
    const second = generic(e, stored);
    await second.operator.advance("2026-11-02");

    // The uncertain send was not repeated; everything else went out once. Total sends equal a clean run.
    expect(sends(e.calls)).toHaveLength(total);
    expect(sends(e.calls).map(key)).toEqual(sends(clean.calls).map(key));
    const asked = stored.held.filter((h) => h.kind === "send_check");
    expect(asked).toHaveLength(1);
    expect(asked[0]!).toMatchObject({ status: "open", needsPasskey: true });
    expect(asked[0]!.text).toContain(WAS_IT_SENT);
    const raised = (x: { entries: { event: string }[] }) => x.entries.filter((y) => y.event === "exception_raised").length;
    expect(raised(e)).toBe(raised(clean) + 1); // the approval requests of a clean run, plus the one question

    // Answering closes it as noted. Nothing is sent by the answer.
    const before = sends(e.calls).length;
    const closed = await second.operator.resolveSendCheck(asked[0]!.id, "already_sent", true);
    expect(closed.status).toBe("noted");
    expect(sends(e.calls)).toHaveLength(before);
  });

  it("uses the original saved call when replay produces different arguments", async () => {
    const e = env();
    e.state.crashOn = "message_sent,message_logged";
    const { op, operator } = generic(e);
    (operator as unknown as { allowed: Set<string> }).allowed.add("MESSAGE_TOOL");
    const send = (operator as unknown as { send: (a: Record<string, unknown>, k: string) => Promise<void> }).send.bind(operator);
    const action = { date: "2026-11-02", key: "sample", rule: "R1", tool: "MESSAGE_TOOL", connector: "mock", args: { text: "Original invoice reminder" } };
    await expect(send(action, "original-key")).rejects.toThrow("process died");
    const second = generic(e, structuredClone(op));
    (second.operator as unknown as { allowed: Set<string> }).allowed.add("MESSAGE_TOOL");
    const retry = (second.operator as unknown as { send: (a: Record<string, unknown>, k: string) => Promise<void> }).send.bind(second.operator);
    await retry({ ...action, args: { text: "Changed reminder" } }, "original-key");
    const held = second.op.held.find((h) => h.kind === "send_check")!;
    expect(held.args).toEqual({ text: "Original invoice reminder" });
    await second.operator.resolveSendCheck(held.id, "send_again", true);
    expect(e.calls.map((call) => call.args)).toEqual([{ text: "Original invoice reminder" }, { text: "Original invoice reminder" }]);
  });

  it("the mark is stored after the receipt and before the call", async () => {
    const e = env();
    await generic(e).operator.advance("2026-11-02");
    const at = e.order.flatMap((o, i) => (o.startsWith("send:") ? [i] : []));
    expect(at.length).toBeGreaterThan(0);
    for (const i of at) expect(e.order.slice(i - 2, i)).toEqual(["receipt:send_started", "stored"]);
  });

  it("when the mark cannot be stored, nothing is sent, no mark is left, and a retry later works without a question", async () => {
    const e = env();
    e.state.savedStateFails = true;
    const { op, operator } = generic(e);
    const err = await operator.advance("2026-11-02").catch((x) => x);
    expect(err).toBeInstanceOf(LedgerWriteError);
    expect(sends(e.calls)).toEqual([]);
    expect(op.sending ?? []).toEqual([]);
    expect(op.clock).toBeNull();

    e.state.savedStateFails = false;
    await operator.advance("2026-11-02");
    expect(sends(e.calls).length).toBeGreaterThan(0);
    expect(op.held.filter((h) => h.kind === "send_check")).toEqual([]);
  });

  it("a receipt stored but no mark yet (the ledger failed first) replays as a normal send, no question", async () => {
    const e = env();
    const { op, operator } = generic(e);
    // Pretend an earlier run stored the receipt for every action and stopped before the sender was called.
    const probe = generic(env());
    await probe.operator.advance("2026-11-02");
    op.started = [...(probe.op.done ?? [])];
    await operator.advance("2026-11-02");
    expect(sends(e.calls).length).toBeGreaterThan(0);
    expect(op.held.filter((h) => h.kind === "send_check")).toEqual([]);
  });

  it("the marks are cleared when the clock moves, so the next day is not mistaken for a replay", async () => {
    const { op, operator } = generic();
    await operator.advance("2026-11-02");
    expect(op).not.toHaveProperty("sending");
    expect(op).not.toHaveProperty("started");
    expect(op).not.toHaveProperty("done");
  });

  it("an uncertain payment is held and retry uses the original idempotency key", async () => {
    const e = env();
    const op = newGenericOperation({ id: "op_p", rulebookId: "rb", receiptHash: "r", datasetId: "sample", startDate: "2026-11-02" });
    const { operator } = generic(e, op);
    const send = (operator as unknown as { send: (a: Record<string, unknown>, k: string) => Promise<void> }).send.bind(operator);
    // The tool must be named by the rulebook, so use one it already allows by borrowing the allowed set.
    (operator as unknown as { allowed: Set<string> }).allowed.add("MOCK_CREATE_INVOICE");
    const action = { date: "2026-11-02", key: "S01", rule: "R1", tool: "MOCK_CREATE_INVOICE", connector: "payments", args: { amount: "1000", customer_name: "X" } };
    await send(action, "R1:S01");
    // An uncertain payment is held. The approved retry uses the original key.
    (op as GenericOperation).sending = ["send:R1:S01"];
    (op as GenericOperation).done = [];
    await send(action, "R1:S01");
    const held = op.held.find((h) => h.kind === "send_check")!;
    expect(held).toBeDefined();
    await operator.resolveSendCheck(held.id, "send_again", true);
    await expect(operator.resolveSendCheck(held.id, "send_again", true)).rejects.toThrow();
    const calls = e.calls.filter((c) => c.tool === "MOCK_CREATE_INVOICE");
    expect(calls).toHaveLength(2);
    expect(calls[0]!.args.idempotency_key).toBe(calls[1]!.args.idempotency_key);
    expect(String(calls[0]!.args.idempotency_key)).toHaveLength(40);
    expect(held.status).toBe("noted");
  });
});

describe("replay: payment invoices use the key the broker passes (BL-019)", () => {
  const args = { amount: 500000, description: "SPP", customer_name: "Eka", customer_ref: "S05", due_date: "2026-11-01" };

  it("the same idempotency key gives one invoice, even if the call is made twice", async () => {
    const created: InvoiceRequest[] = [];
    const rail = new MockRail();
    const spy = { ...rail, createInvoice: async (r: InvoiceRequest) => (created.push(r), rail.createInvoice(r)) } as unknown as MockRail;
    const conn = new PaymentsConnector(() => spy);
    const a = await conn.execute("MOCK_CREATE_INVOICE", { ...args, idempotency_key: "k1" });
    const b = await conn.execute("MOCK_CREATE_INVOICE", { ...args, idempotency_key: "k1" });
    expect(created).toHaveLength(2);
    expect(created[0]?.idempotencyKey).toBe(created[1]?.idempotencyKey);
    expect((a.data as { invoice_id: string }).invoice_id).toBe((b.data as { invoice_id: string }).invoice_id);
  });

  it("a replay after midnight keeps the same key (the due date does not change it), another key or amount does", async () => {
    const keys: string[] = [];
    const rail = new MockRail();
    const spy = { ...rail, createInvoice: async (r: InvoiceRequest) => (keys.push(r.idempotencyKey ?? ""), rail.createInvoice(r)) } as unknown as MockRail;
    const conn = new PaymentsConnector(() => spy);
    await conn.execute("MOCK_CREATE_INVOICE", { ...args, idempotency_key: "k1" });
    await conn.execute("MOCK_CREATE_INVOICE", { ...args, due_date: "2026-11-02", idempotency_key: "k1" });
    await conn.execute("MOCK_CREATE_INVOICE", { ...args, idempotency_key: "k2" });
    await conn.execute("MOCK_CREATE_INVOICE", { ...args, amount: 600000, idempotency_key: "k1" });
    expect(keys[0]).toBe(keys[1]);
    expect(keys[2]).not.toBe(keys[0]);
    expect(keys[3]).not.toBe(keys[0]);
  });

  it("without a key from the broker the old behaviour holds: the same bill twice is one invoice", async () => {
    const keys: string[] = [];
    const rail = new MockRail();
    const spy = { ...rail, createInvoice: async (r: InvoiceRequest) => (keys.push(r.idempotencyKey ?? ""), rail.createInvoice(r)) } as unknown as MockRail;
    const conn = new PaymentsConnector(() => spy);
    await conn.execute("MOCK_CREATE_INVOICE", args);
    await conn.execute("MOCK_CREATE_INVOICE", args);
    expect(keys[0]).toBe(keys[1]);
  });
});

describe("replay: rent bills and reminders (any run that sends invoices or messages)", () => {
  const tenants = kosMelatiScenario().tenants;
  const rent = loadFixtureRulebook();
  const rentPy = compile(rent).files["rules.py"];
  const rentConstraints = prepareAudit(rent, rentPy).files["constraints.json"]!;

  function rentRun(e = env(), existing?: RentOperationRecord) {
    const sent: ToolCall[] = [];
    const op =
      existing ??
      newOperation({ id: "op_r", rulebookId: "rb", receiptHash: "r".repeat(64), rail: "mock", startDate: "2026-11-01", tenants, contacts: { K01: { telegram_chat_id: "9001" } } });
    const operator = new Operator(op, rent, tenants, {
      rail: new MockRail(),
      runRules: (scenario) => runOperate({ repoRoot, rulesPy: rentPy, constraintsJson: rentConstraints, scenario, sandbox: new LocalSandbox() }),
      record: (b) => {
        e.entries.push(b);
        e.order.push(`receipt:${b.event}`);
        if (e.state.crashOn && e.state.crashOn.split(",").includes(b.event) && !e.state.crashed) {
          e.state.crashed = true;
          throw new Error("process died");
        }
      },
      durable: async () => undefined,
      savedState: async () => {
        e.order.push("stored");
      },
      save: () => undefined,
      send: async (c) => {
        sent.push(c);
        e.order.push(`send:${c.tool}`);
        return { ok: true, connector: "composio" };
      },
      now: () => new Date("2026-10-18T03:00:00Z"),
    });
    return { op, operator, sent };
  }

  it("a crash right after a message left asks the owner and sends nothing again; one invoice per key; the answer closes it as noted", async () => {
    const clean = rentRun();
    await clean.operator.advance("2026-11-01");

    const e = env();
    e.state.crashOn = "message_sent,message_logged";
    const first = rentRun(e);
    await expect(first.operator.advance("2026-11-01")).rejects.toThrow("process died");
    expect(first.sent).toHaveLength(1);

    const stored = structuredClone(first.op) as RentOperationRecord;
    const second = rentRun(e, stored);
    await second.operator.advance("2026-11-01");

    // Same number of messages as a clean run, the one that may have gone out is not repeated.
    expect(first.sent.length + second.sent.length).toBe(clean.sent.length);
    expect(new Set(stored.invoices.map((i) => i.key)).size).toBe(stored.invoices.length);
    const asked = stored.exceptions.filter((x) => x.kind === "send_check");
    expect(asked).toHaveLength(1);
    expect(asked[0]!.text).toContain(WAS_IT_SENT);
    expect(asked[0]!.status).toBe("open");

    const closed = await second.operator.resolveSendCheck(asked[0]!.id, "already_sent", true);
    expect(closed.status).toBe("noted");
    expect(first.sent.length + second.sent.length).toBe(clean.sent.length);
    await expect(second.operator.refund(asked[0]!.id, true)).rejects.toThrow();
  });
});
