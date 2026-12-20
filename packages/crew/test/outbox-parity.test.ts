// T-PL-852: the outbox undo and crash cases are one shared list (docs/06-design/rnd/fixtures/outbox-parity/cases.json).
// This test runs every case through the TypeScript outbox. The Rust twin (crates/reeve-control/tests/outbox_parity.rs)
// runs the same file through the Rust outbox and mock connector. Both must give the same item statuses, send counts,
// refusal reasons and receipt counts at every step, so a change on one side that the other does not follow fails here.
// All values are invented; clocks are fixed offsets from a fake start. To change a case, edit the JSON by hand: it is the
// contract, not a recording.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { Ladder, type Level, Outbox, UndoRefused } from "../src/index";
import { testDeps } from "./helpers";

const file = join(__dirname, "../../../docs/06-design/rnd/fixtures/outbox-parity/cases.json");
const T0 = Date.parse("2026-12-01T03:00:00Z");

type FixLevel = "do" | "do_and_report" | "ask_if_unusual" | "ask";
const LEVEL: Record<FixLevel, Level> = { do: "auto", do_and_report: "auto_digest", ask_if_unusual: "ask_if_unusual", ask: "ask" };
const BACK = Object.fromEntries(Object.entries(LEVEL).map(([k, v]) => [v, k]));
const STATUS: Record<string, string> = { staged: "staged", running: "in_flight", done: "sent", failed: "failed", unknown: "unknown", undone: "undone" };

interface Step {
  op: "stage" | "undo" | "flush" | "restart";
  item?: string;
  at_s: number;
  connector?: "accept" | "not_delivered" | "crash";
  expect?: { verdict?: string; level_after?: string; message_id?: string; statuses?: Record<string, string>; calls?: number; crashed?: boolean; persisted?: Record<string, string> };
}
interface Case {
  id: string;
  title: string;
  level: FixLevel;
  steps: Step[];
  final: { statuses: Record<string, string>; calls: Record<string, number>; receipts: Record<string, number>; chain_ok: boolean };
}
const fixture = JSON.parse(readFileSync(file, "utf8")) as { undo_window_s: number; cases: Case[] };

const at = (s: number) => T0 + s * 1000;

async function runCase(c: Case) {
  const t = await testDeps();
  let disk = "{}"; // what a restarted process finds on disk
  const makeStore = (json: string) => {
    const store = {
      data: JSON.parse(json) as object,
      save() {
        disk = JSON.stringify(store.data);
      },
    };
    return store;
  };
  const ladder = new Ladder(t.ws);
  ladder.state.levels.reminder = { level: LEVEL[c.level], since_seq: -1 };
  let box = new Outbox(t.ws, makeStore(disk), ladder);
  const ids = new Map<string, string>();
  const calls = new Map<string, number>();
  let total = 0;
  const connector = (kind: string) => async (_tool: string, a: Record<string, unknown>) => {
    const to = String(a.to);
    calls.set(to, (calls.get(to) ?? 0) + 1);
    total++;
    if (kind === "crash") return new Promise<never>(() => {}); // the program stops here and never answers
    return { ok: kind === "accept", via: "log" };
  };
  const statuses = () => Object.fromEntries(box.items().map((i) => [i.args.to as string, STATUS[i.status]!]));
  const where = (n: number, s: Step) => `${c.id} step ${n + 1} (${s.op} ${s.item ?? ""} at ${s.at_s}s)`;

  for (const [n, s] of c.steps.entries()) {
    const w = where(n, s);
    if (s.op === "stage") {
      const i = await box.stage({ action_class: "reminder", tool: "TELEGRAM_SEND_MESSAGE", args: { to: s.item, template: "remind" }, subject: s.item }, at(s.at_s));
      ids.set(s.item!, i.id);
    } else if (s.op === "undo") {
      let verdict = "undone";
      let message = "";
      let levelAfter = "";
      try {
        const r = await box.undo(ids.get(s.item!) ?? "ob_missing", at(s.at_s));
        levelAfter = BACK[r.level]!;
      } catch (e) {
        if (!(e instanceof UndoRefused)) throw e;
        verdict = `refused:${{ sent: "too_late", undone: "already_undone", missing: "missing" }[e.code]}`;
        message = e.message;
      }
      expect(verdict, w).toBe(s.expect!.verdict);
      if (s.expect!.level_after) expect(levelAfter, w).toBe(s.expect!.level_after);
      if (s.expect!.message_id) expect(message, w).toBe(s.expect!.message_id);
      expect(statuses(), w).toEqual(s.expect!.statuses);
    } else if (s.op === "flush") {
      if (s.connector === "crash") {
        void box.flush(at(s.at_s), connector("crash")); // never finishes, like a stopped program
        for (let k = 0; k < 50 && total < s.expect!.calls!; k++) await new Promise((r) => setTimeout(r, 1));
        expect(total, w).toBe(s.expect!.calls);
        // Only what reached the disk survives the crash.
        const persisted = makeStore(disk).data as { meko_outbox?: { args: { to: string }; status: string }[] };
        expect(Object.fromEntries((persisted.meko_outbox ?? []).map((i) => [i.args.to, STATUS[i.status]])), w).toEqual(s.expect!.persisted);
      } else {
        await box.flush(at(s.at_s), connector(s.connector!));
        expect(statuses(), w).toEqual(s.expect!.statuses);
        expect(total, w).toBe(s.expect!.calls);
      }
    } else {
      // A new process: only the disk and the ledger are left.
      box = new Outbox(t.ws, makeStore(disk), ladder);
      await box.recover(at(s.at_s));
      expect(statuses(), w).toEqual(s.expect!.statuses);
    }
  }

  expect(statuses(), `${c.id} final`).toEqual(c.final.statuses);
  expect(Object.fromEntries([...new Set(Object.keys(c.final.calls))].map((k) => [k, calls.get(k) ?? 0])), `${c.id} calls`).toEqual(c.final.calls);
  const count = (action: string) => t.ws.decisions({ action_class: "reminder" }).filter((d) => d.action === action).length;
  expect({ staged: count("auto_stage"), sent: count("auto_run"), undone: count("undo"), failed: count("auto_failed"), unknown: count("auto_unknown") }, `${c.id} receipts`).toEqual(c.final.receipts);
  expect(t.ws.ledger.verify() === null, `${c.id} chain`).toBe(c.final.chain_ok);
}

describe("outbox parity fixture (T-PL-852)", () => {
  it("is the list both sides promise to run", () => {
    expect(fixture.undo_window_s).toBe(600);
    expect(fixture.cases.length).toBeGreaterThanOrEqual(19);
    expect(fixture.cases.filter((c) => c.id.startsWith("crash-")).length).toBeGreaterThanOrEqual(4);
    expect(new Set(fixture.cases.map((c) => c.id)).size).toBe(fixture.cases.length);
  });

  for (const c of fixture.cases) it(`${c.id}: ${c.title}`, () => runCase(c));
});
