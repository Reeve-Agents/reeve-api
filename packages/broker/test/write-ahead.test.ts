import { describe, expect, it } from "vitest";
import { prepareAudit } from "@reeve/auditor";
import { compile } from "@reeve/builder";
import { bimbelRecords, kosMelatiScenario, loadFixtureRulebook, repoRoot, runOperate } from "@reeve/pipeline";
import { MockRail } from "@reeve/rails";
import { LocalSandbox } from "@reeve/sandbox";
import { GenericOperator, LEDGER_PAUSED, LedgerWriteError, newGenericOperation, newOperation, Operator, type ToolCall } from "../src/index";

// Write-ahead (gate 11, BL-018): the receipt is recorded and stored before an action is handed to a sender.
// The "store" here is a stand-in; no hosted database is involved.

const rb = loadFixtureRulebook("bimbel-cerdas");
const rulesPy = compile(rb).files["rules.py"];
const constraintsJson = prepareAudit(rb, rulesPy).files["constraints.json"]!;

/** A ledger store that can be switched off. `order` lists, in time order, every receipt and every hand-off to a sender. */
function store() {
  const state = { down: false, failAfterCalls: Infinity };
  const order: string[] = [];
  const entries: { event: string; ref?: string; tenant?: string }[] = [];
  return {
    state,
    order,
    entries,
    record: (b: { event: string; ref?: string; tenant?: string }) => {
      entries.push(b);
      order.push(`receipt:${b.event}`);
    },
    durable: async () => {
      if (state.down || order.filter((o) => o.startsWith("send:")).length >= state.failAfterCalls) throw new Error("store unavailable");
    },
  };
}

function generic(s = store()) {
  const calls: { connector: string; tool: string; args: Record<string, unknown> }[] = [];
  const op = newGenericOperation({ id: "op_g", rulebookId: "rb", receiptHash: "r", datasetId: "sample", startDate: "2026-11-02" });
  const operator = new GenericOperator(op, rb, {
    runRules: (scenario) => runOperate({ repoRoot, rulesPy, constraintsJson, scenario, sandbox: new LocalSandbox() }),
    execute: async (connector, tool, args) => {
      calls.push({ connector, tool, args });
      if (tool !== "LOG") s.order.push(`send:${tool}`);
      return { ok: true, connector: tool === "GMAIL_SEND_EMAIL" ? "composio" : "log" };
    },
    records: async () => bimbelRecords().records,
    record: s.record,
    durable: s.durable,
    save: () => undefined,
  });
  return { op, operator, calls, s };
}

const sends = <T extends { tool: string }>(calls: T[]) => calls.filter((c) => c.tool !== "LOG");
const key = (c: { tool: string; args: Record<string, unknown> }) => `${c.tool}:${String(c.args.chat_id ?? c.args.recipient_email ?? "")}`;

describe("write-ahead: a send waits for its receipt (gate 11, BL-018)", () => {
  it("T-VF-103: the receipt is recorded before each action is handed to the sender", async () => {
    const { operator, s } = generic();
    await operator.advance("2026-11-02");
    const hand = s.order.flatMap((o, i) => (o.startsWith("send:") ? [i] : []));
    expect(hand.length).toBeGreaterThan(0);
    for (const i of hand) expect(s.order[i - 1]).toBe("receipt:send_started");
  });

  it("T-VF-103: when the receipt cannot be stored, 0 sends, the run pauses with the plain message, the clock stays, the action stays unsent", async () => {
    const { op, operator, calls, s } = generic();
    s.state.down = true;
    const err = await operator.advance("2026-11-02").catch((e) => e);
    expect(err).toBeInstanceOf(LedgerWriteError);
    expect(err.message).toBe("Reeve could not record this. Paused.");
    expect(err.message).toBe(LEDGER_PAUSED);
    expect(sends(calls)).toEqual([]);
    expect(op.clock).toBeNull();
    expect(op.sent.filter((x) => x.tool !== "LOG")).toEqual([]);
  });

  it("D-09: after recovery the held actions go out in the order of a clean run, one receipt each", async () => {
    const clean = generic();
    await clean.operator.advance("2026-11-02");

    const { op, operator, calls, s } = generic();
    s.state.down = true;
    await operator.advance("2026-11-02").catch(() => undefined);
    s.state.down = false;
    await operator.advance("2026-11-02");

    expect(sends(calls).map(key)).toEqual(sends(clean.calls).map(key));
    expect(s.entries.filter((e) => e.event === "send_started")).toHaveLength(sends(calls).length); // the failed try left no second receipt
    expect(op.clock).toBe("2026-11-02");
  });

  it("an action key stops a second send on replay: a pause part-way, then a re-run, sends each action once", async () => {
    const clean = generic();
    await clean.operator.advance("2026-11-02");
    const total = sends(clean.calls).length;
    expect(total).toBeGreaterThan(2);

    const { operator, calls, s } = generic();
    s.state.failAfterCalls = 2; // the store goes down after two sends
    await expect(operator.advance("2026-11-02")).rejects.toBeInstanceOf(LedgerWriteError);
    expect(sends(calls)).toHaveLength(2);

    s.state.failAfterCalls = Infinity;
    await operator.advance("2026-11-02");
    expect(sends(calls).map(key)).toEqual(sends(clean.calls).map(key)); // same list, no repeats
    expect(sends(calls)).toHaveLength(total);
  });

  it("keys are cleared when the clock moves, so the next day is not mistaken for a replay", async () => {
    const { op, operator, calls } = generic();
    await operator.advance("2026-11-02");
    expect(op).not.toHaveProperty("started");
    expect(op).not.toHaveProperty("done");
    const first = calls.length;
    await operator.advance("2026-11-03");
    expect(calls.length).toBeGreaterThan(first);
  });

  it("an action that only goes to the log needs no receipt first", async () => {
    const { operator, s } = generic();
    s.state.down = true;
    // With the store down, only actions meant for a real sender stop the run; a log line is not a send.
    await operator.advance("2026-11-02").catch(() => undefined);
    expect(s.entries.every((e) => e.event === "send_started")).toBe(true);
  });

  it("T-VF-851: an approved held action also waits for its receipt, and stays open until it is recorded", async () => {
    const { op, operator, calls, s } = generic();
    await operator.advance("2026-11-02");
    const held = op.held.find((h) => h.kind === "approval_request")!;
    const before = calls.length;

    s.state.down = true;
    await expect(operator.approve(held.id, true)).rejects.toBeInstanceOf(LedgerWriteError);
    expect(calls.length).toBe(before);
    expect(op.held.find((h) => h.id === held.id)!.status).toBe("open");

    s.state.down = false;
    await operator.approve(held.id, true);
    expect(calls.length).toBe(before + 1);
    expect(calls.at(-1)).toMatchObject({ tool: "TELEGRAM_SEND_MESSAGE", args: { chat_id: "900000011" } });
    expect(op.held.find((h) => h.id === held.id)!.status).not.toBe("open");
    expect(s.entries.filter((e) => e.event === "send_started" && e.ref?.includes("TELEGRAM_SEND_MESSAGE")).length).toBeGreaterThan(0);
  });
});

describe("write-ahead: rent bills and reminders (any run that sends invoices or messages)", () => {
  const tenants = kosMelatiScenario().tenants;
  const rent = loadFixtureRulebook();
  const rentPy = compile(rent).files["rules.py"];
  const rentConstraints = prepareAudit(rent, rentPy).files["constraints.json"]!;

  function rentRun(s = store()) {
    const sent: ToolCall[] = [];
    const rail = new MockRail();
    const op = newOperation({ id: "op_r", rulebookId: "rb", receiptHash: "r".repeat(64), rail: "mock", startDate: "2026-11-01", tenants, contacts: { K01: { telegram_chat_id: "9001" } } });
    const operator = new Operator(op, rent, tenants, {
      rail,
      runRules: (scenario) => runOperate({ repoRoot, rulesPy: rentPy, constraintsJson: rentConstraints, scenario, sandbox: new LocalSandbox() }),
      record: s.record,
      durable: s.durable,
      save: () => undefined,
      send: async (c) => {
        sent.push(c);
        s.order.push(`send:${c.tool}`);
        return { ok: true, connector: "composio" };
      },
      now: () => new Date("2026-10-18T03:00:00Z"),
    });
    return { op, operator, sent, s };
  }

  it("T-VF-103: with the store down no invoice is created and no message leaves", async () => {
    const { op, operator, sent, s } = rentRun();
    s.state.down = true;
    await expect(operator.advance("2026-11-01")).rejects.toThrow(LEDGER_PAUSED);
    expect(op.invoices).toEqual([]);
    expect(sent).toEqual([]);
    expect(op.clock).toBeNull();
  });

  it("D-09: after recovery each invoice and message goes out once, with its receipt recorded first", async () => {
    const { op, operator, sent, s } = rentRun();
    s.state.down = true;
    await operator.advance("2026-11-01").catch(() => undefined);
    s.state.down = false;
    await operator.advance("2026-11-01");

    expect(op.invoices.length).toBeGreaterThan(0);
    expect(new Set(op.invoices.map((i) => i.key)).size).toBe(op.invoices.length); // one invoice per key
    const hand = s.order.flatMap((o, i) => (o.startsWith("send:") ? [i] : []));
    expect(hand).toHaveLength(sent.length);
    // The first try was stopped after its receipt was recorded, so the receipt can sit further back; it is never missing.
    hand.forEach((at, n) => expect(s.order.slice(0, at).filter((o) => o === "receipt:send_started").length).toBeGreaterThan(n));
    expect(s.entries.filter((e) => e.event === "send_started" && e.ref?.startsWith("invoice:"))).toHaveLength(op.invoices.length);
  });
});
