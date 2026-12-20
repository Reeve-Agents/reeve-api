import { describe, expect, it, vi } from "vitest";
import { newGenericOperation } from "@reeve/broker";
import { approvedRulebook, setup } from "./helpers";

vi.mock("@simplewebauthn/server", async (load) => ({
  ...await load<typeof import("@simplewebauthn/server")>(),
  generateAuthenticationOptions: async () => ({ challenge: "test-challenge" }),
  verifyAuthenticationResponse: async () => ({ verified: true, authenticationInfo: { newCounter: 1 } }),
}));

describe("send-check owner approval", () => {
  it("declines an old send-check on read and records the expiry once", async () => {
    const h = setup();
    const op = newGenericOperation({ id: "sample-op", rulebookId: "rulebook", receiptHash: "receipt", datasetId: "sample", startDate: "2026-12-21" });
    op.held.push({ id: "hold", date: "2026-12-21", key: "sample", rule: "rule", kind: "send_check", text: "Was this already sent?", status: "open", needsPasskey: true, sendCheck: { createdAt: new Date(Date.now() - 24 * 60 * 60 * 1000).toISOString(), actionKey: "original", call: { connector: "log", tool: "LOG", args: {} }, ref: "reminder" } });
    h.store.data.genericOperations[op.id] = op;
    const first = await h.call("GET", `/operations/${op.id}`);
    expect(first.json.held[0].status).toBe("declined");
    await h.call("GET", `/operations/${op.id}`);
    expect(h.ledger.entries().filter((e) => e.kind === "operation" && e.event === "blocked")).toHaveLength(1);
    expect(op.sent).toEqual([]);
  });

  it("requires a passkey, binds the answer and saved action, and consumes approval once", async () => {
    const h = setup();
    const rb = await approvedRulebook(h, "generic");
    const receipt = h.store.data.rulebooks[rb.id]!.approval!.receiptHash;
    const op = newGenericOperation({ id: "sample-op", rulebookId: rb.id, receiptHash: receipt, datasetId: "sample", startDate: "2026-12-21" });
    const original = { connector: "log", tool: "LOG", args: { text: "Invoice reminder" } };
    op.held.push({ id: "hold", date: "2026-12-21", key: "sample", rule: "rule", kind: "send_check", tool: original.tool, connector: original.connector, args: { ...original.args }, text: "Was this already sent?", status: "open", needsPasskey: true, sendCheck: { createdAt: new Date().toISOString(), actionKey: "original", call: original, ref: "reminder" } });
    h.store.data.genericOperations[op.id] = op;
    const path = `/operations/${op.id}/send-check/hold`;
    const decision = await h.call("GET", path);
    expect(decision.json.wording.en.send_again).toBe("No, send again");
    expect(decision.json.wording.id.send_again).toBe("Belum, kirim lagi");
    const keys = h.store.data.passkeys.splice(0);
    expect((await h.call("POST", `${path}/options`, { choice: "already_sent" })).status).toBe(409);
    h.store.data.passkeys.push(...keys);
    const options = await h.call("POST", `${path}/options`, { choice: "already_sent" });
    expect(options.status).toBe(200);
    expect(options.json.wording.id.send_again).toBe("Belum, kirim lagi");
    op.held[0]!.args!.text = "Changed";
    expect((await h.call("POST", `${path}/verify`, { response: { id: "cred1" } })).status).toBe(400);
    op.held[0]!.args!.text = "Invoice reminder";
    expect((await h.call("POST", `${path}/options`, { choice: "already_sent" })).status).toBe(200);
    const result = await h.call("POST", `${path}/verify`, { response: { id: "cred1" } });
    expect(result.status).toBe(200);
    expect(op.held[0]!.status).toBe("noted");
    expect(op.sent).toEqual([]);
    expect((await h.call("POST", `${path}/verify`, { response: { id: "cred1" } })).status).toBe(400);
    expect(h.ledger.entries().some((e) => e.kind === "operation" && e.event === "message_logged")).toBe(true);
  });
});
