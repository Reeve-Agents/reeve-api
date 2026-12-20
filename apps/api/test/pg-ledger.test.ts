import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it, vi } from "vitest";
import { Ledger } from "@reeve/receipts";
import { LEDGER_PAUSED } from "@reeve/broker";
import { openPostgres } from "../src/pg";
import { fakePg } from "./fake-pg";
import { approvedRulebook, setup, waitForOperation } from "./helpers";

// Postgres is always the fake in ./fake-pg: these tests never reach a hosted database.

const opEntry = (ref: string) => ({ kind: "operation" as const, at: "2026-11-01T00:00:00Z", operation_id: "op_1", rail: "mock", receipt_hash: "r".repeat(64), event: "send_started" as const, ref });

async function workspace(pg = fakePg(), id = "w1") {
  const p = await openPostgres("postgres://fake.invalid/db", pg.client);
  const ws = await p.openWorkspace(id);
  return { pg, p, ws, ledger: ws.ledger };
}

describe("hosted ledger: the receipt is stored before anything is sent (gate 11, BL-018)", () => {
  it("T-VF-103: durable() waits for the insert and rejects while Postgres cannot take it", async () => {
    const { pg, ledger } = await workspace();
    ledger.append(opEntry("a"));
    await ledger.durable();
    expect(pg.rows("w1")).toHaveLength(1);

    pg.state.failLedger = true;
    ledger.append(opEntry("b"));
    await expect(ledger.durable()).rejects.toThrow(/connection lost/);
    expect(pg.rows("w1")).toHaveLength(1); // the second receipt is not stored, and the caller is told
  });

  it("T-VF-103: a failed row is retried first, so the stored chain has no gap and stays in order", async () => {
    const { pg, ledger } = await workspace();
    pg.state.failLedger = true;
    for (const ref of ["a", "b", "c"]) ledger.append(opEntry(ref));
    await expect(ledger.durable()).rejects.toThrow();
    expect(pg.rows("w1")).toEqual([]);

    pg.state.failLedger = false;
    await ledger.durable();
    expect(pg.rows("w1").map((e) => e.ref)).toEqual(["a", "b", "c"]);
    expect(pg.rows("w1").map((e) => e.seq)).toEqual([0, 1, 2]);
    expect(ledger.verify()).toBeNull();
  });

  it("a row whose answer was lost is stored once, not twice, when it is retried", async () => {
    const { pg, ledger } = await workspace();
    pg.state.failLedger = true;
    pg.state.landThenFail = true;
    ledger.append(opEntry("a"));
    await expect(ledger.durable()).rejects.toThrow();
    pg.state.failLedger = false;
    await ledger.durable();
    expect(pg.rows("w1")).toHaveLength(1);
  });

  it("the failure is logged, not thrown, for entries nothing waits on (approvals, exceptions)", async () => {
    const err = vi.spyOn(console, "error").mockImplementation(() => undefined);
    const { pg, ledger } = await workspace();
    pg.state.failLedger = true;
    expect(() => ledger.append(opEntry("a"))).not.toThrow();
    await new Promise((r) => setTimeout(r, 5));
    expect(err).toHaveBeenCalledWith(expect.stringContaining("will retry"), expect.any(String));
    pg.state.failLedger = false;
    await ledger.durable(); // the next wait still stores it
    expect(pg.rows("w1")).toHaveLength(1);
    err.mockRestore();
  });

  it("T-VF-851: a failing ledger does not hold up document snapshots, and a failing snapshot does not block a receipt", async () => {
    const err = vi.spyOn(console, "error").mockImplementation(() => undefined);
    const { pg, ws, ledger } = await workspace();
    pg.state.failLedger = true;
    ws.store.save();
    await new Promise((r) => setTimeout(r, 5));
    expect(pg.docs.has("ws:w1")).toBe(true);

    pg.state.failLedger = false;
    pg.state.failDocs = true;
    ledger.append(opEntry("a"));
    await ledger.durable();
    expect(pg.rows("w1")).toHaveLength(1);
    err.mockRestore();
  });

  it("close() stores the rows that are still waiting before it closes the pool", async () => {
    const { pg, p, ledger } = await workspace();
    ledger.append(opEntry("a"));
    ledger.append(opEntry("b"));
    await p.close();
    expect(pg.rows("w1")).toHaveLength(2);
    expect(pg.state.ended).toBe(true);
  });

  it("a reopened workspace sees the stored chain, and the file ledger is durable as soon as it writes", async () => {
    const first = await workspace();
    first.ledger.append(opEntry("a"));
    await first.ledger.durable();
    const again = await workspace(first.pg);
    expect(again.ledger.entries().map((e) => e.seq)).toEqual([0]);

    const file = new Ledger(join(mkdtempSync(join(tmpdir(), "reeve-pg-")), "ledger.jsonl"));
    file.append(opEntry("x"));
    await expect(file.durable()).resolves.toBeUndefined();
  });
});

describe("hosted ledger through the API: a run that cannot record pauses and sends nothing", () => {
  async function run() {
    const pg = fakePg();
    const { ws } = await workspace(pg, "w1");
    const h = setup(undefined, { ledger: ws.ledger });
    const rb = await approvedRulebook(h);
    const op = (await h.call("POST", `/rulebooks/${rb.id}/operations`, { rail: "mock" })).json;
    const advance = async (to: string) => {
      expect((await h.call("POST", `/operations/${op.id}/advance`, { to })).status).toBe(202);
      return waitForOperation(h.call, op.id);
    };
    return { pg, ledger: ws.ledger, h, op, advance };
  }

  it("BR-016, gate 11: with the ledger down the run is paused with the plain message, nothing is billed, the clock stays", async () => {
    const { pg, ledger, op, advance } = await run();
    pg.state.failLedger = true;
    const state = await advance("2026-11-01");
    expect(state.status).toBe("error");
    expect(state.error).toBe(LEDGER_PAUSED);
    expect(state.error).toBe("Reeve could not record this. Paused.");
    expect(state.invoices).toHaveLength(0); // nothing was handed to the payment rail
    expect(state.clock).toBeNull();
    expect(ledger.entries().some((e) => e.kind === "operation" && e.event === "invoice_created")).toBe(false);
    expect(pg.rows("w1").some((e) => e.event === "invoice_created")).toBe(false);
    expect(op.id).toBeTruthy();
  });

  it("D-09: after recovery the held actions go out in order, each with a stored receipt, and none twice", async () => {
    const { pg, ledger, advance } = await run();
    pg.state.failLedger = true;
    await advance("2026-11-01");
    const startedBefore = ledger.entries().filter((e) => e.kind === "operation" && e.event === "send_started").length;

    pg.state.failLedger = false;
    const state = await advance("2026-11-01");
    expect(state.status).toBe("idle");
    expect(state.invoices.length).toBeGreaterThan(0);

    const stored = pg.rows("w1").filter((e) => e.kind === "operation");
    const started = stored.filter((e) => e.event === "send_started");
    const invoices = stored.filter((e) => e.event === "invoice_created");
    expect(invoices).toHaveLength(state.invoices.length);
    // One intent receipt per invoice, stored before the invoice entry that follows it: the retry added no second one.
    const invoiceIntents = started.filter((e) => String(e.ref).startsWith("invoice:"));
    expect(invoiceIntents).toHaveLength(state.invoices.length);
    expect(started.length).toBeGreaterThanOrEqual(startedBefore);
    for (const intent of invoiceIntents) {
      const outcome = invoices.find((i) => i.tenant === intent.tenant)!;
      expect(Number(intent.seq)).toBeLessThan(Number(outcome.seq));
    }
    // Rows are in the order they were made and the stored chain is whole.
    expect(stored.map((e) => e.seq)).toEqual([...stored.map((e) => e.seq)].sort((a, b) => Number(a) - Number(b)));
    expect(ledger.verify()).toBeNull();
    expect(pg.rows("w1")).toHaveLength(ledger.entries().length);
  });
});

describe("hosted state: the 'about to send' mark is stored before the call (BL-019)", () => {
  const stored = (pg: ReturnType<typeof fakePg>) => (pg.docs.get("w1:state") ?? [...pg.docs.values()][0]) as { railAccounts?: Record<string, string> } | undefined;

  it("Store.durable() waits for the stored snapshot and rejects while Postgres cannot take it", async () => {
    const { pg, ws } = await workspace();
    ws.store.data.railAccounts = { mock: "one" };
    ws.store.save();
    await ws.store.durable();
    expect(stored(pg)?.railAccounts).toEqual({ mock: "one" });

    pg.state.failDocs = true;
    ws.store.data.railAccounts = { mock: "two" };
    ws.store.save();
    await expect(ws.store.durable()).rejects.toThrow(/not stored/);
  });

  it("a snapshot that failed is kept and stored by the next try, not dropped", async () => {
    const err = vi.spyOn(console, "error").mockImplementation(() => undefined);
    const { pg, ws } = await workspace();
    pg.state.failDocs = true;
    ws.store.data.railAccounts = { mock: "kept" };
    ws.store.save();
    await expect(ws.store.durable()).rejects.toThrow();
    expect(stored(pg)?.railAccounts).toBeUndefined();

    pg.state.failDocs = false;
    await ws.store.durable(); // nothing new was saved; the kept snapshot is what gets stored
    expect(stored(pg)?.railAccounts).toEqual({ mock: "kept" });
    err.mockRestore();
  });

  it("nothing waits when nothing is pending, and the file store has nothing extra to wait for", async () => {
    const { ws } = await workspace();
    await expect(ws.store.durable()).resolves.toBeUndefined();
    const { Store } = await import("../src/store");
    await expect(new Store(null).durable()).resolves.toBeUndefined();
  });
});
