import { createHash } from "node:crypto";
import { describe, expect, it } from "vitest";
import { loadFixtureRulebook } from "@reeve/pipeline";
import { MockRail } from "@reeve/rails";
import { GenericOperator, newGenericOperation, newOperation, Operator, type GenericOperation } from "../src/index";

const now = new Date("2026-12-21T12:00:00Z");
const rulebook = loadFixtureRulebook("bimbel-cerdas");
const details = (tool = "MESSAGE_TOOL") => ({ createdAt: now.toISOString(), actionKey: "original-action", call: { connector: "mock", tool, args: { text: "Invoice reminder" } }, ref: "reminder" });

function generic(tool = "MESSAGE_TOOL") {
  const op = newGenericOperation({ id: "op", rulebookId: "rulebook", receiptHash: "receipt", datasetId: "sample", startDate: "2026-12-21", now }) as GenericOperation;
  const check = details(tool);
  op.held.push({ id: "hold", date: "2026-12-21", key: "sample", rule: "rule", kind: "send_check", tool, connector: "mock", args: { text: "Invoice reminder" }, text: "Was this already sent?", status: "open", needsPasskey: true, sendCheck: check });
  const calls: Record<string, unknown>[] = [];
  const receipts: string[] = [];
  const snapshots: GenericOperation[] = [];
  let failSave = false;
  let clock = now;
  const operator = new GenericOperator(op, rulebook, {
    runRules: async () => ({ events: [], violations: [] }), records: async () => [],
    execute: async (_connector, _tool, args) => { calls.push(args); return { ok: true, connector: "mock" }; },
    record: (event) => { receipts.push(event.event); }, durable: async () => undefined,
    savedState: async () => { if (failSave) throw new Error("storage failed"); snapshots.push(structuredClone(op)); }, save: () => undefined, now: () => clock,
  });
  (operator as unknown as { allowed: Set<string> }).allowed.add(tool);
  return { op, operator, calls, receipts, snapshots, setSaveFailure: () => { failSave = true; }, setNow: (next: Date) => { clock = next; } };
}

describe("owner resolves uncertain sends", () => {
  it("requires approval and records an already sent answer without sending", async () => {
    const e = generic();
    await expect(e.operator.resolveSendCheck("hold", "already_sent", false)).rejects.toThrow("approval");
    expect(e.receipts).toEqual([]);
    await e.operator.resolveSendCheck("hold", "already_sent", true);
    expect(e.op.done).toContain("send:original-action");
    expect(e.receipts).toEqual(["message_logged"]);
    const retry = (e.operator as unknown as { send: (a: Record<string, unknown>, k: string) => Promise<void> }).send.bind(e.operator);
    await retry({ date: "2026-12-21", key: "sample", rule: "rule", tool: "MESSAGE_TOOL", connector: "mock", args: { text: "Invoice reminder" } }, "original-action");
    expect(e.calls).toEqual([]);
  });

  it("runs a confirmed retry once even for simultaneous repeat requests", async () => {
    const e = generic();
    const results = await Promise.allSettled([
      e.operator.resolveSendCheck("hold", "send_again", true),
      e.operator.resolveSendCheck("hold", "send_again", true),
    ]);
    expect(results.map((r) => r.status).sort()).toEqual(["fulfilled", "rejected"]);
    expect(e.calls).toEqual([{ text: "Invoice reminder" }]);
    expect(e.receipts).toContain("send_started");
  });

  it("stores the claimed answer before sending so a restart cannot repeat it", async () => {
    const e = generic();
    await e.operator.resolveSendCheck("hold", "send_again", true);
    expect(e.snapshots[0]!.held[0]!.status).toBe("noted");
    e.op.held[0] = structuredClone(e.snapshots[0]!.held[0]!);
    await expect(e.operator.resolveSendCheck("hold", "send_again", true)).rejects.toThrow();
    expect(e.calls).toHaveLength(1);
  });

  it("does not call the sender when the claimed answer cannot be stored", async () => {
    const e = generic();
    e.setSaveFailure();
    await expect(e.operator.resolveSendCheck("hold", "send_again", true)).rejects.toThrow("storage failed");
    expect(e.calls).toEqual([]);
  });

  it.each(["already_sent", "send_again"] as const)("declines %s after 24 hours", async (choice) => {
    const e = generic();
    e.setNow(new Date(now.getTime() + 24 * 60 * 60 * 1000));
    const item = await e.operator.resolveSendCheck("hold", choice, true);
    expect(item.status).toBe("declined");
    expect(e.calls).toEqual([]);
    expect(e.receipts).toEqual(["blocked"]);
  });

  it("accepts a confirmed answer just before the deadline", async () => {
    const e = generic();
    e.setNow(new Date(now.getTime() + 24 * 60 * 60 * 1000 - 1));
    expect((await e.operator.resolveSendCheck("hold", "already_sent", true)).status).toBe("noted");
    expect(e.calls).toEqual([]);
  });

  it("fails closed for old questions that lack the saved call", async () => {
    const e = generic();
    delete e.op.held[0]!.sendCheck;
    expect((await e.operator.resolveSendCheck("hold", "send_again", true)).status).toBe("declined");
    expect(e.calls).toEqual([]);
  });

  it("keeps the original payment idempotency key", async () => {
    const e = generic("MOCK_CREATE_INVOICE");
    await e.operator.resolveSendCheck("hold", "send_again", true);
    const expected = createHash("sha256").update("op:original-action").digest("hex").slice(0, 40);
    expect(e.calls).toEqual([{ text: "Invoice reminder", idempotency_key: expected }]);
  });

  it("refuses a retry when the saved call has changed", async () => {
    const e = generic();
    e.op.held[0]!.args!.text = "Changed";
    await expect(e.operator.resolveSendCheck("hold", "send_again", true)).rejects.toThrow("changed");
    expect(e.calls).toEqual([]);
  });

  it("retries the saved call on the other operation path once", async () => {
    const op = newOperation({ id: "op", rulebookId: "rulebook", receiptHash: "receipt", rail: "mock", startDate: "2026-12-21", tenants: [], now });
    op.exceptions.push({ id: "hold", date: "2026-12-21", tenant: "sample", kind: "send_check", amount: 0, text: "Was this already sent?", status: "open", needsPasskey: true, sendCheck: details() });
    const calls: unknown[] = [];
    const operator = new Operator(op, rulebook, [], { rail: new MockRail(), runRules: async () => ({ events: [], violations: [] }), record: () => undefined, durable: async () => undefined, savedState: async () => undefined, save: () => undefined, now: () => now, send: async (call) => { calls.push(call); return { ok: true, connector: "mock" }; } });
    await operator.resolveSendCheck("hold", "send_again", true);
    await expect(operator.resolveSendCheck("hold", "send_again", true)).rejects.toThrow();
    expect(calls).toEqual([details().call]);
  });
});
